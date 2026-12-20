//! Two full nodes talking: pairing, messages, history, files, reconnects, relay path.

use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tandem_core::node::{
    Delivery, LinkState, Node, NodeConfig, NodeEvents, PathKind, Role, ThumbSource,
};
use tandem_core::protocol::{ClipboardContent, ClipboardItem};
use tandem_core::transfer::{FsFileSource, FsFileStore, TransferEvent, TransferState};
use tandem_core::{DeviceInfo, HistoryItem, HistoryKind, Message, Platform, now_ms};
use tokio::sync::mpsc;

#[derive(Debug)]
enum Ev {
    Link(LinkState),
    Msg(Message),
    Xfer(TransferEvent),
    Paired,
    History(HistoryItem),
}

struct Tap(Mutex<mpsc::UnboundedSender<Ev>>);
impl NodeEvents for Tap {
    fn link_changed(&self, _: &DeviceInfo, s: LinkState) {
        let _ = self.0.lock().unwrap().send(Ev::Link(s));
    }
    fn message(&self, _: &DeviceInfo, m: &Message) {
        let _ = self.0.lock().unwrap().send(Ev::Msg(m.clone()));
    }
    fn transfer(&self, _: &DeviceInfo, e: &TransferEvent) {
        let _ = self.0.lock().unwrap().send(Ev::Xfer(e.clone()));
    }
    fn paired(&self, _: &DeviceInfo) {
        let _ = self.0.lock().unwrap().send(Ev::Paired);
    }
    fn history_added(&self, item: &HistoryItem) {
        let _ = self.0.lock().unwrap().send(Ev::History(item.clone()));
    }
    // A stand-in "preview": says what it was made from.
    fn thumbnail(&self, src: ThumbSource<'_>) -> Option<Vec<u8>> {
        match src {
            ThumbSource::Image(d) => Some([b"img:".as_slice(), &d[..d.len().min(4)]].concat()),
            ThumbSource::Location(l) => std::path::Path::new(l).exists().then(|| b"file".to_vec()),
        }
    }
}

fn cfg(dir: &Path, role: Role, relay: Option<String>, lan: bool) -> NodeConfig {
    let files = Arc::new(FsFileStore::new(dir.join("Downloads")));
    let (name, platform) = match role {
        Role::Hub => ("Test PC", Platform::Windows),
        Role::Satellite => ("Test Phone", Platform::Android),
    };
    let mut c = NodeConfig::new(dir.join("data"), name, platform, role, files);
    c.relay_url = relay;
    c.lan = lan;
    c.lan_port = 0;
    c.lan_bind = IpAddr::V4(Ipv4Addr::LOCALHOST);
    c.mdns = false;
    c
}

async fn start(
    dir: &Path,
    role: Role,
    relay: Option<String>,
    lan: bool,
) -> (Node, mpsc::UnboundedReceiver<Ev>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let n = Node::start(cfg(dir, role, relay, lan), Arc::new(Tap(Mutex::new(tx))))
        .await
        .unwrap();
    (n, rx)
}

async fn wait<T>(
    rx: &mut mpsc::UnboundedReceiver<Ev>,
    secs: u64,
    mut f: impl FnMut(&Ev) -> Option<T>,
) -> T {
    tokio::time::timeout(Duration::from_secs(secs), async {
        loop {
            let e = rx.recv().await.expect("events");
            if let Some(t) = f(&e) {
                return t;
            }
        }
    })
    .await
    .expect("timed out waiting for event")
}

