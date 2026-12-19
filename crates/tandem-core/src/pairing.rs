//! One-time QR pairing (Noise XXpsk3).
//!
//! PC: `PairingHost::new` → show `qr_string()` → on an incoming connection whose
//! preamble is `Preamble::Pairing`, call [`accept_pairing`].
//! Phone: scan → `PairingOffer::from_qr_string` → connect to one of `lan_addrs`
//! (or the relay) → [`pair_with_offer`].
//!
//! Message flow (phone = initiator):
//! ```text
//! -> e
//! <- e, ee, s, es                 phone checks PC key == key from QR
//! -> s, se, psk  [phone DeviceInfo]   PSK = one-time QR token
//! <- PairingAccept (transport)    PC DeviceInfo + Wi-Fi Direct credentials
//! ```
//! The PC's message 2 is sent before the PSK is verified, so it carries nothing
//! secret; Wi-Fi Direct credentials only travel after the handshake completes.

use std::fmt;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use snow::Builder;

use crate::framing::FrameTransport;
use crate::identity::{DeviceInfo, Identity};
use crate::keys::PairSecret;
use crate::protocol::Message;
use crate::session::{PAIRING_PATTERN, Preamble, SecureChannel, hs_read, hs_write, prologue};
use crate::util::{now_ms, random_bytes, to_key};
use crate::{Error, Result};

const QR_PREFIX: &str = "tandem1:";
/// How long a QR code stays valid.
pub const PAIRING_TTL: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WifiDirectCredentials {
    pub ssid: String,
    pub passphrase: String,
}

/// Everything the QR code carries.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct PairingOffer {
    pub device: DeviceInfo,
    pub public_key: [u8; 32],
    pub lan_addrs: Vec<SocketAddr>,
    pub relay_url: Option<String>,
    pub token: [u8; 32],
}

impl PairingOffer {
    /// Temporary relay room used when the phone can't reach the PC on the LAN.
    pub fn relay_room(&self) -> String {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::new().chain_update(b"tandem/v1 pairing room").chain_update(self.token).finalize())
    }

    pub fn to_qr_string(&self) -> String {
        let bytes = postcard::to_allocvec(self).expect("offer always serializes");
        format!("{QR_PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes))
    }

    pub fn from_qr_string(s: &str) -> Result<Self> {
        let body = s.trim().strip_prefix(QR_PREFIX).ok_or(Error::InvalidPairingCode("not a pairing code"))?;
        let bytes = URL_SAFE_NO_PAD.decode(body).map_err(|_| Error::InvalidPairingCode("bad encoding"))?;
        postcard::from_bytes(&bytes).map_err(|_| Error::InvalidPairingCode("bad contents"))
    }
}

impl fmt::Debug for PairingOffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairingOffer")
            .field("device", &self.device)
            .field("lan_addrs", &self.lan_addrs)
            .field("relay_url", &self.relay_url)
            .finish_non_exhaustive()
    }
}

/// PC-side state for one displayed QR code. Single use, expires after [`PAIRING_TTL`].
pub struct PairingHost {
    offer: PairingOffer,
    created: Instant,
    consumed: bool,
}

impl PairingHost {
    pub fn new(me: &Identity, lan_addrs: Vec<SocketAddr>, relay_url: Option<String>) -> Result<Self> {
        Ok(Self {
            offer: PairingOffer {
                device: me.info.clone(),
                public_key: *me.public_key(),
                lan_addrs,
                relay_url,
                token: random_bytes()?,
            },
            created: Instant::now(),
            consumed: false,
        })
    }

    pub fn offer(&self) -> &PairingOffer {
        &self.offer
    }

    pub fn qr_string(&self) -> String {
        self.offer.to_qr_string()
    }

    pub fn is_valid(&self) -> bool {
        !self.consumed && self.created.elapsed() < PAIRING_TTL
    }
}

/// What each side stores about the other after pairing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PairedPeer {
    pub info: DeviceInfo,
    pub public_key: [u8; 32],
    pub pair_secret: PairSecret,
    /// Last known LAN addresses (refreshed by mDNS later).
    pub lan_addrs: Vec<SocketAddr>,
    pub relay_url: Option<String>,
    pub wifi_direct: Option<WifiDirectCredentials>,
    pub paired_at_ms: u64,
}

impl PairedPeer {
    /// Does an incoming session preamble belong to this peer?
    pub fn matches(&self, preamble: &Preamble) -> bool {
        matches!(preamble, Preamble::Session { pair_id } if *pair_id == self.pair_secret.pair_id())
    }
}

