//! Connection manager: keeps one encrypted link per paired peer over the best
//! available path, and moves messages, mail and files over it.
//!
//! Roles:
//! * **Hub** (PC, on mains power): listens on TCP, advertises over mDNS, keeps a
//!   hibernated relay socket per peer (free while idle), pings LAN links every
//!   few minutes so a vanished phone is noticed.
//! * **Satellite** (phone): never polls. It connects when the app says the network
//!   changed, the screen came on, or something needs sending: LAN first (last-known
//!   addresses + mDNS), then the relay. Relay links close after a short idle
//!   period; LAN links stay open (no keepalive traffic from the phone side).
//!
//! Path choice: LAN beats relay. A satellite on the relay that sees a network
//! change tries LAN again and silently swaps links when it works.

mod lan;

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, Weak};
use std::time::Duration;

use sha2::Digest;
use tokio::io::WriteHalf;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex as AsyncMutex, Notify, mpsc};
use tokio::task::AbortHandle;
use tokio::time::timeout;

pub use lan::local_addrs;

use crate::framing::{FrameSource, StreamSink, StreamTransport};
use crate::history::{History, HistoryItem, HistoryKind};
use crate::identity::{DeviceId, DeviceInfo, Identity, Platform};
use crate::mail::{open_mail, seal_mail};
use crate::pairing::{
    PairedPeer, PairingHost, PairingOffer, WifiDirectCredentials, accept_pairing, pair_with_offer,
};
use crate::protocol::{
    ClipboardContent, ClipboardItem, FileMessage, Message, PROTOCOL_VERSION, TransferId,
};
use crate::relay::{RelayClient, RelayEvent, RelayLive, RelaySink, relay_initiator};
use crate::session::{
    ChannelRx, ChannelTx, Preamble, SecureChannel, accept_session, connect_session, read_preamble,
};
use crate::transfer::{
    CHUNK, FileSource, FileStore, Receiver, TransferEvent, TransferState, WINDOW, hash_prefix,
};
use crate::util::{now_ms, random_bytes};
use crate::{Error, Result};

const KEEPALIVE: Duration = Duration::from_secs(240);
const PONG_WAIT: Duration = Duration::from_secs(20);
const RELAY_IDLE: Duration = Duration::from_secs(90);
const HANDSHAKE: Duration = Duration::from_secs(12);
const DIAL: Duration = Duration::from_millis(1500);
const MDNS_WAIT: Duration = Duration::from_millis(2500);
const RELAY_PEER_WAIT: Duration = Duration::from_secs(8);
const TRANSFER_PATIENCE: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Hub,
    Satellite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    Lan,
    Relay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    Offline,
    Connecting,
    /// Satellite off-LAN: not connected right now, but the relay will be used on demand.
    Standby,
    Connected(PathKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Live,
    /// Sealed and handed to the relay; delivered when the peer comes online.
    Mailed,
}

pub struct NodeConfig {
    pub data_dir: PathBuf,
    pub device_name: String,
    pub platform: Platform,
    pub role: Role,
    pub relay_url: Option<String>,
    /// Hub TCP port (falls back to a random port if taken).
    pub lan_port: u16,
    pub files: Arc<dyn FileStore>,
    /// History retention; 0 keeps everything.
    pub history_days: u32,
    /// Use the LAN at all (listen/dial). Off = relay only.
    pub lan: bool,
    /// Hub listen address. Loopback is for tests: it also advertises 127.0.0.1.
    pub lan_bind: std::net::IpAddr,
    pub mdns: bool,
}

impl NodeConfig {
    pub fn new(
        data_dir: impl Into<PathBuf>,
        device_name: &str,
        platform: Platform,
        role: Role,
        files: Arc<dyn FileStore>,
    ) -> Self {
        Self {
            data_dir: data_dir.into(),
            device_name: device_name.into(),
            platform,
            role,
            relay_url: None,
            lan_port: 47800,
            files,
            history_days: 30,
            lan: true,
            lan_bind: std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED),
            mdns: true,
        }
    }
}

/// Callbacks to the app. Called from runtime threads; keep them quick.
#[allow(unused_variables)]
pub trait NodeEvents: Send + Sync + 'static {
    fn link_changed(&self, peer: &DeviceInfo, state: LinkState) {}
    /// The peer said hello on a new link. `protocol` says which message kinds it understands.
    fn hello(&self, peer: &DeviceInfo, protocol: u16) {}
    /// Notifications, clipboard, input, replies… (not file transfer messages).
    fn message(&self, peer: &DeviceInfo, msg: &Message) {}
    fn transfer(&self, peer: &DeviceInfo, ev: &TransferEvent) {}
    /// A history item was added or changed (finished transfer, new preview).
    fn history_added(&self, item: &HistoryItem) {}
    /// Make a small JPEG preview (about 160 px on the long side) of an image, or
    /// `None`. Runs on a blocking thread, so it may take a moment. The node
    /// stores the result with the history item.
    fn thumbnail(&self, src: ThumbSource<'_>) -> Option<Vec<u8>> {
        None
    }
    fn paired(&self, peer: &DeviceInfo) {}
    fn unpaired(&self, peer: &DeviceInfo) {}
}

/// What to make a preview from.
#[derive(Clone, Copy, Debug)]
pub enum ThumbSource<'a> {
    /// Encoded image bytes (a clipboard image).
    Image(&'a [u8]),
    /// A received or sent file: a path, or a content URI on Android.
    Location(&'a str),
}

enum ThumbJob {
    Image(Vec<u8>),
    Location(String),
}

/// File names worth previewing.
pub fn is_image_name(name: &str) -> bool {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "heic" | "heif" | "avif"
    )
}

type SealedMail = ([u8; 16], Vec<u8>);
type TcpTx = ChannelTx<StreamSink<WriteHalf<TcpStream>>>;

enum AnyTx {
    Tcp(TcpTx),
    Relay(ChannelTx<RelaySink>),
}

impl AnyTx {
    async fn send(&mut self, m: &Message) -> Result<()> {
        match self {
            AnyTx::Tcp(t) => t.send(m).await,
            AnyTx::Relay(t) => t.send(m).await,
        }
    }
}

struct Link {
    epoch: u64,
    path: PathKind,
    tx: Arc<AsyncMutex<AnyTx>>,
    tasks: Vec<AbortHandle>,
    last_rx: Arc<AtomicU64>,
    last_tx: Arc<AtomicU64>,
    /// From the peer's `Hello`; 0 until it arrives.
    peer_protocol: Arc<AtomicU16>,
}

