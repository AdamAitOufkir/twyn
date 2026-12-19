//! End-to-end tests over real TCP on 127.0.0.1: QR pairing, KK sessions,
//! large messages, attack cases, and sealed mail between the two paired sides.

use std::sync::Arc;

use tandem_core::protocol::{ClipboardContent, ClipboardItem, InputEvent, Notification};
use tandem_core::*;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

type Tcp = StreamTransport<TcpStream>;

async fn listener() -> (TcpListener, std::net::SocketAddr) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    (l, addr)
}

async fn dial(addr: std::net::SocketAddr) -> Tcp {
    let s = TcpStream::connect(addr).await.unwrap();
    s.set_nodelay(true).unwrap();
    StreamTransport::new(s)
}

fn identities() -> (Identity, Identity) {
    (
        Identity::generate("Desktop", Platform::Windows).unwrap(),
        Identity::generate("Galaxy S26 Ultra", Platform::Android).unwrap(),
    )
}

/// Runs a PC that accepts one pairing connection.
fn spawn_pc_pairing(
    l: TcpListener,
    pc: Arc<Identity>,
    host: Arc<Mutex<PairingHost>>,
) -> tokio::task::JoinHandle<Result<(PairedPeer, SecureChannel<Tcp>)>> {
    tokio::spawn(async move {
        let (s, _) = l.accept().await.unwrap();
        let mut t = StreamTransport::new(s);
        assert_eq!(read_preamble(&mut t).await?, Preamble::Pairing);
        let wifi = WifiDirectCredentials { ssid: "DIRECT-tandem".into(), passphrase: "s3cret-pass".into() };
        accept_pairing(t, &pc, &mut *host.lock().await, Some(wifi)).await
    })
}

async fn pair(pc: &Arc<Identity>, phone: &Identity) -> (PairedPeer, PairedPeer) {
    let (l, addr) = listener().await;
    let host = Arc::new(Mutex::new(PairingHost::new(pc, vec![addr], None).unwrap()));
    let qr = host.lock().await.qr_string();
    let pc_task = spawn_pc_pairing(l, pc.clone(), host);

    let offer = PairingOffer::from_qr_string(&qr).unwrap();
    let (pc_record, _) = pair_with_offer(dial(offer.lan_addrs[0]).await, phone, &offer).await.unwrap();
    let (phone_record, _) = pc_task.await.unwrap().unwrap();
    (pc_record, phone_record)
}

#[tokio::test]
async fn qr_pairing_then_messages_on_the_same_channel() {
    let (pc, phone) = identities();
    let pc = Arc::new(pc);
    let (l, addr) = listener().await;
    let host = Arc::new(Mutex::new(PairingHost::new(&pc, vec![addr], Some("wss://relay.test".into())).unwrap()));
    let qr = host.lock().await.qr_string();
    let pc_task = spawn_pc_pairing(l, pc.clone(), host.clone());

    let offer = PairingOffer::from_qr_string(&qr).unwrap();
    let (pc_rec, mut phone_ch) = pair_with_offer(dial(addr).await, &phone, &offer).await.unwrap();
    let (phone_rec, mut pc_ch) = pc_task.await.unwrap().unwrap();

    // Both sides agree on identity and on every derived secret.
    assert_eq!(pc_rec.info, pc.info);
    assert_eq!(phone_rec.info, phone.info);
    assert_eq!(pc_rec.public_key, *pc.public_key());
    assert_eq!(phone_rec.public_key, *phone.public_key());
    assert_eq!(pc_rec.pair_secret, phone_rec.pair_secret);
    assert_eq!(pc_rec.pair_secret.room_id(), phone_rec.pair_secret.room_id());
    assert_eq!(pc_rec.relay_url.as_deref(), Some("wss://relay.test"));
    assert_eq!(pc_rec.wifi_direct.as_ref().unwrap().ssid, "DIRECT-tandem");
    assert!(!host.lock().await.is_valid(), "QR token must be single-use");

    let notif = Message::Notification(Notification {
        key: "0|com.whatsapp|1".into(),
        app_id: "com.whatsapp".into(),
        app_name: "WhatsApp".into(),
        title: "Sam".into(),
        body: "Are you coming?".into(),
        posted_at_ms: now_ms(),
        icon_png: None,
        actions: vec![],
    });
    phone_ch.send(&notif).await.unwrap();
    assert_eq!(pc_ch.recv().await.unwrap(), notif);
    pc_ch.send(&Message::Ping { nonce: 7 }).await.unwrap();
    assert_eq!(phone_ch.recv().await.unwrap(), Message::Ping { nonce: 7 });
}

