//! Local, searchable timeline of files, clipboard items and notifications (SQLite).

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryKind {
    File,
    Clipboard,
    Notification,
}

impl HistoryKind {
    fn as_str(self) -> &'static str {
        match self {
            HistoryKind::File => "file",
            HistoryKind::Clipboard => "clipboard",
            HistoryKind::Notification => "notification",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "file" => HistoryKind::File,
            "clipboard" => HistoryKind::Clipboard,
            _ => HistoryKind::Notification,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryItem {
    pub id: i64,
    pub kind: HistoryKind,
    /// True if it came from the peer.
    pub incoming: bool,
    pub peer: String,
    pub at_ms: u64,
    /// File name, clipboard text (truncated), or notification title.
    pub title: String,
    /// File size/state, app name, or notification body.
    pub detail: String,
    /// File path or content URI, full clipboard text, or notification key.
    pub payload: String,
    /// A small image preview is stored for this item (fetch it with `History::thumb`).
    #[serde(default)]
    pub has_thumb: bool,
}

/// Largest preview we store. Platforms make ~160 px JPEGs, a few KB each.
pub const MAX_THUMB: usize = 48 * 1024;

const COLUMNS: &str = "id, kind, incoming, peer, at_ms, title, detail, payload,
     EXISTS(SELECT 1 FROM thumbs t WHERE t.id = items.id)";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryItem> {
    Ok(HistoryItem {
        id: r.get(0)?,
        kind: HistoryKind::parse(&r.get::<_, String>(1)?),
        incoming: r.get(2)?,
        peer: r.get(3)?,
        at_ms: r.get::<_, i64>(4)? as u64,
        title: r.get(5)?,
        detail: r.get(6)?,
        payload: r.get(7)?,
        has_thumb: r.get(8)?,
    })
}

pub struct History {
    db: Mutex<Connection>,
}

fn db_err(e: rusqlite::Error) -> Error {
    Error::Io(std::io::Error::other(e))
}

impl History {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path).map_err(db_err)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory().map_err(db_err)?)
    }

    fn init(c: Connection) -> Result<Self> {
        c.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS items (
               id INTEGER PRIMARY KEY, kind TEXT NOT NULL, incoming INTEGER NOT NULL,
               peer TEXT NOT NULL, at_ms INTEGER NOT NULL,
               title TEXT NOT NULL, detail TEXT NOT NULL, payload TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS items_at ON items(at_ms DESC);
             -- Previews live apart from items so listing history never loads image data.
             CREATE TABLE IF NOT EXISTS thumbs (id INTEGER PRIMARY KEY, data BLOB NOT NULL);",
        )
        .map_err(db_err)?;
        Ok(Self { db: Mutex::new(c) })
    }

    pub fn add(&self, mut item: HistoryItem) -> Result<HistoryItem> {
        let db = self.db.lock().unwrap();
        db.execute(
            "INSERT INTO items (kind, incoming, peer, at_ms, title, detail, payload) VALUES (?,?,?,?,?,?,?)",
            params![
                item.kind.as_str(),
                item.incoming,
                item.peer,
                item.at_ms as i64,
                item.title,
                item.detail,
                item.payload
            ],
        )
        .map_err(db_err)?;
        item.id = db.last_insert_rowid();
        item.has_thumb = false;
        Ok(item)
    }

    pub fn get(&self, id: i64) -> Result<Option<HistoryItem>> {
        let db = self.db.lock().unwrap();
        let mut st = db
            .prepare(&format!("SELECT {COLUMNS} FROM items WHERE id = ?"))
            .map_err(db_err)?;
        let mut rows = st.query_map([id], row).map_err(db_err)?;
        rows.next().transpose().map_err(db_err)
    }

    /// Store a preview for an item. Oversized or empty previews are ignored.
    pub fn set_thumb(&self, id: i64, data: &[u8]) -> Result<bool> {
        if data.is_empty() || data.len() > MAX_THUMB {
            return Ok(false);
        }
        let n = self
            .db
            .lock()
            .unwrap()
            .execute(
                "INSERT OR REPLACE INTO thumbs (id, data) SELECT id, ? FROM items WHERE id = ?",
                params![data, id],
            )
            .map_err(db_err)?;
        Ok(n > 0)
    }

    pub fn thumb(&self, id: i64) -> Result<Option<Vec<u8>>> {
        let db = self.db.lock().unwrap();
        let mut st = db
            .prepare("SELECT data FROM thumbs WHERE id = ?")
            .map_err(db_err)?;
        let mut rows = st.query_map([id], |r| r.get(0)).map_err(db_err)?;
        rows.next().transpose().map_err(db_err)
    }

    /// Update the detail/payload of an item (e.g. a transfer that finished).
    pub fn update(&self, id: i64, detail: &str, payload: &str) -> Result<()> {
        self.db
            .lock()
            .unwrap()
            .execute(
                "UPDATE items SET detail = ?, payload = ? WHERE id = ?",
                params![detail, payload, id],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// Newest first. `query` matches title, detail or payload; `kind` filters.
    pub fn list(
        &self,
        query: &str,
        kind: Option<HistoryKind>,
        limit: u32,
    ) -> Result<Vec<HistoryItem>> {
        let db = self.db.lock().unwrap();
        let like = format!(
            "%{}%",
            query
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let mut st = db
            .prepare(
                &format!(
                "SELECT {COLUMNS} FROM items
                 WHERE (?1 = '' OR title LIKE ?2 ESCAPE '\\' OR detail LIKE ?2 ESCAPE '\\' OR payload LIKE ?2 ESCAPE '\\')
                   AND (?3 IS NULL OR kind = ?3)
                 ORDER BY at_ms DESC, id DESC LIMIT ?4"
            ))
            .map_err(db_err)?;
        let rows = st
            .query_map(params![query, like, kind.map(|k| k.as_str()), limit], row)
            .map_err(db_err)?;
        rows.collect::<std::result::Result<_, _>>().map_err(db_err)
    }

    /// Delete items older than `max_age_ms`. Returns how many were removed.
    pub fn prune(&self, now_ms: u64, max_age_ms: u64) -> Result<usize> {
        let cutoff = now_ms.saturating_sub(max_age_ms) as i64;
        let db = self.db.lock().unwrap();
        let n = db
            .execute("DELETE FROM items WHERE at_ms < ?", [cutoff])
            .map_err(db_err)?;
        db.execute(
            "DELETE FROM thumbs WHERE id NOT IN (SELECT id FROM items)",
            [],
        )
        .map_err(db_err)?;
        Ok(n)
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("DELETE FROM items WHERE id = ?", [id])
            .map_err(db_err)?;
        db.execute("DELETE FROM thumbs WHERE id = ?", [id])
            .map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: HistoryKind, at: u64, title: &str) -> HistoryItem {
        HistoryItem {
            id: 0,
            kind,
            incoming: true,
            peer: "phone".into(),
            at_ms: at,
            title: title.into(),
            detail: String::new(),
            payload: String::new(),
            has_thumb: false,
        }
    }

    #[test]
    fn add_search_filter_prune() {
        let h = History::in_memory().unwrap();
        h.add(item(HistoryKind::File, 100, "Report-Q4.pdf"))
            .unwrap();
        h.add(item(HistoryKind::Clipboard, 200, "meeting at 3:30"))
            .unwrap();
        let n = h
            .add(item(HistoryKind::Notification, 300, "100% done"))
            .unwrap();
        assert_eq!(h.list("", None, 10).unwrap().len(), 3);
        assert_eq!(h.list("", None, 10).unwrap()[0].id, n.id);
        assert_eq!(h.list("report", None, 10).unwrap().len(), 1);
        assert_eq!(h.list("%", None, 10).unwrap().len(), 1, "% is literal");
        assert_eq!(
            h.list("", Some(HistoryKind::Clipboard), 10).unwrap().len(),
            1
        );
        h.update(n.id, "updated", "x").unwrap();
        assert_eq!(h.list("updated", None, 10).unwrap().len(), 1);
        assert_eq!(h.prune(1000, 750).unwrap(), 2);
        assert_eq!(h.list("", None, 10).unwrap().len(), 1);
    }

    #[test]
    fn thumbs_are_stored_apart_and_cleaned_up() {
        let h = History::in_memory().unwrap();
        let a = h.add(item(HistoryKind::File, 100, "photo.jpg")).unwrap();
        let b = h.add(item(HistoryKind::Clipboard, 200, "Image")).unwrap();
        assert!(!h.list("", None, 10).unwrap()[0].has_thumb);
        assert!(h.set_thumb(a.id, b"jpeg-a").unwrap());
        assert!(h.set_thumb(b.id, b"jpeg-b").unwrap());
        assert!(
            !h.set_thumb(a.id, &vec![0; MAX_THUMB + 1]).unwrap(),
            "too big"
        );
        assert!(!h.set_thumb(9999, b"x").unwrap(), "no such item");
        assert!(h.get(a.id).unwrap().unwrap().has_thumb);
        assert_eq!(h.thumb(a.id).unwrap().as_deref(), Some(&b"jpeg-a"[..]));
        h.delete(a.id).unwrap();
        assert_eq!(h.thumb(a.id).unwrap(), None);
        h.prune(1000, 0).unwrap();
        assert_eq!(h.thumb(b.id).unwrap(), None);
        assert!(h.get(b.id).unwrap().is_none());
    }
}
