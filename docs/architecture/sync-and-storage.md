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

Objects the spreadsheet engine does not model (`filter`, `validation`, `comment`, `chart`, `image`, `table`) are keyed JSON written with `Op::Extra`. A top-level `rect` or `anchor` in the value moves with inserted and removed rows and columns.

Workbook settings are extras on sheet 0 of kind `settings`. `numberLocale` (`"vi"`, or absent for `en`) is how numbers are shown and read from text inside formulas; `Doc` hands it to the engine after every transaction and on loading a snapshot, so the server and every browser compute the same values. It lives in the extras rather than in the engine's workbook, whose snapshot encoding is positional.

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
- An edit is sent under a client id (`cid`, `<client>:<n>`). The room looks each one up, first among recent ones and then in the log (indexed), so an edit sent twice is applied once, also after the room was closed or by another tab. A workbook edit already in the log is answered `reject` `duplicate` with its revision; a text update is acknowledged again.
- A `storage` refusal changes nothing on the server; the client keeps the edit and reconnects with backoff (1 s doubling to 30 s), which sends it again.

## Unconfirmed edits in the browser

- Each open replica keeps its unconfirmed edits in `localStorage` (`web/src/outbox.ts`), rewritten whenever they change: for a workbook its pending transactions with their ids, the revision they apply on and the next id; for a text document its unacknowledged updates with their `cid`s. Text typed within the last 40 ms is saved when the page hides.
- A box belongs to its tab while the tab holds its Web Lock (or, without Web Locks, until `pagehide` or three minutes of silence). Opening the document takes over the boxes of tabs that are gone: a workbook replays each in a hidden replica under the old client id, from the snapshot at the box's revision (the latest if that fails), so the catch-up or a `duplicate` settles what the server already had; a text document merges the updates and sends them under their old `cid`s. The page says how many were saved.
- The workbook keeps its client id and the ids of pending edits when it loads the workbook again (`stale`), so a rescued edit the server already has is not applied twice.
- Both editors warn before the tab closes with unconfirmed edits; Sheets also while a cell is being typed in.
- Boxes stay only in the browser and origin that wrote them (inside a frame, browsers keep a separate store per embedding site). Unclaimed boxes are dropped after 30 days. Storage full or blocked: edits are kept in memory only, as before.
- Deleting a workbook is a soft delete (`docs.deleted_at`).

## Undo

Undo is per client session (200 entries, not persisted). It sends the inverse transaction like any other edit. Region edits are undone by restoring captured cells (`Op::Restore`), structural edits by the engine's diffs plus restored formulas. Deleting a sheet cannot be undone and clears the undo history.

## Formula engine

IronCalc, vendored (`vendor/ironcalc_base`). Every applied transaction recalculates the whole workbook. Snapshots use the engine's binary format, so an engine upgrade needs a migration path.
