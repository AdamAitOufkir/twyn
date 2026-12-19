//! Client for the Cloudflare relay (`relay/src/index.ts`; wire format documented there).
//!
//! One [`RelayClient`] = one WebSocket to the pair's room. It carries
//! * live Noise frames, exposed as a [`FrameTransport`] via [`RelayClient::live`];
//! * sealed mail and presence, exposed as [`RelayEvent`]s.
//!
//! Live frames are tagged with a presence "epoch". When the peer reconnects or
//! leaves, the epoch changes and any open live transport reports `Closed`, so a
//! stale handshake never mixes with a new one.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message as Ws;

use crate::framing::{FrameSink, FrameSource, FrameTransport, MAX_FRAME};
use crate::identity::DeviceId;
use crate::keys::PairSecret;
use crate::{Error, Result};

const C_LIVE: u8 = 0x01;
const C_MAIL: u8 = 0x02;
const C_ACK: u8 = 0x03;
const C_PUSH: u8 = 0x04;
const S_LIVE: u8 = 0x01;
const S_MAIL: u8 = 0x02;
const S_PRESENCE: u8 = 0x10;
const S_STORED: u8 = 0x11;
const S_ERROR: u8 = 0x1f;

/// Text "ping" keeps NAT/proxies from dropping the socket; the relay answers it
/// without waking the Durable Object.
pub const RELAY_PING_INTERVAL: Duration = Duration::from_secs(45);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelayEvent {
    PeerOnline(bool),
    Mail { id: [u8; 16], sealed: Vec<u8> },
    Stored([u8; 16]),
    Error(String),
    Closed,
}

/// Which side starts the Noise KK handshake over the relay: the lower device id.
pub fn relay_initiator(me: DeviceId, peer: DeviceId) -> bool {
    me < peer
}

/// Clean up a relay address typed or pasted by a person: adds `https://` when no
/// scheme is given and drops paths and trailing slashes. Plain `http://` is only
/// accepted for local addresses (development).
pub fn normalize_url(input: &str) -> Result<String> {
    let s = input.trim();
    if s.is_empty() {
        return Err(Error::Relay("Paste your relay address first.".into()));
    }
    let with_scheme = if s.contains("://") { s.to_string() } else { format!("https://{s}") };
    let (scheme, rest) = with_scheme.split_once("://").unwrap();
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let ok_host = !host.is_empty() && !host.contains(char::is_whitespace) && (host.contains('.') || host.starts_with("localhost"));
    let local = host.starts_with("localhost") || host.starts_with("127.0.0.1") || host.starts_with("[::1]");
    match scheme.to_ascii_lowercase().as_str() {
        "https" if ok_host => Ok(format!("https://{}", host.to_ascii_lowercase())),
        "http" if ok_host && local => Ok(format!("http://{host}")),
        "http" if ok_host => Err(Error::Relay("Use the https:// address of your relay.".into())),
        _ => Err(Error::Relay("That doesn't look like a web address. It should look like https://twyn-relay.yourname.workers.dev".into())),
    }
}

/// Check that a relay really works: opens a WebSocket (with TLS) to a fresh,
/// random room, which also starts a Durable Object. Returns the cleaned address.
pub async fn check(input: &str) -> Result<String> {
    let url = normalize_url(input)?;
    let room = hex::encode(crate::util::random_bytes::<32>()?);
    let me = DeviceId(crate::util::random_bytes::<16>()?);
    match RelayClient::connect_room(&url, &room, me).await {
        Ok(_client) => Ok(url),
        Err(Error::Relay(e)) => Err(Error::Relay(explain(&e))),
        Err(e) => Err(e),
    }
}

fn explain(e: &str) -> String {
    let l = e.to_ascii_lowercase();
    if l.contains("timed out") {
        "The relay didn't answer in time. Check the address and your internet connection.".into()
    } else if l.contains("404") || l.contains("426") {
        "Something answered at that address, but it isn't a Twyn relay.".into()
    } else if l.contains("dns") || l.contains("resolve") || l.contains("no such host") || l.contains("failed to lookup") {
        "That address doesn't exist. New workers.dev addresses can take a minute or two to appear.".into()
    } else if l.contains("certificate") || l.contains("tls") {
        format!("Secure connection failed: {e}")
    } else {
        format!("Couldn't reach the relay: {e}")
    }
}

pub fn room_url(base: &str, room_id: &str, me: DeviceId) -> String {
    let base = base.trim_end_matches('/');
    let base = if let Some(rest) = base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        base.to_string()
    };
    format!("{base}/v1/rooms/{room_id}?device={}", me.to_hex())
}

type LiveQueue = Arc<Mutex<mpsc::Receiver<(u64, Vec<u8>)>>>;

