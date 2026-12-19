use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("noise: {0}")]
    Noise(#[from] snow::Error),
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    #[error("encoding: {0}")]
    Encoding(#[from] postcard::Error),
    #[error("invalid pairing code: {0}")]
    InvalidPairingCode(&'static str),
    #[error("pairing code expired or already used")]
    PairingExpired,
    #[error("peer's key does not match the one we expected")]
    PeerMismatch,
    #[error("unknown peer")]
    UnknownPeer,
    #[error("frame too large: {0} bytes")]
    FrameTooLarge(usize),
    #[error("message too large: {0} bytes")]
    MessageTooLarge(usize),
    #[error("protocol violation: {0}")]
    Protocol(&'static str),
    #[error("mail could not be opened")]
    MailOpen,
    #[error("message kind cannot be sent as mail")]
    NotMailable,
    #[error("connection closed")]
    Closed,
    #[error("unsupported version {0}")]
    Version(u8),
    #[error("relay: {0}")]
    Relay(String),
    #[error("system random number generator failed")]
    Rng,
}

pub type Result<T> = std::result::Result<T, Error>;