fn clip(text: &str) -> Message {
    Message::Clipboard(ClipboardItem {
        id: [1; 16],
        copied_at_ms: now_ms(),
        content: ClipboardContent::Text(text.into()),
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn lan_pair_message_file_and_reconnect() {
    let (pc_dir, ph_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (pc, mut pc_rx) = start(pc_dir.path(), Role::Hub, None, true).await;
    let (phone, mut ph_rx) = start(ph_dir.path(), Role::Satellite, None, true).await;

    let qr = pc.begin_pairing().await.unwrap();
    let pc_info = phone.pair(&qr).await.unwrap();
    assert_eq!(pc_info.name, "Test PC");
    wait(&mut pc_rx, 5, |e| matches!(e, Ev::Paired).then_some(())).await;
    wait(&mut ph_rx, 5, |e| {
        matches!(e, Ev::Link(LinkState::Connected(PathKind::Lan))).then_some(())
    })
    .await;
    let phone_id = pc.peers()[0].0.id;

    // Messages both ways, recorded in history.
    assert_eq!(
        phone.send(pc_info.id, clip("from phone")).await.unwrap(),
        Delivery::Live
    );
    let got = wait(&mut pc_rx, 5, |e| match e {
        Ev::Msg(Message::Clipboard(c)) => Some(c.clone()),
        _ => None,
    })
    .await;
    assert_eq!(got.content, ClipboardContent::Text("from phone".into()));
    assert_eq!(
        pc.history()
            .list("phone", Some(HistoryKind::Clipboard), 10)
            .unwrap()
            .len(),
        1
    );
    pc.send(phone_id, clip("from pc")).await.unwrap();
    wait(&mut ph_rx, 5, |e| {
        matches!(e, Ev::Msg(Message::Clipboard(_))).then_some(())
    })
    .await;

    // A 5 MB file, PC → phone, verified and saved.
    let data: Vec<u8> = (0..5_000_000u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 24) as u8)
        .collect();
    let src = pc_dir.path().join("holiday.mp4");
    std::fs::write(&src, &data).unwrap();
    let id = pc
        .send_file(phone_id, Arc::new(FsFileSource::new(&src).unwrap()))
        .unwrap();
    let loc = wait(&mut ph_rx, 30, |e| match e {
        Ev::Xfer(t) if t.id == id => match &t.state {
            TransferState::Done { location } => Some(location.clone().unwrap()),
            TransferState::Failed(r) => panic!("transfer failed: {r}"),
            _ => None,
        },
        _ => None,
    })
    .await;
    assert_eq!(std::fs::read(&loc).unwrap(), data);
    wait(&mut pc_rx, 10, |e| {
        matches!(e, Ev::Xfer(t) if t.id == id && matches!(t.state, TransferState::Done{..}))
            .then_some(())
    })
    .await;
    let files = phone
        .history()
        .list("holiday", Some(HistoryKind::File), 5)
        .unwrap();
    assert!(files[0].detail.starts_with("Received"), "{:?}", files[0]);

    // PC restarts (same data dir, new port): phone notices and reconnects
    // after being told the network changed (the PC advertises its new port
    // over mDNS in real life; here we add the candidate by hand).
    pc.shutdown();
    drop(pc);
    wait(&mut ph_rx, 10, |e| {
        matches!(e, Ev::Link(LinkState::Offline)).then_some(())
    })
    .await;
    let (pc2, mut pc2_rx) = start(pc_dir.path(), Role::Hub, None, true).await;
    phone.add_candidate((Ipv4Addr::LOCALHOST, pc2.lan_port()).into());
    phone.network_changed().await;
    assert_eq!(phone.state(pc_info.id), LinkState::Connected(PathKind::Lan));
    phone.send(pc_info.id, clip("after restart")).await.unwrap();
    wait(&mut pc2_rx, 5, |e| {
        matches!(e, Ev::Msg(Message::Clipboard(_))).then_some(())
    })
    .await;
    pc2.shutdown();
    phone.shutdown();
}

/// Phone and PC on "different networks" (LAN disabled): pairing, live link and
/// mail all go through the relay. Needs `TANDEM_RELAY_URL` (e.g. `wrangler dev`).
#[tokio::test(flavor = "multi_thread")]
async fn relay_only_pair_live_and_mail() {
    let Ok(url) = std::env::var("TANDEM_RELAY_URL") else {
        eprintln!("TANDEM_RELAY_URL not set; skipping");
        return;
    };
    let (pc_dir, ph_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (pc, mut pc_rx) = start(pc_dir.path(), Role::Hub, Some(url.clone()), false).await;
    let (phone, mut ph_rx) = start(ph_dir.path(), Role::Satellite, Some(url.clone()), false).await;

    let qr = pc.begin_pairing().await.unwrap();
    let pc_info = phone.pair(&qr).await.unwrap();
    wait(&mut pc_rx, 10, |e| matches!(e, Ev::Paired).then_some(())).await;
    wait(&mut ph_rx, 20, |e| {
        matches!(e, Ev::Link(LinkState::Connected(PathKind::Relay))).then_some(())
    })
    .await;
    let phone_id = pc.peers()[0].0.id;

    phone.send(pc_info.id, clip("via relay")).await.unwrap();
    wait(&mut pc_rx, 10, |e| {
        matches!(e, Ev::Msg(Message::Clipboard(_))).then_some(())
    })
    .await;

    // A file over the relay (live only).
    let data = vec![7u8; 400_000];
    let src = ph_dir.path().join("note.pdf");
    std::fs::write(&src, &data).unwrap();
    let id = phone
        .send_file(pc_info.id, Arc::new(FsFileSource::new(&src).unwrap()))
        .unwrap();
    wait(&mut pc_rx, 30, |e| match e {
        Ev::Xfer(t) if t.id == id && matches!(t.state, TransferState::Done { .. }) => Some(()),
        Ev::Xfer(t) if matches!(t.state, TransferState::Failed(_)) => panic!("{t:?}"),
        _ => None,
    })
    .await;

    // Phone goes away; the PC's notification becomes mail and arrives when the phone is back.
    phone.shutdown();
    drop(phone);
    wait(&mut pc_rx, 10, |e| {
        matches!(e, Ev::Link(LinkState::Offline)).then_some(())
    })
    .await;
    let d = pc
        .send(phone_id, clip("while you were away"))
        .await
        .unwrap();
    assert_eq!(d, Delivery::Mailed);
    tokio::time::sleep(Duration::from_millis(500)).await;

    let (phone2, mut ph2_rx) = start(ph_dir.path(), Role::Satellite, Some(url), false).await;
    let got = wait(&mut ph2_rx, 20, |e| match e {
        Ev::Msg(Message::Clipboard(c)) => Some(c.content.clone()),
        _ => None,
    })
    .await;
    assert_eq!(got, ClipboardContent::Text("while you were away".into()));
    pc.shutdown();
    phone2.shutdown();
}

/// Image clipboard items and image files get a stored preview on both sides;
/// other files don't. Sent files remember where they are.
#[tokio::test(flavor = "multi_thread")]
async fn previews_for_images() {
    let (pc_dir, ph_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (pc, mut pc_rx) = start(pc_dir.path(), Role::Hub, None, true).await;
    let (phone, mut ph_rx) = start(ph_dir.path(), Role::Satellite, None, true).await;
    let pc_info = phone
        .pair(&pc.begin_pairing().await.unwrap())
        .await
        .unwrap();
    wait(&mut ph_rx, 5, |e| {
        matches!(e, Ev::Link(LinkState::Connected(_))).then_some(())
    })
    .await;
    let phone_id = pc.peers()[0].0.id;

    let shot = Message::Clipboard(ClipboardItem {
        id: [2; 16],
        copied_at_ms: now_ms(),
        content: ClipboardContent::Image {
            mime: "image/png".into(),
            data: b"PNGDATA...".to_vec(),
        },
    });
    phone.send(pc_info.id, shot).await.unwrap();
    let on_pc = wait(&mut pc_rx, 5, |e| match e {
        Ev::History(h) if h.kind == HistoryKind::Clipboard && h.has_thumb => Some(h.id),
        _ => None,
    })
    .await;
    assert_eq!(
        pc.history().thumb(on_pc).unwrap().as_deref(),
        Some(&b"img:PNGD"[..])
    );
    let on_phone = wait(&mut ph_rx, 5, |e| match e {
        Ev::History(h) if h.kind == HistoryKind::Clipboard && h.has_thumb => Some(h.id),
        _ => None,
    })
    .await;
    assert!(
        phone.history().thumb(on_phone).unwrap().is_some(),
        "sender keeps a preview too"
    );

    // An image file PC → phone: both sides get a preview; the sender's entry points at its file.
    let src = pc_dir.path().join("photo.JPG");
    std::fs::write(&src, b"not really a jpeg").unwrap();
    pc.send_file(phone_id, Arc::new(FsFileSource::new(&src).unwrap()))
        .unwrap();
    let got = wait(&mut ph_rx, 10, |e| match e {
        Ev::History(h) if h.kind == HistoryKind::File && h.has_thumb => Some(h.clone()),
        _ => None,
    })
    .await;
    assert!(got.detail.starts_with("Received"));
    let sent = wait(&mut pc_rx, 10, |e| match e {
        Ev::History(h) if h.kind == HistoryKind::File && h.has_thumb => Some(h.clone()),
        _ => None,
    })
    .await;
    assert_eq!(Path::new(&sent.payload), src.as_path());

    // Not an image: no preview, but the entry still updates when it finishes.
    let doc = pc_dir.path().join("notes.txt");
    std::fs::write(&doc, b"hello").unwrap();
    pc.send_file(phone_id, Arc::new(FsFileSource::new(&doc).unwrap()))
        .unwrap();
    let done = wait(&mut pc_rx, 10, |e| match e {
        Ev::History(h) if h.title == "notes.txt" && h.detail.starts_with("Sent") => Some(h.clone()),
        _ => None,
    })
    .await;
    assert!(!done.has_thumb);
    pc.shutdown();
    phone.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
async fn hello_reports_protocol_and_wallpaper_arrives() {
    use tandem_core::protocol::{PROTOCOL_VERSION, Wallpaper, WallpaperKind};
    let (pc_dir, ph_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (pc, mut pc_rx) = start(pc_dir.path(), Role::Hub, None, true).await;
    let (phone, mut ph_rx) = start(ph_dir.path(), Role::Satellite, None, true).await;
    let qr = pc.begin_pairing().await.unwrap();
    let pc_info = phone.pair(&qr).await.unwrap();
    wait(&mut ph_rx, 5, |e| {
        matches!(e, Ev::Link(LinkState::Connected(PathKind::Lan))).then_some(())
    })
    .await;

    // The PC's Hello arrives shortly after the link comes up.
    let mut seen = None;
    for _ in 0..50 {
        seen = phone.peer_protocol(pc_info.id);
        if seen.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(seen, Some(PROTOCOL_VERSION));

    let w = Message::Wallpaper(Wallpaper {
        kind: WallpaperKind::Lock,
        mime: "image/jpeg".into(),
        data: vec![7; 90_000],
    });
    phone.send_if_live(pc_info.id, &w).await.unwrap();
    let got = wait(&mut pc_rx, 5, |e| match e {
        Ev::Msg(m @ Message::Wallpaper(_)) => Some(m.clone()),
        _ => None,
    })
    .await;
    assert_eq!(got, w);
    assert!(!w.is_mailable(), "wallpapers are live-only");
}