impl Drop for Link {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

struct Inner {
    cfg: NodeConfig,
    me: Identity,
    wifi: WifiDirectCredentials,
    ev: Arc<dyn NodeEvents>,
    history: History,
    peers: StdMutex<Vec<PairedPeer>>,
    links: StdMutex<HashMap<DeviceId, Link>>,
    states: StdMutex<HashMap<DeviceId, LinkState>>,
    epoch: AtomicU64,
    pairing: AsyncMutex<Option<PairingHost>>,
    pairing_task: StdMutex<Option<AbortHandle>>,
    receivers: StdMutex<HashMap<DeviceId, Receiver>>,
    outgoing: StdMutex<HashMap<TransferId, mpsc::UnboundedSender<FileMessage>>>,
    transfer_history: StdMutex<HashMap<TransferId, i64>>,
    relays: StdMutex<HashMap<DeviceId, Arc<RelayClient>>>,
    relay_tasks: StdMutex<HashMap<DeviceId, AbortHandle>>,
    pending_mail: StdMutex<HashMap<DeviceId, Vec<SealedMail>>>,
    seen_mail: StdMutex<HashSet<[u8; 16]>>,
    connect_lock: AsyncMutex<()>,
    link_up: Notify,
    candidates: StdMutex<Vec<SocketAddr>>,
    foreground: AtomicBool,
    port: AtomicU16,
    mdns: StdMutex<Option<mdns_sd::ServiceDaemon>>,
    this: StdMutex<Weak<Inner>>,
    tasks: StdMutex<Vec<AbortHandle>>,
}

/// Cheap-to-clone handle to the running node.
#[derive(Clone)]
pub struct Node(Arc<Inner>);

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

fn file_id(m: &FileMessage) -> TransferId {
    match m {
        FileMessage::Offer { id, .. }
        | FileMessage::Accept { id, .. }
        | FileMessage::Reject { id, .. }
        | FileMessage::Chunk { id, .. }
        | FileMessage::Ack { id, .. }
        | FileMessage::Complete { id, .. }
        | FileMessage::Verified { id, .. }
        | FileMessage::Cancel { id, .. } => *id,
    }
}

pub fn human_size(n: u64) -> String {
    match n {
        n if n >= 1 << 30 => format!("{:.1} GB", n as f64 / (1u64 << 30) as f64),
        n if n >= 1 << 20 => format!("{:.1} MB", n as f64 / (1u64 << 20) as f64),
        n if n >= 1 << 10 => format!("{} KB", n >> 10),
        n => format!("{n} B"),
    }
}

impl Node {
    pub async fn start(cfg: NodeConfig, ev: Arc<dyn NodeEvents>) -> Result<Node> {
        std::fs::create_dir_all(&cfg.data_dir)?;
        let id_path = cfg.data_dir.join("identity.bin");
        let mut me = match std::fs::read(&id_path) {
            Ok(b) => Identity::from_bytes(&b)?,
            Err(_) => Identity::generate(&cfg.device_name, cfg.platform)?,
        };
        if me.info.name != cfg.device_name {
            me.info.name = cfg.device_name.clone();
        }
        write_atomic(&id_path, &me.to_bytes()?)?;

        let wifi_path = cfg.data_dir.join("wifi-direct.bin");
        let wifi = match std::fs::read(&wifi_path)
            .ok()
            .and_then(|b| postcard::from_bytes(&b).ok())
        {
            Some(w) => w,
            None => {
                let r: [u8; 12] = random_bytes()?;
                let w = WifiDirectCredentials {
                    ssid: format!("DIRECT-TD-{}", &me.id().to_hex()[..6]),
                    passphrase: hex::encode(r),
                };
                write_atomic(&wifi_path, &postcard::to_allocvec(&w)?)?;
                w
            }
        };

        let peers: Vec<PairedPeer> = std::fs::read(cfg.data_dir.join("peers.bin"))
            .ok()
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default();
        let history = History::open(&cfg.data_dir.join("history.db"))?;
        if cfg.history_days > 0 {
            let _ = history.prune(now_ms(), cfg.history_days as u64 * 86_400_000);
        }

        let inner = Arc::new(Inner {
            cfg,
            me,
            wifi,
            ev,
            history,
            peers: StdMutex::new(peers),
            links: Default::default(),
            states: Default::default(),
            epoch: AtomicU64::new(0),
            pairing: AsyncMutex::new(None),
            pairing_task: Default::default(),
            receivers: Default::default(),
            outgoing: Default::default(),
            transfer_history: Default::default(),
            relays: Default::default(),
            relay_tasks: Default::default(),
            pending_mail: Default::default(),
            seen_mail: Default::default(),
            connect_lock: AsyncMutex::new(()),
            link_up: Notify::new(),
            candidates: Default::default(),
            foreground: AtomicBool::new(false),
            port: AtomicU16::new(0),
            mdns: StdMutex::new(None),
            this: StdMutex::new(Weak::new()),
            tasks: Default::default(),
        });
        *inner.this.lock().unwrap() = Arc::downgrade(&inner);
        let node = Node(inner.clone());

        match inner.cfg.role {
            Role::Hub => {
                if inner.cfg.lan {
                    let bind = inner.cfg.lan_bind;
                    let l = match TcpListener::bind((bind, inner.cfg.lan_port)).await {
                        Ok(l) => l,
                        Err(_) => TcpListener::bind((bind, 0)).await?,
                    };
                    let port = l.local_addr()?.port();
                    inner.port.store(port, Ordering::SeqCst);
                    let t = tokio::spawn(accept_loop(inner.clone(), l));
                    inner.tasks.lock().unwrap().push(t.abort_handle());
                    if inner.cfg.mdns {
                        *inner.mdns.lock().unwrap() =
                            lan::advertise(inner.me.id(), &inner.me.info.name, port);
                    }
                }
                for p in inner.peer_list() {
                    inner.start_hub_relay(p.info.id);
                }
            }
            Role::Satellite => {
                for p in inner.peer_list() {
                    inner.set_state(p.info.id, LinkState::Offline);
                    let n = node.clone();
                    tokio::spawn(async move { n.connect(p.info.id).await });
                }
            }
        }
        Ok(node)
    }

    pub fn me(&self) -> DeviceInfo {
        self.0.me.info.clone()
    }

    pub fn lan_port(&self) -> u16 {
        self.0.port.load(Ordering::SeqCst)
    }

    pub fn wifi_direct_credentials(&self) -> WifiDirectCredentials {
        self.0.wifi.clone()
    }

    pub fn history(&self) -> &History {
        &self.0.history
    }

    pub fn peers(&self) -> Vec<(DeviceInfo, LinkState)> {
        self.0
            .peer_list()
            .into_iter()
            .map(|p| (p.info.clone(), self.0.state(p.info.id)))
            .collect()
    }

