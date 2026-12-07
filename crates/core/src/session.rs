//! One replica of a workbook being edited: a browser tab, or an agent that
//! keeps a workbook open.
//!
//! The replica shows the server's workbook plus its own edits that the server
//! has not ordered yet. When somebody else's transaction arrives, its own
//! pending edits are taken out, the transaction is applied, and the pending
//! edits are carried over it and put back. So what a replica has confirmed is
//! always exactly the server's log, in the server's order.

use crate::doc::{Doc, Receipt};
use crate::ops::{Op, OpError};
use crate::transform::xform;

struct Pending {
    id: u64,
    tx: Vec<Op>,
    /// What was sent, when it has been sent.
    sent: Option<Vec<Op>>,
    /// `None` when the transaction could not be put back after a rebase.
    receipt: Option<Receipt>,
}

struct HistoryEntry {
    /// The pending transaction this entry undoes or redoes.
    id: u64,
    tx: Vec<Op>,
}

pub struct Session {
    doc: Doc,
    rev: u64,
    pending: Vec<Pending>,
    undo: Vec<HistoryEntry>,
    redo: Vec<HistoryEntry>,
    next_id: u64,
}

/// A transaction to send to the server.
#[derive(Debug, Clone, PartialEq)]
pub struct Outgoing {
    pub id: u64,
    pub base: u64,
    pub tx: Vec<Op>,
}

#[derive(thiserror::Error, Debug, Clone, PartialEq)]
pub enum SyncError {
    /// The replica no longer matches the server and must load the workbook again.
    #[error("out of sync: {0}")]
    OutOfSync(String),
}

const MAX_HISTORY: usize = 200;

impl Session {
    pub fn new(doc: Doc, rev: u64) -> Session {
        Session { doc, rev, pending: vec![], undo: vec![], redo: vec![], next_id: 1 }
    }

    pub fn doc(&self) -> &Doc {
        &self.doc
    }
    pub fn rev(&self) -> u64 {
        self.rev
    }
    /// The id of the oldest transaction the server has not ordered yet.
    pub fn first_pending(&self) -> Option<u64> {
        self.pending.first().map(|p| p.id)
    }
    /// Read access that needs the engine's own selection (the clipboard).
    pub fn doc_mut(&mut self) -> &mut Doc {
        &mut self.doc
    }
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
    /// The edits made here that the server has not confirmed, oldest first.
    pub fn pending_txs(&self) -> Vec<Vec<Op>> {
        self.pending.iter().map(|p| p.tx.clone()).collect()
    }
    /// The same with each one's id, so a replica that takes them over can
    /// send them under the ids the server may already know.
    pub fn pending_entries(&self) -> Vec<(u64, Vec<Op>)> {
        self.pending.iter().map(|p| (p.id, p.tx.clone())).collect()
    }
    /// The id the next edit made here will get.
    pub fn next_id(&self) -> u64 {
        self.next_id
    }
    /// Makes the next edit's id at least `id`: ids are never given twice,
    /// also across replicas that carry on one another's edits.
    pub fn skip_to(&mut self, id: u64) {
        self.next_id = self.next_id.max(id);
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn push_pending(&mut self, tx: Vec<Op>, receipt: Receipt) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.pending.push(Pending { id, tx, sent: None, receipt: Some(receipt) });
        id
    }

    /// An edit made here: shown at once, sent when its turn comes.
    pub fn local(&mut self, tx: Vec<Op>) -> Result<u64, OpError> {
        let (receipt, inverse) = self.doc.apply_with_inverse(&tx)?;
        let id = self.push_pending(tx, receipt);
        match inverse {
            Some(inv) => {
                self.undo.push(HistoryEntry { id, tx: inv });
                if self.undo.len() > MAX_HISTORY {
                    self.undo.remove(0);
                }
            }
            // What cannot be undone ends the history: undoing past it would
            // put back edits around a change that stays.
            None => self.undo.clear(),
        }
        self.redo.clear();
        Ok(id)
    }

    pub fn undo(&mut self) -> Result<Option<u64>, OpError> {
        let Some(entry) = self.undo.pop() else { return Ok(None) };
        if entry.tx.is_empty() {
            return Ok(None);
        }
        let (receipt, inverse) = self.doc.apply_with_inverse(&entry.tx)?;
        let id = self.push_pending(entry.tx, receipt);
        if let Some(inv) = inverse {
            self.redo.push(HistoryEntry { id, tx: inv });
        }
        Ok(Some(id))
    }

