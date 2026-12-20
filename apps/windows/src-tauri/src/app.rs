//! Application state: the node, settings, and the glue between the node and Windows.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tandem_core::node::{
    LinkState, Node, NodeConfig, NodeEvents, PathKind, Role, ThumbSource, human_size, is_image_name,
};
use tandem_core::protocol::{ClipboardContent, ClipboardItem, DeviceStatus, Message, Notification};
use tandem_core::transfer::{FsFileSource, FsFileStore, TransferEvent, TransferState};
use tandem_core::{DeviceId, DeviceInfo, HistoryItem, Platform, now_ms};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

use crate::APP_NAME;
use crate::thumbs;
use crate::wallpaper::{self, Wallpapers};
use crate::win::net::{Hotspot, HotspotState};
use crate::win::toast::{ToastAction, Toasts};
use crate::win::{clipboard, input, system};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub device_name: String,
    pub download_dir: PathBuf,
    /// Send copied text automatically.
    pub clipboard_auto: bool,
    /// Send screenshots and other copied images automatically (live only).
    pub screenshots: bool,
    pub mirror_notifications: bool,
    pub history_days: u32,
    /// Empty = no relay (LAN and Wi-Fi Direct only).
    pub relay_url: String,
    pub start_at_login: bool,
    pub wifi_direct: bool,
    /// Window background: dark | wallpaper (the phone's) | dusk | coast | mica (Plain).
    pub theme: String,
    /// Which phone wallpaper: lock | home.
    pub wallpaper_source: String,
    /// Take the accent color from the wallpaper.
    pub wallpaper_auto_color: bool,
    /// muted | vivid
    pub wallpaper_style: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            device_name: std::env::var("COMPUTERNAME")
                .map(|n| title_case(&n))
                .unwrap_or_else(|_| "Windows PC".into()),
            download_dir: dirs::download_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(APP_NAME),
            clipboard_auto: true,
            screenshots: true,
            mirror_notifications: true,
            history_days: 30,
            relay_url: option_env!("TANDEM_DEFAULT_RELAY").unwrap_or("").into(),
            start_at_login: true,
            wifi_direct: true,
            theme: "dark".into(),
            wallpaper_source: "lock".into(),
            wallpaper_auto_color: false,
            wallpaper_style: "muted".into(),
        }
    }
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f
            .to_uppercase()
            .chain(c.flat_map(|x| x.to_lowercase()))
            .collect(),
        None => String::new(),
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct PeerView {
    pub id: String,
    pub name: String,
    pub platform: Platform,
    /// offline | connecting | standby | connected
    pub state: &'static str,
    /// lan | relay
    pub path: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TransferView {
    pub id: String,
    pub peer: String,
    pub name: String,
    pub size: u64,
    pub done: u64,
    pub incoming: bool,
    /// active | done | failed
    pub state: &'static str,
    pub error: Option<String>,
    pub location: Option<String>,
    pub updated_ms: u64,
    /// A finished image: the window can show a preview of `location`.
    pub preview: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct AppView {
    pub app_name: &'static str,
    pub version: String,
    /// True when this build can update itself (release builds carry an updater key).
    pub updates: bool,
    pub me: String,
    pub peers: Vec<PeerView>,
    pub settings: Settings,
    pub transfers: Vec<TransferView>,
    pub hotspot: HotspotState,
    pub lan_port: u16,
    pub notifications: Vec<NotificationView>,
    pub phone_status: Option<DeviceStatus>,
    /// The phone's wallpapers we have (served at thumb://…/w/home and /w/lock).
    pub wallpapers: Wallpapers,
}

#[derive(Clone, Debug, Serialize)]
pub struct NotificationView {
    pub key: String,
    pub peer: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub posted_at_ms: u64,
    pub icon: Option<String>,
    /// (action id, label, is_reply)
    pub actions: Vec<(String, String, bool)>,
}

fn notif_view(n: &Notification, peer: &str) -> NotificationView {
    use std::fmt::Write;
    let icon = n
        .icon_png
        .as_ref()
        .filter(|p| !p.is_empty() && p.len() < 64 * 1024)
        .map(|p| {
            let mut s = String::from("data:image/png;base64,");
            let _ = write!(s, "{}", b64(p));
            s
        });
    NotificationView {
        key: n.key.clone(),
        peer: peer.into(),
        app_name: n.app_name.clone(),
        title: n.title.clone(),
        body: n.body.clone(),
        posted_at_ms: n.posted_at_ms,
        icon,
        actions: n
            .actions
            .iter()
            .map(|a| (a.id.clone(), a.label.clone(), a.is_reply))
            .collect(),
    }
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                o.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                o.push('=');
            }
        }
    }
    o
}

