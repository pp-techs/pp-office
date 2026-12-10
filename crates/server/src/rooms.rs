//! Open documents. Each one lives on a thread of its own, which is the only
//! thing that touches it: sockets and HTTP handlers send it messages.
//!
//! A room holds either a workbook or a text document. Joining, presence,
//! durability, snapshots and closing work the same for both; only how an edit
//! is ordered and applied differs.

use std::collections::HashMap;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use pp_office_core::{Doc, Op, Room, Sequenced, SubmitError};
use pp_office_text::{TextDoc, TextError, TextRoom};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::{mpsc as tmpsc, oneshot};

use crate::auth::Access;
use crate::store::{Kind, Store};

/// A room with nobody in it is saved and closed after this long.
const IDLE: Duration = Duration::from_secs(120);
/// A snapshot is taken every this many transactions.
const SNAPSHOT_EVERY: u64 = 500;
/// A client further behind than this loads the workbook again.
const MAX_CATCH_UP: u64 = 5000;
const COLORS: [&str; 10] = ["#1a73e8", "#d93025", "#188038", "#e37400", "#9334e6", "#00796b", "#c2185b", "#5d4037", "#3949ab", "#00838f"];

#[derive(Serialize, Clone, Debug)]
pub struct Peer {
    pub id: String,
    pub user: String,
    pub name: String,
    pub color: String,
    pub can_write: bool,
    pub access: Access,
}

struct Conn {
    peer: Peer,
    out: tmpsc::Sender<String>,
    sel: Option<Value>,
}

pub struct Joined {
    pub peer: Peer,
    pub kind: Kind,
    pub rev: u64,
    pub peers: Vec<Value>,
    /// The transactions the client has not seen, or `None` when it is too
    /// far behind and must load the workbook again.
    pub catch_up: Option<Vec<Value>>,
}

type Job = Box<dyn FnOnce(Result<&mut RoomState, String>) + Send>;

pub enum Msg {
    Join { user: String, name: String, access: Access, since: u64, out: tmpsc::Sender<String>, reply: oneshot::Sender<Result<Joined, String>> },
    Leave { peer: String },
    Submit { peer: String, id: u64, cid: String, base: u64, tx: Vec<Op> },
    /// A text document's Yjs update.
    Update { peer: String, id: u64, cid: String, update: Vec<u8> },
    Presence { peer: String, sel: Value },
    /// Runs on the room's thread with the workbook in hand.
    Job(Job),
    /// Drops everybody connected as this user.
    Kick { user: String },
    /// Saves and closes the room.
    Close,
}

/// What a room holds.
pub enum Content {
    Sheet(Room),
    Text(TextRoom),
}

impl Content {
    pub fn kind(&self) -> Kind {
        match self {
            Content::Sheet(_) => Kind::Sheet,
            Content::Text(_) => Kind::Text,
        }
    }
    pub fn rev(&self) -> u64 {
        match self {
            Content::Sheet(room) => room.rev,
            Content::Text(room) => room.rev,
        }
    }
    pub fn snapshot(&self) -> Vec<u8> {
        match self {
            Content::Sheet(room) => room.doc.snapshot(),
            Content::Text(room) => room.doc.snapshot(),
        }
    }

    /// The document from its snapshot at `rev` and the log after it, up to `until`.
    pub fn load(kind: Kind, store: &Store, id: &str, rev: u64, bytes: &[u8], until: u64) -> Result<Content, String> {
        let mut content = match kind {
            Kind::Sheet => Content::Sheet(Room::new(Doc::from_snapshot(bytes)?, rev)),
            Kind::Text => Content::Text(TextRoom::new(TextDoc::from_snapshot(bytes)?, rev)),
        };
        let mut after = rev;
        while after < until {
            let entries = store.log(id, after, 2000)?;
            if entries.is_empty() {
                break;
            }
            for entry in entries {
                if entry.rev > until {
                    return Ok(content);
                }
                match &mut content {
                    Content::Sheet(room) => {
                        let tx: Vec<Op> = serde_json::from_value(entry.tx).unwrap_or_default();
                        room.replay(entry.rev, &tx)?;
                    }
                    Content::Text(room) => room.replay(entry.rev, entry.bin.as_deref().unwrap_or_default())?,
                }
                after = entry.rev;
            }
        }
        Ok(content)
    }
}

