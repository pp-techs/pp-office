#![allow(dead_code)]
//! Random edits for the replica tests.

use pp_office_core::ops::*;
use pp_office_core::{Doc, Op, Rect};
use serde_json::json;

pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    pub fn range(&mut self, a: i32, b: i32) -> i32 {
        a + self.below((b - a + 1) as u64) as i32
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

pub fn rect(rng: &mut Rng) -> Rect {
    let r1 = rng.range(1, 10);
    let c1 = rng.range(1, 6);
    Rect::new(r1, c1, r1 + rng.range(0, 3), c1 + rng.range(0, 2))
}

pub fn random_tx(rng: &mut Rng, doc: &Doc) -> Vec<Op> {
    let ids = doc.sheet_ids();
    let sheet = *rng.pick(&ids);
    let inputs = ["1", "2.5", "hello", "=A1+1", "=SUM(A1:B3)", "", "100%", "2024-01-05", "TRUE", "=B2*C3", "x y", "007", "=ROW()"];
    let op = match rng.below(28) {
        0..=7 => {
            let n = rng.range(1, 3);
            let cells = (0..n).map(|_| (rng.range(1, 12), rng.range(1, 7), rng.pick(&inputs).to_string())).collect();
            Op::Input { sheet, cells }
        }
        8 => Op::Cells {
            sheet,
            cells: vec![CellWrite { r: rng.range(1, 12), c: rng.range(1, 7), v: Some(json!("42")), ..Default::default() }],
        },
        9 => Op::Clear { sheet, rect: rect(rng), what: *rng.pick(&[ClearWhat::Contents, ClearWhat::All, ClearWhat::Formats]) },
        10 => Op::Style { sheet, rect: rect(rng), path: "font.b".into(), value: "true".into() },
        11 => Op::Style { sheet, rect: rect(rng), path: "fill.color".into(), value: rng.pick(&["#FF0000", "#00FF00", ""]).to_string() },
        12 => Op::Border { sheet, rect: rect(rng), kind: rng.pick(&["All", "Outer", "None", "Top"]).to_string(), style: "thin".into(), color: "#000000".into() },
        13 => Op::InsertRows { sheet, at: rng.range(1, 10), n: rng.range(1, 2) },
        14 => Op::DeleteRows { sheet, at: rng.range(1, 10), n: rng.range(1, 2) },
        15 => Op::InsertCols { sheet, at: rng.range(1, 6), n: 1 },
        16 => Op::DeleteCols { sheet, at: rng.range(1, 6), n: 1 },
        17 => Op::RowHeight { sheet, from: rng.range(1, 5), to: rng.range(5, 8), height: 40.0 },
        18 => Op::Merge { sheet, rect: rect(rng), mode: MergeMode::All },
        19 => Op::Unmerge { sheet, rect: rect(rng) },
        20 => {
            let r = rect(rng);
            Op::Sort { sheet, rect: r, keys: vec![SortKey { col: r.c1, desc: rng.below(2) == 0 }] }
        }
        21 => match rng.below(4) {
            0 => Op::AddSheet { name: None },
            1 => Op::RenameSheet { sheet, name: format!("S{}", rng.below(1000)) },
            2 if ids.len() > 1 => Op::DeleteSheet { sheet },
            _ => Op::MoveSheet { sheet, to: rng.below(ids.len() as u64) as u32 },
        },
        22 => Op::Extra { sheet, kind: "note".into(), id: format!("n{}", rng.below(4)), value: Some(json!({"anchor": {"r": rng.range(1, 10), "c": rng.range(1, 6)}, "text": "hi"})) },
        23 => {
            let r = rect(rng);
            Op::Autofill { sheet, rect: r, to: r.r2 + rng.range(1, 3), axis: Axis::Rows }
        }
        26 | 27 => {
            let (at, n) = (rng.range(1, 6), rng.range(1, 2));
            // Anywhere but inside the block.
            let to = if at > 1 && rng.below(2) == 0 { rng.range(1, at - 1) } else { at + n + rng.range(1, 3) };
            if rng.below(2) == 0 { Op::MoveRows { sheet, at, n, to } } else { Op::MoveCols { sheet, at, n, to } }
        }
        24 => Op::ColWidth { sheet, from: rng.range(1, 3), to: rng.range(3, 5), width: 120.0 },
        _ => Op::Freeze { sheet, rows: Some(rng.range(0, 2)), cols: None },
    };
    vec![op]
}

