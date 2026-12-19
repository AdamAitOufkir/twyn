//! Connection preamble, Noise KK sessions and the encrypted message channel.
//!
//! Wire format of every connection (TCP, relay, Wi-Fi Direct):
//! 1. Initiator sends one clear frame, the preamble: `"TDM" | version | kind [| pair_id]`.
//!    It is mixed into the Noise prologue, so tampering breaks the handshake.
//! 2. Noise handshake frames (XXpsk3 for pairing, KK for sessions).
//! 3. Transport frames. Each carries `flag | data`, where flag 1 = more
//!    fragments follow and 0 = last fragment, so messages may exceed one frame.

use std::sync::{Arc, Mutex};

use snow::{Builder, HandshakeState, TransportState};

use crate::framing::{FrameSink, FrameSource, FrameTransport, MAX_FRAME};
use crate::identity::Identity;
use crate::pairing::PairedPeer;
use crate::protocol::Message;
use crate::util::to_key;
use crate::{Error, Result};

pub const PAIRING_PATTERN: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
pub const SESSION_PATTERN: &str = "Noise_KK_25519_ChaChaPoly_BLAKE2s";

const MAGIC: &[u8; 3] = b"TDM";
const WIRE_VERSION: u8 = 1;
const KIND_PAIRING: u8 = 0;
const KIND_SESSION: u8 = 1;
const NOISE_TAG: usize = 16;
const FRAGMENT: usize = MAX_FRAME - NOISE_TAG - 1;

/// Upper bound for one reassembled application message.
pub const MAX_MESSAGE: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preamble {
    Pairing,
    Session { pair_id: [u8; 16] },
}

impl Preamble {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = MAGIC.to_vec();
        b.push(WIRE_VERSION);
        match self {
            Preamble::Pairing => b.push(KIND_PAIRING),
            Preamble::Session { pair_id } => {
                b.push(KIND_SESSION);
                b.extend_from_slice(pair_id);
            }
        }
        b
    }

    pub fn parse(b: &[u8]) -> Result<Self> {
        if b.len() < 5 || &b[..3] != MAGIC {
            return Err(Error::Protocol("bad preamble"));
        }
        if b[3] != WIRE_VERSION {
            return Err(Error::Version(b[3]));
        }
        match (b[4], b.len()) {
            (KIND_PAIRING, 5) => Ok(Preamble::Pairing),
            (KIND_SESSION, 21) => Ok(Preamble::Session { pair_id: b[5..21].try_into().unwrap() }),
            _ => Err(Error::Protocol("bad preamble")),
        }
    }
}

/// Responder side: read the preamble to decide between pairing and which peer's session.
pub async fn read_preamble<T: FrameTransport>(t: &mut T) -> Result<Preamble> {
    Preamble::parse(&t.recv_frame().await?)
}

pub(crate) fn prologue(preamble: &Preamble) -> Vec<u8> {
    [b"tandem/v1 ".as_slice(), &preamble.to_bytes()].concat()
}

pub(crate) async fn hs_write<T: FrameTransport>(
    t: &mut T,
    hs: &mut HandshakeState,
    payload: &[u8],
) -> Result<()> {
    let mut buf = vec![0u8; MAX_FRAME];
    let n = hs.write_message(payload, &mut buf)?;
    t.send_frame(&buf[..n]).await
}

pub(crate) async fn hs_read<T: FrameTransport>(t: &mut T, hs: &mut HandshakeState) -> Result<Vec<u8>> {
    let frame = t.recv_frame().await?;
    let mut buf = vec![0u8; MAX_FRAME];
    let n = hs.read_message(&frame, &mut buf)?;
    buf.truncate(n);
    Ok(buf)
}

/// Open a session to an already-paired peer (Noise KK, we are the initiator).
pub async fn connect_session<T: FrameTransport>(
    mut t: T,
    me: &Identity,
    peer: &PairedPeer,
) -> Result<SecureChannel<T>> {
    let pre = Preamble::Session { pair_id: peer.pair_secret.pair_id() };
    t.send_frame(&pre.to_bytes()).await?;
    let prologue = prologue(&pre);
    let mut hs = Builder::new(SESSION_PATTERN.parse()?)
        .local_private_key(me.secret_key())?
        .remote_public_key(&peer.public_key)?
        .prologue(&prologue)?
        .build_initiator()?;
    hs_write(&mut t, &mut hs, &[]).await?; // -> e, es, ss
    hs_read(&mut t, &mut hs).await?; // <- e, ee, se
    SecureChannel::new(t, hs.into_transport_mode()?)
}

/// Accept a session after [`read_preamble`] returned `Preamble::Session`; the
/// caller looks the peer up by `pair_id` (see [`PairedPeer::matches`]).
pub async fn accept_session<T: FrameTransport>(
    mut t: T,
    me: &Identity,
    preamble: &Preamble,
    peer: &PairedPeer,
) -> Result<SecureChannel<T>> {
    if !peer.matches(preamble) {
        return Err(Error::UnknownPeer);
    }
    let prologue = prologue(preamble);
    let mut hs = Builder::new(SESSION_PATTERN.parse()?)
        .local_private_key(me.secret_key())?
        .remote_public_key(&peer.public_key)?
        .prologue(&prologue)?
        .build_responder()?;
    hs_read(&mut t, &mut hs).await?;
    hs_write(&mut t, &mut hs, &[]).await?;
    SecureChannel::new(t, hs.into_transport_mode()?)
}