/// Who an edit is from and what they may do with this document. Whether they
/// may see the document at all is settled before they reach its room.
#[derive(Clone, Copy)]
pub struct Author<'a> {
    pub name: &'a str,
    pub access: Access,
}

/// Why an edit did not happen.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    ReadOnly,
    /// More than a comment, from somebody who may only comment.
    CommentOnly,
    /// A workbook edit written against a revision too far back.
    Stale,
    Invalid(String),
    /// It could not be written down.
    Storage(String),
}

impl Refusal {
    /// The `reason` of a `reject` frame: what a client may branch on.
    pub fn reason(&self) -> &'static str {
        match self {
            Refusal::ReadOnly => "read-only",
            Refusal::CommentOnly => "comment-only",
            Refusal::Stale => "stale",
            Refusal::Invalid(_) => "invalid",
            Refusal::Storage(_) => "storage",
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Refusal::ReadOnly => f.write_str("read-only"),
            Refusal::CommentOnly => f.write_str("you may only comment"),
            Refusal::Stale => f.write_str("stale"),
            Refusal::Invalid(m) => f.write_str(m),
            Refusal::Storage(m) => write!(f, "storage: {m}"),
        }
    }
}

impl From<SubmitError> for Refusal {
    fn from(e: SubmitError) -> Refusal {
        match e {
            SubmitError::Stale => Refusal::Stale,
            SubmitError::Invalid(m) => Refusal::Invalid(m),
            SubmitError::Storage(m) => Refusal::Storage(m),
        }
    }
}

impl From<TextError> for Refusal {
    fn from(e: TextError) -> Refusal {
        match e {
            TextError::Invalid(m) => Refusal::Invalid(m),
            TextError::Storage(m) => Refusal::Storage(m),
        }
    }
}

fn not_sheet() -> String {
    "this document is not a spreadsheet".into()
}

pub struct RoomState {
    pub id: String,
    pub content: Content,
    store: Store,
    conns: HashMap<String, Conn>,
    /// Client transaction ids seen lately, and the revision each became.
    seen: HashMap<String, u64>,
    saved_rev: u64,
    last_used: Instant,
    next_color: usize,
}

impl RoomState {
    fn load(id: &str, store: &Store) -> Result<RoomState, String> {
        let meta = store.meta(id)?.ok_or("not found")?;
        let (rev, bytes) = store.snapshot(id, None)?.ok_or("document has no snapshot")?;
        let content = Content::load(meta.kind, store, id, rev, &bytes, u64::MAX)?;
        Ok(RoomState {
            id: id.to_string(),
            content,
            store: store.clone(),
            conns: HashMap::new(),
            seen: HashMap::new(),
            saved_rev: rev,
            last_used: Instant::now(),
            next_color: 0,
        })
    }

    /// The workbook, or an error when this is another kind of document.
    pub fn sheet(&self) -> Result<&Doc, String> {
        match &self.content {
            Content::Sheet(room) => Ok(&room.doc),
            _ => Err(not_sheet()),
        }
    }

    pub fn text(&self) -> Result<&TextDoc, String> {
        match &self.content {
            Content::Text(room) => Ok(&room.doc),
            _ => Err("this document is not a text document".into()),
        }
    }

    /// The revision a client id was given, if it has been seen (here or in the log).
    pub fn rev_of(&self, cid: &str) -> Result<Option<u64>, String> {
        if let Some(rev) = self.seen.get(cid) {
            return Ok(Some(*rev));
        }
        self.store.rev_of_cid(&self.id, cid)
    }

    pub fn rev(&self) -> u64 {
        self.content.rev()
    }

