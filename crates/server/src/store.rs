//! Where documents live: an append-only log of transactions and snapshots.
//!
//! A transaction is on disk before anybody is told it happened. A document is
//! loaded from its latest snapshot plus the log entries after it. Workbooks log
//! their transactions as JSON (`ops.tx`); text documents log Yjs updates as
//! bytes (`ops.bin`).

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

/// What a document is; fixed when it is created.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Sheet,
    Text,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Sheet => "sheet",
            Kind::Text => "text",
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "sheet" => Some(Kind::Sheet),
            "text" => Some(Kind::Text),
            _ => None,
        }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct DocMeta {
    pub id: String,
    pub kind: Kind,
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
    /// A text document's Yjs update.
    #[serde(skip)]
    pub bin: Option<Vec<u8>>,
}

/// The picture of a document as it was at `rev`, drawn by version `renderer`.
#[derive(Clone, Debug)]
pub struct Thumbnail {
    pub rev: u64,
    pub renderer: u32,
    pub png: Vec<u8>,
}

const META_COLS: &str = "id, kind, name, rev, created_at, updated_at";

fn meta_row(r: &rusqlite::Row) -> rusqlite::Result<DocMeta> {
    let kind: String = r.get(1)?;
    // An unknown kind is a newer server's document: refuse it rather than
    // open it as something it is not.
    let kind = Kind::parse(&kind).ok_or_else(|| rusqlite::Error::FromSqlConversionFailure(1, rusqlite::types::Type::Text, format!("unknown document kind '{kind}'").into()))?;
    Ok(DocMeta {
        id: r.get(0)?,
        kind,
        name: r.get(2)?,
        rev: r.get::<_, i64>(3)? as u64,
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
    })
}

fn log_row(r: &rusqlite::Row) -> rusqlite::Result<LogEntry> {
    let tx: String = r.get(4)?;
    Ok(LogEntry {
        rev: r.get::<_, i64>(0)? as u64,
        author: r.get(1)?,
        ts: r.get(2)?,
        cid: r.get(3)?,
        tx: serde_json::from_str(&tx).unwrap_or(serde_json::Value::Null),
        bin: r.get(5)?,
    })
}

