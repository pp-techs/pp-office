# Known gaps and risks

State as of 2026-12-04.

## Security — resolve before shared use

No security review has been done.

- **Open mode is the default**: without `PP_OFFICE_SECRET` or `PP_OFFICE_API_KEY`, anyone who can reach the server can read and edit everything.
- Cross-origin browser requests are refused (`Origin` must match `Host`); an open server on loopback also refuses other `Host` names (DNS rebinding). `PP_OFFICE_ALLOW_OPEN=1` turns that off. A reverse proxy must pass `Host` through.
- A token without `doc` covers every document.
- Comment authorship is the token's `name`, which need not be unique; writers can still change any comment.
- In a text document, a commenter cannot comment on text that already has a comment: the change is refused and the page reloads.
- Permissions are fixed when a socket connects: removed access ends when the token expires, or when the host calls `POST /api/revoke`.
- Images and downloads still carry the token in the URL (`?token=`), where logs and history can keep it; API calls and sockets send it in headers.
- No range- or sheet-level permissions, rate limits or quotas.

## Correctness and data

- Deleting a sheet cannot be undone.
- Undo of a paste that carried conditional formatting is not exact.
- HTTP/MCP writes are not idempotent on retry.
- No restore from history in place: view an old revision and make a copy.
- The compose file takes daily backups onto the same machine; nothing ships them elsewhere.
- Engine upgrades can break old snapshots and change how logs replay.

## Performance — unmeasured

- Every transaction recalculates the whole workbook; structural edits scan every formula.
- The web client parses all sheet objects, including base64 images, on every change.
- A real 34-sheet, 1.3 MB workbook imported and opened quickly; nothing larger has been measured.

## Sheets features missing

Sharing UI, pivot tables, filter views, slicers, moving rows/columns, CSV import, split to columns, print/PDF, touch UI, `@` mentions and notifications, scripting, several Google functions. `.xlsx` limits are in [xlsx-interchange.md](../architecture/xlsx-interchange.md).

Imported sheets look larger than in Google Sheets (seen 2026-12-04: columns about 28% wider, rows about 17% taller), from the engine's unit factors. Formatting of parts of a cell's text can be shown and exported but not edited.

## Docs (text documents)

- No limit on a whole document's size, only 4 MB per update.
- The server cannot check that an update keeps the document valid for the editor's schema; a client can write any Yjs content.
- An update that is logged but then refused by Yrs keeps its revision and is not sent to others; its author is told `invalid`.
- Images are kept forever: an image removed from a document stays in `assets`.
- Edits made offline are kept only while the tab stays open (no `y-indexeddb`).
- Agent edits address top-level blocks only; text inside a table or list is changed with `replaceText` or by replacing the whole block.
- `.docx` limits (footnotes, headers, equations, …) are listed in [text-documents.md](../architecture/text-documents.md#docx); they are reported, not silently dropped.
- Print layout is worked out in the browser: a table, image or list item taller than a page is not split (its sheet grows), nested list items move with their parent, and the browser's own print can break pages a little differently. Body text does not make room for a header or footer taller than its margin.
- One header and one footer for the whole document: no different first page, odd and even pages, or sections. A page number in the body shows `#`; no total page count field.
- Tables: one line style for the whole table (no per-cell or per-side borders); dragging a column changes that column only, so the table grows or shrinks.
- Character styles' fonts in `.docx` and exact line spacing ("at least"/"exactly") are not read; font sizes are whole points. Indents inside lists come from the list level.
- No suggesting mode yet. The table of contents lists top-level headings only (none inside tables or quotes) and links them all; its `.docx` export lists levels 1–3. Find looks within a paragraph (not across paragraphs or inside images' text) and does not use regular expressions.

## Not verified

- Real Vietnamese IME input (only simulated), in Sheets and in Docs while another person edits the same paragraph.
- `.docx` exports opened in Microsoft Word or LibreOffice (checked with `officecli validate` and `pandoc` only).
- JWT mode through the UI.
- Exports opened in Microsoft Excel or Google Sheets.
- Use by anyone other than the developer.
