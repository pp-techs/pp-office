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
- [ ] Close the security items in [known-gaps.md](known-gaps.md) — done 2026-12-03: cross-origin requests refused, no open server beyond loopback; token and session items remain
- [x] Backup and restore procedure (2026-12-03); Docker image, compose with daily backups, restore rehearsed in containers (2026-12-04)
- [ ] Browser tests in the repository — first formula, undo and two-person tests (2026-12-03); most of the editor is untested
- [ ] Measure large and formula-heavy workbooks

### S4 — Host integration and permissions

- [x] Read, comment and write enforced from the token (2026-12-03)
- [x] Comment threads through `.docx` and `.xlsx` threaded comments (2026-12-03); not opened in Word or Excel
- [x] Session revocation (`POST /api/revoke`, 2026-12-04); PP Hub does not call it yet
- [x] Thumbnails drawn on the server, `GET /api/docs/{id}/thumbnail.png` (2026-12-10); PP Hub does not show them yet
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

## Docs (word processor) — done 2026-12-02

Confirmed on 2026-12-02: Docs goes before S3, pageless (PDF through print CSS, no print-accurate pagination), Yrs on the server with Yjs and Tiptap in the browser. Native document; `.docx` only for import/export. Design: [text-documents.md](../architecture/text-documents.md).

Versions checked on 2026-12-02: `yrs` 0.28.2, `yjs` 13.6.33, Tiptap 3.35.1 (`@tiptap/y-tiptap` 3.3.1). The Tiptap extensions planned below are MIT; Tiptap's comments and pagination extensions are paid and not used.

### D1 — Server hosts two document kinds (done 2026-12-02)

- [x] `crates/text`: Yrs document, ordering, replay
- [x] `docs.kind`, `ops.bin`, `assets` table; old databases migrate on start
- [x] Rooms hold a workbook or a text document; text updates over the same WebSocket
- [x] `POST /docs {"kind":"text"}`; workbook-only routes and MCP tools refuse text documents
- [x] Tests: convergence, replay, failed write, updates written by JavaScript Yjs; end to end with two clients, `kill -9` and restart

### D2 — Collaborative editor (done 2026-12-02)

- [x] Tiptap 3: StarterKit, Table, Image, Link, Underline, TextAlign, Highlight/Color, Placeholder, TaskList, Collaboration, CollaborationCaret
- [x] `text-sync.ts` provider over the existing socket: unacknowledged updates resent on reconnect
- [x] `/d/{id}` opens the sheet or text editor by `kind`; home list shows the kind and "Tài liệu mới"
- [x] Image upload into `assets` (paste, drop, toolbar); rename; word count
- [x] Undo with `Y.UndoManager` (own edits only)
- [x] Playwright tests in the repository (`web/tests`)
- [ ] Vietnamese IME (Telex/VNI) with a real input method while another person edits the same paragraph — only simulated input tested
- [ ] `y-indexeddb` for edits made while the tab closes offline — not done
- Done: two browsers edit one document with each other's carets, and nothing is lost across a server restart (Playwright).

### D3 — Comments, history, agents (done 2026-12-02)

- [x] Comments: `comment{id}` mark plus threads in `Y.Map("comments")`; reply, resolve, delete
- [x] History panel and read-only view of a revision, copy of a revision
- [x] Stable block ids: the Yjs id of each top-level element (no UniqueID extension needed)
- [x] `GET /docs/{id}/content?format=markdown|blocks`, `POST /docs/{id}/edit` (append, insert after, replace, delete, replace text, comment, reply, resolve), with an idempotency key
- [x] MCP: `list_documents`, `create_document`, `read_document`, `edit_document`

### D4 — `.docx` (done 2026-12-02)

- [x] Import and export: headings, inline formatting, links, lists, tables (with spans), images
- [x] Report of what was dropped, shown in the editor
- [x] `export.md`, `export.html`
- [x] Round trip tests (Rust and Playwright); exports pass `officecli validate` and read in `pandoc`
- [ ] Open exports in Word or LibreOffice — not available on the development machine

### D5 — Like Google Docs (2026-12-03)

Agreed on 2026-12-02: fix bugs first, then the Google Docs look and formatting, then tools. Pageless stays, with page setup and manual page breaks; on-screen pagination, headers and footers later. New formatting lives in the Yjs document and goes through `.docx`; Markdown keeps the words. Suggesting mode is a later phase.

- [x] Editor bugs: Tab left the page, a link from the caret split the paragraph, resolved comments stayed marked, clear formatting removed links and comments, new tables had a header row, Backspace after a table, empty paragraphs after text, `Ctrl+Y`, undo of the first words left an extra paragraph
- [x] Menu bar and Google-style toolbar; Google Docs defaults and shortcuts
- [x] Font, size, superscript, subscript, line and paragraph spacing, indent, paint format, borderless tables, image resize, page breaks, page setup; all through `.docx`
- [x] Find and replace, outline, word count, special characters, link bubble, list of shortcuts
- [x] Print layout: sheets of paper on screen, text flowing onto the next one (2026-12-03)
- [x] Table properties: line width and colour, cell fill, vertical alignment, column widths (dialog, drag, right-click menu); all through `.docx` (2026-12-03)
- [x] Page size typed in, page colour, a ruler for the margins and indent (2026-12-03)
- [x] First-line, hanging and right indents (ruler and dialog), a vertical ruler for the top and bottom margins, text case, table of contents, Home/End on a Mac; all through `.docx` (2026-12-03)
- [x] Headers, footers and page numbers: on every sheet, edited in place, printed and through `.docx` (2026-12-03)
- [ ] Suggesting mode

Slides and Forms: not planned.
