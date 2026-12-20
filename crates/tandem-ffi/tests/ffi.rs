//! Drives the exact API the Android app uses against a real PC node (loopback).

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tandem_core::node::{Node, NodeConfig, NodeEvents, Role};
use tandem_core::protocol::{ClipboardContent, Message};
use tandem_core::transfer::{FsFileStore, TransferEvent, TransferState};
use tandem_core::{DeviceInfo, Platform};
use tandem_ffi::*;
use tokio::sync::mpsc;

#[derive(Default)]
struct MemFiles(Mutex<HashMap<String, Vec<u8>>>);
impl ReceivedFiles for MemFiles {
    fn begin(&self, id: String, _: String, _: u64, _: Option<String>) -> Result<u64, TandemError> {
        Ok(self.0.lock().unwrap().entry(id).or_default().len() as u64)
    }
    fn write_at(&self, id: String, offset: u64, data: Vec<u8>) -> Result<(), TandemError> {
        let mut m = self.0.lock().unwrap();
        let v = m.get_mut(&id).unwrap();
        v.truncate(offset as usize);
        v.extend_from_slice(&data);
        Ok(())
    }
    fn read_partial(&self, id: String, offset: u64, len: u32) -> Result<Vec<u8>, TandemError> {
        let m = self.0.lock().unwrap();
        let v = &m[&id];
        Ok(v[offset as usize..(offset as usize + len as usize).min(v.len())].to_vec())
    }
    fn finish(&self, _: String, ok: bool) -> Result<Option<String>, TandemError> {
        Ok(ok.then(|| "content://test/1".into()))
    }
}

struct Bytes(Vec<u8>);
impl OutgoingFile for Bytes {
    fn name(&self) -> String {
        "photo.jpg".into()
    }
    fn size(&self) -> u64 {
        self.0.len() as u64
    }
    fn mime(&self) -> Option<String> {
        Some("image/jpeg".into())
    }
    fn location(&self) -> Option<String> {
        None
    }
    fn read_at(&self, offset: u64, len: u32) -> Result<Vec<u8>, TandemError> {
        let o = offset as usize;
        Ok(self.0[o..(o + len as usize).min(self.0.len())].to_vec())
    }
}

struct PhoneTap(mpsc::UnboundedSender<String>);
impl Listener for PhoneTap {
    fn on_link(&self, p: PeerInfo) {
        let _ = self.0.send(format!("link {:?}", p.link));
    }
    fn on_hello(&self, _: PeerInfo, protocol: u16) {
        let _ = self.0.send(format!("hello {protocol}"));
    }
    fn on_incoming(&self, _: PeerInfo, m: Incoming) {
        let _ = self.0.send(format!("in {m:?}"));
    }
    fn on_transfer(&self, t: Transfer) {
        let _ = self.0.send(format!("xfer {:?} {:?}", t.status, t.location));
    }
    fn on_history(&self, _: HistoryEntry) {}
    fn on_paired(&self, _: PeerInfo) {}
    fn on_unpaired(&self, _: PeerInfo) {}
    fn thumbnail(&self, _: ThumbInput) -> Option<Vec<u8>> {
        None
    }
}

struct PcTap(mpsc::UnboundedSender<String>);
impl NodeEvents for PcTap {
    fn message(&self, _: &DeviceInfo, m: &Message) {
        let s = match m {
            Message::Clipboard(c) => match &c.content {
                ClipboardContent::Text(t) => format!("clip {t}"),
                _ => "clip image".into(),
            },
            Message::Notification(n) => format!("notif {}", n.title),
            Message::Input(i) => format!("input {i:?}"),
            Message::Status(s) => format!("status {:?}", s.battery_percent),
            other => format!("{other:?}"),
        };
        let _ = self.0.send(s);
    }
    fn transfer(&self, _: &DeviceInfo, e: &TransferEvent) {
        if let TransferState::Done { location } = &e.state {
            let _ = self
                .0
                .send(format!("file {} {}", e.name, location.is_some()));
        }
    }
}

