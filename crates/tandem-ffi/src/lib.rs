//! Kotlin-facing API of the core (Android phone = satellite role).
//!
//! All network work runs on one small Tokio runtime owned here; async functions
//! become Kotlin `suspend` functions, and fire-and-forget calls (touchpad,
//! status) return immediately.

use std::sync::{Arc, LazyLock};

use tandem_core::node::{LinkState, Node, NodeConfig, NodeEvents, PathKind, Role, ThumbSource};
use tandem_core::protocol::{
    ClipboardContent, ClipboardItem, DeviceStatus, InputEvent, Message, MouseButton, Notification,
    NotificationActionDef, SpecialKey, Wallpaper, WallpaperKind,
};
use tandem_core::transfer::{FileSource, FileStore, TransferEvent, TransferState};
use tandem_core::{DeviceId, DeviceInfo, HistoryItem, HistoryKind, Platform, now_ms};
use tokio::runtime::Runtime;

uniffi::setup_scaffolding!();

static RT: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("tandem")
        .enable_all()
        .build()
        .expect("tokio runtime")
});

#[derive(Debug, uniffi::Error)]
pub enum TandemError {
    Failed { msg: String },
}

impl std::error::Error for TandemError {}

impl std::fmt::Display for TandemError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TandemError::Failed { msg } => f.write_str(msg),
        }
    }
}

impl From<tandem_core::Error> for TandemError {
    fn from(e: tandem_core::Error) -> Self {
        let msg = match e {
            tandem_core::Error::InvalidPairingCode(_) => {
                "That isn't a pairing code. Scan the code shown on your PC.".into()
            }
            tandem_core::Error::PairingExpired => {
                "The code expired or was already used. Make a new one on the PC.".into()
            }
            tandem_core::Error::PeerMismatch => {
                "Security check failed: the device answering isn't the PC that showed the code."
                    .into()
            }
            tandem_core::Error::Relay(m) => m,
            other => other.to_string(),
        };
        TandemError::Failed { msg }
    }
}

impl From<uniffi::UnexpectedUniFFICallbackError> for TandemError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        TandemError::Failed { msg: e.reason }
    }
}

fn err(msg: impl Into<String>) -> TandemError {
    TandemError::Failed { msg: msg.into() }
}

// ---- records ---------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Link {
    Offline,
    Connecting,
    /// Off the LAN; the relay is used on demand.
    Standby,
    ConnectedLan,
    ConnectedInternet,
}