    pub fn redo(&mut self) -> Result<Option<u64>, OpError> {
        let Some(entry) = self.redo.pop() else { return Ok(None) };
        if entry.tx.is_empty() {
            return Ok(None);
        }
        let (receipt, inverse) = self.doc.apply_with_inverse(&entry.tx)?;
        let id = self.push_pending(entry.tx, receipt);
        if let Some(inv) = inverse {
            self.undo.push(HistoryEntry { id, tx: inv });
        }
        Ok(Some(id))
    }

    /// The next transaction to send, if none is on its way. One at a time: the
    /// server then never meets a transaction written against edits of its own
    /// author that it has not ordered.
    pub fn next_to_send(&mut self) -> Option<Outgoing> {
        let first = self.pending.first_mut()?;
        if first.sent.is_some() {
            return None;
        }
        first.sent = Some(first.tx.clone());
        Some(Outgoing { id: first.id, base: self.rev, tx: first.tx.clone() })
    }

    /// After a reconnect nothing is on its way any more: what was is sent again.
    pub fn connection_reset(&mut self) {
        for p in &mut self.pending {
            p.sent = None;
        }
    }

    fn take_out_pending(&mut self) {
        for p in self.pending.iter_mut().rev() {
            if let Some(receipt) = p.receipt.take() {
                self.doc.revert(receipt);
            }
        }
    }

    fn put_back_pending(&mut self) {
        for p in self.pending.iter_mut() {
            p.receipt = self.doc.apply(&p.tx).ok();
        }
    }

    /// Somebody else's transaction, in the server's order.
    pub fn remote(&mut self, rev: u64, tx: &[Op]) -> Result<(), SyncError> {
        if rev != self.rev + 1 {
            return Err(SyncError::OutOfSync(format!("at {} got {}", self.rev, rev)));
        }
        self.take_out_pending();
        if let Err(e) = self.doc.apply(tx) {
            return Err(SyncError::OutOfSync(format!("cannot apply revision {rev}: {e}")));
        }
        self.rev = rev;
        // Carry each pending transaction over the remote one, and the remote
        // one over each of them for the ones that follow.
        let mut over = tx.to_vec();
        for p in self.pending.iter_mut() {
            let (mine, theirs) = xform(&p.tx, &over, true);
            p.tx = mine;
            over = theirs;
        }
        for entry in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            entry.tx = xform(&entry.tx, &over, true).0;
        }
        self.put_back_pending();
        Ok(())
    }

    /// The server ordered our transaction `id` as revision `rev`. `tx` is what
    /// it applied when that differs from what was sent.
    pub fn ack(&mut self, id: u64, rev: u64, tx: Option<Vec<Op>>) -> Result<(), SyncError> {
        if rev != self.rev + 1 {
            return Err(SyncError::OutOfSync(format!("at {} acked {}", self.rev, rev)));
        }
        let Some(first) = self.pending.first() else {
            return Err(SyncError::OutOfSync("ack with nothing pending".into()));
        };
        if first.id != id {
            return Err(SyncError::OutOfSync(format!("ack for {id}, expected {}", first.id)));
        }
        let applied = tx.or_else(|| first.sent.clone()).unwrap_or_else(|| first.tx.clone());
        if first.receipt.is_some() && applied == first.tx {
            self.pending.remove(0);
            self.rev = rev;
            return Ok(());
        }
        // The server applied something else than what is shown here.
        self.take_out_pending();
        self.pending.remove(0);
        if let Err(e) = self.doc.apply(&applied) {
            return Err(SyncError::OutOfSync(format!("cannot apply revision {rev}: {e}")));
        }
        self.rev = rev;
        self.put_back_pending();
        Ok(())
    }

    /// The server refused our transaction `id`: it never happened.
    pub fn reject(&mut self, id: u64) {
        self.take_out_pending();
        self.pending.retain(|p| p.id != id);
        self.undo.retain(|e| e.id != id);
        self.redo.retain(|e| e.id != id);
        self.put_back_pending();
    }
}