    pub fn snapshot(&self) -> Vec<u8> {
        self.content.snapshot()
    }

    /// The revision of an edit sent under `cid` before: seen lately, or in
    /// the log (the room was closed since, or the edit came from a tab that
    /// was closed before it heard back).
    fn known(&self, cid: Option<&str>) -> Option<u64> {
        let cid = cid?;
        if let Some(rev) = self.seen.get(cid) {
            return Some(*rev);
        }
        match self.store.rev_of_cid(&self.id, cid) {
            Ok(rev) => rev,
            Err(e) => {
                tracing::error!(doc = %self.id, "cannot look up {cid}: {e}");
                None
            }
        }
    }

    fn remember(&mut self, cid: Option<&str>, rev: u64) {
        if let Some(cid) = cid {
            if self.seen.len() > 20_000 {
                self.seen.clear();
            }
            self.seen.insert(cid.to_string(), rev);
        }
    }

    /// Sends the author its ack and everybody else `frame`.
    fn announce(&mut self, from: Option<(&str, u64)>, ack: impl Fn() -> String, frame: String) {
        let mut dead = Vec::new();
        for (pid, conn) in &self.conns {
            let text = match from {
                Some((p, _)) if p == pid => ack(),
                _ => frame.clone(),
            };
            if conn.out.try_send(text).is_err() {
                dead.push(pid.clone());
            }
        }
        for pid in dead {
            self.leave(&pid);
        }
        if self.rev() - self.saved_rev >= SNAPSHOT_EVERY {
            self.save();
        }
    }

    /// The only way into a workbook: checks that `who` may do this, orders it,
    /// writes it down, applies it and tells everybody. `from` is the connection
    /// it came from, if it came from one; `base` is the revision it was written
    /// against, the latest when absent.
    pub fn edit_ops(&mut self, who: Author, from: Option<(&str, u64)>, cid: Option<&str>, base: Option<u64>, tx: Vec<Op>) -> Result<Sequenced, Refusal> {
        self.last_used = Instant::now();
        if let Some(rev) = self.known(cid) {
            // Sent twice (a reconnect, or a tab that took over the edits of
            // one that was closed): it already has its place, and is not
            // judged again. Its author is told where, and drops its copy once
            // its replica has reached that revision.
            if let Some((peer, id)) = from {
                self.send_to(peer, json!({"t": "reject", "id": id, "reason": "duplicate", "rev": rev}).to_string());
            }
            return Ok(Sequenced { rev, tx: vec![], changed: true });
        }
        let base = base.unwrap_or(self.rev());
        self.permit_ops(who, base, &tx)?;
        Ok(self.order_ops(who.name, from, cid, base, tx)?)
    }

    /// The same for a text document's Yjs update. Returns the revision it has
    /// (or, for one that carries nothing, the current revision).
    pub fn edit_update(&mut self, who: Author, from: Option<(&str, u64)>, cid: Option<&str>, update: &[u8]) -> Result<u64, Refusal> {
        self.last_used = Instant::now();
        if let Some(rev) = self.known(cid) {
            if let Some((peer, id)) = from {
                self.send_to(peer, json!({"t": "ack", "id": id, "rev": rev}).to_string());
            }
            return Ok(rev);
        }
        self.permit_update(who, update)?;
        Ok(self.order_update(who.name, from, cid, update)?)
    }

