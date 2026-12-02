//! One replica and a server, step by step: names the first edit after which
//! the replica and the server differ.

use pp_office_core::{Doc, Op, Room, Session};

#[path = "gen.rs"]
mod gen;
use gen::*;

fn first_diff(a: &serde_json::Value, b: &serde_json::Value) -> String {
    let (w, g) = (serde_json::to_string_pretty(a).unwrap(), serde_json::to_string_pretty(b).unwrap());
    let (wl, gl): (Vec<&str>, Vec<&str>) = (w.lines().collect(), g.lines().collect());
    let i = wl.iter().zip(gl.iter()).position(|(x, y)| x != y).unwrap_or(wl.len().min(gl.len()).saturating_sub(1));
    let from = i.saturating_sub(14);
    format!(
        "--- server\n{}\n--- replica\n{}",
        wl[from..(i + 6).min(wl.len())].join("\n"),
        gl[from..(i + 6).min(gl.len())].join("\n")
    )
}

fn run(seed: u64, steps: usize) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let snapshot = Doc::new("test").unwrap().snapshot();
    let mut room = Room::new(Doc::from_snapshot(&snapshot).unwrap(), 0);
    let mut s = Session::new(Doc::from_snapshot(&snapshot).unwrap(), 0);
    let mut history: Vec<String> = vec![];
    for _ in 0..steps {
        let what = match rng.below(12) {
            0 => {
                let _ = s.undo();
                "undo".to_string()
            }
            1 => {
                let _ = s.redo();
                "redo".to_string()
            }
            _ => {
                let tx: Vec<Op> = random_tx(&mut rng, s.doc());
                let text = serde_json::to_string(&tx).unwrap();
                match s.local(tx) {
                    Ok(_) => text,
                    Err(e) => format!("{text} -> refused locally: {e}"),
                }
            }
        };
        history.push(what);
        while let Some(out) = s.next_to_send() {
            history.push(format!("    sent {}", serde_json::to_string(&out.tx).unwrap()));
            match room.submit(out.base, out.tx) {
                Ok(seq) => s.ack(out.id, seq.rev, seq.changed.then(|| seq.tx.clone())).map_err(|e| e.to_string())?,
                Err(e) => {
                    history.push(format!("    server refused: {e}"));
                    s.reject(out.id)
                }
            }
        }
        let (want, got) = (room.doc.dump(), s.doc().dump());
        if want != got {
            let tail = history[history.len().saturating_sub(8)..].join("\n");
            return Err(format!("seed {seed}\n{tail}\n{}", first_diff(&want, &got)));
        }
    }
    Ok(())
}

#[test]
fn replica_follows_server() {
    let seeds: u64 = std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
    let mut failures = vec![];
    for seed in 1..=seeds {
        if let Err(e) = run(seed, 150) {
            failures.push(e);
        }
    }
    if !failures.is_empty() {
        panic!("{} of {seeds} seeds failed. First:\n{}", failures.len(), failures[0]);
    }
}
