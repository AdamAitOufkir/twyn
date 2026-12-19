//! Tandem shared core: identity, QR pairing, Noise sessions, protocol messages,
//! framing and sealed offline mail. Platform apps (Windows/Tauri, Android/UniFFI)
//! and the connection manager build on top of this crate.
//!
//! Security model in one paragraph:
//! * Pairing happens once, via a QR code shown on the PC. The QR carries the PC's
//!   static public key and a one-time 256-bit token. The phone runs
//!   `Noise_XXpsk3` with the token as PSK, so only someone who scanned the QR can
//!   complete the handshake, and the phone checks the PC's static key against the
//!   QR, so nobody can impersonate the PC.
//! * Both sides derive a 32-byte pair secret from the handshake hash. Room IDs,
//!   pair IDs and the mail key are derived from it with HKDF-SHA256.
//! * Every later connection uses `Noise_KK` (both static keys already known).
//! * Messages for an offline peer are sealed with XChaCha20-Poly1305 under the
//!   mail key, so the relay only ever stores ciphertext.

pub mod error;
pub mod framing;
pub mod history;
pub mod identity;
pub mod keys;
pub mod mail;
pub mod node;
pub mod pairing;
pub mod protocol;
pub mod relay;
pub mod session;
pub mod transfer;
mod util;

pub use error::{Error, Result};
pub use framing::{FrameSink, FrameSource, FrameTransport, MemoryTransport, StreamTransport};
pub use history::{History, HistoryItem, HistoryKind};
pub use identity::{DeviceId, DeviceInfo, Identity, Platform};
pub use keys::PairSecret;
pub use mail::{MailPayload, open_mail, seal_mail};
pub use node::{Delivery, LinkState, Node, NodeConfig, NodeEvents, PathKind, Role, ThumbSource};
pub use pairing::{
    PairedPeer, PairingHost, PairingOffer, WifiDirectCredentials, accept_pairing, pair_with_offer,
};
pub use protocol::Message;
pub use relay::{RelayClient, RelayEvent};
pub use session::{
    ChannelRx, ChannelTx, Preamble, SecureChannel, accept_session, connect_session, read_preamble,
};
pub use util::now_ms;
