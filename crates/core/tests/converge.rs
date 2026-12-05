//! Several replicas and a server, random edits delivered in random order:
//! when the dust settles every replica holds the server's workbook.

use std::collections::VecDeque;

use pp_office_core::{Doc, Op, Outgoing, Room, Session, SubmitError};

#[path = "gen.rs"]
mod gen;
use gen::*;

enum Msg {
    Ack { id: u64, rev: u64, tx: Option<Vec<Op>> },
    Remote { rev: u64, tx: Vec<Op> },
    Reject { id: u64 },
}

struct Client {
    session: Session,
    inbox: VecDeque<Msg>,
    outbox: VecDeque<Outgoing>,
}

fn run(seed: u64, clients: usize, steps: usize) {
    let mut rng = Rng::new(seed);
    let base = Doc::new("test").unwrap();
    let snapshot = base.snapshot();
    let mut room = Room::new(Doc::from_snapshot(&snapshot).unwrap(), 0);
    let mut cs: Vec<Client> = (0..clients)
        .map(|_| Client { session: Session::new(Doc::from_snapshot(&snapshot).unwrap(), 0), inbox: VecDeque::new(), outbox: VecDeque::new() })
        .collect();

    let server_step = |room: &mut Room, cs: &mut Vec<Client>, k: usize| {
        let Some(out) = cs[k].outbox.pop_front() else { return };
        match room.submit(out.base, out.tx) {
            Ok(seq) => {
                for (i, c) in cs.iter_mut().enumerate() {
                    if i == k {
                        c.inbox.push_back(Msg::Ack { id: out.id, rev: seq.rev, tx: seq.changed.then(|| seq.tx.clone()) });
                    } else {
                        c.inbox.push_back(Msg::Remote { rev: seq.rev, tx: seq.tx.clone() });
                    }
                }
            }
            Err(SubmitError::Invalid(_)) => cs[k].inbox.push_back(Msg::Reject { id: out.id }),
            Err(e) => panic!("seed {seed}: {e}"),
        }
    };
    let client_step = |c: &mut Client| {
        let Some(msg) = c.inbox.pop_front() else { return };
        match msg {
            Msg::Ack { id, rev, tx } => c.session.ack(id, rev, tx).unwrap(),
            Msg::Remote { rev, tx } => c.session.remote(rev, &tx).unwrap(),
            Msg::Reject { id } => c.session.reject(id),
        }
        if let Some(out) = c.session.next_to_send() {
            c.outbox.push_back(out);
        }
    };

    for _ in 0..steps {
        let k = rng.below(clients as u64) as usize;
        match rng.below(10) {
            0..=3 => {
                let c = &mut cs[k];
                match rng.below(12) {
                    0 => {
                        let _ = c.session.undo();
                    }
                    1 => {
                        let _ = c.session.redo();
                    }
                    _ => {
                        let tx = random_tx(&mut rng, c.session.doc());
                        let _ = c.session.local(tx);
                    }
                }
                if let Some(out) = c.session.next_to_send() {
                    c.outbox.push_back(out);
                }
            }
            4..=6 => server_step(&mut room, &mut cs, k),
            _ => client_step(&mut cs[k]),
        }
    }
    // Let everything arrive.
    loop {
        let mut busy = false;
        for k in 0..clients {
            if !cs[k].outbox.is_empty() {
                server_step(&mut room, &mut cs, k);
                busy = true;
            }
        }
        for c in cs.iter_mut() {
            if !c.inbox.is_empty() {
                client_step(c);
                busy = true;
            }
            if let Some(out) = c.session.next_to_send() {
                c.outbox.push_back(out);
                busy = true;
            }
        }
        if !busy {
            break;
        }
    }
    let want = room.doc.dump();
    for (i, c) in cs.iter().enumerate() {
        assert_eq!(c.session.pending_count(), 0);
        assert_eq!(c.session.rev(), room.rev, "seed {seed}: client {i} revision");
        let got = c.session.doc().dump();
        if got != want {
            let (w, g) = (serde_json::to_string_pretty(&want).unwrap(), serde_json::to_string_pretty(&got).unwrap());
            let diff: Vec<String> = w
                .lines()
                .zip(g.lines())
                .filter(|(a, b)| a != b)
                .take(12)
                .map(|(a, b)| format!("  server: {a}\n  client: {b}"))
                .collect();
            panic!("seed {seed}: client {i} differs from the server at revision {}\n{}", room.rev, diff.join("\n"));
        }
    }
    // A fresh replica built from a snapshot matches too.
    let again = Doc::from_snapshot(&room.doc.snapshot()).unwrap();
    assert_eq!(again.dump(), want, "seed {seed}: snapshot round trip");
}

#[test]
fn replicas_converge() {
    let seeds: u64 = std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    for seed in 1..=seeds {
        run(seed, 3, 160);
    }
}

#[test]
fn one_replica_alone() {
    for seed in 1..=10 {
        run(seed, 1, 120);
    }
}

#[test]
fn seeds_that_once_differed() {
    // Formulas and merges under merged cells, met when taking edits back.
    for seed in [67, 436, 963, 1251, 2650] {
        run(seed, 3, 160);
    }
}

/// A rebased undo can write a cell outside the rectangles it clears; taking it
/// out again has to bring that cell back too.
#[test]
fn a_restore_is_taken_back_whole() {
    let mut doc = Doc::new("t").unwrap();
    let ops = |v: serde_json::Value| -> Vec<Op> { serde_json::from_value(v).unwrap() };
    let sheet = doc.sheet_ids()[0];
    doc.apply(&ops(serde_json::json!([{"t": "style", "sheet": sheet, "rect": {"r1": 6, "c1": 5, "r2": 6, "c2": 5}, "path": "fill.color", "value": "#00FF00"}]))).unwrap();
    let before = doc.dump();
    let receipt = doc.apply(&ops(serde_json::json!([{"t": "restore", "sheet": sheet, "rects": [{"r1": 6, "c1": 3, "r2": 6, "c2": 4}], "cells": [{"r": 6, "c": 5}]}]))).unwrap();
    doc.revert(receipt);
    assert_eq!(doc.dump(), before);
}
