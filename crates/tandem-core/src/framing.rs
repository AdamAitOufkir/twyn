//! Frame transports. A frame carries exactly one Noise message (≤ 65 535 bytes).
//!
//! * [`StreamTransport`]: TCP or any byte stream; 2-byte big-endian length prefix.
//! * [`crate::relay::RelayLive`]: one relay WebSocket message per frame.
//! * [`MemoryTransport`]: in-process pair, for tests and UI development.
//!
//! Every transport can be split into a sending and a receiving half so a session
//! can read and write at the same time.

use std::future::Future;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::sync::mpsc;

use crate::{Error, Result};

/// Largest frame: the Noise protocol's maximum message size.
pub const MAX_FRAME: usize = 65_535;

pub trait FrameSink: Send + 'static {
    fn send_frame(&mut self, frame: &[u8]) -> impl Future<Output = Result<()>> + Send;
}

pub trait FrameSource: Send + 'static {
    /// Not cancel-safe: drive it from one task, don't race it in `select!`.
    fn recv_frame(&mut self) -> impl Future<Output = Result<Vec<u8>>> + Send;
}

pub trait FrameTransport: FrameSink + FrameSource {
    type Sink: FrameSink;
    type Source: FrameSource;
    fn split(self) -> (Self::Sink, Self::Source);
}

/// Length-prefixed frames over a byte stream (e.g. `tokio::net::TcpStream`).
pub struct StreamTransport<S> {
    stream: S,
}

impl<S> StreamTransport<S> {
    pub fn new(stream: S) -> Self {
        Self { stream }
    }
}

async fn write_prefixed<W: AsyncWrite + Unpin>(w: &mut W, frame: &[u8]) -> Result<()> {
    if frame.len() > MAX_FRAME {
        return Err(Error::FrameTooLarge(frame.len()));
    }
    // One write call so small frames go out as a single TCP segment.
    let mut buf = Vec::with_capacity(2 + frame.len());
    buf.extend_from_slice(&(frame.len() as u16).to_be_bytes());
    buf.extend_from_slice(frame);
    w.write_all(&buf).await?;
    w.flush().await?;
    Ok(())
}

async fn read_prefixed<R: AsyncRead + Unpin>(r: &mut R) -> Result<Vec<u8>> {
    let mut len = [0u8; 2];
    match r.read_exact(&mut len).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Err(Error::Closed),
        Err(e) => return Err(e.into()),
    }
    let mut frame = vec![0u8; u16::from_be_bytes(len) as usize];
    r.read_exact(&mut frame).await.map_err(|e| match e.kind() {
        std::io::ErrorKind::UnexpectedEof => Error::Closed,
        _ => e.into(),
    })?;
    Ok(frame)
}

impl<S: AsyncRead + AsyncWrite + Unpin + Send + 'static> FrameSink for StreamTransport<S> {
    async fn send_frame(&mut self, frame: &[u8]) -> Result<()> {
        write_prefixed(&mut self.stream, frame).await
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin + Send + 'static> FrameSource for StreamTransport<S> {
    async fn recv_frame(&mut self) -> Result<Vec<u8>> {
        read_prefixed(&mut self.stream).await
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin + Send + 'static> FrameTransport for StreamTransport<S> {
    type Sink = StreamSink<WriteHalf<S>>;
    type Source = StreamSource<ReadHalf<S>>;
    fn split(self) -> (Self::Sink, Self::Source) {
        let (r, w) = tokio::io::split(self.stream);
        (StreamSink(w), StreamSource(r))
    }
}

pub struct StreamSink<W>(W);
pub struct StreamSource<R>(R);

impl<W: AsyncWrite + Unpin + Send + 'static> FrameSink for StreamSink<W> {
    async fn send_frame(&mut self, frame: &[u8]) -> Result<()> {
        write_prefixed(&mut self.0, frame).await
    }
}

impl<R: AsyncRead + Unpin + Send + 'static> FrameSource for StreamSource<R> {
    async fn recv_frame(&mut self) -> Result<Vec<u8>> {
        read_prefixed(&mut self.0).await
    }
}

/// In-memory frame pipe. `MemoryTransport::pair()` gives two connected ends.
pub struct MemoryTransport {
    tx: MemorySink,
    rx: MemorySource,
}

pub struct MemorySink(mpsc::Sender<Vec<u8>>);
pub struct MemorySource(mpsc::Receiver<Vec<u8>>);

impl MemoryTransport {
    pub fn pair() -> (Self, Self) {
        let (a_tx, b_rx) = mpsc::channel(64);
        let (b_tx, a_rx) = mpsc::channel(64);
        (
            Self { tx: MemorySink(a_tx), rx: MemorySource(a_rx) },
            Self { tx: MemorySink(b_tx), rx: MemorySource(b_rx) },
        )
    }
}

impl FrameSink for MemorySink {
    async fn send_frame(&mut self, frame: &[u8]) -> Result<()> {
        if frame.len() > MAX_FRAME {
            return Err(Error::FrameTooLarge(frame.len()));
        }
        self.0.send(frame.to_vec()).await.map_err(|_| Error::Closed)
    }
}

impl FrameSource for MemorySource {
    async fn recv_frame(&mut self) -> Result<Vec<u8>> {
        self.0.recv().await.ok_or(Error::Closed)
    }
}

impl FrameSink for MemoryTransport {
    async fn send_frame(&mut self, frame: &[u8]) -> Result<()> {
        self.tx.send_frame(frame).await
    }
}

impl FrameSource for MemoryTransport {
    async fn recv_frame(&mut self) -> Result<Vec<u8>> {
        self.rx.recv_frame().await
    }
}

impl FrameTransport for MemoryTransport {
    type Sink = MemorySink;
    type Source = MemorySource;
    fn split(self) -> (MemorySink, MemorySource) {
        (self.tx, self.rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stream_frames_roundtrip() {
        let (a, b) = tokio::io::duplex(1 << 20);
        let (mut a, mut b) = (StreamTransport::new(a), StreamTransport::new(b));
        let big = vec![0xAB; MAX_FRAME];
        a.send_frame(b"hello").await.unwrap();
        a.send_frame(&[]).await.unwrap();
        a.send_frame(&big).await.unwrap();
        assert_eq!(b.recv_frame().await.unwrap(), b"hello");
        assert_eq!(b.recv_frame().await.unwrap(), b"");
        assert_eq!(b.recv_frame().await.unwrap(), big);
        assert!(matches!(a.send_frame(&vec![0; MAX_FRAME + 1]).await, Err(Error::FrameTooLarge(_))));
        let (mut a_tx, _a_rx) = a.split();
        let (_b_tx, mut b_rx) = b.split();
        a_tx.send_frame(b"split").await.unwrap();
        assert_eq!(b_rx.recv_frame().await.unwrap(), b"split");
        drop(a_tx);
        drop(_a_rx);
        assert!(matches!(b_rx.recv_frame().await, Err(Error::Closed)));
    }
}
