//! File transfer pieces: where bytes come from / go to, and the receiving state machine.
//!
//! Flow: `Offer → Accept{resume_from} → Chunk… (Ack every ACK_EVERY bytes; the
//! sender keeps ≤ WINDOW un-acked) → Complete{sha256} → Verified{ok}`. If the
//! connection drops, the sender re-offers the same id on the next connection and
//! the receiver answers with how many bytes it already has.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use crate::protocol::{FileMessage, TransferId};

pub const CHUNK: usize = 60 * 1024;
pub const ACK_EVERY: u64 = 512 * 1024;
pub const WINDOW: u64 = 4 * 1024 * 1024;

/// Something to send. Android implements it over a content:// URI.
pub trait FileSource: Send + Sync + 'static {
    fn name(&self) -> String;
    fn size(&self) -> u64;
    fn mime(&self) -> Option<String>;
    fn read_at(&self, offset: u64, len: u32) -> std::io::Result<Vec<u8>>;
    /// Where the file lives (path or URI), so history can open it later.
    fn location(&self) -> Option<String> {
        None
    }
}

/// Where received files go. Android implements it with a cache file that is
/// moved into the chosen SAF folder / MediaStore on `finish`.
pub trait FileStore: Send + Sync + 'static {
    /// Prepare to receive; return how many bytes of this transfer already exist.
    fn begin(
        &self,
        id: &TransferId,
        name: &str,
        size: u64,
        mime: Option<&str>,
    ) -> std::io::Result<u64>;
    fn write_at(&self, id: &TransferId, offset: u64, data: &[u8]) -> std::io::Result<()>;
    fn read_partial(&self, id: &TransferId, offset: u64, len: u32) -> std::io::Result<Vec<u8>>;
    /// Commit (`ok`) or discard. On success returns the final location (path or URI).
    fn finish(&self, id: &TransferId, ok: bool) -> std::io::Result<Option<String>>;
}

#[derive(Clone, Debug, PartialEq)]
pub enum TransferState {
    Active,
    Done { location: Option<String> },
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TransferEvent {
    pub id: TransferId,
    pub incoming: bool,
    pub name: String,
    pub size: u64,
    pub done: u64,
    pub state: TransferState,
}

struct Incoming {
    name: String,
    size: u64,
    received: u64,
    last_ack: u64,
    hasher: Sha256,
}

/// Receiving side of all transfers from one peer. Sans-I/O apart from the FileStore.
pub struct Receiver {
    store: Arc<dyn FileStore>,
    active: HashMap<TransferId, Incoming>,
}

impl Receiver {
    pub fn new(store: Arc<dyn FileStore>) -> Self {
        Self {
            store,
            active: HashMap::new(),
        }
    }

    pub fn is_incoming(&self, id: &TransferId) -> bool {
        self.active.contains_key(id)
    }

