//! Open workbooks. Each one lives on a thread of its own, which is the only
//! thing that touches it: sockets and HTTP handlers send it messages.

use std::collections::HashMap;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pp_office_core::{Doc, Op, Room, Sequenced, SubmitError};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::{mpsc as tmpsc, oneshot};

use crate::store::Store;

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
}

struct Conn {
    peer: Peer,
    out: tmpsc::Sender<String>,
    sel: Option<Value>,
}

pub struct Joined {
    pub peer: Peer,
    pub rev: u64,
    pub peers: Vec<Value>,
    /// The transactions the client has not seen, or `None` when it is too
    /// far behind and must load the workbook again.
    pub catch_up: Option<Vec<Value>>,
}

type Job = Box<dyn FnOnce(Result<&mut RoomState, String>) + Send>;

pub enum Msg {
    Join { user: String, name: String, can_write: bool, since: u64, out: tmpsc::Sender<String>, reply: oneshot::Sender<Result<Joined, String>> },
    Leave { peer: String },
    Submit { peer: String, id: u64, cid: String, base: u64, tx: Vec<Op> },
    Presence { peer: String, sel: Value },
    /// Runs on the room's thread with the workbook in hand.
    Job(Job),
    /// Saves and closes the room.
    Close,
}

pub struct RoomState {
    pub id: String,
    pub room: Room,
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
        let (rev, bytes) = store.snapshot(id, None)?.ok_or("workbook has no snapshot")?;
        let doc = Doc::from_snapshot(&bytes)?;
        let mut room = Room::new(doc, rev);
        let mut after = rev;
        loop {
            let entries = store.log(id, after, 2000)?;
            if entries.is_empty() {
                break;
            }
            for entry in &entries {
                let tx: Vec<Op> = serde_json::from_value(entry.tx.clone()).unwrap_or_default();
                room.replay(entry.rev, &tx)?;
                after = entry.rev;
            }
        }
        Ok(RoomState {
            id: id.to_string(),
            room,
            store: store.clone(),
            conns: HashMap::new(),
            seen: HashMap::new(),
            saved_rev: rev,
            last_used: Instant::now(),
            next_color: 0,
        })
    }

    pub fn doc(&self) -> &Doc {
        &self.room.doc
    }

    pub fn rev(&self) -> u64 {
        self.room.rev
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
        let seq = self.room.submit_with(base, tx, |rev, tx| {
            let text = serde_json::to_string(tx).map_err(|e| e.to_string())?;
            store.append(&id, rev, author, cid, &text).map(|_| ())
        })?;
        if let Some(Op::WorkbookName { name }) = seq.tx.iter().rev().find(|op| matches!(op, Op::WorkbookName { .. })) {
            let _ = self.store.rename(&self.id, name);
        }
        if let Some(cid) = cid {
            if self.seen.len() > 20_000 {
                self.seen.clear();
            }
            self.seen.insert(cid.to_string(), seq.rev);
        }
        let from_peer = from.map(|(p, _)| p);
        let frame = json!({"t": "op", "rev": seq.rev, "tx": seq.tx, "author": from_peer, "name": author, "cid": cid}).to_string();
        let mut dead = Vec::new();
        for (pid, conn) in &self.conns {
            let text = match from {
                Some((p, id)) if p == pid => {
                    let mut ack = json!({"t": "ack", "id": id, "rev": seq.rev});
                    if seq.changed {
                        ack["tx"] = json!(seq.tx);
                    }
                    ack.to_string()
                }
                _ => frame.clone(),
            };
            if conn.out.try_send(text).is_err() {
                dead.push(pid.clone());
            }
        }
        for pid in dead {
            self.leave(&pid);
        }
        if self.room.rev - self.saved_rev >= SNAPSHOT_EVERY {
            self.save();
        }
        Ok(seq)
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
        if self.room.rev == self.saved_rev {
            return;
        }
        let bytes = self.room.doc.snapshot();
        match self.store.save_snapshot(&self.id, self.room.rev, &bytes, None) {
            Ok(()) => self.saved_rev = self.room.rev,
            Err(e) => tracing::error!(doc = %self.id, "snapshot failed: {e}"),
        }
    }

    fn handle(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Join { user, name, can_write, since, out, reply } => {
                self.last_used = Instant::now();
                if since > self.room.rev {
                    let _ = reply.send(Err("ahead of the server".into()));
                    return true;
                }
                let catch_up = if self.room.rev - since > MAX_CATCH_UP {
                    None
                } else if since == self.room.rev {
                    Some(vec![])
                } else {
                    match self.store.log(&self.id, since, MAX_CATCH_UP as u32 + 1) {
                        Ok(entries) => Some(entries.into_iter().map(|e| json!({"rev": e.rev, "tx": e.tx, "cid": e.cid, "name": e.author})).collect()),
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
                    can_write,
                };
                self.next_color += 1;
                let peers: Vec<Value> = self.conns.values().map(|c| json!({"peer": c.peer, "sel": c.sel})).collect();
                self.broadcast(None, json!({"t": "peer", "event": "join", "peer": peer}).to_string());
                self.conns.insert(peer.id.clone(), Conn { peer: peer.clone(), out, sel: None });
                let _ = reply.send(Ok(Joined { peer, rev: self.room.rev, peers, catch_up }));
            }
            Msg::Leave { peer } => self.leave(&peer),
            Msg::Submit { peer, id, cid, base, tx } => {
                let Some(conn) = self.conns.get(&peer) else { return true };
                let (name, can_write, out) = (conn.peer.name.clone(), conn.peer.can_write, conn.out.clone());
                let result = if can_write {
                    self.submit(&name, Some((&peer, id)), Some(&cid), base, tx)
                } else {
                    Err(SubmitError::Invalid("read-only".into()))
                };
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