    pub fn state(&self, peer: DeviceId) -> LinkState {
        self.0.state(peer)
    }

    /// The protocol version the peer announced on the current live link, if any.
    pub fn peer_protocol(&self, peer: DeviceId) -> Option<u16> {
        let links = self.0.links.lock().unwrap();
        let v = links.get(&peer)?.peer_protocol.load(Ordering::SeqCst);
        (v > 0).then_some(v)
    }

    /// Hub: create a QR code; it stays valid for 5 minutes or one pairing.
    pub async fn begin_pairing(&self) -> Result<String> {
        let inner = &self.0;
        let addrs = if !inner.cfg.lan {
            vec![]
        } else if inner.cfg.lan_bind.is_loopback() {
            vec![SocketAddr::new(inner.cfg.lan_bind, self.lan_port())]
        } else {
            local_addrs(self.lan_port())
        };
        let host = PairingHost::new(&inner.me, addrs, inner.cfg.relay_url.clone())?;
        let qr = host.qr_string();
        let offer = host.offer().clone();
        *inner.pairing.lock().await = Some(host);
        if let Some(url) = inner.cfg.relay_url.clone() {
            let i = inner.clone();
            let t = tokio::spawn(async move {
                let _ = hub_pair_via_relay(i, url, offer).await;
            });
            if let Some(old) = inner.pairing_task.lock().unwrap().replace(t.abort_handle()) {
                old.abort();
            }
        }
        Ok(qr)
    }

    pub async fn cancel_pairing(&self) {
        *self.0.pairing.lock().await = None;
        if let Some(t) = self.0.pairing_task.lock().unwrap().take() {
            t.abort();
        }
    }

    /// Satellite: pair using a scanned QR code. LAN first, relay as fallback.
    pub async fn pair(&self, qr: &str) -> Result<DeviceInfo> {
        let inner = &self.0;
        let offer = PairingOffer::from_qr_string(qr)?;
        let lan_addrs = if inner.cfg.lan {
            offer.lan_addrs.clone()
        } else {
            vec![]
        };
        // Scanning the QR code puts the app in the background, and Android cuts a
        // background app's network until it is back on screen. A dial made in that
        // moment fails at once, so keep trying for a few seconds before giving up.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let mut hit = None;
        while !lan_addrs.is_empty() {
            hit = lan::race_connect(lan_addrs.clone(), Duration::from_secs(2)).await;
            if hit.is_some() || tokio::time::Instant::now() >= deadline {
                break;
            }
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
        if let Some((s, addr)) = hit {
            let (mut peer, ch) = timeout(
                HANDSHAKE,
                pair_with_offer(StreamTransport::new(s), &inner.me, &offer),
            )
            .await
            .map_err(|_| Error::Closed)??;
            peer.lan_addrs.retain(|a| *a != addr);
            peer.lan_addrs.insert(0, addr);
            let info = peer.info.clone();
            inner.add_peer(peer);
            inner.install_tcp(info.id, ch);
            return Ok(info);
        }
        let url = offer
            .relay_url
            .clone()
            .ok_or(Error::Relay("PC not reachable on this network".into()))?;
        let mut c = RelayClient::connect_room(&url, &offer.relay_room(), inner.me.id()).await?;
        let mut seen = vec![];
        if !c.wait_for_peer(Duration::from_secs(10), &mut seen).await {
            return Err(Error::Relay("PC is not showing its pairing code".into()));
        }
        let (peer, _ch) = timeout(HANDSHAKE, pair_with_offer(c.live(), &inner.me, &offer))
            .await
            .map_err(|_| Error::Closed)??;
        let info = peer.info.clone();
        inner.add_peer(peer);
        drop(c);
        let n = self.clone();
        tokio::spawn(async move { n.connect(info.id).await });
        Ok(info)
    }

    /// Satellite: make sure there is a link to `peer`, using the best path available.
    pub async fn connect(&self, peer: DeviceId) -> LinkState {
        let inner = self.0.clone();
        if inner.cfg.role == Role::Hub {
            return inner.state(peer);
        }
        let _g = inner.connect_lock.lock().await;
        if inner.link_path(peer) == Some(PathKind::Lan) {
            return inner.state(peer);
        }
        let Some(p) = inner.peer(peer) else {
            return LinkState::Offline;
        };
        if inner.link_path(peer).is_none() {
            inner.set_state(peer, LinkState::Connecting);
        }

        // 1. LAN: last-known addresses and extra candidates now, mDNS in parallel.
        let mut hit = None;
        if inner.cfg.lan {
            let mut cands = p.lan_addrs.clone();
            cands.extend(inner.candidates.lock().unwrap().iter().copied());
            let browse = inner
                .cfg
                .mdns
                .then(|| tokio::task::spawn_blocking(move || lan::browse_for(peer, MDNS_WAIT)));
            hit = lan::race_connect(cands, DIAL).await;
            if hit.is_none()
                && let Some(Ok(found)) = match browse {
                    Some(b) => Some(b.await),
                    None => None,
                }
            {
                hit = lan::race_connect(found, DIAL).await;
            }
        }
        if let Some((s, addr)) = hit
            && let Ok(Ok(ch)) = timeout(
                HANDSHAKE,
                connect_session(StreamTransport::new(s), &inner.me, &p),
            )
            .await
        {
            inner.remember_addr(peer, addr);
            inner.install_tcp(peer, ch);
            return inner.state(peer);
        }

        // 2. Relay.
        if inner.link_path(peer) == Some(PathKind::Relay) {
            return inner.state(peer);
        }
        if inner.relay_url(&p).is_some() {
            if inner.clone().relay_client(peer).await.is_ok() {
                let _ = timeout(RELAY_PEER_WAIT, async {
                    while inner.link_path(peer).is_none() {
                        inner.link_up.notified().await;
                    }
                })
                .await;
            }
            if inner.link_path(peer).is_none() {
                inner.set_state(peer, LinkState::Standby);
            }
        } else if inner.link_path(peer).is_none() {
            inner.set_state(peer, LinkState::Offline);
        }
        inner.state(peer)
    }

    /// Call on every network change (Android ConnectivityManager / Windows NLM).
    pub async fn network_changed(&self) {
        let inner = self.0.clone();
        match inner.cfg.role {
            Role::Hub => {
                // Relay sockets may be dead after a network switch: reconnect them now.
                for p in inner.peer_list() {
                    inner.start_hub_relay(p.info.id);
                }
            }
            Role::Satellite => {
                for p in inner.peer_list() {
                    let id = p.info.id;
                    if inner.link_path(id) == Some(PathKind::Lan) && !inner.probe(id).await {
                        inner.drop_link(id);
                    }
                    self.connect(id).await;
                }
            }
        }
    }

    /// Extra LAN candidate (e.g. the PC's Wi-Fi Direct address).
    pub fn add_candidate(&self, addr: SocketAddr) {
        let mut c = self.0.candidates.lock().unwrap();
        if !c.contains(&addr) {
            c.push(addr);
        }
    }

    /// While true (an app screen is open), satellite relay links don't idle out.
    pub fn set_foreground(&self, on: bool) {
        self.0.foreground.store(on, Ordering::SeqCst);
    }

    pub fn set_push_token(&self, token: &str) {
        for c in self.0.relays.lock().unwrap().values() {
            let _ = c.set_push_token(token);
        }
    }

    /// Send a message: live if possible, otherwise as sealed mail if the kind allows it.
    pub async fn send(&self, peer: DeviceId, msg: Message) -> Result<Delivery> {
        let inner = self.0.clone();
        inner.record_outgoing(peer, &msg);
        if inner.send_live(peer, &msg).await.is_ok() {
            return Ok(Delivery::Live);
        }
        if inner.cfg.role == Role::Satellite && !msg.is_mailable() {
            self.connect(peer).await;
            if inner.send_live(peer, &msg).await.is_ok() {
                return Ok(Delivery::Live);
            }
        }
        if msg.is_mailable() {
            inner.send_mail(peer, &msg).await?;
            return Ok(Delivery::Mailed);
        }
        Err(Error::Closed)
    }

    /// Send only over an existing live link (touchpad, status): never connects or mails.
    pub async fn send_if_live(&self, peer: DeviceId, msg: &Message) -> Result<()> {
        self.0.send_live(peer, msg).await
    }

    /// The paired PC's Wi-Fi Direct access point, for the "no network" path.
    pub fn wifi_direct_for(&self, peer: DeviceId) -> Option<WifiDirectCredentials> {
        self.0.peer(peer).and_then(|p| p.wifi_direct)
    }

    /// Start sending a file; progress arrives via `NodeEvents::transfer`.
    pub fn send_file(&self, peer: DeviceId, src: Arc<dyn FileSource>) -> Result<TransferId> {
        let id: TransferId = random_bytes()?;
        let inner = self.0.clone();
        let item = inner.history.add(HistoryItem {
            id: 0,
            kind: HistoryKind::File,
            incoming: false,
            peer: inner.peer_name(peer),
            at_ms: now_ms(),
            title: src.name(),
            detail: format!("Sending · {}", human_size(src.size())),
            payload: String::new(),
            has_thumb: false,
        })?;
        inner.ev.history_added(&item);
        inner.transfer_history.lock().unwrap().insert(id, item.id);
        tokio::spawn(run_outgoing(inner, peer, id, src));
        Ok(id)
    }

    pub fn cancel_transfer(&self, id: TransferId) {
        if let Some(tx) = self.0.outgoing.lock().unwrap().get(&id) {
            let _ = tx.send(FileMessage::Cancel {
                id,
                reason: "cancelled".into(),
            });
        }
    }

    /// Stop everything (listener, relay sockets, links). The handle is unusable afterwards.
    pub fn shutdown(&self) {
        let inner = &self.0;
        for t in inner.tasks.lock().unwrap().drain(..) {
            t.abort();
        }
        for (_, t) in inner.relay_tasks.lock().unwrap().drain() {
            t.abort();
        }
        if let Some(t) = inner.pairing_task.lock().unwrap().take() {
            t.abort();
        }
        inner.relays.lock().unwrap().clear();
        inner.links.lock().unwrap().clear();
        if let Some(d) = inner.mdns.lock().unwrap().take() {
            let _ = d.shutdown();
        }
    }

    pub async fn unpair(&self, peer: DeviceId) {
        let _ = timeout(Duration::from_secs(3), self.send(peer, Message::Unpair)).await;
        self.0.forget(peer);
    }
}

impl Inner {
    fn peer_list(&self) -> Vec<PairedPeer> {
        self.peers.lock().unwrap().clone()
    }

