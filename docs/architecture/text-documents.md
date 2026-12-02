# Text documents (Docs)

Status: server side built (D1, 2026-12-02); editor, comments, agent API and `.docx` planned. See [milestones.md](../project-pdr/milestones.md).

## Model

A text document is a **Yjs document**. Its content is the XML fragment `default`, shaped the way Tiptap's collaboration binding writes it: elements named after editor nodes (`paragraph`, `heading` with `level`, `bulletList`, `listItem`, `table`, `image`, …) holding text whose formatting attributes are the marks (`bold`, `italic`, `link`, `comment`, …).

The browser edits with Yjs (JavaScript) through Tiptap; the server holds the same state with Yrs (`crates/text`). Yjs and Yrs share the v1 binary update format, so replicas converge without the server transforming anything. Unlike workbooks, the browser does **not** run the Rust core for text documents.

## Ordering and durability

The rules are the workbook rules ([sync-and-storage.md](sync-and-storage.md)):

```
browser (Tiptap + Yjs) ─ws: {"t":"update","u":base64}─┐
                                                       ├─► room thread (TextRoom: Yrs Doc + rev) ─► SQLite
agent (HTTP/MCP, D3) ──────────────────────────────────┘
```

- Every update gets the next revision and is written to `ops.bin` **before** it is applied, acknowledged or broadcast. If the write fails nothing has changed and the author is told `storage`.
- There is no base revision and nothing to rebase: an update means the same thing whatever it follows. A client keeps unacknowledged updates and sends them again after reconnecting; the room recognises a client id (`cid`) it has seen, and applying a Yjs update twice changes nothing.
- An empty update is acknowledged with the current revision and not logged.
- Replay applies the logged updates in order; one that Yrs refuses is skipped the same way live and on replay, so both reach the same state.
- Snapshots (every 500 revisions and on close) are the whole state as one Yjs update. History, named versions and copies of a revision work as for workbooks.
- Limits: 4 MB per update. Images go in the `assets` table (D2), not inside the document.

## Joining

The client loads `GET /docs/{id}/snapshot` (header `x-rev`), then opens `ws?since=rev`. `welcome` carries `kind` and the updates logged since, each as `{"rev","u","cid","name"}`. A client more than 5000 revisions behind is told to reload.

Presence (cursor, selection) uses the existing `presence` frame and is never stored.

## Agents (D3)

Agents should not need to know Yjs. Planned surface:

- `GET /docs/{id}/content?format=markdown|blocks`: `blocks` is `[{id, type, level, markdown}]` with stable block ids.
- `POST /docs/{id}/edit`: `append`, `insert` after a block, `replace` a block, `delete` a block, `replaceText`; content as Markdown, turned into editor nodes on the server and applied as an ordinary update through the room. Requests carry an idempotency key.
- MCP tools `list_documents`, `create_document`, `read_document`, `edit_document`.

The node and mark names must stay identical between the Tiptap schema and the Rust reader and writer; a fixture test keeps them honest.

## Testing

- `crates/text/tests/sync.rs`: concurrent clients converge through the room, the log replays to the same document, a failed write changes nothing, bad and empty updates, and updates written by JavaScript Yjs (`tests/fixtures/yjs.json`, made by `web/scripts/text-fixture.ts`).
- Checked by hand on 2026-12-02 with a throwaway script: two WebSocket clients editing at once converge with the server, a repeated `cid` is not logged twice, revision views and copies work, and after `kill -9` and restart every acknowledged update is present. A copy of an existing database opened with all documents as `sheet`.
