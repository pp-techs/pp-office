//! Where workbooks live: an append-only log of transactions and snapshots.
//!
//! A transaction is on disk before anybody is told it happened. A workbook is
//! loaded from its latest snapshot plus the log entries after it.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

#[derive(Serialize, Clone, Debug)]
pub struct DocMeta {
    pub id: String,
    pub name: String,
    pub rev: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Serialize, Clone, Debug)]
pub struct LogEntry {
    pub rev: u64,
    pub author: String,
    pub ts: i64,
    /// The client's own id for the transaction, when it gave one.
    pub cid: Option<String>,
    pub tx: serde_json::Value,
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

type Res<T> = Result<T, String>;

fn e<T: std::fmt::Display>(err: T) -> String {
    err.to_string()
}

impl Store {
    pub fn open(path: &Path, full_fsync: bool) -> Res<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(e)?;
        }
        let conn = Connection::open(path).map_err(e)?;
        conn.pragma_update(None, "journal_mode", "WAL").map_err(e)?;
        // FULL: a committed transaction survives the process and the machine
        // going down. `fullfsync` makes macOS really flush the disk.
        conn.pragma_update(None, "synchronous", "FULL").map_err(e)?;
        if full_fsync {
            conn.pragma_update(None, "fullfsync", "ON").map_err(e)?;
        }
        conn.pragma_update(None, "busy_timeout", 5000).map_err(e)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS docs (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                rev INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                deleted_at INTEGER
            );
            CREATE TABLE IF NOT EXISTS ops (
                doc_id TEXT NOT NULL,
                rev INTEGER NOT NULL,
                author TEXT NOT NULL,
                ts INTEGER NOT NULL,
                cid TEXT,
                tx TEXT NOT NULL,
                PRIMARY KEY (doc_id, rev)
            ) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS snapshots (
                doc_id TEXT NOT NULL,
                rev INTEGER NOT NULL,
                ts INTEGER NOT NULL,
                label TEXT,
                bytes BLOB NOT NULL,
                PRIMARY KEY (doc_id, rev)
            ) WITHOUT ROWID;",
        )
        .map_err(e)?;
        Ok(Store { conn: Arc::new(Mutex::new(conn)) })
    }

    fn with<T>(&self, f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>) -> Res<T> {
        let mut conn = self.conn.lock().map_err(|_| "store poisoned".to_string())?;
        f(&mut conn).map_err(e)
    }

    /// Creates a workbook from its first snapshot.
    pub fn create(&self, id: &str, name: &str, snapshot: &[u8]) -> Res<()> {
        let now = now_ms();
        self.with(|c| {
            let t = c.transaction()?;
            t.execute("INSERT INTO docs (id, name, rev, created_at, updated_at) VALUES (?1, ?2, 0, ?3, ?3)", params![id, name, now])?;
            t.execute("INSERT INTO snapshots (doc_id, rev, ts, bytes) VALUES (?1, 0, ?2, ?3)", params![id, now, snapshot])?;
            t.commit()
        })
    }

    pub fn meta(&self, id: &str) -> Res<Option<DocMeta>> {
        self.with(|c| {
            c.query_row(
                "SELECT id, name, rev, created_at, updated_at FROM docs WHERE id = ?1 AND deleted_at IS NULL",
                params![id],
                |r| Ok(DocMeta { id: r.get(0)?, name: r.get(1)?, rev: r.get::<_, i64>(2)? as u64, created_at: r.get(3)?, updated_at: r.get(4)? }),
            )
            .optional()
        })
    }

    pub fn list(&self) -> Res<Vec<DocMeta>> {
        self.with(|c| {
            let mut stmt = c.prepare(
                "SELECT id, name, rev, created_at, updated_at FROM docs WHERE deleted_at IS NULL ORDER BY updated_at DESC LIMIT 1000",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(DocMeta { id: r.get(0)?, name: r.get(1)?, rev: r.get::<_, i64>(2)? as u64, created_at: r.get(3)?, updated_at: r.get(4)? })
            })?;
            rows.collect()
        })
    }

    pub fn delete(&self, id: &str) -> Res<bool> {
        let now = now_ms();
        self.with(|c| c.execute("UPDATE docs SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL", params![id, now])).map(|n| n > 0)
    }

    pub fn rename(&self, id: &str, name: &str) -> Res<()> {
        self.with(|c| c.execute("UPDATE docs SET name = ?2 WHERE id = ?1", params![id, name])).map(|_| ())
    }

    /// Writes one transaction to the log. When this returns the transaction
    /// is durable.
    pub fn append(&self, id: &str, rev: u64, author: &str, cid: Option<&str>, tx: &str) -> Res<i64> {
        let now = now_ms();
        self.with(|c| {
            let t = c.transaction()?;
            t.execute(
                "INSERT INTO ops (doc_id, rev, author, ts, cid, tx) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, rev as i64, author, now, cid, tx],
            )?;
            t.execute("UPDATE docs SET rev = ?2, updated_at = ?3 WHERE id = ?1", params![id, rev as i64, now])?;
            t.commit()
        })?;
        Ok(now)
    }

    /// The latest snapshot at or before `at` (or the latest of all).
    pub fn snapshot(&self, id: &str, at: Option<u64>) -> Res<Option<(u64, Vec<u8>)>> {
        self.with(|c| {
            c.query_row(
                "SELECT rev, bytes FROM snapshots WHERE doc_id = ?1 AND rev <= ?2 ORDER BY rev DESC LIMIT 1",
                params![id, at.map(|r| r as i64).unwrap_or(i64::MAX)],
                |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, Vec<u8>>(1)?)),
            )
            .optional()
        })
    }

    /// Saves a snapshot and drops the unlabelled ones that are older than
    /// the previous one. The log is kept: it is the workbook's history.
    pub fn save_snapshot(&self, id: &str, rev: u64, bytes: &[u8], label: Option<&str>) -> Res<()> {
        let now = now_ms();
        self.with(|c| {
            let t = c.transaction()?;
            t.execute(
                "INSERT INTO snapshots (doc_id, rev, ts, label, bytes) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (doc_id, rev) DO UPDATE SET label = COALESCE(excluded.label, snapshots.label)",
                params![id, rev as i64, now, label, bytes],
            )?;
            t.execute(
                "DELETE FROM snapshots WHERE doc_id = ?1 AND label IS NULL AND rev > 0 AND rev < (
                    SELECT COALESCE(MIN(rev), 0) FROM (
                        SELECT rev FROM snapshots WHERE doc_id = ?1 AND label IS NULL ORDER BY rev DESC LIMIT 3
                    )
                 )",
                params![id],
            )?;
            t.commit()
        })
    }

    /// Log entries after `after`, oldest first.
    pub fn log(&self, id: &str, after: u64, limit: u32) -> Res<Vec<LogEntry>> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT rev, author, ts, cid, tx FROM ops WHERE doc_id = ?1 AND rev > ?2 ORDER BY rev ASC LIMIT ?3")?;
            let rows = stmt.query_map(params![id, after as i64, limit], |r| {
                let tx: String = r.get(4)?;
                Ok(LogEntry {
                    rev: r.get::<_, i64>(0)? as u64,
                    author: r.get(1)?,
                    ts: r.get(2)?,
                    cid: r.get(3)?,
                    tx: serde_json::from_str(&tx).unwrap_or(serde_json::Value::Null),
                })
            })?;
            rows.collect()
        })
    }

    /// The newest entries first: a workbook's history as people browse it.
    pub fn history(&self, id: &str, before: u64, limit: u32) -> Res<Vec<LogEntry>> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT rev, author, ts, cid, tx FROM ops WHERE doc_id = ?1 AND rev < ?2 ORDER BY rev DESC LIMIT ?3")?;
            let rows = stmt.query_map(params![id, before.min(i64::MAX as u64) as i64, limit], |r| {
                let tx: String = r.get(4)?;
                Ok(LogEntry {
                    rev: r.get::<_, i64>(0)? as u64,
                    author: r.get(1)?,
                    ts: r.get(2)?,
                    cid: r.get(3)?,
                    tx: serde_json::from_str(&tx).unwrap_or(serde_json::Value::Null),
                })
            })?;
            rows.collect()
        })
    }

    pub fn labelled_snapshots(&self, id: &str) -> Res<Vec<(u64, i64, String)>> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT rev, ts, label FROM snapshots WHERE doc_id = ?1 AND label IS NOT NULL ORDER BY rev DESC")?;
            let rows = stmt.query_map(params![id], |r| Ok((r.get::<_, i64>(0)? as u64, r.get(1)?, r.get(2)?)))?;
            rows.collect()
        })
    }
}
