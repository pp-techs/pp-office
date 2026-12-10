# Known gaps and risks

State as of 2026-12-05.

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
- A row or column move made while someone else edits is dropped when its block is no longer in one piece.
- Replicas can still differ until reloaded in rare cases around merged cells: the convergence test first fails at seed 5767 (`SEEDS=12000`).
- Undo of a paste that carried conditional formatting is not exact.
- HTTP/MCP writes are not idempotent on retry.
- A host that removes the editor's frame without checking `pp-office:save-state` leaves unsent edits in the browser until the document is opened there again. PP Hub does not handle `save-state` or `token-request` yet.
- No restore from history in place: view an old revision and make a copy.
- The compose file takes daily backups onto the same machine; nothing ships them elsewhere.
- Engine upgrades can break old snapshots and change how logs replay.

## Performance — unmeasured

- Every transaction recalculates the whole workbook; structural edits scan every formula.
- The web client parses all sheet objects, including base64 images, on every change.
- A real 34-sheet, 1.3 MB workbook imported and opened quickly; nothing larger has been measured.

## Sheets features missing

A sharing UI of its own (the host's dialog is used when embedded), filter views, slicers, touch UI, `@` mentions outside comments, scripting, some Google functions (SPARKLINE, IMPORTRANGE, …), parts of QUERY (`pivot`, `format`). `.xlsx` limits are in [xlsx-interchange.md](../architecture/xlsx-interchange.md).

Printing (File > Print) is the current sheet as a table with its charts and images floating over it (they can be cut by a page break): frozen rows repeat on each page but frozen columns do not, page settings are A4 only (orientation, fit to width, gridlines; no margins, other paper or print selection).

Pivot tables are formulas written on a new sheet: one grouping column and one value, a source range fixed at creation, no editor afterwards.

Number locale (`vi`, 1.234,5) is for display and for text read inside formulas only. Typing (`3,5`), pasted text, `parse` writes and CSV import still read English, and formulas are always written in English. Numbers turned into text inside a formula (`A1&""`, `LEFT(A1,3)`, `FIXED`, `DOLLAR`), `NUMBERVALUE`'s default separators, `DATEVALUE` and the formats picked for typed dates and currencies stay English. Only `en` and `vi`.

Imported sheets look larger than in Google Sheets (seen 2026-12-04: columns about 28% wider, rows about 17% taller), from the engine's unit factors. Formatting of parts of a cell's text can be shown and exported but not edited.

## Docs (text documents)

- No limit on a whole document's size, only 4 MB per update.
- The server cannot check that an update keeps the document valid for the editor's schema; a client can write any Yjs content.
- An update that is logged but then refused by Yrs keeps its revision and is not sent to others; its author is told `invalid`.
- Images are kept forever: an image removed from a document stays in `assets`.
- Edits made offline are kept in `localStorage` and sent the next time the document opens in the same browser (and, when embedded, the same host site); not on another device.
- Agent edits address top-level blocks only; text inside a table or list is changed with `replaceText` or by replacing the whole block.
- `.docx` limits (footnotes, headers, equations, …) are listed in [text-documents.md](../architecture/text-documents.md#docx); they are reported, not silently dropped.
- Print layout is worked out in the browser: a table, image or list item taller than a page is not split (its sheet grows), nested list items move with their parent, and the browser's own print can break pages a little differently. Body text does not make room for a header or footer taller than its margin.
- One header and one footer for the document, plus pairs of their own for the first page and for even pages: no sections. A page number in the body shows `#`; the total page count shows `#` while its header or footer is being edited.
- Tables: one line style for the whole table (no per-cell or per-side borders); dragging a column changes that column only, so the table grows or shrinks.
- Character styles' fonts in `.docx` and exact line spacing ("at least"/"exactly") are not read; font sizes are whole points. Indents inside lists come from the list level.
- No suggesting mode yet. The table of contents lists top-level headings only (none inside tables or quotes) and links them all; its `.docx` export lists levels 1–3. Find looks within a paragraph (not across paragraphs or inside images' text).

## Thumbnails

- Layout is approximate: line and page breaks can differ from the editor's.
- Only Latin and Vietnamese letters are drawn; other scripts and emoji show as boxes. Other fonts are drawn as Arial, Times New Roman or Courier New.
- A workbook's charts, floating images and rich text within a cell are not drawn; a sheet that holds only charts looks empty.
- Drawing a closed workbook loads it whole; a very large one takes as long as opening it.
- A document that cannot be drawn is tried again on every request.

## Not verified

- Real Vietnamese IME input (only simulated), in Sheets and in Docs while another person edits the same paragraph.
- `.docx` exports opened in Microsoft Word or LibreOffice (checked with `officecli validate` and `pandoc` only).
- JWT mode through the UI.
- Exports opened in Microsoft Excel or Google Sheets.
- Use by anyone other than the developer.