    fn order_ops(&mut self, author: &str, from: Option<(&str, u64)>, cid: Option<&str>, base: u64, tx: Vec<Op>) -> Result<Sequenced, SubmitError> {
        let (store, id) = (self.store.clone(), self.id.clone());
        let Content::Sheet(room) = &mut self.content else { return Err(SubmitError::Invalid(not_sheet())) };
        let seq = room.submit_with(base, tx, |rev, tx| {
            let text = serde_json::to_string(tx).map_err(|e| e.to_string())?;
            store.append(&id, rev, author, cid, &text).map(|_| ())
        })?;
        if let Some(Op::WorkbookName { name }) = seq.tx.iter().rev().find(|op| matches!(op, Op::WorkbookName { .. })) {
            let _ = self.store.rename(&self.id, name);
        }
        self.remember(cid, seq.rev);
        let from_peer = from.map(|(p, _)| p);
        let frame = json!({"t": "op", "rev": seq.rev, "tx": seq.tx, "author": from_peer, "name": author, "cid": cid}).to_string();
        let ack = || {
            let mut ack = json!({"t": "ack", "id": from.map(|f| f.1), "rev": seq.rev});
            if seq.changed {
                ack["tx"] = json!(seq.tx);
            }
            ack.to_string()
        };
        self.announce(from, ack, frame);
        Ok(seq)
    }

    fn order_update(&mut self, author: &str, from: Option<(&str, u64)>, cid: Option<&str>, update: &[u8]) -> Result<u64, TextError> {
        let (store, id) = (self.store.clone(), self.id.clone());
        let Content::Text(room) = &mut self.content else { return Err(TextError::Invalid("this document is not a text document".into())) };
        let applied = room.submit_with(update, |rev| store.append_bin(&id, rev, author, cid, update).map(|_| ()));
        let rev = match applied {
            Ok(Some(rev)) => rev,
            Ok(None) => {
                let rev = room.rev;
                if let Some((peer, id)) = from {
                    self.send_to(peer, json!({"t": "ack", "id": id, "rev": rev}).to_string());
                }
                return Ok(rev);
            }
            Err(e) => return Err(e),
        };
        self.remember(cid, rev);
        let b64 = base64::engine::general_purpose::STANDARD.encode(update);
        let frame = json!({"t": "update", "rev": rev, "u": b64, "author": from.map(|f| f.0), "name": author, "cid": cid}).to_string();
        self.announce(from, || json!({"t": "ack", "id": from.map(|f| f.1), "rev": rev}).to_string(), frame);
        Ok(rev)
    }

    /// Refuses a transaction that does more than `who` may.
    fn permit_ops(&self, who: Author, base: u64, tx: &[Op]) -> Result<(), Refusal> {
        match (who.access, &self.content) {
            (Access::Write, _) => Ok(()),
            (Access::Comment, Content::Sheet(room)) => {
                // Checked as it will be applied, after what its author has not seen.
                let rebased = room.rebase(base, tx)?;
                crate::comments::check(&room.doc, who.name, &rebased).map_err(|_| Refusal::CommentOnly)
            }
            (Access::Comment, _) => Err(Refusal::Invalid(not_sheet())),
            (Access::Read, _) => Err(Refusal::ReadOnly),
        }
    }

    /// The same for a text document's update.
    fn permit_update(&self, who: Author, update: &[u8]) -> Result<(), Refusal> {
        match (who.access, &self.content) {
            (Access::Write, _) => Ok(()),
            (Access::Comment, Content::Text(room)) => pp_office_text::access::comment_only(&room.doc, update, who.name).map_err(|e| {
                tracing::debug!("more than a comment: {e}");
                Refusal::CommentOnly
            }),
            (Access::Comment, _) => Err(Refusal::Invalid("this document is not a text document".into())),
            (Access::Read, _) => Err(Refusal::ReadOnly),
        }
    }

    fn reject(&self, out: &tmpsc::Sender<String>, id: u64, e: Refusal) {
        match e {
            Refusal::Storage(_) => tracing::error!(doc = %self.id, "{e}"),
            _ => tracing::warn!(doc = %self.id, "edit refused: {e}"),
        }
        let _ = out.try_send(json!({"t": "reject", "id": id, "reason": e.reason(), "detail": e.to_string()}).to_string());
    }

    fn send_to(&mut self, peer: &str, text: String) {
        let failed = self.conns.get(peer).is_some_and(|c| c.out.try_send(text).is_err());
        if failed {
            self.leave(peer);
        }
    }

