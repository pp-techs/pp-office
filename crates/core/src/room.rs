//! The server's side of a workbook being edited: one order for everybody.

use std::collections::VecDeque;

use crate::doc::Doc;
use crate::ops::{Op, OpError};
use crate::transform::transform_tx;

/// How many sequenced transactions are kept to carry late ones over.
const TAIL: usize = 2000;

pub struct Room {
    pub doc: Doc,
    /// The number of transactions applied since the workbook was created.
    pub rev: u64,
    tail: VecDeque<(u64, Vec<Op>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sequenced {
    pub rev: u64,
    /// The transaction as it was applied, after being carried over the ones
    /// its author had not seen.
    pub tx: Vec<Op>,
    /// Whether that differs from what was submitted.
    pub changed: bool,
}

#[derive(thiserror::Error, Debug, Clone, PartialEq)]
pub enum SubmitError {
    /// The author is too far behind (or ahead): it must load the workbook again.
    #[error("stale")]
    Stale,
    #[error("{0}")]
    Invalid(String),
    /// The transaction could not be written down, so it did not happen.
    #[error("storage: {0}")]
    Storage(String),
}

impl Room {
    pub fn new(doc: Doc, rev: u64) -> Room {
        Room { doc, rev, tail: VecDeque::new() }
    }

    /// Carries a transaction written against revision `base` over everything
    /// sequenced since, without applying it.
    pub fn rebase(&self, base: u64, tx: &[Op]) -> Result<Vec<Op>, SubmitError> {
        if base > self.rev {
            return Err(SubmitError::Stale);
        }
        if base == self.rev {
            return Ok(tx.to_vec());
        }
        match self.tail.front() {
            Some((first, _)) if *first <= base + 1 => {}
            _ => return Err(SubmitError::Stale),
        }
        let mut out = tx.to_vec();
        for (rev, entry) in &self.tail {
            if *rev > base {
                out = transform_tx(&out, entry);
            }
        }
        Ok(out)
    }

    /// Gives a transaction its place in the order and applies it.
    pub fn submit(&mut self, base: u64, tx: Vec<Op>) -> Result<Sequenced, SubmitError> {
        self.submit_with(base, tx, |_, _| Ok(()))
    }

    /// Like [`Room::submit`], and hands the transaction to `persist` before it
    /// counts: if `persist` fails the transaction is taken back out and the
    /// room is as if it had never been submitted.
    pub fn submit_with(
        &mut self,
        base: u64,
        tx: Vec<Op>,
        persist: impl FnOnce(u64, &[Op]) -> Result<(), String>,
    ) -> Result<Sequenced, SubmitError> {
        let rebased = self.rebase(base, &tx)?;
        let receipt = match self.doc.apply(&rebased) {
            Ok(receipt) => receipt,
            Err(OpError::Invalid(m)) => return Err(SubmitError::Invalid(m)),
        };
        if let Err(e) = persist(self.rev + 1, &rebased) {
            self.doc.revert(receipt);
            return Err(SubmitError::Storage(e));
        }
        self.rev += 1;
        let changed = rebased != tx;
        self.tail.push_back((self.rev, rebased.clone()));
        while self.tail.len() > TAIL {
            self.tail.pop_front();
        }
        Ok(Sequenced { rev: self.rev, tx: rebased, changed })
    }

    /// Applies a transaction that already has its place: replaying a log.
    pub fn replay(&mut self, rev: u64, tx: &[Op]) -> Result<(), String> {
        if rev != self.rev + 1 {
            return Err(format!("log gap: at {} got {}", self.rev, rev));
        }
        // A logged transaction applied once; if the engine now refuses it the
        // log is kept in order by treating it as empty.
        let _ = self.doc.apply(tx);
        self.rev = rev;
        self.tail.push_back((rev, tx.to_vec()));
        while self.tail.len() > TAIL {
            self.tail.pop_front();
        }
        Ok(())
    }
}