async fn send_fragments<S: FrameSink>(
    sink: &mut S,
    data: &[u8],
    buf: &mut [u8],
    mut encrypt: impl FnMut(&[u8], &mut [u8]) -> Result<usize> + Send,
) -> Result<()> {
    if data.len() > MAX_MESSAGE {
        return Err(Error::MessageTooLarge(data.len()));
    }
    let mut plain = Vec::with_capacity(FRAGMENT.min(data.len()) + 1);
    let mut rest = data;
    loop {
        let take = rest.len().min(FRAGMENT);
        let last = take == rest.len();
        plain.clear();
        plain.push(if last { 0 } else { 1 });
        plain.extend_from_slice(&rest[..take]);
        let n = encrypt(&plain, buf)?;
        sink.send_frame(&buf[..n]).await?;
        rest = &rest[take..];
        if last {
            return Ok(());
        }
    }
}

async fn recv_fragments<S: FrameSource>(
    source: &mut S,
    buf: &mut [u8],
    mut decrypt: impl FnMut(&[u8], &mut [u8]) -> Result<usize> + Send,
) -> Result<Vec<u8>> {
    let mut msg = Vec::new();
    loop {
        let frame = source.recv_frame().await?;
        let n = decrypt(&frame, buf)?;
        let Some((&flag, body)) = buf[..n].split_first() else {
            return Err(Error::Protocol("empty transport frame"));
        };
        if msg.len() + body.len() > MAX_MESSAGE {
            return Err(Error::MessageTooLarge(msg.len() + body.len()));
        }
        msg.extend_from_slice(body);
        match flag {
            0 => return Ok(msg),
            1 => continue,
            _ => return Err(Error::Protocol("bad fragment flag")),
        }
    }
}

/// Authenticated, encrypted, message-oriented channel over any frame transport.
pub struct SecureChannel<T> {
    transport: T,
    noise: TransportState,
    peer_key: [u8; 32],
    buf: Vec<u8>,
}

impl<T: FrameTransport> SecureChannel<T> {
    pub(crate) fn new(transport: T, noise: TransportState) -> Result<Self> {
        let peer_key = to_key(noise.get_remote_static().ok_or(Error::Protocol("no remote key"))?)?;
        Ok(Self { transport, noise, peer_key, buf: vec![0u8; MAX_FRAME] })
    }

    pub fn peer_public_key(&self) -> &[u8; 32] {
        &self.peer_key
    }

    pub async fn send(&mut self, msg: &Message) -> Result<()> {
        self.send_bytes(&postcard::to_allocvec(msg)?).await
    }

    pub async fn recv(&mut self) -> Result<Message> {
        Ok(postcard::from_bytes(&self.recv_bytes().await?)?)
    }

    pub async fn send_bytes(&mut self, data: &[u8]) -> Result<()> {
        let noise = &mut self.noise;
        send_fragments(&mut self.transport, data, &mut self.buf, |p, out| Ok(noise.write_message(p, out)?))
            .await
    }

    pub async fn recv_bytes(&mut self) -> Result<Vec<u8>> {
        let noise = &mut self.noise;
        recv_fragments(&mut self.transport, &mut self.buf, |f, out| Ok(noise.read_message(f, out)?)).await
    }

    /// Split into halves that can be used from different tasks.
    pub fn split(self) -> (ChannelTx<T::Sink>, ChannelRx<T::Source>) {
        let noise = Arc::new(Mutex::new(self.noise));
        let (sink, source) = self.transport.split();
        (
            ChannelTx { sink, noise: noise.clone(), buf: vec![0u8; MAX_FRAME] },
            ChannelRx { source, noise, buf: self.buf },
        )
    }
}

/// Sending half. Keep it behind one async mutex: a message's fragments must not interleave.
pub struct ChannelTx<S> {
    sink: S,
    noise: Arc<Mutex<TransportState>>,
    buf: Vec<u8>,
}

impl<S: FrameSink> ChannelTx<S> {
    pub async fn send(&mut self, msg: &Message) -> Result<()> {
        let bytes = postcard::to_allocvec(msg)?;
        let noise = &self.noise;
        send_fragments(&mut self.sink, &bytes, &mut self.buf, |p, out| {
            Ok(noise.lock().expect("noise lock").write_message(p, out)?)
        })
        .await
    }
}

pub struct ChannelRx<S> {
    source: S,
    noise: Arc<Mutex<TransportState>>,
    buf: Vec<u8>,
}

impl<S: FrameSource> ChannelRx<S> {
    pub async fn recv(&mut self) -> Result<Message> {
        let noise = &self.noise;
        let bytes = recv_fragments(&mut self.source, &mut self.buf, |f, out| {
            Ok(noise.lock().expect("noise lock").read_message(f, out)?)
        })
        .await?;
        Ok(postcard::from_bytes(&bytes)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preamble_roundtrip() {
        for p in [Preamble::Pairing, Preamble::Session { pair_id: [9; 16] }] {
            assert_eq!(Preamble::parse(&p.to_bytes()).unwrap(), p);
        }
        assert!(Preamble::parse(b"XYZ\x01\x00").is_err());
        assert!(matches!(Preamble::parse(b"TDM\x02\x00"), Err(Error::Version(2))));
        assert!(Preamble::parse(b"TDM\x01\x01short").is_err());
    }
}