    /// Tells everybody in the room something that is not an edit.
    pub fn notify(&mut self, text: String) {
        self.broadcast(None, text);
    }

    fn broadcast(&mut self, except: Option<&str>, text: String) {
        let mut dead = Vec::new();
        for (pid, conn) in &self.conns {
            if Some(pid.as_str()) == except {
                continue;
            }
            if conn.out.try_send(text.clone()).is_err() {
                dead.push(pid.clone());
            }
        }
        for pid in dead {
            self.leave(&pid);
        }
    }

    fn leave(&mut self, peer: &str) {
        if self.conns.remove(peer).is_some() {
            self.broadcast(None, json!({"t": "peer", "event": "leave", "peer": peer}).to_string());
        }
        self.last_used = Instant::now();
    }

    /// Writes a snapshot at the current revision.
    pub fn save(&mut self) {
        let rev = self.rev();
        if rev == self.saved_rev {
            return;
        }
        let bytes = self.snapshot();
        match self.store.save_snapshot(&self.id, rev, &bytes, None) {
            Ok(()) => self.saved_rev = rev,
            Err(e) => tracing::error!(doc = %self.id, "snapshot failed: {e}"),
        }
    }

    fn handle(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Join { user, name, access, since, out, reply } => {
                self.last_used = Instant::now();
                let rev = self.rev();
                if since > rev {
                    let _ = reply.send(Err("ahead of the server".into()));
                    return true;
                }
                let catch_up = if rev - since > MAX_CATCH_UP {
                    None
                } else if since == rev {
                    Some(vec![])
                } else {
                    let b64 = base64::engine::general_purpose::STANDARD;
                    match self.store.log(&self.id, since, MAX_CATCH_UP as u32 + 1) {
                        Ok(entries) => Some(
                            entries
                                .into_iter()
                                .map(|e| match &e.bin {
                                    Some(bin) => json!({"rev": e.rev, "u": b64.encode(bin), "cid": e.cid, "name": e.author}),
                                    None => json!({"rev": e.rev, "tx": e.tx, "cid": e.cid, "name": e.author}),
                                })
                                .collect(),
                        ),
                        Err(e) => {
                            let _ = reply.send(Err(e));
                            return true;
                        }
                    }
                };
                let peer = Peer {
                    id: uuid::Uuid::new_v4().simple().to_string()[..12].to_string(),
                    user,
                    name,
                    color: COLORS[self.next_color % COLORS.len()].to_string(),
                    can_write: access == Access::Write,
                    access,
                };
                self.next_color += 1;
                let peers: Vec<Value> = self.conns.values().map(|c| json!({"peer": c.peer, "sel": c.sel})).collect();
                self.broadcast(None, json!({"t": "peer", "event": "join", "peer": peer}).to_string());
                self.conns.insert(peer.id.clone(), Conn { peer: peer.clone(), out, sel: None });
                let _ = reply.send(Ok(Joined { peer, kind: self.content.kind(), rev, peers, catch_up }));
            }
            Msg::Leave { peer } => self.leave(&peer),
            Msg::Submit { peer, id, cid, base, tx } => {
                let Some(conn) = self.conns.get(&peer) else { return true };
                let (name, access, out) = (conn.peer.name.clone(), conn.peer.access, conn.out.clone());
                let result = self.edit_ops(Author { name: &name, access }, Some((&peer, id)), Some(&cid), Some(base), tx);
                if let Err(e) = result {
                    self.reject(&out, id, e);
                }
            }
            Msg::Update { peer, id, cid, update } => {
                let Some(conn) = self.conns.get(&peer) else { return true };
                let (name, access, out) = (conn.peer.name.clone(), conn.peer.access, conn.out.clone());
                let result = self.edit_update(Author { name: &name, access }, Some((&peer, id)), Some(&cid), &update);
                if let Err(e) = result {
                    self.reject(&out, id, e);
                }
            }
            Msg::Presence { peer, sel } => {
                if let Some(conn) = self.conns.get_mut(&peer) {
                    conn.sel = Some(sel.clone());
                    self.broadcast(Some(&peer), json!({"t": "presence", "peer": peer, "sel": sel}).to_string());
                }
            }
            Msg::Job(job) => {
                self.last_used = Instant::now();
                job(Ok(self));
            }
            Msg::Kick { user } => {
                let gone: Vec<String> = self.conns.values().filter(|c| c.peer.user == user).map(|c| c.peer.id.clone()).collect();
                for peer in gone {
                    self.leave(&peer);
                }
            }
            Msg::Close => {
                self.save();
                self.broadcast(None, json!({"t": "reload", "reason": "closed"}).to_string());
                return false;
            }
        }
        true
    }
}

