# Text documents (Docs)

Status: D1–D4 built (2026-12-02): server, collaborative editor, comments, history, agent API and `.docx`. See [milestones.md](../project-pdr/milestones.md).

## Model

A text document is a **Yjs document**. Its content is the XML fragment `default`, shaped the way Tiptap's collaboration binding (`@tiptap/y-tiptap`) writes it:

- one element per editor node, named after it (`paragraph`, `heading`, `bulletList`, `orderedList`, `taskList`, `listItem`, `taskItem`, `blockquote`, `codeBlock`, `horizontalRule`, `image`, `table`, `tableRow`, `tableHeader`, `tableCell`, `hardBreak`), with node attributes as element attributes holding JSON values (`level` stays a number);
- text as `XmlText` whose formatting attributes are the marks: `bold: {}`, `italic`, `underline`, `strike`, `code`, `link: {href}`, `textStyle: {color}`, `highlight: {color}`, `comment: {id}`. Two overlapping marks of one type get a `--hash` suffix, which the reader strips.

The browser edits with Yjs (JavaScript) through Tiptap; the server holds the same state with Yrs (`crates/text`). Yjs and Yrs share the v1 binary update format, so replicas converge without the server transforming anything. Unlike workbooks, the browser does **not** run the Rust core for text documents.

`crates/text/src/model.rs` is the plain Rust view of a document (`Block`, `Inline`, `Marks`) that Markdown, HTML and `.docx` go through. `yjs.rs` reads and writes it. The browser's binding **deletes** content that does not fit the editor schema, so `model::normalize` runs before anything is written: a list item starts with a paragraph, a table cell holds at least one block and no table, a quote is not empty, a heading level is 1–6.

## Ordering and durability

The rules are the workbook rules ([sync-and-storage.md](sync-and-storage.md)):

```
browser (Tiptap + Yjs) ─ws: {"t":"update","u":base64}─┐
                                                       ├─► room thread (TextRoom: Yrs Doc + rev) ─► SQLite
agent (HTTP / MCP edits, imports) ─────────────────────┘
```

- Every update gets the next revision and is written to `ops.bin` **before** it is applied, acknowledged or broadcast. If the write fails nothing has changed and the author is told `storage`.
- There is no base revision and nothing to rebase: an update means the same thing whatever it follows. A client keeps unacknowledged updates and sends them again after reconnecting; the room recognises a client id (`cid`) it has seen, and applying a Yjs update twice changes nothing.
- An empty update is acknowledged with the current revision and not logged.
- Replay applies the logged updates in order; one that Yrs refuses is skipped the same way live and on replay, so both reach the same state.
- Snapshots (every 500 revisions and on close) are the whole state as one Yjs update. History, named versions and copies of a revision work as for workbooks; a copy takes the original's images.
- Limits: 4 MB per update. Images go in the `assets` table, not inside the document.

## Joining

The client loads `GET /docs/{id}/snapshot` (header `x-rev`), then opens `ws?since=rev`. `welcome` carries `kind` and the updates logged since, each as `{"rev","u","cid","name"}`. A client more than 5000 revisions behind is told to reload.

Presence uses the existing `presence` frame and is never stored: `sel` is `{client, aw}`, where `aw` is a base64 Yjs awareness update (cursor, selection, name, colour) that `CollaborationCaret` draws.

## Editor (`web/src`)

- `textSync.ts`: `TextSession` loads the snapshot, joins the socket, batches local updates for 40 ms into one merged update, keeps them until acknowledged and resends them on `welcome`. It also opens a past revision read-only (`frozen`).
- `text/extensions.ts`: Tiptap 3 with StarterKit (its own undo off), text style and colour, highlight, alignment, task lists, tables, images, placeholder, character count, `Collaboration` and `CollaborationCaret`, plus the `comment` mark. Image `src` is stored as `asset:<hash>` and shown from `/docs/{id}/assets/{hash}`.
- Undo is Yjs's `UndoManager`: only the person's own edits, merged when typed within 500 ms.
- `ui/TextEditor.tsx`: title (rename), connection state, people present, download menu (`.docx`, `.md`, `.html`, print to PDF), comments and history panels, images by paste, drop or toolbar (upload to `assets`), `Ctrl+K` link, `Ctrl+Alt+M` comment, word count. Print CSS hides the chrome so the browser's "Save as PDF" gives a clean document.

## Comments

A comment is the mark `comment{id}` on the text (marks do not overlap; a new comment over commented text replaces the mark) plus a thread in `Y.Map("comments")`: `{quote, author, ts, resolved, messages: Y.Array<{id, author, ts, text}>}`. Because both live in the Yjs document they merge, undo and travel with history like the text. Deleting all commented text leaves an orphan thread, shown as such in the panel.

