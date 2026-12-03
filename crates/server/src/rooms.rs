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

    /// Orders a transaction, writes it down, applies it and tells everybody.
    /// `from` is the connection it came from, if it came from one.
    pub fn submit(&mut self, author: &str, from: Option<(&str, u64)>, cid: Option<&str>, base: u64, tx: Vec<Op>) -> Result<Sequenced, SubmitError> {
        self.last_used = Instant::now();
        if let Some(rev) = cid.and_then(|c| self.seen.get(c)) {
            // Sent twice (a reconnect): it already has its place.
            return Ok(Sequenced { rev: *rev, tx: vec![], changed: true });
        }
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

    /// Orders a text document's update, writes it down, applies it and tells
    /// everybody. Returns the revision the update has (or, for one that
    /// carries nothing, the current revision).
    pub fn submit_text(&mut self, author: &str, from: Option<(&str, u64)>, cid: Option<&str>, update: &[u8]) -> Result<u64, TextError> {
        self.last_used = Instant::now();
        if let Some(rev) = cid.and_then(|c| self.seen.get(c)) {
            let rev = *rev;
            if let Some((peer, id)) = from {
                self.send_to(peer, json!({"t": "ack", "id": id, "rev": rev}).to_string());
            }
            return Ok(rev);
        }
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

    /// Refuses a transaction that does more than somebody with `access` may.
    pub fn permit_tx(&self, access: Access, author: &str, base: u64, tx: &[Op]) -> Result<(), SubmitError> {
        match (access, &self.content) {
            (Access::Write, _) => Ok(()),
            (Access::Comment, Content::Sheet(room)) => {
                // Checked as it will be applied, after what its author has not seen.
                let rebased = room.rebase(base, tx)?;
                crate::comments::check(&room.doc, author, &rebased).map_err(SubmitError::Invalid)
            }
            _ => Err(SubmitError::Invalid("read-only".into())),
        }
    }

    /// The same for a text document's update.
    pub fn permit_update(&self, access: Access, author: &str, update: &[u8]) -> Result<(), TextError> {
        match (access, &self.content) {
            (Access::Write, _) => Ok(()),
            (Access::Comment, Content::Text(room)) => pp_office_text::access::comment_only(&room.doc, update, author).map_err(TextError::Invalid),
            _ => Err(TextError::Invalid("read-only".into())),
        }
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
                // One already applied is acknowledged again, not judged again.
                let permitted = if self.seen.contains_key(&cid) { Ok(()) } else { self.permit_tx(access, &name, base, &tx) };
                let result = permitted.and_then(|()| self.submit(&name, Some((&peer, id)), Some(&cid), base, tx));
                if let Err(e) = result {
                    let reason = match &e {
                        SubmitError::Stale => "stale",
                        SubmitError::Invalid(_) => "invalid",
                        SubmitError::Storage(_) => "storage",
                    };
                    if matches!(e, SubmitError::Storage(_)) {
                        tracing::error!(doc = %self.id, "{e}");
                    }
                    let _ = out.try_send(json!({"t": "reject", "id": id, "reason": reason, "detail": e.to_string()}).to_string());
                }
            }
            Msg::Update { peer, id, cid, update } => {
                let Some(conn) = self.conns.get(&peer) else { return true };
                let (name, access, out) = (conn.peer.name.clone(), conn.peer.access, conn.out.clone());
                let permitted = if self.seen.contains_key(&cid) { Ok(()) } else { self.permit_update(access, &name, &update) };
                let result = permitted.and_then(|()| self.submit_text(&name, Some((&peer, id)), Some(&cid), &update));
                if let Err(e) = result {
                    let reason = match &e {
                        TextError::Invalid(_) => "invalid",
                        TextError::Storage(_) => "storage",
                    };
                    tracing::warn!(doc = %self.id, "update refused: {e}");
                    let _ = out.try_send(json!({"t": "reject", "id": id, "reason": reason, "detail": e.to_string()}).to_string());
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

    /// Closes one room, if it is open (the workbook was deleted or replaced).
    pub fn close(&self, id: &str) {
        if let Some(tx) = self.open.lock().ok().and_then(|o| o.get(id).cloned()) {
            let _ = tx.send(Msg::Close);
        }
    }
}