fn link(s: LinkState) -> Link {
    match s {
        LinkState::Offline => Link::Offline,
        LinkState::Connecting => Link::Connecting,
        LinkState::Standby => Link::Standby,
        LinkState::Connected(PathKind::Lan) => Link::ConnectedLan,
        LinkState::Connected(PathKind::Relay) => Link::ConnectedInternet,
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct PeerInfo {
    pub id: String,
    pub name: String,
    pub is_windows: bool,
    pub link: Link,
}

fn peer_info(p: &DeviceInfo, s: LinkState) -> PeerInfo {
    PeerInfo {
        id: p.id.to_hex(),
        name: p.name.clone(),
        is_windows: p.platform == Platform::Windows,
        link: link(s),
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct NotificationAction {
    pub id: String,
    pub label: String,
    pub is_reply: bool,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct PhoneNotification {
    pub key: String,
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub posted_at_ms: u64,
    pub icon_png: Option<Vec<u8>>,
    pub actions: Vec<NotificationAction>,
}

#[derive(Clone, Debug, uniffi::Enum)]
pub enum Incoming {
    ClipboardText {
        text: String,
    },
    ClipboardImage {
        mime: String,
        data: Vec<u8>,
    },
    Notification {
        n: PhoneNotification,
    },
    NotificationRemoved {
        key: String,
    },
    /// The PC user dismissed it: cancel it on the phone.
    NotificationDismiss {
        key: String,
    },
    NotificationAction {
        key: String,
        action_id: String,
    },
    NotificationReply {
        key: String,
        action_id: String,
        text: String,
    },
}

#[derive(Clone, Copy, Debug, uniffi::Enum)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, uniffi::Enum)]
pub enum Key {
    Enter,
    Backspace,
    Delete,
    Tab,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Space,
    F { n: u8 },
    VolumeUp,
    VolumeDown,
    Mute,
    PlayPause,
    NextTrack,
    PrevTrack,
}

#[derive(Clone, Debug, uniffi::Enum)]
pub enum Input {
    Move { dx: f32, dy: f32 },
    Scroll { dx: f32, dy: f32 },
    Press { button: Button, pressed: bool },
    Click { button: Button, count: u8 },
    Key { key: Key, modifiers: u8 },
    Text { text: String },
}

fn button(b: Button) -> MouseButton {
    match b {
        Button::Left => MouseButton::Left,
        Button::Right => MouseButton::Right,
        Button::Middle => MouseButton::Middle,
    }
}

fn special(k: Key) -> SpecialKey {
    use Key as K;
    use SpecialKey as S;
    match k {
        K::Enter => S::Enter,
        K::Backspace => S::Backspace,
        K::Delete => S::Delete,
        K::Tab => S::Tab,
        K::Escape => S::Escape,
        K::Left => S::Left,
        K::Right => S::Right,
        K::Up => S::Up,
        K::Down => S::Down,
        K::Home => S::Home,
        K::End => S::End,
        K::PageUp => S::PageUp,
        K::PageDown => S::PageDown,
        K::Space => S::Space,
        K::F { n } => S::F(n),
        K::VolumeUp => S::VolumeUp,
        K::VolumeDown => S::VolumeDown,
        K::Mute => S::Mute,
        K::PlayPause => S::PlayPause,
        K::NextTrack => S::NextTrack,
        K::PrevTrack => S::PrevTrack,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Delivered {
    Now,
    /// Queued on the relay; arrives when the PC is reachable.
    Later,
}

/// Which wallpaper of the phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum WallpaperSlot {
    Home,
    Lock,
}

#[derive(Clone, Copy, Debug, uniffi::Enum)]
pub enum TransferStatus {
    Active,
    Done,
    Failed,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct Transfer {
    pub id: String,
    pub peer: String,
    pub name: String,
    pub size: u64,
    pub done: u64,
    pub incoming: bool,
    pub status: TransferStatus,
    pub error: Option<String>,
    pub location: Option<String>,
}

#[derive(Clone, Copy, Debug, uniffi::Enum)]
pub enum EntryKind {
    File,
    Clipboard,
    Notification,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct HistoryEntry {
    pub id: i64,
    pub kind: EntryKind,
    pub incoming: bool,
    pub peer: String,
    pub at_ms: u64,
    pub title: String,
    pub detail: String,
    pub payload: String,
    /// A preview is stored: fetch it with `TandemNode::history_thumb`.
    pub has_thumb: bool,
}

/// What the app should make a preview from (see `Listener::thumbnail`).
#[derive(Clone, Debug, uniffi::Enum)]
pub enum ThumbInput {
    /// Encoded image bytes (a clipboard image).
    Image { data: Vec<u8> },
    /// A received or sent file's content URI or path.
    Location { location: String },
}

fn entry(h: &HistoryItem) -> HistoryEntry {
    HistoryEntry {
        id: h.id,
        kind: match h.kind {
            HistoryKind::File => EntryKind::File,
            HistoryKind::Clipboard => EntryKind::Clipboard,
            HistoryKind::Notification => EntryKind::Notification,
        },
        incoming: h.incoming,
        peer: h.peer.clone(),
        at_ms: h.at_ms,
        title: h.title.clone(),
        detail: h.detail.clone(),
        payload: h.payload.clone(),
        has_thumb: h.has_thumb,
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct DirectWifi {
    pub ssid: String,
    pub passphrase: String,
}

// ---- foreign traits --------------------------------------------------------------

#[uniffi::export(with_foreign)]
pub trait Listener: Send + Sync {
    fn on_link(&self, peer: PeerInfo);
    /// The PC said hello on a new link; `protocol` tells which kinds it understands.
    fn on_hello(&self, peer: PeerInfo, protocol: u16);
    fn on_incoming(&self, peer: PeerInfo, msg: Incoming);
    fn on_transfer(&self, t: Transfer);
    fn on_history(&self, e: HistoryEntry);
    fn on_paired(&self, peer: PeerInfo);
    fn on_unpaired(&self, peer: PeerInfo);
    /// Make a small JPEG preview (about 160 px on the long side), or None.
    /// Called on a background thread.
    fn thumbnail(&self, src: ThumbInput) -> Option<Vec<u8>>;
}

/// Where received files go (app cache → SAF folder or MediaStore on finish).
#[uniffi::export(with_foreign)]
pub trait ReceivedFiles: Send + Sync {
    fn begin(
        &self,
        id: String,
        name: String,
        size: u64,
        mime: Option<String>,
    ) -> Result<u64, TandemError>;
    fn write_at(&self, id: String, offset: u64, data: Vec<u8>) -> Result<(), TandemError>;
    fn read_partial(&self, id: String, offset: u64, len: u32) -> Result<Vec<u8>, TandemError>;
    fn finish(&self, id: String, ok: bool) -> Result<Option<String>, TandemError>;
}

/// A file to send (a content:// URI on Android).
#[uniffi::export(with_foreign)]
pub trait OutgoingFile: Send + Sync {
    fn name(&self) -> String;
    fn size(&self) -> u64;
    fn mime(&self) -> Option<String>;
    fn read_at(&self, offset: u64, len: u32) -> Result<Vec<u8>, TandemError>;
    /// The content URI, so history can open and preview sent files.
    fn location(&self) -> Option<String>;
}

fn io(e: TandemError) -> std::io::Error {
    std::io::Error::other(e.to_string())
}

struct StoreAdapter(Arc<dyn ReceivedFiles>);
impl FileStore for StoreAdapter {
    fn begin(
        &self,
        id: &[u8; 16],
        name: &str,
        size: u64,
        mime: Option<&str>,
    ) -> std::io::Result<u64> {
        self.0
            .begin(hex::encode(id), name.into(), size, mime.map(Into::into))
            .map_err(io)
    }
    fn write_at(&self, id: &[u8; 16], offset: u64, data: &[u8]) -> std::io::Result<()> {
        self.0
            .write_at(hex::encode(id), offset, data.to_vec())
            .map_err(io)
    }
    fn read_partial(&self, id: &[u8; 16], offset: u64, len: u32) -> std::io::Result<Vec<u8>> {
        self.0
            .read_partial(hex::encode(id), offset, len)
            .map_err(io)
    }
    fn finish(&self, id: &[u8; 16], ok: bool) -> std::io::Result<Option<String>> {
        self.0.finish(hex::encode(id), ok).map_err(io)
    }
}

struct SourceAdapter(Arc<dyn OutgoingFile>);
impl FileSource for SourceAdapter {
    fn name(&self) -> String {
        self.0.name()
    }
    fn size(&self) -> u64 {
        self.0.size()
    }
    fn mime(&self) -> Option<String> {
        self.0.mime()
    }
    fn read_at(&self, offset: u64, len: u32) -> std::io::Result<Vec<u8>> {
        self.0.read_at(offset, len).map_err(io)
    }
    fn location(&self) -> Option<String> {
        self.0.location()
    }
}

struct Events {
    l: Arc<dyn Listener>,
    node: std::sync::OnceLock<Node>,
}

impl Events {
    fn info(&self, p: &DeviceInfo) -> PeerInfo {
        let s = self
            .node
            .get()
            .map(|n| n.state(p.id))
            .unwrap_or(LinkState::Offline);
        peer_info(p, s)
    }
}

impl NodeEvents for Events {
    fn link_changed(&self, peer: &DeviceInfo, state: LinkState) {
        self.l.on_link(peer_info(peer, state));
    }
    fn hello(&self, peer: &DeviceInfo, protocol: u16) {
        self.l.on_hello(self.info(peer), protocol);
    }
    fn message(&self, peer: &DeviceInfo, msg: &Message) {
        let m = match msg {
            Message::Clipboard(c) => match &c.content {
                ClipboardContent::Text(text) => Incoming::ClipboardText { text: text.clone() },
                ClipboardContent::Image { mime, data } => Incoming::ClipboardImage {
                    mime: mime.clone(),
                    data: data.clone(),
                },
            },
            Message::Notification(n) => Incoming::Notification {
                n: PhoneNotification {
                    key: n.key.clone(),
                    app_id: n.app_id.clone(),
                    app_name: n.app_name.clone(),
                    title: n.title.clone(),
                    body: n.body.clone(),
                    posted_at_ms: n.posted_at_ms,
                    icon_png: n.icon_png.clone(),
                    actions: n
                        .actions
                        .iter()
                        .map(|a| NotificationAction {
                            id: a.id.clone(),
                            label: a.label.clone(),
                            is_reply: a.is_reply,
                        })
                        .collect(),
                },
            },
            Message::NotificationRemoved { key } => {
                Incoming::NotificationRemoved { key: key.clone() }
            }
            Message::NotificationDismiss { key } => {
                Incoming::NotificationDismiss { key: key.clone() }
            }
            Message::NotificationAction { key, action_id } => Incoming::NotificationAction {
                key: key.clone(),
                action_id: action_id.clone(),
            },
            Message::NotificationReply {
                key,
                action_id,
                text,
            } => Incoming::NotificationReply {
                key: key.clone(),
                action_id: action_id.clone(),
                text: text.clone(),
            },
            _ => return,
        };
        self.l.on_incoming(self.info(peer), m);
    }
    fn transfer(&self, peer: &DeviceInfo, e: &TransferEvent) {
        let (status, error, location) = match &e.state {
            TransferState::Active => (TransferStatus::Active, None, None),
            TransferState::Done { location } => (TransferStatus::Done, None, location.clone()),
            TransferState::Failed(r) => (TransferStatus::Failed, Some(r.clone()), None),
        };
        self.l.on_transfer(Transfer {
            id: hex::encode(e.id),
            peer: peer.name.clone(),
            name: e.name.clone(),
            size: e.size,
            done: e.done,
            incoming: e.incoming,
            status,
            error,
            location,
        });
    }
    fn history_added(&self, item: &HistoryItem) {
        self.l.on_history(entry(item));
    }
    fn thumbnail(&self, src: ThumbSource<'_>) -> Option<Vec<u8>> {
        self.l.thumbnail(match src {
            ThumbSource::Image(d) => ThumbInput::Image { data: d.to_vec() },
            ThumbSource::Location(l) => ThumbInput::Location { location: l.into() },
        })
    }
    fn paired(&self, peer: &DeviceInfo) {
        self.l.on_paired(self.info(peer));
    }
    fn unpaired(&self, peer: &DeviceInfo) {
        self.l.on_unpaired(peer_info(peer, LinkState::Offline));
    }
}

// ---- the node --------------------------------------------------------------------

#[derive(uniffi::Object)]
pub struct TandemNode {
    node: Node,
}

/// Start the node (call once per process, from a background coroutine).
#[uniffi::export]
pub async fn start_node(
    data_dir: String,
    device_name: String,
    history_days: u32,
    files: Arc<dyn ReceivedFiles>,
    listener: Arc<dyn Listener>,
) -> Result<Arc<TandemNode>, TandemError> {
    RT.spawn(async move {
        let events = Arc::new(Events {
            l: listener,
            node: std::sync::OnceLock::new(),
        });
        let mut cfg = NodeConfig::new(
            data_dir,
            &device_name,
            Platform::Android,
            Role::Satellite,
            Arc::new(StoreAdapter(files)),
        );
        cfg.history_days = history_days;
        let node = Node::start(cfg, events.clone()).await?;
        let _ = events.node.set(node.clone());
        Ok(Arc::new(TandemNode { node }))
    })
    .await
    .map_err(|e| err(e.to_string()))?
}

impl TandemNode {
    /// The PC to talk to: connected first, else the most recently paired.
    fn target(&self) -> Result<DeviceId, TandemError> {
        let peers = self.node.peers();
        peers
            .iter()
            .find(|(_, s)| matches!(s, LinkState::Connected(_)))
            .or(peers.last())
            .map(|(p, _)| p.id)
            .ok_or_else(|| err("No PC paired yet"))
    }

    async fn send(&self, msg: Message) -> Result<Delivered, TandemError> {
        let peer = self.target()?;
        let node = self.node.clone();
        let d = RT
            .spawn(async move { node.send(peer, msg).await })
            .await
            .map_err(|e| err(e.to_string()))??;
        Ok(match d {
            tandem_core::Delivery::Live => Delivered::Now,
            tandem_core::Delivery::Mailed => Delivered::Later,
        })
    }

    fn fire(&self, msg: Message) {
        let Ok(peer) = self.target() else { return };
        let node = self.node.clone();
        RT.spawn(async move {
            let _ = node.send_if_live(peer, &msg).await;
        });
    }
}

#[uniffi::export]
impl TandemNode {
    pub fn device_name(&self) -> String {
        self.node.me().name
    }

    pub fn peers(&self) -> Vec<PeerInfo> {
        self.node
            .peers()
            .iter()
            .map(|(p, s)| peer_info(p, *s))
            .collect()
    }

    pub async fn pair(&self, qr: String) -> Result<PeerInfo, TandemError> {
        let node = self.node.clone();
        let info = RT
            .spawn(async move { node.pair(&qr).await })
            .await
            .map_err(|e| err(e.to_string()))??;
        Ok(peer_info(&info, self.node.state(info.id)))
    }

    /// Connect now if possible (app opened, screen on, before sending).
    pub async fn connect(&self) {
        let node = self.node.clone();
        let _ = RT
            .spawn(async move {
                for (p, _) in node.peers() {
                    node.connect(p.id).await;
                }
            })
            .await;
    }

    /// Call from ConnectivityManager callbacks.
    pub async fn network_changed(&self) {
        let node = self.node.clone();
        let _ = RT.spawn(async move { node.network_changed().await }).await;
    }

    pub fn set_foreground(&self, on: bool) {
        self.node.set_foreground(on);
    }

    /// Extra address to try, e.g. the PC on the Wi-Fi Direct network ("192.168.137.1:47800").
    pub fn add_candidate(&self, addr: String) -> Result<(), TandemError> {
        let a = addr.parse().map_err(|_| err("bad address"))?;
        self.node.add_candidate(a);
        Ok(())
    }

    pub fn direct_wifi(&self) -> Option<DirectWifi> {
        let peer = self.target().ok()?;
        self.node.wifi_direct_for(peer).map(|w| DirectWifi {
            ssid: w.ssid,
            passphrase: w.passphrase,
        })
    }

    pub fn set_push_token(&self, token: String) {
        self.node.set_push_token(&token);
    }

    pub async fn send_clipboard_text(&self, text: String) -> Result<Delivered, TandemError> {
        self.send(clip(ClipboardContent::Text(text))).await
    }

    pub async fn send_clipboard_image(
        &self,
        mime: String,
        data: Vec<u8>,
    ) -> Result<Delivered, TandemError> {
        self.send(clip(ClipboardContent::Image { mime, data }))
            .await
    }

    pub async fn send_notification(&self, n: PhoneNotification) -> Result<Delivered, TandemError> {
        self.send(Message::Notification(Notification {
            key: n.key,
            app_id: n.app_id,
            app_name: n.app_name,
            title: n.title,
            body: n.body,
            posted_at_ms: n.posted_at_ms,
            icon_png: n.icon_png,
            actions: n
                .actions
                .into_iter()
                .map(|a| NotificationActionDef {
                    id: a.id,
                    label: a.label,
                    is_reply: a.is_reply,
                })
                .collect(),
        }))
        .await
    }

    pub async fn notification_removed(&self, key: String) -> Result<Delivered, TandemError> {
        self.send(Message::NotificationRemoved { key }).await
    }

    /// Touchpad/keyboard: sent only over a live link, never queued.
    pub fn send_input(&self, input: Input) {
        let ev = match input {
            Input::Move { dx, dy } => InputEvent::Move { dx, dy },
            Input::Scroll { dx, dy } => InputEvent::Scroll { dx, dy },
            Input::Press { button: b, pressed } => InputEvent::Button {
                button: button(b),
                pressed,
            },
            Input::Click { button: b, count } => InputEvent::Click {
                button: button(b),
                count,
            },
            Input::Key { key, modifiers } => InputEvent::Key {
                key: special(key),
                modifiers,
            },
            Input::Text { text } => InputEvent::Text(text),
        };
        self.fire(Message::Input(ev));
    }

    /// Battery for the PC's status card; only when already connected.
    pub fn send_status(&self, battery_percent: Option<u8>, charging: bool) {
        self.fire(Message::Status(DeviceStatus {
            battery_percent,
            charging,
        }));
    }

    /// Sends a small copy of a wallpaper (empty data = none) over the live link.
    /// Returns false, sending nothing, when the PC is not connected or is too
    /// old to understand it (an old PC would drop the link).
    pub fn send_wallpaper(&self, slot: WallpaperSlot, mime: String, data: Vec<u8>) -> bool {
        let Ok(peer) = self.target() else { return false };
        if self.node.peer_protocol(peer).unwrap_or(0) < 2 {
            return false;
        }
        self.fire(Message::Wallpaper(Wallpaper {
            kind: match slot {
                WallpaperSlot::Home => WallpaperKind::Home,
                WallpaperSlot::Lock => WallpaperKind::Lock,
            },
            mime,
            data,
        }));
        true
    }

    pub fn send_file(&self, file: Arc<dyn OutgoingFile>) -> Result<String, TandemError> {
        let peer = self.target()?;
        let _g = RT.enter();
        let id = self.node.send_file(peer, Arc::new(SourceAdapter(file)))?;
        Ok(hex::encode(id))
    }

    pub fn cancel_transfer(&self, id: String) {
        if let Ok(Ok(id)) = hex::decode(id).map(<[u8; 16]>::try_from) {
            self.node.cancel_transfer(id);
        }
    }

    pub fn history(&self, query: String, kind: Option<EntryKind>, limit: u32) -> Vec<HistoryEntry> {
        let kind = kind.map(|k| match k {
            EntryKind::File => HistoryKind::File,
            EntryKind::Clipboard => HistoryKind::Clipboard,
            EntryKind::Notification => HistoryKind::Notification,
        });
        self.node
            .history()
            .list(&query, kind, limit)
            .unwrap_or_default()
            .iter()
            .map(entry)
            .collect()
    }

    /// The stored preview (a small JPEG) of a history item.
    pub fn history_thumb(&self, id: i64) -> Option<Vec<u8>> {
        self.node.history().thumb(id).ok().flatten()
    }

    pub fn history_delete(&self, id: i64) {
        let _ = self.node.history().delete(id);
    }

    pub fn history_clear(&self) {
        let _ = self.node.history().prune(now_ms() + 1, 0);
    }

    pub fn history_prune(&self, days: u32) {
        if days > 0 {
            let _ = self
                .node
                .history()
                .prune(now_ms(), days as u64 * 86_400_000);
        }
    }

    pub async fn unpair(&self, id: String) -> Result<(), TandemError> {
        let id = DeviceId::from_hex(&id)?;
        let node = self.node.clone();
        RT.spawn(async move { node.unpair(id).await })
            .await
            .map_err(|e| err(e.to_string()))
    }

    pub fn shutdown(&self) {
        self.node.shutdown();
    }
}

fn clip(content: ClipboardContent) -> Message {
    let mut id = [0u8; 16];
    id[..8].copy_from_slice(&now_ms().to_le_bytes());
    Message::Clipboard(ClipboardItem {
        id,
        copied_at_ms: now_ms(),
        content,
    })
}
