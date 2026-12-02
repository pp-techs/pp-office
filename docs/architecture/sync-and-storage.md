# Sync and storage

## The source of truth

A workbook is a **snapshot plus an ordered log of transactions** in SQLite. `.xlsx` and `.csv` are only imports and exports. Nothing is locked; people and agents send the same operations.

```
browser (wasm replica) ─ws─┐
                           ├─► room (one thread per open workbook) ─► SQLite
agent / host (HTTP, MCP) ──┘        orders, applies, persists, broadcasts
```

## Operations

`Op` (`crates/core/src/ops.rs`) is one edit; a transaction is a `Vec<Op>` applied atomically. Rows and columns are 1-based. Sheets are addressed by stable numeric id, never by position. The same `Doc` code applies operations on the server and in the browser.

Objects the spreadsheet engine does not model (`filter`, `validation`, `comment`, `chart`, `image`) are keyed JSON written with `Op::Extra`. A top-level `rect` or `anchor` in the value moves with inserted and removed rows and columns.

## Ordering and concurrency

- The server (`Room`) gives every transaction a revision. A transaction written against an older revision is transformed over what happened since (`transform.rs`). Only row and column insertion and removal move coordinates; everything else applies in order, so the later write wins.
- The client (`Session`) applies edits at once and keeps one transaction in flight. When a remote transaction arrives it takes its pending edits out, applies the remote one, and puts the pending edits back transformed.
- A client more than 2000 transactions behind the server's in-memory tail is `stale`; one more than 5000 behind on reconnect reloads the workbook.
- Presence (cursor, selection) is broadcast and never stored.

## Durability

- A transaction is committed (WAL, `synchronous=FULL`) **before** it is acknowledged. If the write fails, it is reverted in memory.
- A snapshot is taken every 500 transactions and when a room closes (idle for 120 s, or shutdown). Revision 0, named versions and the three latest unnamed snapshots are kept. The log is never trimmed: it is the version history.
- Viewing an old revision loads the nearest earlier snapshot and replays the log.
- One server per data directory, enforced by a lock file.
- Deleting a workbook is a soft delete (`docs.deleted_at`).

## Undo

Undo is per client session (200 entries, not persisted). It sends the inverse transaction like any other edit. Region edits are undone by restoring captured cells (`Op::Restore`), structural edits by the engine's diffs plus restored formulas. Deleting a sheet cannot be undone and clears the undo history.

## Formula engine

IronCalc, vendored (`vendor/ironcalc_base`). Every applied transaction recalculates the whole workbook. Snapshots use the engine's binary format, so an engine upgrade needs a migration path.