pub struct RelayClient {
    out: mpsc::UnboundedSender<Ws>,
    events: Option<mpsc::UnboundedReceiver<RelayEvent>>,
    live: LiveQueue,
    epoch: Arc<AtomicU64>,
    online: Arc<AtomicBool>,
    tasks: [JoinHandle<()>; 2],
}

impl Drop for RelayClient {
    fn drop(&mut self) {
        // Stop reading now, but let the writer flush queued frames (e.g. the final
        // PairingAccept) and close the socket politely. It ends by itself once every
        // sender is gone; the delayed abort is a backstop for a stuck socket.
        let [writer, reader] = &self.tasks;
        reader.abort();
        let writer = writer.abort_handle();
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                tokio::time::sleep(Duration::from_secs(5)).await;
                writer.abort();
            });
        } else {
            writer.abort();
        }
    }
}

impl RelayClient {
    pub async fn connect(base_url: &str, secret: &PairSecret, me: DeviceId) -> Result<Self> {
        Self::connect_room(base_url, &secret.room_id(), me).await
    }

    /// Connect to any room (pairing uses a temporary room derived from the QR token).
    pub async fn connect_room(base_url: &str, room_id: &str, me: DeviceId) -> Result<Self> {
        let url = room_url(base_url, room_id, me);
        let (ws, _) = tokio::time::timeout(Duration::from_secs(15), { ensure_tls(); tokio_tungstenite::connect_async(url) })
            .await
            .map_err(|_| Error::Relay("connect timed out".into()))?
            .map_err(|e| Error::Relay(e.to_string()))?;
        let (mut sink, mut stream) = ws.split();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Ws>();
        let (ev_tx, ev_rx) = mpsc::unbounded_channel();
        let (live_tx, live_rx) = mpsc::channel::<(u64, Vec<u8>)>(256);
        let epoch = Arc::new(AtomicU64::new(0));
        let online = Arc::new(AtomicBool::new(false));

        let writer = tokio::spawn(async move {
            let mut ping = tokio::time::interval(RELAY_PING_INTERVAL);
            ping.tick().await;
            loop {
                tokio::select! {
                    m = out_rx.recv() => match m {
                        Some(m) => if sink.send(m).await.is_err() { break },
                        None => { let _ = sink.close().await; break }
                    },
                    _ = ping.tick() => if sink.send(Ws::Text("ping".into())).await.is_err() { break },
                }
            }
        });

        let (ep, on) = (epoch.clone(), online.clone());
        let reader = tokio::spawn(async move {
            while let Some(msg) = stream.next().await {
                let b = match msg {
                    Ok(Ws::Binary(b)) => b,
                    Ok(Ws::Close(_)) | Err(_) => break,
                    Ok(_) => continue,
                };
                let Some((&kind, body)) = b.split_first() else { continue };
                match kind {
                    S_LIVE => {
                        if live_tx.send((ep.load(Ordering::SeqCst), body.to_vec())).await.is_err() {
                            break;
                        }
                    }
                    S_PRESENCE if body.len() == 1 => {
                        let up = body[0] == 1;
                        on.store(up, Ordering::SeqCst);
                        let e = ep.fetch_add(1, Ordering::SeqCst) + 1;
                        let _ = live_tx.send((e, Vec::new())).await; // wakes stale live readers
                        let _ = ev_tx.send(RelayEvent::PeerOnline(up));
                    }
                    S_MAIL if body.len() >= 16 => {
                        let id = body[..16].try_into().unwrap();
                        let _ = ev_tx.send(RelayEvent::Mail { id, sealed: body[16..].to_vec() });
                    }
                    S_STORED if body.len() == 16 => {
                        let _ = ev_tx.send(RelayEvent::Stored(body.try_into().unwrap()));
                    }
                    S_ERROR => {
                        let _ = ev_tx.send(RelayEvent::Error(String::from_utf8_lossy(body).into_owned()));
                    }
                    _ => {}
                }
            }
            on.store(false, Ordering::SeqCst);
            let e = ep.fetch_add(1, Ordering::SeqCst) + 1;
            let _ = live_tx.try_send((e, Vec::new()));
            let _ = ev_tx.send(RelayEvent::Closed);
        });

        Ok(Self {
            out: out_tx,
            events: Some(ev_rx),
            live: Arc::new(Mutex::new(live_rx)),
            epoch,
            online,
            tasks: [writer, reader],
        })
    }

    pub fn peer_online(&self) -> bool {
        self.online.load(Ordering::SeqCst)
    }

    pub async fn next_event(&mut self) -> RelayEvent {
        match self.events.as_mut() {
            Some(rx) => rx.recv().await.unwrap_or(RelayEvent::Closed),
            None => RelayEvent::Closed,
        }
    }

    /// Hand the event stream to a pump task (the client itself stays usable for sending).
    pub fn take_events(&mut self) -> Option<mpsc::UnboundedReceiver<RelayEvent>> {
        self.events.take()
    }