pub fn link_view(s: LinkState) -> (&'static str, Option<&'static str>) {
    match s {
        LinkState::Offline => ("offline", None),
        LinkState::Connecting => ("connecting", None),
        LinkState::Standby => ("standby", None),
        LinkState::Connected(PathKind::Lan) => ("connected", Some("lan")),
        LinkState::Connected(PathKind::Relay) => ("connected", Some("relay")),
    }
}

pub type StatusHook = Box<dyn Fn(&App) + Send + Sync>;

pub struct App {
    pub handle: AppHandle,
    pub data_dir: PathBuf,
    node: RwLock<Option<Node>>,
    pub settings: Mutex<Settings>,
    files: Arc<FsFileStore>,
    transfers: Mutex<HashMap<String, TransferView>>,
    pub toasts: Toasts,
    notif_peer: Mutex<HashMap<String, DeviceId>>,
    notifs: Mutex<Vec<NotificationView>>,
    phone_status: Mutex<Option<DeviceStatus>>,
    wallpapers: Mutex<Wallpapers>,
    pub file_thumbs: thumbs::FileCache,
    /// Hash of the clipboard content we last wrote (to not echo it back) or sent.
    clip_last: Mutex<[u8; 32]>,
    hotspot: Mutex<Option<Hotspot>>,
    hotspot_state: Mutex<HotspotState>,
    /// Updates the tray when link state changes.
    pub on_status: Mutex<Option<StatusHook>>,
}

struct Bridge(Arc<App>);

