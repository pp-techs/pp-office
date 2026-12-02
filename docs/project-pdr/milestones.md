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

## Docs (word processor) — not started

Status: proposed on 2026-12-02, awaiting confirmation. Native document, `.docx` only for import/export.

- [ ] D1 — separate the server's document layer so it can host two types
- [ ] D2 — collaborative editor: headings, formatting, lists, tables, images, links, remote cursors
- [ ] D3 — comments, version history, agent read/write over API and MCP
- [ ] D4 — `.docx` import and export

Proposed technology: Yrs (Rust Yjs) for sync, Tiptap/ProseMirror for editing; verify current versions before starting. Proposed scope: pageless first. Open question: is print-accurate pagination required?

Slides and Forms: not planned.
