//! Sealed offline mail: messages the relay stores while the peer is away.
//!
//! Envelope: `version(1) | nonce(24) | XChaCha20-Poly1305(mail_key, payload)`.
//! The payload carries a random id (dedupe on redelivery), the sender's device
//! id (rejects mail reflected back by the relay) and a timestamp.

use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::identity::DeviceId;
use crate::keys::PairSecret;
use crate::protocol::Message;
use crate::util::{now_ms, random_bytes};
use crate::{Error, Result};

const VERSION: u8 = 1;
const NONCE_LEN: usize = 24;
const TAG_LEN: usize = 16;
const AAD: &[u8] = b"tandem/v1/mail";
/// Relay storage cap per mail item. Bigger things (large clipboard images) are live-only.
pub const MAX_MAIL_SIZE: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MailPayload {
    pub id: [u8; 16],
    pub from: DeviceId,
    pub sent_at_ms: u64,
    pub message: Message,
}

#[derive(Serialize)]
struct MailPayloadRef<'a> {
    id: [u8; 16],
    from: DeviceId,
    sent_at_ms: u64,
    message: &'a Message,
}

fn cipher(secret: &PairSecret) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new_from_slice(secret.mail_key().as_slice()).expect("32-byte key")
}

/// Seal `message` for the peer. Returns the mail id and the envelope bytes.
pub fn seal_mail(secret: &PairSecret, from: DeviceId, message: &Message) -> Result<([u8; 16], Vec<u8>)> {
    if !message.is_mailable() {
        return Err(Error::NotMailable);
    }
    let id = random_bytes()?;
    let plain = Zeroizing::new(postcard::to_allocvec(&MailPayloadRef {
        id,
        from,
        sent_at_ms: now_ms(),
        message,
    })?);
    let size = 1 + NONCE_LEN + plain.len() + TAG_LEN;
    if size > MAX_MAIL_SIZE {
        return Err(Error::MessageTooLarge(size));
    }
    let nonce: [u8; NONCE_LEN] = random_bytes()?;
    let ct = cipher(secret)
        .encrypt(&XNonce::from(nonce), Payload { msg: &plain, aad: AAD })
        .map_err(|_| Error::Protocol("seal failed"))?;
    let mut out = Vec::with_capacity(size);
    out.push(VERSION);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok((id, out))
}

/// Open an envelope that must have been sealed by `expected_from`.
pub fn open_mail(secret: &PairSecret, expected_from: DeviceId, sealed: &[u8]) -> Result<MailPayload> {
    if sealed.len() < 1 + NONCE_LEN + TAG_LEN {
        return Err(Error::MailOpen);
    }
    if sealed[0] != VERSION {
        return Err(Error::Version(sealed[0]));
    }
    let nonce: [u8; NONCE_LEN] = sealed[1..1 + NONCE_LEN].try_into().unwrap();
    let plain = Zeroizing::new(
        cipher(secret)
            .decrypt(&XNonce::from(nonce), Payload { msg: &sealed[1 + NONCE_LEN..], aad: AAD })
            .map_err(|_| Error::MailOpen)?,
    );
    let payload: MailPayload = postcard::from_bytes(&plain).map_err(|_| Error::MailOpen)?;
    if payload.from != expected_from {
        return Err(Error::MailOpen);
    }
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{ClipboardContent, ClipboardItem, InputEvent};

    fn clip(text: &str) -> Message {
        Message::Clipboard(ClipboardItem {
            id: [1; 16],
            copied_at_ms: 42,
            content: ClipboardContent::Text(text.into()),
        })
    }

    #[test]
    fn seal_open_roundtrip() {
        let s = PairSecret::from_bytes([3; 32]);
        let phone = DeviceId([1; 16]);
        let (id, sealed) = seal_mail(&s, phone, &clip("hello")).unwrap();
        let p = open_mail(&s, phone, &sealed).unwrap();
        assert_eq!(p.id, id);
        assert_eq!(p.message, clip("hello"));
        assert!(!sealed.windows(5).any(|w| w == b"hello"));
    }

    #[test]
    fn rejects_tamper_wrong_key_reflection_and_live_only() {
        let s = PairSecret::from_bytes([3; 32]);
        let phone = DeviceId([1; 16]);
        let pc = DeviceId([2; 16]);
        let (_, mut sealed) = seal_mail(&s, phone, &clip("x")).unwrap();
        assert!(matches!(open_mail(&PairSecret::from_bytes([4; 32]), phone, &sealed), Err(Error::MailOpen)));
        assert!(matches!(open_mail(&s, pc, &sealed), Err(Error::MailOpen)));
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert!(matches!(open_mail(&s, phone, &sealed), Err(Error::MailOpen)));
        assert!(matches!(
            seal_mail(&s, phone, &Message::Input(InputEvent::Text("x".into()))),
            Err(Error::NotMailable)
        ));
        assert!(matches!(
            seal_mail(&s, phone, &clip(&"a".repeat(MAX_MAIL_SIZE))),
            Err(Error::MessageTooLarge(_))
        ));
    }
}