/// Adds a column to a table created by an older server.
fn add_column(conn: &Connection, table: &str, column: &str, decl: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = ?1"))?;
    if !stmt.exists(params![column])? {
        conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"))?;
    }
    Ok(())
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

type Res<T> = Result<T, String>;

fn e<T: std::fmt::Display>(err: T) -> String {
    err.to_string()
}

/// Copies the database into `dest`, which must not exist yet. The copy is one
/// consistent state, with no `-wal` file beside it.
pub fn backup(db: &Path, dest: &Path) -> Res<()> {
    if dest.exists() {
        return Err(format!("{} already exists", dest.display()));
    }
    let conn = Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(e)?;
    conn.pragma_update(None, "busy_timeout", 5000).map_err(e)?;
    conn.execute("VACUUM INTO ?1", params![dest.to_str().ok_or("backup path is not UTF-8")?]).map_err(e)?;
    Ok(())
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
            ) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS assets (
                doc_id TEXT NOT NULL,
                hash TEXT NOT NULL,
                mime TEXT NOT NULL,
                ts INTEGER NOT NULL,
                bytes BLOB NOT NULL,
                PRIMARY KEY (doc_id, hash)
            ) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS thumbnails (
                doc_id TEXT PRIMARY KEY,
                rev INTEGER NOT NULL,
                renderer INTEGER NOT NULL,
                png BLOB NOT NULL
            );
            CREATE TABLE IF NOT EXISTS revoked (
                user TEXT NOT NULL,
                doc TEXT NOT NULL,
                at INTEGER NOT NULL,
                PRIMARY KEY (user, doc)
            ) WITHOUT ROWID;",
        )
        .map_err(e)?;
        // Databases written before text documents existed hold only workbooks.
        add_column(&conn, "docs", "kind", "TEXT NOT NULL DEFAULT 'sheet'").map_err(e)?;
        add_column(&conn, "ops", "bin", "BLOB").map_err(e)?;
        // Every edit from a socket is looked up by its client id, so that one
        // sent twice is applied once.
        conn.execute_batch("CREATE INDEX IF NOT EXISTS ops_cid ON ops (doc_id, cid) WHERE cid IS NOT NULL").map_err(e)?;
        Ok(Store { conn: Arc::new(Mutex::new(conn)) })
    }

    fn with<T>(&self, f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>) -> Res<T> {
        let mut conn = self.conn.lock().map_err(|_| "store poisoned".to_string())?;
        f(&mut conn).map_err(e)
    }

    /// Refuses the tokens `user` holds so far, for one document or (`""`) all.
    pub fn revoke(&self, user: &str, doc: &str, at: i64) -> Res<()> {
        self.with(|c| c.execute("INSERT OR REPLACE INTO revoked (user, doc, at) VALUES (?1, ?2, ?3)", params![user, doc, at]).map(|_| ()))
    }

    /// Whether a token of `user` for `doc` (`None`: for all), issued at
    /// `issued`, was revoked. One without `iat` cannot be told apart from a
    /// newer one, so it is refused for an hour.
    pub fn is_revoked(&self, user: &str, doc: Option<&str>, issued: Option<i64>, now: i64) -> Res<bool> {
        self.with(|c| {
            c.query_row(
                "SELECT EXISTS (SELECT 1 FROM revoked WHERE user = ?1 AND (doc = '' OR ?2 IS NULL OR doc = ?2)
                   AND CASE WHEN ?3 IS NULL THEN ?4 - at < 3600 ELSE ?3 <= at END)",
                params![user, doc, issued, now],
                |r| r.get(0),
            )
        })
    }

    /// Creates a document from its first snapshot.
    pub fn create(&self, id: &str, kind: Kind, name: &str, snapshot: &[u8]) -> Res<()> {
        let now = now_ms();
        self.with(|c| {
            let t = c.transaction()?;
            t.execute("INSERT INTO docs (id, kind, name, rev, created_at, updated_at) VALUES (?1, ?2, ?3, 0, ?4, ?4)", params![id, kind.as_str(), name, now])?;
            t.execute("INSERT INTO snapshots (doc_id, rev, ts, bytes) VALUES (?1, 0, ?2, ?3)", params![id, now, snapshot])?;
            t.commit()
        })
    }

    pub fn meta(&self, id: &str) -> Res<Option<DocMeta>> {
        self.with(|c| {
            c.query_row(&format!("SELECT {META_COLS} FROM docs WHERE id = ?1 AND deleted_at IS NULL"), params![id], meta_row).optional()
        })
    }

    pub fn list(&self) -> Res<Vec<DocMeta>> {
        self.with(|c| {
            let mut stmt = c.prepare(&format!("SELECT {META_COLS} FROM docs WHERE deleted_at IS NULL ORDER BY updated_at DESC LIMIT 1000"))?;
            let rows = stmt.query_map([], meta_row)?;
            rows.collect()
        })
    }

    /// Hides a document. Its content stays; its thumbnail, which can be drawn
    /// again from that, does not.
    pub fn delete(&self, id: &str) -> Res<bool> {
        let now = now_ms();
        self.with(|c| {
            let t = c.transaction()?;
            let n = t.execute("UPDATE docs SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL", params![id, now])?;
            t.execute("DELETE FROM thumbnails WHERE doc_id = ?1", params![id])?;
            t.commit()?;
            Ok(n > 0)
        })
    }

    pub fn thumbnail(&self, id: &str) -> Res<Option<Thumbnail>> {
        self.with(|c| {
            c.query_row("SELECT rev, renderer, png FROM thumbnails WHERE doc_id = ?1", params![id], |r| {
                Ok(Thumbnail { rev: r.get::<_, i64>(0)? as u64, renderer: r.get(1)?, png: r.get(2)? })
            })
            .optional()
        })
    }

    /// Keeps a thumbnail, unless one of a later revision is already there or
    /// the document was deleted while it was being drawn.
    pub fn put_thumbnail(&self, id: &str, t: &Thumbnail) -> Res<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO thumbnails (doc_id, rev, renderer, png)
                 SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM docs WHERE id = ?1 AND deleted_at IS NULL)
                 ON CONFLICT (doc_id) DO UPDATE SET rev = excluded.rev, renderer = excluded.renderer, png = excluded.png
                 WHERE excluded.rev >= thumbnails.rev",
                params![id, t.rev as i64, t.renderer, t.png],
            )
        })
        .map(|_| ())
    }

    pub fn rename(&self, id: &str, name: &str) -> Res<()> {
        self.with(|c| c.execute("UPDATE docs SET name = ?2 WHERE id = ?1", params![id, name])).map(|_| ())
    }

    /// Writes one transaction to the log. When this returns the transaction
    /// is durable.
    pub fn append(&self, id: &str, rev: u64, author: &str, cid: Option<&str>, tx: &str) -> Res<i64> {
        self.append_entry(id, rev, author, cid, tx, None)
    }

    /// Writes one text-document update to the log; durable when this returns.
    pub fn append_bin(&self, id: &str, rev: u64, author: &str, cid: Option<&str>, update: &[u8]) -> Res<i64> {
        self.append_entry(id, rev, author, cid, "", Some(update))
    }

    fn append_entry(&self, id: &str, rev: u64, author: &str, cid: Option<&str>, tx: &str, bin: Option<&[u8]>) -> Res<i64> {
        let now = now_ms();
        self.with(|c| {
            let t = c.transaction()?;
            t.execute(
                "INSERT INTO ops (doc_id, rev, author, ts, cid, tx, bin) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, rev as i64, author, now, cid, tx, bin],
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
            let mut stmt = c.prepare("SELECT rev, author, ts, cid, tx, bin FROM ops WHERE doc_id = ?1 AND rev > ?2 ORDER BY rev ASC LIMIT ?3")?;
            let rows = stmt.query_map(params![id, after as i64, limit], log_row)?;
            rows.collect()
        })
    }

    /// The newest entries first: a workbook's history as people browse it.
    pub fn history(&self, id: &str, before: u64, limit: u32) -> Res<Vec<LogEntry>> {
        self.with(|c| {
            // The history list shows who and when; a text update's bytes stay out of it.
            let mut stmt = c.prepare("SELECT rev, author, ts, cid, tx, NULL FROM ops WHERE doc_id = ?1 AND rev < ?2 ORDER BY rev DESC LIMIT ?3")?;
            let rows = stmt.query_map(params![id, before.min(i64::MAX as u64) as i64, limit], log_row)?;
            rows.collect()
        })
    }

    /// Stores an image a text document shows; the same bytes are stored once.
    pub fn put_asset(&self, id: &str, hash: &str, mime: &str, bytes: &[u8]) -> Res<()> {
        let now = now_ms();
        self.with(|c| {
            c.execute(
                "INSERT INTO assets (doc_id, hash, mime, ts, bytes) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (doc_id, hash) DO NOTHING",
                params![id, hash, mime, now, bytes],
            )
        })
        .map(|_| ())
    }

    pub fn asset(&self, id: &str, hash: &str) -> Res<Option<(String, Vec<u8>)>> {
        self.with(|c| c.query_row("SELECT mime, bytes FROM assets WHERE doc_id = ?1 AND hash = ?2", params![id, hash], |r| Ok((r.get(0)?, r.get(1)?))).optional())
    }

    /// Gives a copy of a document the images the original had.
    pub fn copy_assets(&self, from: &str, to: &str) -> Res<()> {
        self.with(|c| c.execute("INSERT OR IGNORE INTO assets (doc_id, hash, mime, ts, bytes) SELECT ?2, hash, mime, ts, bytes FROM assets WHERE doc_id = ?1", params![from, to])).map(|_| ())
    }

    /// The revision a client transaction id got, if it was logged.
    pub fn rev_of_cid(&self, id: &str, cid: &str) -> Res<Option<u64>> {
        self.with(|c| c.query_row("SELECT rev FROM ops WHERE doc_id = ?1 AND cid = ?2 LIMIT 1", params![id, cid], |r| r.get::<_, i64>(0)).optional()).map(|r| r.map(|v| v as u64))
    }

    pub fn labelled_snapshots(&self, id: &str) -> Res<Vec<(u64, i64, String)>> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT rev, ts, label FROM snapshots WHERE doc_id = ?1 AND label IS NOT NULL ORDER BY rev DESC")?;
            let rows = stmt.query_map(params![id], |r| Ok((r.get::<_, i64>(0)? as u64, r.get(1)?, r.get(2)?)))?;
            rows.collect()
        })
    }
}
