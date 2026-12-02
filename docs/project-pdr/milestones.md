# Milestones

Dates and order of planned milestones are not committed. "Done" means implemented and checked by the developer's tests; **no milestone has been accepted by real users yet**.

## Done

### S1 — Sheets core (2026-12-02)

- [x] Core model, operations, ordering, transform, undo, convergence tests
- [x] Server: persistence, WebSocket, presence, history and versions, JWT/API key
- [x] HTTP API and MCP for agents
- [x] Editor: editing, formatting, formulas, fill, clipboard, sort, find/replace, merge, freeze, names, links
- [x] Filter, data validation, conditional formatting, comments, charts, images
- [x] Offline edits resent after reconnect and server restart

### S2 — `.xlsx` fidelity (2026-12-02)

- [x] Opens workbooks the library rejected (tables without `name`)
- [x] Images, comments, data validation, value filters: import and export
- [x] Fixed black fills from the system background colour
- [x] Fixed a data-loss bug: an Enter from the name box or a dialog overwrote the selected cell

## Sheets — to resume

### S3 — Trial readiness (recommended first)

- [ ] Real use with company files for several days
- [ ] Vietnamese IME (Telex/VNI) checked with a real input method
- [ ] Close the security items in [known-gaps.md](known-gaps.md)
- [ ] Backup and restore procedure
- [ ] Browser tests in the repository
- [ ] Measure large and formula-heavy workbooks

### S4 — Host integration and permissions

- [ ] Share roles enforced from the token, session revocation
- [ ] Webhooks, embedding, management API
- [ ] Protected ranges and sheets
- [ ] `@` mentions
- Done when: PP Hub creates, opens, shares and deletes a workbook without PP Office keeping users. See [host-integration.md](../architecture/host-integration.md).

### S5 — Everyday editing gaps

- [ ] Move rows and columns
- [ ] CSV import
- [ ] Split text into columns
- [ ] Print / PDF
- [ ] Touch and small screens
- [ ] Report what an `.xlsx` import or export dropped

### S6 — Analysis and fidelity

- [ ] Pivot tables, filter views, slicers
- [ ] Google-only functions (`QUERY`, `IMPORTRANGE`, `ARRAYFORMULA`, `SPLIT`, `REGEXMATCH`, `SPARKLINE`)
- [ ] Charts and tables through `.xlsx`

## Docs (word processor) — in progress

Confirmed on 2026-12-02: Docs goes before S3, pageless (PDF through print CSS, no print-accurate pagination), Yrs on the server with Yjs and Tiptap in the browser. Native document; `.docx` only for import/export. Design: [text-documents.md](../architecture/text-documents.md).

Versions checked on 2026-12-02: `yrs` 0.28.2, `yjs` 13.6.33, Tiptap 3.35.1 (`@tiptap/y-tiptap` 3.3.1). The Tiptap extensions planned below are MIT; Tiptap's comments and pagination extensions are paid and not used.

### D1 — Server hosts two document kinds (done 2026-12-02)

- [x] `crates/text`: Yrs document, ordering, replay
- [x] `docs.kind`, `ops.bin`, `assets` table; old databases migrate on start
- [x] Rooms hold a workbook or a text document; text updates over the same WebSocket
- [x] `POST /docs {"kind":"text"}`; workbook-only routes and MCP tools refuse text documents
- [x] Tests: convergence, replay, failed write, updates written by JavaScript Yjs; end to end with two clients, `kill -9` and restart

### D2 — Collaborative editor

- [ ] Tiptap 3: StarterKit, Table, Image, Link, Underline, TextAlign, Highlight/Color, Placeholder, TaskList, Collaboration, CollaborationCaret
- [ ] `textSync.ts` provider over the existing socket: unacknowledged updates resent on reconnect; consider `y-indexeddb` for edits made while the tab closes offline
- [ ] `/d/{id}` opens the sheet or text editor by `kind`; home list shows the kind and "Tài liệu mới"
- [ ] Image upload into `assets`; rename; word count
- [ ] Undo with `Y.UndoManager` (own edits only)
- [ ] Vietnamese IME (Telex/VNI) with a real input method while another person edits the same paragraph
- [ ] Playwright tests in the repository
- Done when: two people edit one document in two browsers, see each other's cursors, and nothing is lost across a server restart.

### D3 — Comments, history, agents

- [ ] Comments: `comment{id}` mark plus threads in `Y.Map("comments")`
- [ ] History panel and read-only view of a revision
- [ ] Stable block ids (UniqueID extension)
- [ ] `GET /docs/{id}/content?format=markdown|blocks`, `POST /docs/{id}/edit` (append, insert after, replace, delete, replace text), with an idempotency key
- [ ] MCP: `list_documents`, `create_document`, `read_document`, `edit_document`

### D4 — `.docx`

- [ ] Import and export: headings, inline formatting, links, lists, tables, images
- [ ] Report of what was dropped, from the start
- [ ] `export.md`, `export.html`
- [ ] Round trip test; open exports in Word or LibreOffice

Slides and Forms: not planned.
