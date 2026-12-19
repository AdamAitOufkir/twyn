//! Tests against a running relay. Start one with `npm run dev` in `relay/`, then:
//!   $env:TANDEM_RELAY_URL="http://127.0.0.1:8787"; cargo test -p tandem-core --test relay
//! Without TANDEM_RELAY_URL these tests are skipped.

use std::time::Duration;

use tandem_core::protocol::{ClipboardContent, ClipboardItem};
use tandem_core::relay::relay_initiator;
use tandem_core::*;

fn relay_url() -> Option<String> {
    let u = std::env::var("TANDEM_RELAY_URL").ok();
    if u.is_none() {
        eprintln!("TANDEM_RELAY_URL not set; skipping relay test");
    }
    u
}

async fn paired() -> (Identity, Identity, PairedPeer, PairedPeer) {
    let pc = Identity::generate("Desktop", Platform::Windows).unwrap();
    let phone = Identity::generate("Phone", Platform::Android).unwrap();
    let (a, mut b) = MemoryTransport::pair();
    let mut host = PairingHost::new(&pc, vec![], None).unwrap();
    let offer = host.offer().clone();
    let pc_side = async {
        read_preamble(&mut b).await.unwrap();
        accept_pairing(b, &pc, &mut host, None).await.unwrap().0
    };
    let (phone_side, phone_rec) = tokio::join!(pair_with_offer(a, &phone, &offer), pc_side);
    let pc_rec = phone_side.unwrap().0;
    (pc, phone, pc_rec, phone_rec)
}

fn clip(s: &str) -> Message {
    Message::Clipboard(ClipboardItem { id: [1; 16], copied_at_ms: now_ms(), content: ClipboardContent::Text(s.into()) })
}

#[tokio::test]
async fn live_session_and_mailbox_through_relay() {
    let Some(url) = relay_url() else { return };
    let (pc, phone, pc_rec, phone_rec) = paired().await;
    let secret = pc_rec.pair_secret.clone();

    // --- Live: both online, Noise KK over the relay -------------------------
    let mut pc_relay = RelayClient::connect(&url, &secret, pc.id()).await.unwrap();
    let mut phone_relay = RelayClient::connect(&url, &secret, phone.id()).await.unwrap();
    let mut seen = vec![];
    assert!(pc_relay.wait_for_peer(Duration::from_secs(5), &mut seen).await);
    assert!(phone_relay.wait_for_peer(Duration::from_secs(5), &mut seen).await);

    let (pc_live, phone_live) = (pc_relay.live(), phone_relay.live());
    let pc_inits = relay_initiator(pc.id(), phone.id());
    let pc_fut = async {
        if pc_inits {
            connect_session(pc_live, &pc, &phone_rec).await
        } else {
            let mut t = pc_live;
            let pre = read_preamble(&mut t).await.unwrap();
            accept_session(t, &pc, &pre, &phone_rec).await
        }
    };
    let phone_fut = async {
        if pc_inits {
            let mut t = phone_live;
            let pre = read_preamble(&mut t).await.unwrap();
            accept_session(t, &phone, &pre, &pc_rec).await
        } else {
            connect_session(phone_live, &phone, &pc_rec).await
        }
    };
    let (pc_ch, phone_ch) = tokio::join!(pc_fut, phone_fut);
    let (mut pc_ch, mut phone_ch) = (pc_ch.unwrap(), phone_ch.unwrap());
    let big = clip(&"x".repeat(200_000)); // several frames
    phone_ch.send(&big).await.unwrap();
    assert!(pc_ch.recv().await.unwrap() == big, "large message mismatch");
    pc_ch.send(&Message::Ping { nonce: 1 }).await.unwrap();
    assert_eq!(phone_ch.recv().await.unwrap(), Message::Ping { nonce: 1 });

    // --- PC leaves: the phone's live session ends -----------------------------
    drop(pc_ch);
    drop(pc_relay);
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(5), phone_ch.recv()).await,
        Ok(Err(Error::Closed))
    ));

    // --- Mail while the PC is offline -----------------------------------------
    let msg = clip("sent while you were away");
    let (id, sealed) = seal_mail(&secret, phone.id(), &msg).unwrap();
    phone_relay.send_mail(id, &sealed).unwrap();
    loop {
        match tokio::time::timeout(Duration::from_secs(5), phone_relay.next_event()).await.unwrap() {
            RelayEvent::Stored(s) => {
                assert_eq!(s, id);
                break;
            }
            RelayEvent::PeerOnline(false) => {}
            other => panic!("unexpected {other:?}"),
        }
    }
    drop(phone_relay);

    // PC comes back: gets the mail, opens it, acks it.
    let mut pc_relay = RelayClient::connect(&url, &secret, pc.id()).await.unwrap();
    let got = loop {
        match tokio::time::timeout(Duration::from_secs(5), pc_relay.next_event()).await.unwrap() {
            RelayEvent::Mail { id: mid, sealed } => break (mid, sealed),
            RelayEvent::PeerOnline(_) => {}
            other => panic!("unexpected {other:?}"),
        }
    };
    assert_eq!(got.0, id);
    let opened = open_mail(&secret, phone.id(), &got.1).unwrap();
    assert_eq!(opened.message, msg);
    pc_relay.ack_mail(id).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(pc_relay);

    // After the ack, nothing is redelivered.
    let mut pc_relay = RelayClient::connect(&url, &secret, pc.id()).await.unwrap();
    let mut extra = vec![];
    let _ = tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            let e = pc_relay.next_event().await;
            if !matches!(e, RelayEvent::PeerOnline(_)) {
                extra.push(e);
            }
        }
    })
    .await;
    assert!(extra.is_empty(), "{extra:?}");
}

#[tokio::test]
async fn third_device_cannot_join_a_room() {
    let Some(url) = relay_url() else { return };
    let (pc, phone, pc_rec, _) = paired().await;
    let s = pc_rec.pair_secret;
    let _a = RelayClient::connect(&url, &s, pc.id()).await.unwrap();
    let _b = RelayClient::connect(&url, &s, phone.id()).await.unwrap();
    let stranger = DeviceId([7; 16]);
    assert!(RelayClient::connect(&url, &s, stranger).await.is_err());
}

#[tokio::test]
async fn relay_check_accepts_a_relay_and_rejects_other_sites() {
    let Some(url) = relay_url() else { return };
    assert!(tandem_core::relay::check(&url).await.is_ok());
    // A real website that is not a relay.
    let err = tandem_core::relay::check("https://example.com").await.unwrap_err().to_string();
    assert!(err.contains("isn't a Twyn relay") || err.contains("Couldn't reach"), "{err}");
    let err = tandem_core::relay::check("https://does-not-exist.invalid").await.unwrap_err().to_string();
    assert!(!err.is_empty());
}