pub struct Rooms {
    store: Store,
    open: Mutex<HashMap<String, mpsc::Sender<Msg>>>,
    /// Set when the server is stopping: no room is opened again, so nothing is
    /// written after the final save.
    closing: std::sync::atomic::AtomicBool,
}

impl Rooms {
    pub fn new(store: Store) -> Arc<Rooms> {
        Arc::new(Rooms { store, open: Mutex::new(HashMap::new()), closing: std::sync::atomic::AtomicBool::new(false) })
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Sends a message to a workbook's room, opening it if need be.
    pub fn send(self: &Arc<Self>, id: &str, mut msg: Msg) -> Result<(), String> {
        // A room may close between being found and being sent to; the
        // message then comes back and goes to a new room.
        for _ in 0..3 {
            let tx = self.sender(id)?;
            match tx.send(msg) {
                Ok(()) => return Ok(()),
                Err(mpsc::SendError(back)) => {
                    msg = back;
                    let mut open = self.open.lock().map_err(|_| "rooms poisoned")?;
                    open.remove(id);
                }
            }
        }
        Err("room unavailable".into())
    }

    fn sender(self: &Arc<Self>, id: &str) -> Result<mpsc::Sender<Msg>, String> {
        let mut open = self.open.lock().map_err(|_| "rooms poisoned")?;
        if self.closing.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("the server is shutting down".into());
        }
        if let Some(tx) = open.get(id) {
            return Ok(tx.clone());
        }
        if self.store.meta(id)?.is_none() {
            return Err("not found".into());
        }
        let (tx, rx) = mpsc::channel::<Msg>();
        open.insert(id.to_string(), tx.clone());
        let rooms = self.clone();
        let doc_id = id.to_string();
        std::thread::Builder::new()
            .name(format!("room-{}", &doc_id[..doc_id.len().min(8)]))
            .spawn(move || rooms.run(doc_id, rx))
            .map_err(|e| e.to_string())?;
        Ok(tx)
    }