    fn peer(&self, id: DeviceId) -> Option<PairedPeer> {
        self.peers
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.info.id == id)
            .cloned()
    }

    fn peer_name(&self, id: DeviceId) -> String {
        self.peer(id).map(|p| p.info.name).unwrap_or_default()
    }

    fn relay_url(&self, p: &PairedPeer) -> Option<String> {
        p.relay_url.clone().or_else(|| self.cfg.relay_url.clone())
    }

    fn save_peers(&self) {
        let v = self.peer_list();
        if let Ok(b) = postcard::to_allocvec(&v) {
            let _ = write_atomic(&self.cfg.data_dir.join("peers.bin"), &b);
        }
    }

    fn add_peer(self: &Arc<Self>, peer: PairedPeer) {
        let info = peer.info.clone();
        {
            let mut ps = self.peers.lock().unwrap();
            ps.retain(|p| p.info.id != info.id);
            ps.push(peer);
        }
        self.save_peers();
        self.ev.paired(&info);
        if self.cfg.role == Role::Hub {
            self.start_hub_relay(info.id);
        }
    }

    fn forget(self: &Arc<Self>, id: DeviceId) {
        let Some(p) = self.peer(id) else { return };
        if let Some(t) = self.relay_tasks.lock().unwrap().remove(&id) {
            t.abort();
        }
        self.relays.lock().unwrap().remove(&id);
        self.links.lock().unwrap().remove(&id);
        self.peers.lock().unwrap().retain(|p| p.info.id != id);
        self.states.lock().unwrap().remove(&id);
        self.save_peers();
        self.ev.unpaired(&p.info);
    }

    fn remember_addr(&self, id: DeviceId, addr: SocketAddr) {
        let changed = {
            let mut ps = self.peers.lock().unwrap();
            match ps.iter_mut().find(|p| p.info.id == id) {
                Some(p) if p.lan_addrs.first() != Some(&addr) => {
                    p.lan_addrs.retain(|a| *a != addr);
                    p.lan_addrs.insert(0, addr);
                    p.lan_addrs.truncate(4);
                    true
                }
                _ => false,
            }
        };
        if changed {
            self.save_peers();
        }
    }

    fn state(&self, id: DeviceId) -> LinkState {
        self.states
            .lock()
            .unwrap()
            .get(&id)
            .copied()
            .unwrap_or(LinkState::Offline)
    }

    fn set_state(&self, id: DeviceId, s: LinkState) {
        let changed = self.states.lock().unwrap().insert(id, s) != Some(s);
        if changed && let Some(p) = self.peer(id) {
            self.ev.link_changed(&p.info, s);
        }
    }

    fn link_path(&self, id: DeviceId) -> Option<PathKind> {
        self.links.lock().unwrap().get(&id).map(|l| l.path)
    }