## Agents

Agents do not need to know Yjs. An edit is made on a **copy** of the document (Yrs client id `0x7f000001`), and the difference is sent through the room as one ordinary update, so it is written down before it applies. A request's edits apply all together or not at all.

- `GET /docs/{id}/content?format=markdown|blocks`: Markdown of the whole document, or `[{id, type, markdown}]` per top-level block, both with `comments`. A block id is the Yjs id of its element (`<client>-<clock>`): stable while the block exists, gone when it is replaced.
- `POST /docs/{id}/edit` `{"edits":[…], "key"?}`: `append`, `insert` (`after` a block id, or at the start), `replace` a block, `delete` a block, `replaceText` (`find`, `replace`, `all`; keeps formatting), `comment` (`find`, `text`), `reply` (`thread`, `text`), `resolve` (`thread`, `resolved`). Content is Markdown (GFM tables, task lists, `<u>`, `<mark>`). A repeated `key` is answered with the revision it got and not applied again.
- MCP: `list_documents`, `create_document`, `read_document`, `edit_document`.

The node and mark names must stay identical between the Tiptap schema and the Rust reader and writer; `tests/fixtures/yjs.json` (written by real Yjs and y-tiptap) and the Playwright tests keep them honest.

## Interchange

- **Markdown** (`export.md`, agent input): round trips headings, inline marks, links, lists (nested, ordered with start, tasks), quotes, code, rules, images, tables. Neighbouring lists of one kind alternate markers (`-`/`*`, `.`/`)`) so they stay apart. Text colour, alignment and cell spans have no Markdown form.
- **HTML** (`export.html`): standalone page with images inlined as data URIs; links other than `http`, `https`, `mailto`, `tel` are dropped.
- **`.docx`** (`crates/text/src/docx.rs`, feature `docx`): see below.

### `.docx`

Import is `POST /docs/import` with a `.docx` name (or a zip holding `word/document.xml`); export is `GET /docs/{id}/export.docx`. Both return a **report** of what did not carry: the import answer has `report`, the export the `x-report` header (JSON), and the editor shows it in a banner.

| Carried | How |
| ------- | --- |
| Headings | paragraph styles named `heading N`, `Title`/`Subtitle`, or an outline level |
| Bold, italic, underline, strike, colour, highlight, code | run properties; highlight names map to colours; monospace fonts mean code |
| Links | external hyperlinks; internal bookmarks keep their text |
| Lists | numbering (own or from the paragraph style): bullet vs numbered, start, nesting by level; items starting with ☐/☑/☒ become task items |
| Quotes, code blocks | paragraph styles with "quote" or "code" in the name; neighbouring paragraphs join |
| Tables | cells, header rows, `gridSpan`, `vMerge`; a table inside a cell becomes text |
| Images | PNG, JPEG, GIF, WebP stored as assets (8 MB each, 40 MB per file) |
| Alignment, line breaks, tabs, tracked insertions, field results | kept |

Reported and left out: comments, footnotes, endnotes, page headers and footers, page and column breaks, equations, text boxes, shapes, tracked deletions, EMF/WMF/TIFF images. On export: comment threads (the text stays), WebP images and images from other sites (written as links). A Word list that continues its numbering across other paragraphs imports as separate lists each counting from their own start.

Export writes styles Word knows (`Heading1`…, `Quote`, `Code`, `ListParagraph`, `Hyperlink`, `TableGrid`), one numbering instance per list, A4 with 2.54 cm margins, and images at their pixel size capped at the text width. Checked with `officecli validate` and `pandoc`; not yet opened in Word or LibreOffice.

## Testing

- `crates/text/tests/sync.rs`: concurrent clients converge, the log replays to the same document, a failed write changes nothing, bad and empty updates, updates written by JavaScript Yjs (`tests/fixtures/yjs.json`, made by `web/scripts/text-fixture.ts`).
- `tests/convert.rs`: Markdown round trip through the Yjs layout, formatting not spilling into the next run, invalid shapes made valid, agent edits and comments, HTML escaping.
- `tests/docx.rs` (`--features docx`): round trip, spans, what is reported, a hand-written package with what Word writes (styles by name, numbering from styles, fields, tracked changes, merged cells, headers). `PP_DOCX_OUT=dir` writes a sample for other tools.
- `web/tests/text.spec.ts`, `agent.spec.ts` (Playwright): two browsers editing with carets, undo of own edits only, comments, history, images, restart without loss, agent edits showing live, MCP, downloads, `.docx` out and back in.