/// Phone side: complete pairing with a scanned offer. Returns the stored peer
/// record and a ready-to-use channel.
pub async fn pair_with_offer<T: FrameTransport>(
    mut t: T,
    me: &Identity,
    offer: &PairingOffer,
) -> Result<(PairedPeer, SecureChannel<T>)> {
    let pre = Preamble::Pairing;
    t.send_frame(&pre.to_bytes()).await?;
    let prologue = prologue(&pre);
    let mut hs = Builder::new(PAIRING_PATTERN.parse()?)
        .local_private_key(me.secret_key())?
        .psk(3, &offer.token)?
        .prologue(&prologue)?
        .build_initiator()?;

    hs_write(&mut t, &mut hs, &[]).await?;
    hs_read(&mut t, &mut hs).await?;
    // Before revealing anything about ourselves, make sure this is the PC from the QR.
    if hs.get_remote_static() != Some(offer.public_key.as_slice()) {
        return Err(Error::PeerMismatch);
    }
    hs_write(&mut t, &mut hs, &postcard::to_allocvec(&me.info)?).await?;

    let pair_secret = PairSecret::from_handshake_hash(hs.get_handshake_hash());
    let mut channel = SecureChannel::new(t, hs.into_transport_mode()?)?;
    let (device, wifi_direct) = match channel.recv().await {
        Ok(Message::PairingAccept { device, wifi_direct }) => (device, wifi_direct),
        Ok(_) => return Err(Error::Protocol("expected PairingAccept")),
        // The PC closes without a word when the token is wrong or expired.
        Err(Error::Closed) => return Err(Error::PairingExpired),
        Err(e) => return Err(e),
    };
    if device.id != offer.device.id {
        return Err(Error::PeerMismatch);
    }
    let peer = PairedPeer {
        info: device,
        public_key: offer.public_key,
        pair_secret,
        lan_addrs: offer.lan_addrs.clone(),
        relay_url: offer.relay_url.clone(),
        wifi_direct,
        paired_at_ms: now_ms(),
    };
    Ok((peer, channel))
}

/// PC side: call after [`crate::read_preamble`] returned `Preamble::Pairing`.
pub async fn accept_pairing<T: FrameTransport>(
    mut t: T,
    me: &Identity,
    host: &mut PairingHost,
    wifi_direct: Option<WifiDirectCredentials>,
) -> Result<(PairedPeer, SecureChannel<T>)> {
    if !host.is_valid() {
        return Err(Error::PairingExpired);
    }
    let prologue = prologue(&Preamble::Pairing);
    let mut hs = Builder::new(PAIRING_PATTERN.parse()?)
        .local_private_key(me.secret_key())?
        .psk(3, &host.offer.token)?
        .prologue(&prologue)?
        .build_responder()?;

    hs_read(&mut t, &mut hs).await?;
    hs_write(&mut t, &mut hs, &[]).await?;
    // Fails here unless the initiator knows the QR token.
    let payload = hs_read(&mut t, &mut hs).await?;
    host.consumed = true;

    let device: DeviceInfo = postcard::from_bytes(&payload)?;
    let public_key = to_key(hs.get_remote_static().ok_or(Error::Protocol("no remote key"))?)?;
    let pair_secret = PairSecret::from_handshake_hash(hs.get_handshake_hash());
    let mut channel = SecureChannel::new(t, hs.into_transport_mode()?)?;
    channel
        .send(&Message::PairingAccept { device: me.info.clone(), wifi_direct: wifi_direct.clone() })
        .await?;

    let peer = PairedPeer {
        info: device,
        public_key,
        pair_secret,
        lan_addrs: Vec::new(),
        relay_url: host.offer.relay_url.clone(),
        wifi_direct,
        paired_at_ms: now_ms(),
    };
    Ok((peer, channel))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::Platform;

    #[test]
    fn qr_roundtrip_and_size() {
        let me = Identity::generate("Test PC", Platform::Windows).unwrap();
        let host = PairingHost::new(
            &me,
            vec!["192.168.1.20:47800".parse().unwrap(), "[fe80::1]:47800".parse().unwrap()],
            Some("wss://tandem-relay.example.workers.dev".into()),
        )
        .unwrap();
        let qr = host.qr_string();
        assert!(qr.len() < 300, "QR payload is {} chars", qr.len());
        assert_eq!(PairingOffer::from_qr_string(&qr).unwrap(), *host.offer());
        assert!(!format!("{:?}", host.offer()).contains("token"));
    }

    #[test]
    fn qr_rejects_garbage() {
        assert!(PairingOffer::from_qr_string("https://example.com").is_err());
        assert!(PairingOffer::from_qr_string("tandem1:!!!").is_err());
        assert!(PairingOffer::from_qr_string("tandem1:AAAA").is_err());
    }
}