#[tokio::test]
async fn kk_session_after_pairing_with_large_message() {
    let (pc, phone) = identities();
    let pc = Arc::new(pc);
    let (pc_rec, phone_rec) = pair(&pc, &phone).await;

    let (l, addr) = listener().await;
    let peers = [phone_rec];
    let pc2 = pc.clone();
    let server = tokio::spawn(async move {
        let (s, _) = l.accept().await.unwrap();
        let mut t = StreamTransport::new(s);
        let pre = read_preamble(&mut t).await.unwrap();
        let peer = peers.iter().find(|p| p.matches(&pre)).expect("known peer");
        let mut ch = accept_session(t, &pc2, &pre, peer).await.unwrap();
        // Echo three messages.
        for _ in 0..3 {
            let m = ch.recv().await.unwrap();
            ch.send(&m).await.unwrap();
        }
    });

    let mut ch = connect_session(dial(addr).await, &phone, &pc_rec).await.unwrap();
    assert_eq!(ch.peer_public_key(), pc.public_key());

    let image: Vec<u8> = (0..3_000_000u32).map(|i| (i * 31 % 251) as u8).collect();
    let msgs = [
        Message::Hello { protocol: protocol::PROTOCOL_VERSION, app_version: "0.1.0".into() },
        Message::Clipboard(ClipboardItem {
            id: [5; 16],
            copied_at_ms: now_ms(),
            content: ClipboardContent::Image { mime: "image/png".into(), data: image },
        }),
        Message::Input(InputEvent::Move { dx: 4.0, dy: -2.5 }),
    ];
    for m in &msgs {
        ch.send(m).await.unwrap();
        assert_eq!(&ch.recv().await.unwrap(), m);
    }
    server.await.unwrap();
}

#[tokio::test]
async fn wrong_token_is_rejected_and_qr_stays_valid() {
    let (pc, phone) = identities();
    let pc = Arc::new(pc);
    let (l, addr) = listener().await;
    let host = Arc::new(Mutex::new(PairingHost::new(&pc, vec![addr], None).unwrap()));
    let mut offer = host.lock().await.offer().clone();
    offer.token[0] ^= 0xFF; // attacker guessing the token
    let pc_task = spawn_pc_pairing(l, pc.clone(), host.clone());

    let r = pair_with_offer(dial(addr).await, &phone, &offer).await;
    assert!(matches!(r, Err(Error::PairingExpired)), "{:?}", r.err());
    assert!(matches!(pc_task.await.unwrap(), Err(Error::Noise(_))));
    assert!(host.lock().await.is_valid(), "a failed attempt must not burn the real QR");
}

#[tokio::test]
async fn qr_cannot_be_reused() {
    let (pc, phone) = identities();
    let pc = Arc::new(pc);
    let (l, addr) = listener().await;
    let host = Arc::new(Mutex::new(PairingHost::new(&pc, vec![addr], None).unwrap()));
    let offer = host.lock().await.offer().clone();
    let first = spawn_pc_pairing(l, pc.clone(), host.clone());
    pair_with_offer(dial(addr).await, &phone, &offer).await.unwrap();
    first.await.unwrap().unwrap();

    let (l2, addr2) = listener().await;
    let second = spawn_pc_pairing(l2, pc.clone(), host.clone());
    let intruder = Identity::generate("Intruder", Platform::Android).unwrap();
    assert!(pair_with_offer(dial(addr2).await, &intruder, &offer).await.is_err());
    assert!(matches!(second.await.unwrap(), Err(Error::PairingExpired)));
}