    fn run(self: Arc<Self>, id: String, rx: mpsc::Receiver<Msg>) {
        let started = Instant::now();
        let mut state = match RoomState::load(&id, &self.store) {
            Ok(s) => s,
            Err(e) => {
                tracing::error!(doc = %id, "cannot open: {e}");
                if let Ok(mut open) = self.open.lock() {
                    open.remove(&id);
                }
                // Whoever is waiting is told.
                while let Ok(msg) = rx.try_recv() {
                    match msg {
                        Msg::Join { reply, .. } => {
                            let _ = reply.send(Err(e.clone()));
                        }
                        Msg::Job(job) => job(Err(e.clone())),
                        _ => {}
                    }
                }
                return;
            }
        };
        tracing::info!(doc = %id, rev = state.rev(), ms = started.elapsed().as_millis() as u64, "room opened");
        loop {
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(msg) => {
                    if !state.handle(msg) {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if state.conns.is_empty() && state.last_used.elapsed() > IDLE {
                        state.save();
                        // Leaves only if nothing arrived meanwhile.
                        let Ok(mut open) = self.open.lock() else { break };
                        match rx.try_recv() {
                            Ok(msg) => {
                                drop(open);
                                if !state.handle(msg) {
                                    break;
                                }
                            }
                            Err(_) => {
                                open.remove(&id);
                                tracing::info!(doc = %id, rev = state.rev(), "room closed (idle)");
                                return;
                            }
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        state.save();
        if let Ok(mut open) = self.open.lock() {
            open.remove(&id);
        }
        tracing::info!(doc = %id, rev = state.rev(), "room closed");
    }

    /// Runs `f` on the workbook's thread and waits for what it returns.
    pub async fn with<T: Send + 'static>(self: &Arc<Self>, id: &str, f: impl FnOnce(&mut RoomState) -> T + Send + 'static) -> Result<T, String> {
        let (tx, rx) = oneshot::channel();
        self.send(
            id,
            Msg::Job(Box::new(move |state| {
                let _ = tx.send(state.map(f));
            })),
        )?;
        rx.await.map_err(|_| "room closed".to_string())?
    }

    /// Like [`Rooms::with`], but only for a document that is already open:
    /// `None` otherwise, and nothing is loaded.
    pub async fn with_open<T: Send + 'static>(&self, id: &str, f: impl FnOnce(&mut RoomState) -> T + Send + 'static) -> Option<T> {
        let room = self.open.lock().ok()?.get(id).cloned()?;
        let (tx, rx) = oneshot::channel();
        let job: Job = Box::new(move |state| {
            if let Ok(state) = state {
                let _ = tx.send(f(state));
            }
        });
        room.send(Msg::Job(job)).ok()?;
        rx.await.ok()
    }

    /// Saves and closes every open room: the server is stopping.
    pub fn close_all(&self) {
        {
            // Under the lock, so no room is opened between this and the list below.
            let _open = self.open.lock();
            self.closing.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        let senders: Vec<_> = self.open.lock().map(|o| o.values().cloned().collect()).unwrap_or_default();
        for tx in &senders {
            let _ = tx.send(Msg::Close);
        }
        // Rooms take themselves off the list as they finish.
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if self.open.lock().map(|o| o.is_empty()).unwrap_or(true) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Disconnects a user from one open room, or from all of them.
    pub fn kick(&self, user: &str, doc: Option<&str>) {
        let Ok(open) = self.open.lock() else { return };
        for (id, tx) in open.iter() {
            if doc.is_none_or(|d| d == id) {
                let _ = tx.send(Msg::Kick { user: user.to_string() });
            }
        }
    }

    /// Closes one room, if it is open (the workbook was deleted or replaced).
    pub fn close(&self, id: &str) {
        if let Some(tx) = self.open.lock().ok().and_then(|o| o.get(id).cloned()) {
            let _ = tx.send(Msg::Close);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pp_office_text::Edit;

    fn open(kind: Kind) -> RoomState {
        let dir = std::env::temp_dir().join(format!("pp-office-room-{}", uuid::Uuid::new_v4().simple()));
        let store = Store::open(&dir.join("t.db"), false).unwrap();
        let snapshot = match kind {
            Kind::Sheet => Doc::new("t").unwrap().snapshot(),
            Kind::Text => TextDoc::from_markdown("hello world").snapshot(),
        };
        store.create("d", kind, "t", &snapshot).unwrap();
        RoomState::load("d", &store).unwrap()
    }

    fn by(access: Access) -> Author<'static> {
        Author { name: "Binh", access }
    }

    fn op(v: Value) -> Vec<Op> {
        vec![serde_json::from_value(v).unwrap()]
    }

    fn rename_sheet() -> Vec<Op> {
        op(json!({"t": "addSheet", "name": "Q3"}))
    }

    fn update(room: &RoomState, edit: Value) -> Vec<u8> {
        let edit: Edit = serde_json::from_value(edit).unwrap();
        pp_office_text::edit::update_for(room.text().unwrap(), &[edit], "Binh", 1, &mut || "c1".into()).unwrap().unwrap()
    }

    #[test]
    fn a_reader_changes_nothing() {
        let mut sheet = open(Kind::Sheet);
        assert_eq!(sheet.edit_ops(by(Access::Read), None, None, None, rename_sheet()), Err(Refusal::ReadOnly));
        let mut text = open(Kind::Text);
        let u = update(&text, json!({"op": "append", "markdown": "more"}));
        assert_eq!(text.edit_update(by(Access::Read), None, None, &u), Err(Refusal::ReadOnly));
        assert_eq!((sheet.rev(), text.rev()), (0, 0));
    }

    #[test]
    fn a_commenter_comments_and_nothing_else() {
        let mut sheet = open(Kind::Sheet);
        assert_eq!(sheet.edit_ops(by(Access::Comment), None, None, None, rename_sheet()), Err(Refusal::CommentOnly));
        let thread = op(json!({"t": "extra", "sheet": 1, "kind": "comment", "id": "k", "value": {"anchor": {"r": 1, "c": 1}, "items": [{"author": "Binh", "text": "?", "ts": 1}]}}));
        assert_eq!(sheet.edit_ops(by(Access::Comment), None, None, None, thread).unwrap().rev, 1);

        let mut text = open(Kind::Text);
        let u = update(&text, json!({"op": "append", "markdown": "more"}));
        assert_eq!(text.edit_update(by(Access::Comment), None, None, &u), Err(Refusal::CommentOnly));
        let u = update(&text, json!({"op": "comment", "find": "world", "text": "?"}));
        let other = Author { name: "Mallory", access: Access::Comment };
        assert_eq!(text.edit_update(other, None, None, &u), Err(Refusal::CommentOnly), "in another's name");
        assert_eq!(text.edit_update(by(Access::Comment), None, None, &u), Ok(1));
    }

    #[test]
    fn an_edit_sent_twice_is_applied_once_and_not_judged_again() {
        let mut sheet = open(Kind::Sheet);
        sheet.edit_ops(by(Access::Write), None, Some("a"), None, rename_sheet()).unwrap();
        assert_eq!(sheet.edit_ops(by(Access::Read), None, Some("a"), Some(0), rename_sheet()).unwrap().rev, 1);
        let mut text = open(Kind::Text);
        let u = update(&text, json!({"op": "append", "markdown": "more"}));
        text.edit_update(by(Access::Write), None, Some("a"), &u).unwrap();
        assert_eq!(text.edit_update(by(Access::Read), None, Some("a"), &u), Ok(1));
        assert_eq!((sheet.rev(), text.rev()), (1, 1));
    }

    #[test]
    fn an_edit_sent_again_after_the_room_was_closed_is_applied_once() {
        let mut sheet = open(Kind::Sheet);
        sheet.edit_ops(by(Access::Write), None, Some("tab:1"), None, rename_sheet()).unwrap();
        let mut again = RoomState::load("d", &sheet.store).unwrap();
        assert!(again.seen.is_empty());
        assert_eq!(again.edit_ops(by(Access::Write), None, Some("tab:1"), Some(0), rename_sheet()).unwrap().rev, 1);
        assert_eq!(again.rev(), 1);
        assert_eq!(again.edit_ops(by(Access::Write), None, Some("tab:2"), None, op(json!({"t": "addSheet", "name": "Q4"}))).unwrap().rev, 2);

        let mut text = open(Kind::Text);
        let u = update(&text, json!({"op": "append", "markdown": "more"}));
        text.edit_update(by(Access::Write), None, Some("tab:1"), &u).unwrap();
        let mut again = RoomState::load("d", &text.store).unwrap();
        assert_eq!(again.edit_update(by(Access::Write), None, Some("tab:1"), &u), Ok(1));
        assert_eq!(again.rev(), 1);
    }

    #[test]
    fn the_wrong_kind_of_edit_is_invalid() {
        let mut text = open(Kind::Text);
        assert!(matches!(text.edit_ops(by(Access::Write), None, None, None, rename_sheet()), Err(Refusal::Invalid(_))));
    }
}