    /// Handle a message for an incoming transfer: returns replies to send and an event.
    pub fn handle(&mut self, msg: FileMessage) -> (Vec<FileMessage>, Option<TransferEvent>) {
        match msg {
            FileMessage::Offer {
                id,
                name,
                size,
                mime,
                ..
            } => {
                let name = sanitize_name(&name);
                let have = match self.store.begin(&id, &name, size, mime.as_deref()) {
                    Ok(h) if h <= size => h,
                    Ok(_) => 0,
                    Err(e) => {
                        let reason = format!("can't save file: {e}");
                        return (
                            vec![FileMessage::Reject {
                                id,
                                reason: reason.clone(),
                            }],
                            Some(ev(id, &name, size, 0, TransferState::Failed(reason))),
                        );
                    }
                };
                let mut hasher = Sha256::new();
                let mut off = 0;
                while off < have {
                    let n = (have - off).min(1 << 20) as u32;
                    match self.store.read_partial(&id, off, n) {
                        Ok(b) if !b.is_empty() => {
                            hasher.update(&b);
                            off += b.len() as u64;
                        }
                        _ => break,
                    }
                }
                let have = off;
                self.active.insert(
                    id,
                    Incoming {
                        name: name.clone(),
                        size,
                        received: have,
                        last_ack: have,
                        hasher,
                    },
                );
                (
                    vec![FileMessage::Accept {
                        id,
                        resume_from: have,
                    }],
                    Some(ev(id, &name, size, have, TransferState::Active)),
                )
            }
            FileMessage::Chunk { id, offset, data } => {
                let Some(t) = self.active.get_mut(&id) else {
                    return (vec![], None);
                };
                if offset != t.received || t.received + data.len() as u64 > t.size {
                    return (vec![], None); // stale chunk from a dropped connection
                }
                if let Err(e) = self.store.write_at(&id, offset, &data) {
                    let t = self.active.remove(&id).unwrap();
                    let _ = self.store.finish(&id, false);
                    let reason = format!("write failed: {e}");
                    return (
                        vec![FileMessage::Cancel {
                            id,
                            reason: reason.clone(),
                        }],
                        Some(ev(
                            id,
                            &t.name,
                            t.size,
                            t.received,
                            TransferState::Failed(reason),
                        )),
                    );
                }
                t.hasher.update(&data);
                t.received += data.len() as u64;
                if t.received - t.last_ack >= ACK_EVERY || t.received == t.size {
                    t.last_ack = t.received;
                    let e = ev(id, &t.name, t.size, t.received, TransferState::Active);
                    return (
                        vec![FileMessage::Ack {
                            id,
                            received: t.received,
                        }],
                        Some(e),
                    );
                }
                (vec![], None)
            }
            FileMessage::Complete { id, sha256 } => {
                let Some(t) = self.active.remove(&id) else {
                    return (vec![], None);
                };
                let ok = t.received == t.size && t.hasher.finalize().as_slice() == sha256;
                let state = match self.store.finish(&id, ok) {
                    Ok(location) if ok => TransferState::Done { location },
                    Ok(_) => TransferState::Failed("file was corrupted in transit".into()),
                    Err(e) => TransferState::Failed(format!("couldn't save: {e}")),
                };
                let ok = matches!(state, TransferState::Done { .. });
                (
                    vec![FileMessage::Verified { id, ok }],
                    Some(ev(id, &t.name, t.size, t.received, state)),
                )
            }
            FileMessage::Cancel { id, reason } => {
                let Some(t) = self.active.remove(&id) else {
                    return (vec![], None);
                };
                let _ = self.store.finish(&id, false);
                (
                    vec![],
                    Some(ev(
                        id,
                        &t.name,
                        t.size,
                        t.received,
                        TransferState::Failed(reason),
                    )),
                )
            }
            _ => (vec![], None),
        }
    }
}

fn ev(id: TransferId, name: &str, size: u64, done: u64, state: TransferState) -> TransferEvent {
    TransferEvent {
        id,
        incoming: true,
        name: name.to_string(),
        size,
        done,
        state,
    }
}

/// Strip path components and characters Windows/Android reject.
pub fn sanitize_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        "file".into()
    } else {
        cleaned.chars().take(200).collect()
    }
}

/// Hash `[0, upto)` of a source (used by the sender when resuming).
pub fn hash_prefix(src: &dyn FileSource, upto: u64) -> std::io::Result<Sha256> {
    let mut h = Sha256::new();
    let mut off = 0;
    while off < upto {
        let b = src.read_at(off, (upto - off).min(1 << 20) as u32)?;
        if b.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "source shrank",
            ));
        }
        h.update(&b);
        off += b.len() as u64;
    }
    Ok(h)
}

// ---- Filesystem implementations (Windows, tests) ---------------------------------

pub struct FsFileSource {
    path: PathBuf,
    size: u64,
}

impl FsFileSource {
    pub fn new(path: impl Into<PathBuf>) -> std::io::Result<Self> {
        let path = path.into();
        let size = std::fs::metadata(&path)?.len();
        Ok(Self { path, size })
    }
}

impl FileSource for FsFileSource {
    fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".into())
    }
    fn size(&self) -> u64 {
        self.size
    }
    fn mime(&self) -> Option<String> {
        None
    }
    fn read_at(&self, offset: u64, len: u32) -> std::io::Result<Vec<u8>> {
        let mut f = File::open(&self.path)?;
        f.seek(SeekFrom::Start(offset))?;
        let mut buf = Vec::with_capacity(len as usize);
        f.take(len as u64).read_to_end(&mut buf)?;
        Ok(buf)
    }
    fn location(&self) -> Option<String> {
        Some(self.path.to_string_lossy().into_owned())
    }
}

/// Saves into a folder. Partial data lives in `.<id>.tandem-part` until verified.
pub struct FsFileStore {
    dir: Mutex<PathBuf>,
    names: Mutex<HashMap<TransferId, String>>,
}