    fn drop_link(&self, id: DeviceId) {
        let gone = self.links.lock().unwrap().remove(&id);
        if let Some(l) = gone {
            self.after_link_lost(id, l.path);
        }
    }

    fn link_lost(self: &Arc<Self>, id: DeviceId, epoch: u64) {
        let gone = {
            let mut links = self.links.lock().unwrap();
            match links.get(&id) {
                Some(l) if l.epoch == epoch => links.remove(&id),
                _ => None,
            }
        };
        if let Some(l) = gone {
            // May run on the link's own reader task: dropping `l` aborts it, which
            // only takes effect at its next await, after this returns.
            self.after_link_lost(id, l.path);
        }
    }

    fn after_link_lost(&self, id: DeviceId, path: PathKind) {
        let next = match self.cfg.role {
            Role::Hub => LinkState::Offline,
            Role::Satellite => match self.peer(id) {
                Some(p) if self.relay_url(&p).is_some() => LinkState::Standby,
                _ => LinkState::Offline,
            },
        };
        self.set_state(id, next);
        self.link_up.notify_waiters();
        if self.cfg.role == Role::Satellite && path == PathKind::Lan {
            // The PC may have restarted: try again once, quietly.
            if let Some(me) = self.this.lock().unwrap().upgrade() {
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    Node(me).connect(id).await;
                });
            }
        }
    }

    fn install_tcp(
        self: &Arc<Self>,
        peer: DeviceId,
        ch: SecureChannel<StreamTransport<TcpStream>>,
    ) {
        let (tx, rx) = ch.split();
        self.install(peer, PathKind::Lan, AnyTx::Tcp(tx), rx);
    }

    fn install_relay(self: &Arc<Self>, peer: DeviceId, ch: SecureChannel<RelayLive>) {
        let (tx, rx) = ch.split();
        self.install(peer, PathKind::Relay, AnyTx::Relay(tx), rx);
    }

    fn install<S: FrameSource>(
        self: &Arc<Self>,
        peer: DeviceId,
        path: PathKind,
        tx: AnyTx,
        mut rx: ChannelRx<S>,
    ) {
        let epoch = self.epoch.fetch_add(1, Ordering::SeqCst) + 1;
        let last_rx = Arc::new(AtomicU64::new(now_ms()));
        let last_tx = Arc::new(AtomicU64::new(now_ms()));
        let tx = Arc::new(AsyncMutex::new(tx));

        let peer_protocol = Arc::new(AtomicU16::new(0));

        let me = self.clone();
        let lr = last_rx.clone();
        let pp = peer_protocol.clone();
        let reader = tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(m) => {
                        lr.store(now_ms(), Ordering::SeqCst);
                        if let Message::Hello { protocol, .. } = &m {
                            pp.store((*protocol).max(1), Ordering::SeqCst);
                        }
                        me.clone().dispatch(peer, m).await;
                    }
                    // A kind from a newer version: skip it, keep the link.
                    Err(Error::Encoding(_)) => lr.store(now_ms(), Ordering::SeqCst),
                    Err(_) => break,
                }
            }
            me.link_lost(peer, epoch);
        });
        let mut tasks = vec![reader.abort_handle()];
        match (self.cfg.role, path) {
            (Role::Hub, PathKind::Lan) => {
                tasks.push(tokio::spawn(keepalive(self.clone(), peer, epoch)).abort_handle())
            }
            (Role::Satellite, PathKind::Relay) => {
                tasks.push(tokio::spawn(relay_idle_watch(self.clone(), peer, epoch)).abort_handle())
            }
            _ => {}
        }
        let old = self.links.lock().unwrap().insert(
            peer,
            Link {
                epoch,
                path,
                tx: tx.clone(),
                tasks,
                last_rx,
                last_tx,
                peer_protocol,
            },
        );
        drop(old);
        if self.cfg.role == Role::Satellite && path == PathKind::Lan {
            // On the LAN the relay socket is pure battery cost.
            self.relays.lock().unwrap().remove(&peer);
        }
        self.set_state(peer, LinkState::Connected(path));
        self.link_up.notify_waiters();
        tokio::spawn(async move {
            let hello = Message::Hello {
                protocol: PROTOCOL_VERSION,
                app_version: env!("CARGO_PKG_VERSION").into(),
            };
            let _ = tx.lock().await.send(&hello).await;
        });
    }

    async fn send_live(&self, peer: DeviceId, msg: &Message) -> Result<()> {
        let (tx, epoch, last_tx) = {
            let links = self.links.lock().unwrap();
            let l = links.get(&peer).ok_or(Error::Closed)?;
            (l.tx.clone(), l.epoch, l.last_tx.clone())
        };
        let r = tx.lock().await.send(msg).await;
        match r {
            Ok(()) => {
                last_tx.store(now_ms(), Ordering::SeqCst);
                Ok(())
            }
            Err(e) => {
                let gone = {
                    let mut links = self.links.lock().unwrap();
                    match links.get(&peer) {
                        Some(l) if l.epoch == epoch => links.remove(&peer),
                        _ => None,
                    }
                };
                if let Some(l) = gone {
                    self.after_link_lost(peer, l.path);
                }
                Err(e)
            }
        }
    }

    /// Is the LAN link still alive? Ping and wait briefly for any reply.
    async fn probe(&self, peer: DeviceId) -> bool {
        let Some(last_rx) = self
            .links
            .lock()
            .unwrap()
            .get(&peer)
            .map(|l| l.last_rx.clone())
        else {
            return false;
        };
        let sent = now_ms();
        if self
            .send_live(peer, &Message::Ping { nonce: sent as u32 })
            .await
            .is_err()
        {
            return false;
        }
        for _ in 0..30 {
            if last_rx.load(Ordering::SeqCst) >= sent {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        false
    }

    async fn dispatch(self: Arc<Self>, peer: DeviceId, m: Message) {
        match m {
            Message::Ping { nonce } => {
                let _ = self.send_live(peer, &Message::Pong { nonce }).await;
            }
            Message::Hello { protocol, .. } => {
                if let Some(p) = self.peer(peer) {
                    self.ev.hello(&p.info, protocol);
                }
            }
            Message::Pong { .. } | Message::PairingAccept { .. } => {}
            Message::File(fm) => self.on_file(peer, fm).await,
            Message::Unpair => self.forget(peer),
            other => {
                let Some(p) = self.peer(peer) else { return };
                self.record_incoming(&p.info, &other);
                self.ev.message(&p.info, &other);
            }
        }
    }

    async fn on_file(self: &Arc<Self>, peer: DeviceId, fm: FileMessage) {
        let id = file_id(&fm);
        if let Some(tx) = self.outgoing.lock().unwrap().get(&id) {
            let _ = tx.send(fm);
            return;
        }
        let (replies, event) = {
            let mut rs = self.receivers.lock().unwrap();
            rs.entry(peer)
                .or_insert_with(|| Receiver::new(self.cfg.files.clone()))
                .handle(fm)
        };
        for r in replies {
            let _ = self.send_live(peer, &Message::File(r)).await;
        }
        if let Some(e) = event {
            self.transfer_event(peer, e);
        }
    }

    fn transfer_event(&self, peer: DeviceId, e: TransferEvent) {
        let Some(p) = self.peer(peer) else { return };
        let hid = self.transfer_history.lock().unwrap().get(&e.id).copied();
        let hid = match hid {
            Some(h) => Some(h),
            None if e.incoming => self
                .history
                .add(HistoryItem {
                    id: 0,
                    kind: HistoryKind::File,
                    incoming: true,
                    peer: p.info.name.clone(),
                    at_ms: now_ms(),
                    title: e.name.clone(),
                    detail: format!("Receiving · {}", human_size(e.size)),
                    payload: String::new(),
                    has_thumb: false,
                })
                .ok()
                .map(|item| {
                    self.ev.history_added(&item);
                    self.transfer_history.lock().unwrap().insert(e.id, item.id);
                    item.id
                }),
            None => None,
        };
        if let Some(h) = hid {
            let verb = if e.incoming { "Received" } else { "Sent" };
            match &e.state {
                TransferState::Done { location } => {
                    let _ = self.history.update(
                        h,
                        &format!("{verb} · {}", human_size(e.size)),
                        location.as_deref().unwrap_or(""),
                    );
                    self.transfer_history.lock().unwrap().remove(&e.id);
                    self.history_changed(h);
                    if let Some(loc) = location.as_ref().filter(|_| is_image_name(&e.name)) {
                        self.thumb_later(h, ThumbJob::Location(loc.clone()));
                    }
                }
                TransferState::Failed(reason) => {
                    let _ = self.history.update(h, &format!("Failed · {reason}"), "");
                    self.transfer_history.lock().unwrap().remove(&e.id);
                    self.history_changed(h);
                }
                TransferState::Active => {}
            }
        }
        self.ev.transfer(&p.info, &e);
    }

    fn record_incoming(&self, from: &DeviceInfo, m: &Message) {
        let item = match m {
            Message::Clipboard(c) => clip_item(c, true, &from.name),
            Message::Notification(n) => Some(HistoryItem {
                id: 0,
                kind: HistoryKind::Notification,
                incoming: true,
                peer: from.name.clone(),
                at_ms: now_ms(),
                title: if n.title.is_empty() {
                    n.app_name.clone()
                } else {
                    n.title.clone()
                },
                detail: format!("{} · {}", n.app_name, n.body),
                payload: n.key.clone(),
                has_thumb: false,
            }),
            _ => None,
        };
        if let Some(i) = item.and_then(|i| self.history.add(i).ok()) {
            self.ev.history_added(&i);
            self.clip_thumb(i.id, m);
        }
    }

    fn record_outgoing(&self, to: DeviceId, m: &Message) {
        if let Message::Clipboard(c) = m
            && let Some(i) =
                clip_item(c, false, &self.peer_name(to)).and_then(|i| self.history.add(i).ok())
        {
            self.ev.history_added(&i);
            self.clip_thumb(i.id, m);
        }
    }

    fn clip_thumb(&self, id: i64, m: &Message) {
        if let Message::Clipboard(ClipboardItem {
            content: ClipboardContent::Image { data, .. },
            ..
        }) = m
        {
            self.thumb_later(id, ThumbJob::Image(data.clone()));
        }
    }

    fn history_changed(&self, id: i64) {
        if let Ok(Some(item)) = self.history.get(id) {
            self.ev.history_added(&item);
        }
    }

    /// Ask the app for a preview off the async threads, then store it.
    fn thumb_later(&self, id: i64, job: ThumbJob) {
        let Some(me) = self.this.lock().unwrap().upgrade() else {
            return;
        };
        let Ok(rt) = tokio::runtime::Handle::try_current() else {
            return;
        };
        rt.spawn_blocking(move || {
            let src = match &job {
                ThumbJob::Image(d) => ThumbSource::Image(d),
                ThumbJob::Location(l) => ThumbSource::Location(l),
            };
            let thumb =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| me.ev.thumbnail(src)))
                    .ok()
                    .flatten();
            if let Some(t) = thumb
                && me.history.set_thumb(id, &t).unwrap_or(false)
            {
                me.history_changed(id);
            }
        });
    }

    // ---- relay -------------------------------------------------------------

    fn start_hub_relay(self: &Arc<Self>, id: DeviceId) {
        let t = tokio::spawn(hub_relay_loop(self.clone(), id));
        if let Some(old) = self
            .relay_tasks
            .lock()
            .unwrap()
            .insert(id, t.abort_handle())
        {
            old.abort();
        }
    }

    /// Satellite: get (or open) the on-demand relay connection for `peer`.
    async fn relay_client(self: Arc<Self>, peer: DeviceId) -> Result<Arc<RelayClient>> {
        if let Some(c) = self.relays.lock().unwrap().get(&peer) {
            return Ok(c.clone());
        }
        let p = self.peer(peer).ok_or(Error::UnknownPeer)?;
        let url = self
            .relay_url(&p)
            .ok_or(Error::Relay("no relay configured".into()))?;
        let mut c = RelayClient::connect(&url, &p.pair_secret, self.me.id()).await?;
        let events = c.take_events().expect("fresh client");
        let c = Arc::new(c);
        self.relays.lock().unwrap().insert(peer, c.clone());
        self.flush_mail(peer, &c);
        let me = self.clone();
        let weak = Arc::downgrade(&c);
        tokio::spawn(async move { me.relay_pump(peer, weak, events).await });
        Ok(c)
    }

    /// Handles relay events. Holds the client weakly so dropping it from `relays`
    /// really closes the socket (and ends this loop).
    async fn relay_pump(
        self: Arc<Self>,
        peer: DeviceId,
        c: Weak<RelayClient>,
        mut events: mpsc::UnboundedReceiver<RelayEvent>,
    ) {
        while let Some(e) = events.recv().await {
            let Some(client) = c.upgrade() else { break };
            match e {
                RelayEvent::Mail { id, sealed } => {
                    let Some(p) = self.peer(peer) else { break };
                    if let Ok(mail) = open_mail(&p.pair_secret, peer, &sealed) {
                        let fresh = {
                            let mut seen = self.seen_mail.lock().unwrap();
                            if seen.len() > 2000 {
                                seen.clear();
                            }
                            seen.insert(mail.id)
                        };
                        if fresh {
                            self.clone().dispatch(peer, mail.message).await;
                        }
                    }
                    let _ = client.ack_mail(id);
                }
                RelayEvent::PeerOnline(true) => {
                    let me = self.clone();
                    tokio::spawn(async move { me.relay_session(peer, client).await });
                }
                RelayEvent::Closed => break,
                _ => {}
            }
        }
        let mut relays = self.relays.lock().unwrap();
        if relays
            .get(&peer)
            .is_some_and(|x| std::ptr::eq(Arc::as_ptr(x), c.as_ptr()))
        {
            relays.remove(&peer);
        }
    }

    async fn relay_session(self: Arc<Self>, peer: DeviceId, c: Arc<RelayClient>) {
        if self.cfg.role == Role::Satellite && self.link_path(peer) == Some(PathKind::Lan) {
            return;
        }
        let Some(p) = self.peer(peer) else { return };
        let live = c.live();
        let r = timeout(HANDSHAKE, async {
            if relay_initiator(self.me.id(), peer) {
                connect_session(live, &self.me, &p).await
            } else {
                let mut t = live;
                let pre = read_preamble(&mut t).await?;
                accept_session(t, &self.me, &pre, &p).await
            }
        })
        .await;
        if let Ok(Ok(ch)) = r {
            if self.cfg.role == Role::Satellite && self.link_path(peer) == Some(PathKind::Lan) {
                return; // LAN won the race meanwhile
            }
            self.install_relay(peer, ch);
        }
    }

    fn flush_mail(&self, peer: DeviceId, c: &RelayClient) {
        let items = self
            .pending_mail
            .lock()
            .unwrap()
            .remove(&peer)
            .unwrap_or_default();
        for (id, sealed) in items {
            if c.send_mail(id, &sealed).is_err() {
                self.pending_mail
                    .lock()
                    .unwrap()
                    .entry(peer)
                    .or_default()
                    .push((id, sealed));
            }
        }
    }

    async fn send_mail(self: &Arc<Self>, peer: DeviceId, msg: &Message) -> Result<()> {
        let p = self.peer(peer).ok_or(Error::UnknownPeer)?;
        let (id, sealed) = seal_mail(&p.pair_secret, self.me.id(), msg)?;
        {
            let mut pm = self.pending_mail.lock().unwrap();
            let q = pm.entry(peer).or_default();
            q.push((id, sealed));
            if q.len() > 200 {
                q.remove(0);
            }
        }
        let client = match self.cfg.role {
            Role::Hub => self.relays.lock().unwrap().get(&peer).cloned(),
            Role::Satellite => self.clone().relay_client(peer).await.ok(),
        };
        if let Some(c) = client {
            self.flush_mail(peer, &c);
        }
        Ok(())
    }
}