#[tokio::test]
async fn impostor_pc_is_detected_before_phone_reveals_itself() {
    let (real_pc, phone) = identities();
    let impostor = Arc::new(Identity::generate("Evil", Platform::Windows).unwrap());
    let (l, addr) = listener().await;
    // The phone scanned the real PC's QR, but its connection lands on an impostor
    // (e.g. ARP spoofing). The key check happens at message 2, before the PSK
    // matters, so it holds even if the token leaked.
    let real_offer = PairingHost::new(&real_pc, vec![addr], None).unwrap().offer().clone();
    let imp = impostor.clone();
    let task = tokio::spawn(async move {
        let (s, _) = l.accept().await.unwrap();
        let mut t = StreamTransport::new(s);
        read_preamble(&mut t).await.unwrap();
        let mut evil_host = PairingHost::new(&imp, vec![], None).unwrap();
        accept_pairing(t, &imp, &mut evil_host, None).await
    });
    let r = pair_with_offer(dial(addr).await, &phone, &real_offer).await;
    assert!(matches!(r, Err(Error::PeerMismatch)), "{:?}", r.err());
    // The impostor never got message 3, so it never learned the phone's identity.
    assert!(task.await.unwrap().is_err());
}

#[tokio::test]
async fn session_with_unknown_or_wrong_keys_fails() {
    let (pc, phone) = identities();
    let pc = Arc::new(pc);
    let (pc_rec, phone_rec) = pair(&pc, &phone).await;

    // A stranger who copies the pair_id but has the wrong static key.
    let stranger = Identity::generate("Stranger", Platform::Android).unwrap();
    let (l, addr) = listener().await;
    let pc2 = pc.clone();
    let server = tokio::spawn(async move {
        let (s, _) = l.accept().await.unwrap();
        let mut t = StreamTransport::new(s);
        let pre = read_preamble(&mut t).await.unwrap();
        accept_session(t, &pc2, &pre, &phone_rec).await.map(|_| ())
    });
    let r = connect_session(dial(addr).await, &stranger, &pc_rec).await;
    assert!(r.is_err());
    assert!(matches!(server.await.unwrap(), Err(Error::Noise(_))));

    // Preamble for a pair the PC does not know.
    let mut other = pc_rec.clone();
    other.pair_secret = PairSecret::from_bytes([0; 32]);
    assert!(!other.matches(&Preamble::Session { pair_id: pc_rec.pair_secret.pair_id() }));
}

#[tokio::test]
async fn mail_sealed_by_phone_opens_on_pc() {
    let (pc, phone) = identities();
    let pc = Arc::new(pc);
    let (pc_rec, phone_rec) = pair(&pc, &phone).await;
    let msg = Message::Clipboard(ClipboardItem {
        id: [9; 16],
        copied_at_ms: now_ms(),
        content: ClipboardContent::Text("copied on the bus".into()),
    });
    // Phone seals with its record of the PC, PC opens with its record of the phone.
    let (id, sealed) = seal_mail(&pc_rec.pair_secret, phone.id(), &msg).unwrap();
    let opened = open_mail(&phone_rec.pair_secret, phone_rec.info.id, &sealed).unwrap();
    assert_eq!(opened.id, id);
    assert_eq!(opened.message, msg);
}

#[tokio::test]
async fn memory_transport_pairing_works_too() {
    let (pc, phone) = identities();
    let (a, mut b) = MemoryTransport::pair();
    let mut host = PairingHost::new(&pc, vec![], None).unwrap();
    let offer = host.offer().clone();
    let pc_side = async {
        assert_eq!(read_preamble(&mut b).await.unwrap(), Preamble::Pairing);
        accept_pairing(b, &pc, &mut host, None).await.unwrap()
    };
    let (r1, r2) = tokio::join!(pair_with_offer(a, &phone, &offer), pc_side);
    assert_eq!(r1.unwrap().0.pair_secret, r2.0.pair_secret);
}
