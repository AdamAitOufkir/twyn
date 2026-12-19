//! The per-pair shared secret and everything derived from it.

use std::fmt;

use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::Zeroizing;

const SALT: &[u8] = b"tandem/v1";

/// 32-byte secret shared by exactly two paired devices.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairSecret(Zeroizing<[u8; 32]>);

impl PairSecret {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// Both sides of a completed pairing handshake see the same handshake hash,
    /// which commits to every key and the PSK, so it makes an ideal root secret.
    pub(crate) fn from_handshake_hash(hash: &[u8]) -> Self {
        Self::from_bytes(hkdf(hash, b"pair-secret"))
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    fn derive(&self, label: &[u8]) -> [u8; 32] {
        hkdf(self.0.as_slice(), label)
    }

    /// Relay room name. Unguessable without the pair secret; the relay sees it
    /// but learns nothing from it.
    pub fn room_id(&self) -> String {
        hex::encode(self.derive(b"room-id"))
    }

    /// Short identifier sent in clear at the start of a session so the responder
    /// knows which peer key to use. Stable per pair but reveals no identity.
    pub fn pair_id(&self) -> [u8; 16] {
        self.derive(b"pair-id")[..16].try_into().expect("16 bytes")
    }

    /// Key for sealing offline mail.
    pub fn mail_key(&self) -> Zeroizing<[u8; 32]> {
        Zeroizing::new(self.derive(b"mail-key"))
    }
}

impl fmt::Debug for PairSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairSecret(..)")
    }
}

fn hkdf(ikm: &[u8], info: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    Hkdf::<Sha256>::new(Some(SALT), ikm)
        .expand(info, &mut out)
        .expect("32 bytes is a valid HKDF-SHA256 output length");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derivations_are_stable_and_distinct() {
        let a = PairSecret::from_bytes([7; 32]);
        let b = PairSecret::from_bytes([8; 32]);
        assert_eq!(a.room_id(), a.room_id());
        assert_ne!(a.room_id(), b.room_id());
        assert_eq!(a.room_id().len(), 64);
        assert_ne!(&a.mail_key()[..16], &a.pair_id()[..]);
        assert_eq!(format!("{a:?}"), "PairSecret(..)");
    }
}