fn clip_item(c: &ClipboardItem, incoming: bool, peer: &str) -> Option<HistoryItem> {
    let (title, payload) = match &c.content {
        ClipboardContent::Text(t) => (t.chars().take(200).collect(), t.clone()),
        ClipboardContent::Image { data, .. } => (
            format!("Image · {}", human_size(data.len() as u64)),
            String::new(),
        ),
    };
    Some(HistoryItem {
        id: 0,
        kind: HistoryKind::Clipboard,
        incoming,
        peer: peer.to_string(),
        at_ms: now_ms(),
        title,
        detail: if incoming {
            format!("Clipboard from {peer}")
        } else {
            format!("Clipboard to {peer}")
        },
        payload,
        has_thumb: false,
    })
}

async fn accept_loop(inner: Arc<Inner>, l: TcpListener) {
    loop {
        let Ok((s, _)) = l.accept().await else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        let _ = s.set_nodelay(true);
        let i = inner.clone();
        tokio::spawn(async move {
            let _ = handle_incoming(i, s).await;
        });
    }
}

async fn handle_incoming(inner: Arc<Inner>, s: TcpStream) -> Result<()> {
    let mut t = StreamTransport::new(s);
    let pre = timeout(Duration::from_secs(10), read_preamble(&mut t))
        .await
        .map_err(|_| Error::Closed)??;
    match pre {
        Preamble::Pairing => {
            let mut guard = inner.pairing.lock().await;
            let host = guard.as_mut().ok_or(Error::PairingExpired)?;
            let (peer, ch) = timeout(
                HANDSHAKE,
                accept_pairing(t, &inner.me, host, Some(inner.wifi.clone())),
            )
            .await
            .map_err(|_| Error::Closed)??;
            *guard = None;
            drop(guard);
            if let Some(task) = inner.pairing_task.lock().unwrap().take() {
                task.abort();
            }
            let id = peer.info.id;
            inner.add_peer(peer);
            inner.install_tcp(id, ch);
        }
        Preamble::Session { .. } => {
            let peer = inner
                .peer_list()
                .into_iter()
                .find(|p| p.matches(&pre))
                .ok_or(Error::UnknownPeer)?;
            let ch = timeout(HANDSHAKE, accept_session(t, &inner.me, &pre, &peer))
                .await
                .map_err(|_| Error::Closed)??;
            inner.install_tcp(peer.info.id, ch);
        }
    }
    Ok(())
}