impl FsFileStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: Mutex::new(dir.into()),
            names: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_dir(&self, dir: impl Into<PathBuf>) {
        *self.dir.lock().unwrap() = dir.into();
    }

    pub fn dir(&self) -> PathBuf {
        self.dir.lock().unwrap().clone()
    }

    fn part(&self, id: &TransferId) -> PathBuf {
        self.dir().join(format!(".{}.tandem-part", hex::encode(id)))
    }
}

/// `photo.jpg` → `photo (1).jpg` … until the name is free.
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .expect("some free name")
}

impl FileStore for FsFileStore {
    fn begin(
        &self,
        id: &TransferId,
        name: &str,
        _size: u64,
        _mime: Option<&str>,
    ) -> std::io::Result<u64> {
        std::fs::create_dir_all(self.dir())?;
        self.names.lock().unwrap().insert(*id, name.to_string());
        let f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.part(id))?;
        Ok(f.metadata()?.len())
    }
    fn write_at(&self, id: &TransferId, offset: u64, data: &[u8]) -> std::io::Result<()> {
        let mut f = OpenOptions::new().write(true).open(self.part(id))?;
        f.set_len(offset)?;
        f.seek(SeekFrom::Start(offset))?;
        f.write_all(data)
    }
    fn read_partial(&self, id: &TransferId, offset: u64, len: u32) -> std::io::Result<Vec<u8>> {
        FsFileSource::new(self.part(id))?.read_at(offset, len)
    }
    fn finish(&self, id: &TransferId, ok: bool) -> std::io::Result<Option<String>> {
        let part = self.part(id);
        let name = self
            .names
            .lock()
            .unwrap()
            .remove(id)
            .unwrap_or_else(|| "file".into());
        if !ok {
            let _ = std::fs::remove_file(part);
            return Ok(None);
        }
        let dest = unique_path(&self.dir(), &name);
        std::fs::rename(part, &dest)?;
        Ok(Some(dest.to_string_lossy().into_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sanitized() {
        assert_eq!(sanitize_name("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_name(r"C:\x\a:b?.txt"), "a_b_.txt");
        assert_eq!(sanitize_name(".."), "file");
    }

    #[test]
    fn receive_resume_and_verify() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(FsFileStore::new(dir.path()));
        let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let sha: [u8; 32] = Sha256::digest(&data).into();
        let id = [4u8; 16];
        let offer = || FileMessage::Offer {
            id,
            name: "v.bin".into(),
            size: data.len() as u64,
            mime: None,
            modified_ms: None,
        };

        let mut r = Receiver::new(store.clone());
        let (rep, _) = r.handle(offer());
        assert_eq!(rep, vec![FileMessage::Accept { id, resume_from: 0 }]);
        r.handle(FileMessage::Chunk {
            id,
            offset: 0,
            data: data[..100_000].to_vec(),
        });
        // Connection drops; a fresh receiver (as after an app restart) resumes.
        let mut r = Receiver::new(store.clone());
        let (rep, _) = r.handle(offer());
        assert_eq!(
            rep,
            vec![FileMessage::Accept {
                id,
                resume_from: 100_000
            }]
        );
        // A stale chunk is ignored.
        assert_eq!(
            r.handle(FileMessage::Chunk {
                id,
                offset: 0,
                data: vec![0; 10]
            })
            .0,
            vec![]
        );
        let (rep, _) = r.handle(FileMessage::Chunk {
            id,
            offset: 100_000,
            data: data[100_000..].to_vec(),
        });
        assert_eq!(
            rep,
            vec![FileMessage::Ack {
                id,
                received: 300_000
            }]
        );
        let (rep, e) = r.handle(FileMessage::Complete { id, sha256: sha });
        assert_eq!(rep, vec![FileMessage::Verified { id, ok: true }]);
        let TransferState::Done { location: Some(p) } = e.unwrap().state else {
            panic!()
        };
        assert_eq!(std::fs::read(&p).unwrap(), data);

        // Same name again gets a new file name; a bad hash is rejected and discarded.
        let mut r = Receiver::new(store.clone());
        r.handle(offer());
        r.handle(FileMessage::Chunk {
            id,
            offset: 0,
            data: data.clone(),
        });
        let (rep, _) = r.handle(FileMessage::Complete {
            id,
            sha256: [0; 32],
        });
        assert_eq!(rep, vec![FileMessage::Verified { id, ok: false }]);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(
            unique_path(dir.path(), "v.bin"),
            dir.path().join("v (1).bin")
        );
    }
}