impl App {
    pub fn new(handle: AppHandle) -> (Arc<App>, mpsc::UnboundedReceiver<ToastAction>) {
        let data_dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(APP_NAME);
        let _ = std::fs::create_dir_all(&data_dir);
        let settings: Settings = std::fs::read(data_dir.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let icon = data_dir.join("icon.png");
        let _ = std::fs::write(&icon, include_bytes!("../icons/128x128.png"));
        let (ttx, trx) = mpsc::unbounded_channel();
        let toasts = Toasts::new(
            &format!("{APP_NAME}.Desktop"),
            APP_NAME,
            &icon,
            &data_dir,
            ttx,
        );
        let files = Arc::new(FsFileStore::new(settings.download_dir.clone()));
        let wallpapers = wallpaper::load(&data_dir);
        let app = Arc::new(App {
            handle,
            data_dir,
            node: RwLock::new(None),
            settings: Mutex::new(settings),
            files,
            transfers: Mutex::new(HashMap::new()),
            toasts,
            notif_peer: Mutex::new(HashMap::new()),
            notifs: Mutex::new(Vec::new()),
            phone_status: Mutex::new(None),
            wallpapers: Mutex::new(wallpapers),
            file_thumbs: Default::default(),
            clip_last: Mutex::new([0; 32]),
            hotspot: Mutex::new(None),
            hotspot_state: Mutex::new(HotspotState::Off),
            on_status: Mutex::new(None),
        });
        (app, trx)
    }

    pub fn node(&self) -> Option<Node> {
        self.node.read().unwrap().clone()
    }

    pub async fn start_node(self: &Arc<Self>) -> Result<(), String> {
        if let Some(old) = self.node.write().unwrap().take() {
            old.shutdown();
        }
        let s = self.settings.lock().unwrap().clone();
        let mut cfg = NodeConfig::new(
            self.data_dir.join("node"),
            &s.device_name,
            Platform::Windows,
            Role::Hub,
            self.files.clone(),
        );
        cfg.relay_url = Some(s.relay_url.trim().to_string()).filter(|u| !u.is_empty());
        cfg.history_days = s.history_days;
        let node = Node::start(cfg, Arc::new(Bridge(self.clone())))
            .await
            .map_err(|e| e.to_string())?;
        *self.node.write().unwrap() = Some(node);
        self.refresh_hotspot();
        self.changed();
        Ok(())
    }

    pub fn save_settings(self: &Arc<Self>, new: Settings) -> bool {
        let old = std::mem::replace(&mut *self.settings.lock().unwrap(), new.clone());
        if let Ok(b) = serde_json::to_vec_pretty(&new) {
            let _ = std::fs::write(self.data_dir.join("settings.json"), b);
        }
        if old.download_dir != new.download_dir {
            self.files.set_dir(new.download_dir.clone());
        }
        if old.start_at_login != new.start_at_login {
            system::set_start_at_login(APP_NAME, new.start_at_login);
        }
        if old.history_days != new.history_days
            && new.history_days > 0
            && let Some(n) = self.node()
        {
            let _ = n
                .history()
                .prune(now_ms(), new.history_days as u64 * 86_400_000);
        }
        if old.wifi_direct != new.wifi_direct {
            self.refresh_hotspot();
        }
        // Name and relay are baked into the running node: restart it.
        old.device_name != new.device_name || old.relay_url.trim() != new.relay_url.trim()
    }

    pub fn changed(&self) {
        let _ = self.handle.emit("changed", ());
        if let Some(f) = self.on_status.lock().unwrap().as_ref() {
            f(self);
        }
    }

    pub fn view(&self) -> AppView {
        let node = self.node();
        let peers = node
            .as_ref()
            .map(|n| {
                n.peers()
                    .into_iter()
                    .map(|(p, s)| {
                        let (state, path) = link_view(s);
                        PeerView {
                            id: p.id.to_hex(),
                            name: p.name,
                            platform: p.platform,
                            state,
                            path,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut transfers: Vec<TransferView> =
            self.transfers.lock().unwrap().values().cloned().collect();
        transfers.sort_by_key(|t| std::cmp::Reverse(t.updated_ms));
        AppView {
            app_name: APP_NAME,
            version: env!("CARGO_PKG_VERSION").into(),
            updates: false,
            me: node.as_ref().map(|n| n.me().name).unwrap_or_default(),
            peers,
            settings: self.settings.lock().unwrap().clone(),
            transfers,
            hotspot: self.hotspot_state.lock().unwrap().clone(),
            lan_port: node.as_ref().map(|n| n.lan_port()).unwrap_or(0),
            notifications: self.notifs.lock().unwrap().clone(),
            phone_status: self.phone_status.lock().unwrap().clone(),
            wallpapers: self.wallpapers.lock().unwrap().clone(),
        }
    }

    /// The phone to talk to: connected first, else the most recently paired.
    pub fn target(&self) -> Option<(Node, DeviceId)> {
        let n = self.node()?;
        let peers = n.peers();
        let best = peers
            .iter()
            .find(|(_, s)| matches!(s, LinkState::Connected(_)))
            .or_else(|| peers.last())
            .map(|(p, _)| p.id)?;
        Some((n, best))
    }

    pub fn status_line(&self) -> (String, bool) {
        let Some(n) = self.node() else {
            return ("Starting…".into(), false);
        };
        let peers = n.peers();
        let Some((p, s)) = peers
            .iter()
            .find(|(_, s)| matches!(s, LinkState::Connected(_)))
            .or(peers.last())
        else {
            return ("No phone paired yet".into(), false);
        };
        let text = match s {
            LinkState::Connected(PathKind::Lan) => format!("{} · Connected (same network)", p.name),
            LinkState::Connected(PathKind::Relay) => {
                format!("{} · Connected (via internet)", p.name)
            }
            LinkState::Connecting => format!("{} · Connecting…", p.name),
            _ => format!("{} · Not reachable", p.name),
        };
        (text, matches!(s, LinkState::Connected(_)))
    }

    pub async fn send_clipboard_now(&self) -> Result<&'static str, String> {
        let content = tokio::task::spawn_blocking(clipboard::read)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("The clipboard is empty")?;
        self.send_clip(content).await
    }

    async fn send_clip(&self, content: ClipboardContent) -> Result<&'static str, String> {
        let (node, peer) = self.target().ok_or("No phone paired yet")?;
        let h = clipboard::content_hash(&content);
        *self.clip_last.lock().unwrap() = h;
        let mut id = [0u8; 16];
        id.copy_from_slice(
            &Sha256::new()
                .chain_update(h)
                .chain_update(now_ms().to_le_bytes())
                .finalize()[..16],
        );
        let msg = Message::Clipboard(ClipboardItem {
            id,
            copied_at_ms: now_ms(),
            content,
        });
        match node.send(peer, msg).await {
            Ok(tandem_core::Delivery::Live) => Ok("Sent"),
            Ok(tandem_core::Delivery::Mailed) => Ok("Will arrive when your phone is back online"),
            Err(_) => Err("Your phone isn't reachable right now".into()),
        }
    }

    /// Called on every clipboard change notification.
    pub async fn on_local_clipboard(&self) {
        let (text_on, images_on) = {
            let s = self.settings.lock().unwrap();
            (s.clipboard_auto, s.screenshots)
        };
        if !(text_on || images_on) || self.target().is_none() {
            return;
        }
        let Ok(Some(content)) = tokio::task::spawn_blocking(clipboard::read).await else {
            return;
        };
        if clipboard::content_hash(&content) == *self.clip_last.lock().unwrap() {
            return; // we just wrote this one ourselves, or already sent it
        }
        let wanted = match &content {
            ClipboardContent::Text(_) => text_on,
            ClipboardContent::Image { .. } => images_on,
        };
        if !wanted {
            return;
        }
        if let ClipboardContent::Image { data, .. } = &content {
            // Images go live only; don't queue big blobs as mail.
            let live = self
                .target()
                .map(|(n, p)| matches!(n.state(p), LinkState::Connected(_)))
                .unwrap_or(false);
            if !live || data.len() > 12 * 1024 * 1024 {
                return;
            }
        }
        let _ = self.send_clip(content).await;
    }

    /// Only files we just received or sent may be previewed through `thumb://`.
    pub fn is_transfer_location(&self, path: &str) -> bool {
        self.transfers
            .lock()
            .unwrap()
            .values()
            .any(|t| t.preview && t.location.as_deref() == Some(path))
    }

    pub fn send_files(&self, paths: Vec<PathBuf>) -> Result<usize, String> {
        let (node, peer) = self.target().ok_or("No phone paired yet")?;
        let mut n = 0;
        for p in paths {
            if p.is_dir() {
                continue;
            }
            let src = FsFileSource::new(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            node.send_file(peer, Arc::new(src))
                .map_err(|e| e.to_string())?;
            n += 1;
        }
        if n == 0 {
            return Err("Folders can't be sent yet — pick files".into());
        }
        Ok(n)
    }

    pub async fn handle_toast(self: &Arc<Self>, a: ToastAction) {
        let node = self.node();
        let peer_of = |key: &str| self.notif_peer.lock().unwrap().get(key).copied();
        match a {
            ToastAction::Open => crate::open_window(&self.handle),
            ToastAction::OpenFile(p) => system::open_path(&p),
            ToastAction::RevealFile(p) => system::reveal_path(&p),
            ToastAction::Reply {
                key,
                action_id,
                text,
            } => {
                if let (Some(n), Some(peer)) = (node, peer_of(&key)) {
                    let _ = n
                        .send(
                            peer,
                            Message::NotificationReply {
                                key,
                                action_id,
                                text,
                            },
                        )
                        .await;
                }
            }
            ToastAction::Action { key, action_id } => {
                if let (Some(n), Some(peer)) = (node, peer_of(&key)) {
                    let _ = n
                        .send(peer, Message::NotificationAction { key, action_id })
                        .await;
                }
            }
            ToastAction::Dismissed { key } => {
                self.notifs.lock().unwrap().retain(|x| x.key != key);
                self.toasts.remove(&key);
                self.changed();
                if let (Some(n), Some(peer)) = (node, peer_of(&key)) {
                    self.notif_peer.lock().unwrap().remove(&key);
                    let _ = n.send(peer, Message::NotificationDismiss { key }).await;
                }
            }
        }
    }

    pub fn refresh_hotspot(self: &Arc<Self>) {
        let want = self.settings.lock().unwrap().wifi_direct
            && self.node().is_some_and(|n| !n.peers().is_empty());
        let mut hs = self.hotspot.lock().unwrap();
        if !want {
            *hs = None;
            *self.hotspot_state.lock().unwrap() = HotspotState::Off;
            return;
        }
        if hs.is_some() {
            return;
        }
        let Some(node) = self.node() else { return };
        let creds = node.wifi_direct_credentials();
        let me = Arc::downgrade(self);
        let r = Hotspot::start(&creds.ssid, &creds.passphrase, move |s| {
            if let Some(app) = me.upgrade() {
                *app.hotspot_state.lock().unwrap() = s;
                let _ = app.handle.emit("changed", ());
            }
        });
        match r {
            Ok(h) => *hs = Some(h),
            Err(e) => {
                *self.hotspot_state.lock().unwrap() = HotspotState::Failed(e.message().to_string())
            }
        }
    }

    fn on_transfer(&self, peer: &DeviceInfo, e: &TransferEvent) {
        let id = hex::encode(e.id);
        let (state, error, location) = match &e.state {
            TransferState::Active => ("active", None, None),
            TransferState::Done { location } => ("done", None, location.clone()),
            TransferState::Failed(r) => ("failed", Some(r.clone()), None),
        };
        let view = TransferView {
            id: id.clone(),
            peer: peer.name.clone(),
            name: e.name.clone(),
            size: e.size,
            done: if state == "done" { e.size } else { e.done },
            incoming: e.incoming,
            state,
            error: error.clone(),
            location: location.clone(),
            updated_ms: now_ms(),
            preview: state == "done" && location.is_some() && is_image_name(&e.name),
        };
        {
            let mut t = self.transfers.lock().unwrap();
            t.insert(id, view.clone());
            if t.len() > 50 {
                let oldest = t
                    .values()
                    .filter(|v| v.state != "active")
                    .min_by_key(|v| v.updated_ms)
                    .map(|v| v.id.clone());
                if let Some(o) = oldest {
                    t.remove(&o);
                }
            }
        }
        let _ = self.handle.emit("transfer", &view);
        match (state, e.incoming) {
            ("done", true) => self.toasts.info(
                &format!("Received {}", e.name),
                &format!("{} from {}", human_size(e.size), peer.name),
                location.as_deref(),
            ),
            ("failed", _) => self.toasts.info(
                &format!(
                    "Couldn't {} {}",
                    if e.incoming { "receive" } else { "send" },
                    e.name
                ),
                error.as_deref().unwrap_or("Transfer failed"),
                None,
            ),
            _ => {}
        }
    }
}

impl NodeEvents for Bridge {
    fn link_changed(&self, _peer: &DeviceInfo, _state: LinkState) {
        self.0.changed();
    }

    fn message(&self, peer: &DeviceInfo, msg: &Message) {
        let app = &self.0;
        match msg {
            Message::Notification(n) => {
                app.notif_peer
                    .lock()
                    .unwrap()
                    .insert(n.key.clone(), peer.id);
                {
                    let mut v = app.notifs.lock().unwrap();
                    v.retain(|x| x.key != n.key);
                    v.insert(0, notif_view(n, &peer.name));
                    v.truncate(50);
                }
                let _ = app.handle.emit("changed", ());
                if app.settings.lock().unwrap().mirror_notifications {
                    app.toasts.show_notification(n, &peer.name);
                }
            }
            Message::NotificationRemoved { key } => {
                app.notif_peer.lock().unwrap().remove(key);
                app.notifs.lock().unwrap().retain(|x| &x.key != key);
                app.toasts.remove(key);
                let _ = app.handle.emit("changed", ());
            }
            Message::Status(st) => {
                *app.phone_status.lock().unwrap() = Some(st.clone());
                let _ = app.handle.emit("changed", ());
            }
            Message::Clipboard(c) => {
                let content = c.content.clone();
                let app = app.clone();
                let from = peer.name.clone();
                std::thread::spawn(move || {
                    // Before writing, so the change we cause is recognized as ours.
                    *app.clip_last.lock().unwrap() = clipboard::content_hash(&content);
                    let image = matches!(content, ClipboardContent::Image { .. });
                    if clipboard::write(&content) && image {
                        app.toasts.info(
                            &format!("Image from {from} copied"),
                            "Paste it anywhere with Ctrl+V.",
                            None,
                        );
                    }
                });
            }
            Message::Input(ev) => input::inject(ev),
            Message::Wallpaper(w) => {
                let app = app.clone();
                let w = w.clone();
                std::thread::spawn(move || {
                    let all = wallpaper::store(&app.data_dir, w.kind, &w.data, now_ms());
                    *app.wallpapers.lock().unwrap() = all;
                    let _ = app.handle.emit("changed", ());
                });
            }
            _ => {}
        }
    }

    fn transfer(&self, peer: &DeviceInfo, ev: &TransferEvent) {
        self.0.on_transfer(peer, ev);
    }

    fn history_added(&self, item: &HistoryItem) {
        let _ = self.0.handle.emit("history", item);
    }

    fn thumbnail(&self, src: ThumbSource<'_>) -> Option<Vec<u8>> {
        match src {
            ThumbSource::Image(data) => thumbs::from_bytes(data),
            ThumbSource::Location(path) => thumbs::from_path(path),
        }
    }

    fn paired(&self, peer: &DeviceInfo) {
        let _ = self.0.handle.emit("paired", &peer.name);
        self.0.toasts.info(
            &format!("Paired with {}", peer.name),
            "You're all set.",
            None,
        );
        let app = self.0.clone();
        // Can't take the hotspot lock from inside a node callback chain safely; defer.
        tauri::async_runtime::spawn(async move { app.refresh_hotspot() });
        self.0.changed();
    }

    fn unpaired(&self, _peer: &DeviceInfo) {
        let app = self.0.clone();
        tauri::async_runtime::spawn(async move { app.refresh_hotspot() });
        self.0.changed();
    }
}