async fn hub_pair_via_relay(inner: Arc<Inner>, url: String, offer: PairingOffer) -> Result<()> {
    let mut c = RelayClient::connect_room(&url, &offer.relay_room(), inner.me.id()).await?;
    let mut seen = vec![];
    if !c
        .wait_for_peer(crate::pairing::PAIRING_TTL, &mut seen)
        .await
    {
        return Ok(());
    }
    let mut live = c.live();
    if read_preamble(&mut live).await? != Preamble::Pairing {
        return Err(Error::Protocol("expected pairing"));
    }
    let mut guard = inner.pairing.lock().await;
    let host = guard.as_mut().ok_or(Error::PairingExpired)?;
    let (peer, _ch) = timeout(
        HANDSHAKE,
        accept_pairing(live, &inner.me, host, Some(inner.wifi.clone())),
    )
    .await
    .map_err(|_| Error::Closed)??;
    *guard = None;
    drop(guard);
    inner.add_peer(peer);
    Ok(())
}

async fn hub_relay_loop(inner: Arc<Inner>, id: DeviceId) {
    let mut backoff = Duration::from_secs(2);
    loop {
        let Some(p) = inner.peer(id) else { return };
        let Some(url) = inner.relay_url(&p) else {
            return;
        };
        if let Ok(mut c) = RelayClient::connect(&url, &p.pair_secret, inner.me.id()).await {
            backoff = Duration::from_secs(2);
            let events = c.take_events().expect("fresh client");
            let c = Arc::new(c);
            inner.relays.lock().unwrap().insert(id, c.clone());
            inner.flush_mail(id, &c);
            inner
                .clone()
                .relay_pump(id, Arc::downgrade(&c), events)
                .await;
            drop(c);
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(120));
    }
}