async fn until(rx: &mut mpsc::UnboundedReceiver<String>, want: &str) -> String {
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let s = rx.recv().await.unwrap();
            if s.contains(want) {
                return s;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("never saw {want:?}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn phone_api_against_pc() {
    let dir = tempfile::tempdir().unwrap();
    let (pc_tx, mut pc_rx) = mpsc::unbounded_channel();
    let mut cfg = NodeConfig::new(
        dir.path().join("pc"),
        "Desk PC",
        Platform::Windows,
        Role::Hub,
        Arc::new(FsFileStore::new(dir.path().join("dl"))),
    );
    cfg.lan_port = 0;
    cfg.lan_bind = IpAddr::V4(Ipv4Addr::LOCALHOST);
    cfg.mdns = false;
    let pc = Node::start(cfg, Arc::new(PcTap(pc_tx))).await.unwrap();

    let (ph_tx, mut ph_rx) = mpsc::unbounded_channel();
    let files = Arc::new(MemFiles::default());
    let phone = start_node(
        dir.path().join("phone").display().to_string(),
        "Galaxy S26 Ultra".into(),
        30,
        files.clone(),
        Arc::new(PhoneTap(ph_tx)),
    )
    .await
    .unwrap();

    let bad = phone.pair("nonsense".into()).await.unwrap_err();
    assert!(bad.to_string().contains("isn't a pairing code"), "{bad}");

    let qr = pc.begin_pairing().await.unwrap();
    let info = phone.pair(qr).await.unwrap();
    assert_eq!(info.name, "Desk PC");
    assert!(info.is_windows);
    until(&mut ph_rx, "link ConnectedLan").await;
    assert!(
        phone.direct_wifi().is_some(),
        "Wi-Fi Direct credentials come with pairing"
    );

    assert_eq!(
        phone
            .send_clipboard_text("hi from android".into())
            .await
            .unwrap(),
        Delivered::Now
    );
    until(&mut pc_rx, "clip hi from android").await;

    phone
        .send_notification(PhoneNotification {
            key: "0|com.whatsapp|1".into(),
            app_id: "com.whatsapp".into(),
            app_name: "WhatsApp".into(),
            title: "Sam".into(),
            body: "Are you coming?".into(),
            posted_at_ms: 1,
            icon_png: None,
            actions: vec![NotificationAction {
                id: "0".into(),
                label: "Reply".into(),
                is_reply: true,
            }],
        })
        .await
        .unwrap();
    until(&mut pc_rx, "notif Sam").await;

    phone.send_input(Input::Move { dx: 3.0, dy: -2.0 });
    until(&mut pc_rx, "input Move").await;
    phone.send_status(Some(82), true);
    until(&mut pc_rx, "status Some(82)").await;

    // PC replies to the notification and sends a file to the phone.
    let phone_id = pc.peers()[0].0.id;
    pc.send(
        phone_id,
        Message::NotificationReply {
            key: "0|com.whatsapp|1".into(),
            action_id: "0".into(),
            text: "On my way".into(),
        },
    )
    .await
    .unwrap();
    until(&mut ph_rx, "On my way").await;

    let src = dir.path().join("report.pdf");
    std::fs::write(&src, vec![9u8; 700_000]).unwrap();
    pc.send_file(
        phone_id,
        Arc::new(tandem_core::transfer::FsFileSource::new(&src).unwrap()),
    )
    .unwrap();
    until(&mut ph_rx, "xfer Done Some(\"content://test/1\")").await;

    // Phone → PC file through the foreign OutgoingFile trait.
    phone
        .send_file(Arc::new(Bytes(vec![1u8; 300_000])))
        .unwrap();
    until(&mut pc_rx, "file photo.jpg true").await;

    assert!(!phone.history(String::new(), None, 50).is_empty());
    phone.shutdown();
    pc.shutdown();
}