    /// Wait until the peer is connected to the room (true) or the timeout passes.
    /// Mail and other events that arrive meanwhile are returned in `seen`.
    pub async fn wait_for_peer(&mut self, timeout: Duration, seen: &mut Vec<RelayEvent>) -> bool {
        let deadline = tokio::time::Instant::now() + timeout;
        while !self.peer_online() {
            match tokio::time::timeout_at(deadline, self.next_event()).await {
                Ok(RelayEvent::Closed) | Err(_) => return false,
                Ok(RelayEvent::PeerOnline(_)) => {}
                Ok(ev) => seen.push(ev),
            }
        }
        true
    }

    fn push(&self, kind: u8, parts: &[&[u8]]) -> Result<()> {
        let mut v = vec![kind];
        for p in parts {
            v.extend_from_slice(p);
        }
        self.out.send(Ws::Binary(v.into())).map_err(|_| Error::Closed)
    }

    pub fn send_mail(&self, id: [u8; 16], sealed: &[u8]) -> Result<()> {
        self.push(C_MAIL, &[&id, sealed])
    }

    pub fn ack_mail(&self, id: [u8; 16]) -> Result<()> {
        self.push(C_ACK, &[&id])
    }

    pub fn set_push_token(&self, token: &str) -> Result<()> {
        self.push(C_PUSH, &[token.as_bytes()])
    }

    /// A frame transport for one Noise session with the peer, valid until the
    /// peer's presence changes.
    pub fn live(&self) -> RelayLive {
        RelayLive {
            sink: RelaySink { out: self.out.clone() },
            source: RelaySource { live: self.live.clone(), epoch: self.epoch.load(Ordering::SeqCst) },
        }
    }
}

pub struct RelayLive {
    sink: RelaySink,
    source: RelaySource,
}

pub struct RelaySink {
    out: mpsc::UnboundedSender<Ws>,
}

pub struct RelaySource {
    live: LiveQueue,
    epoch: u64,
}

impl FrameSink for RelaySink {
    async fn send_frame(&mut self, frame: &[u8]) -> Result<()> {
        if frame.len() > MAX_FRAME {
            return Err(Error::FrameTooLarge(frame.len()));
        }
        let mut v = Vec::with_capacity(frame.len() + 1);
        v.push(C_LIVE);
        v.extend_from_slice(frame);
        self.out.send(Ws::Binary(v.into())).map_err(|_| Error::Closed)
    }
}

impl FrameSource for RelaySource {
    async fn recv_frame(&mut self) -> Result<Vec<u8>> {
        let mut q = self.live.lock().await;
        loop {
            let (e, f) = q.recv().await.ok_or(Error::Closed)?;
            if e > self.epoch {
                return Err(Error::Closed);
            }
            if e == self.epoch && !f.is_empty() {
                return Ok(f);
            }
        }
    }
}

impl FrameSink for RelayLive {
    async fn send_frame(&mut self, frame: &[u8]) -> Result<()> {
        self.sink.send_frame(frame).await
    }
}

impl FrameSource for RelayLive {
    async fn recv_frame(&mut self) -> Result<Vec<u8>> {
        self.source.recv_frame().await
    }
}

impl FrameTransport for RelayLive {
    type Sink = RelaySink;
    type Source = RelaySource;
    fn split(self) -> (RelaySink, RelaySource) {
        (self.sink, self.source)
    }
}

/// rustls needs a process-wide crypto provider before the first wss:// connection.
fn ensure_tls() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // ring is marked deprecated in favour of aws-lc-rs (post-quantum key exchange),
        // but aws-lc-rs needs CMake and NASM to cross-compile for Android. Message
        // content is end-to-end encrypted with Noise inside this TLS link anyway.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        let d = DeviceId([0xab; 16]);
        assert_eq!(
            room_url("https://r.example.dev/", "00ff", d),
            format!("wss://r.example.dev/v1/rooms/00ff?device={}", "ab".repeat(16))
        );
        assert!(room_url("http://127.0.0.1:8787", "x", d).starts_with("ws://127.0.0.1:8787/v1/"));
    }

    #[test]
    fn pasted_addresses_are_cleaned() {
        let ok = |s: &str| normalize_url(s).unwrap();
        assert_eq!(ok("twyn-relay.me.workers.dev"), "https://twyn-relay.me.workers.dev");
        assert_eq!(ok("  https://Twyn-Relay.me.workers.dev/ "), "https://twyn-relay.me.workers.dev");
        assert_eq!(ok("https://twyn-relay.me.workers.dev/v1/rooms?x=1"), "https://twyn-relay.me.workers.dev");
        assert_eq!(ok("http://127.0.0.1:8787"), "http://127.0.0.1:8787");
        assert!(normalize_url("").is_err());
        assert!(normalize_url("http://relay.example.com").is_err());
        assert!(normalize_url("not an address").is_err());
        assert!(normalize_url("ftp://x.example.com").is_err());
    }
}