async fn keepalive(inner: Arc<Inner>, peer: DeviceId, epoch: u64) {
    loop {
        tokio::time::sleep(KEEPALIVE).await;
        let Some(last_rx) = inner
            .links
            .lock()
            .unwrap()
            .get(&peer)
            .filter(|l| l.epoch == epoch)
            .map(|l| l.last_rx.clone())
        else {
            return;
        };
        if now_ms() - last_rx.load(Ordering::SeqCst) < KEEPALIVE.as_millis() as u64 / 2 {
            continue; // recent traffic proves the link is alive
        }
        let sent = now_ms();
        if inner
            .send_live(peer, &Message::Ping { nonce: sent as u32 })
            .await
            .is_err()
        {
            return;
        }
        tokio::time::sleep(PONG_WAIT).await;
        if last_rx.load(Ordering::SeqCst) < sent {
            inner.link_lost(peer, epoch);
            return;
        }
    }
}

async fn relay_idle_watch(inner: Arc<Inner>, peer: DeviceId, epoch: u64) {
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let (lr, lt) = {
            let links = inner.links.lock().unwrap();
            match links.get(&peer) {
                Some(l) if l.epoch == epoch => (
                    l.last_rx.load(Ordering::SeqCst),
                    l.last_tx.load(Ordering::SeqCst),
                ),
                _ => return,
            }
        };
        let busy = inner.foreground.load(Ordering::SeqCst)
            || !inner.outgoing.lock().unwrap().is_empty()
            || !inner.transfer_history.lock().unwrap().is_empty();
        if !busy && now_ms().saturating_sub(lr.max(lt)) > RELAY_IDLE.as_millis() as u64 {
            inner.relays.lock().unwrap().remove(&peer);
            inner.link_lost(peer, epoch);
            return;
        }
    }
}

async fn run_outgoing(inner: Arc<Inner>, peer: DeviceId, id: TransferId, src: Arc<dyn FileSource>) {
    let (tx, mut rx) = mpsc::unbounded_channel();
    inner.outgoing.lock().unwrap().insert(id, tx);
    let (name, size) = (src.name(), src.size());
    let event = |done: u64, state: TransferState| TransferEvent {
        id,
        incoming: false,
        name: name.clone(),
        size,
        done,
        state,
    };

    let result: std::result::Result<(), String> = async {
        let deadline = tokio::time::Instant::now() + TRANSFER_PATIENCE;
        'attempt: loop {
            if tokio::time::Instant::now() > deadline {
                return Err("peer unreachable".into());
            }
            if inner.link_path(peer).is_none() {
                if inner.cfg.role == Role::Satellite {
                    Node(inner.clone()).connect(peer).await;
                }
                if inner.link_path(peer).is_none() {
                    let _ = timeout(Duration::from_secs(60), inner.link_up.notified()).await;
                    continue;
                }
            }
            while rx.try_recv().is_ok() {}
            let offer = FileMessage::Offer {
                id,
                name: name.clone(),
                size,
                mime: src.mime(),
                modified_ms: None,
            };
            if inner.send_live(peer, &Message::File(offer)).await.is_err() {
                continue;
            }
            let resume = loop {
                match timeout(Duration::from_secs(20), rx.recv()).await {
                    Ok(Some(FileMessage::Accept { resume_from, .. })) => {
                        break resume_from.min(size);
                    }
                    Ok(Some(FileMessage::Reject { reason, .. })) => return Err(reason),
                    Ok(Some(FileMessage::Cancel { reason, .. })) => return Err(reason),
                    Ok(Some(_)) => continue,
                    _ => continue 'attempt,
                }
            };
            let mut hasher = hash_prefix(src.as_ref(), resume).map_err(|e| e.to_string())?;
            let (mut off, mut acked) = (resume, resume);
            inner.transfer_event(peer, event(off, TransferState::Active));
            while off < size {
                while let Ok(m) = rx.try_recv() {
                    match m {
                        FileMessage::Ack { received, .. } => {
                            acked = acked.max(received);
                            inner.transfer_event(peer, event(acked, TransferState::Active));
                        }
                        FileMessage::Cancel { reason, .. } => {
                            let _ = inner
                                .send_live(
                                    peer,
                                    &Message::File(FileMessage::Cancel {
                                        id,
                                        reason: reason.clone(),
                                    }),
                                )
                                .await;
                            return Err(reason);
                        }
                        _ => {}
                    }
                }
                if off - acked >= WINDOW {
                    match timeout(Duration::from_secs(30), rx.recv()).await {
                        Ok(Some(FileMessage::Ack { received, .. })) => {
                            acked = acked.max(received);
                            inner.transfer_event(peer, event(acked, TransferState::Active));
                        }
                        Ok(Some(FileMessage::Cancel { reason, .. })) => return Err(reason),
                        Ok(Some(_)) => {}
                        _ => continue 'attempt,
                    }
                    continue;
                }
                let n = (size - off).min(CHUNK as u64) as u32;
                let data = src.read_at(off, n).map_err(|e| e.to_string())?;
                if data.is_empty() {
                    return Err("file changed while sending".into());
                }
                hasher.update(&data);
                let len = data.len() as u64;
                if inner
                    .send_live(
                        peer,
                        &Message::File(FileMessage::Chunk {
                            id,
                            offset: off,
                            data,
                        }),
                    )
                    .await
                    .is_err()
                {
                    continue 'attempt;
                }
                off += len;
            }
            let sha256: [u8; 32] = hasher.finalize().into();
            if inner
                .send_live(peer, &Message::File(FileMessage::Complete { id, sha256 }))
                .await
                .is_err()
            {
                continue;
            }
            loop {
                match timeout(Duration::from_secs(60), rx.recv()).await {
                    Ok(Some(FileMessage::Verified { ok: true, .. })) => return Ok(()),
                    Ok(Some(FileMessage::Verified { ok: false, .. })) => {
                        return Err("verification failed".into());
                    }
                    Ok(Some(FileMessage::Cancel { reason, .. })) => return Err(reason),
                    Ok(Some(_)) => continue,
                    _ => continue 'attempt,
                }
            }
        }
    }
    .await;

    inner.outgoing.lock().unwrap().remove(&id);
    let state = match result {
        Ok(()) => TransferState::Done {
            location: src.location(),
        },
        Err(r) => TransferState::Failed(r),
    };
    inner.transfer_event(
        peer,
        event(
            if matches!(state, TransferState::Done { .. }) {
                size
            } else {
                0
            },
            state,
        ),
    );
}
