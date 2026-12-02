# Known gaps and risks

State as of 2026-12-02.

## Security — resolve before shared use

No security review has been done.

- **Open mode is the default**: without `PP_OFFICE_SECRET` or `PP_OFFICE_API_KEY`, anyone who can reach the server can read and edit everything.
- CORS is permissive. Combined with open mode, a web page visited in a browser on the same machine or network may be able to call the server (not tested).
- A token without `mode`, or with any value other than `ro`, can write; without `doc` it covers every workbook.
- Permissions are fixed when a socket connects: an expired token or removed access does not end an open session.
- Tokens may travel in the URL (`?token=`), where logs and history can keep them.
- No range- or sheet-level permissions, rate limits or quotas.

## Correctness and data

- Deleting a sheet cannot be undone.
- Undo of a paste that carried conditional formatting is not exact.
- HTTP/MCP writes are not idempotent on retry.
- No restore from history in place: view an old revision and make a copy.
- No backup procedure.
- Engine upgrades can break old snapshots and change how logs replay.

## Performance — unmeasured

- Every transaction recalculates the whole workbook; structural edits scan every formula.
- The web client parses all sheet objects, including base64 images, on every change.
- A real 34-sheet, 1.3 MB workbook imported and opened quickly; nothing larger has been measured.

## Sheets features missing

Sharing UI, pivot tables, filter views, slicers, moving rows/columns, CSV import, split to columns, print/PDF, touch UI, `@` mentions and notifications, scripting, several Google functions. `.xlsx` limits are in [xlsx-interchange.md](../architecture/xlsx-interchange.md).

## Docs (text documents)

- No editor in the browser yet (D2): text documents exist only through the API; the web client opens every document with the spreadsheet editor, which cannot show one.
- No limit on a whole document's size, only 4 MB per update.
- The server cannot check that an update keeps the document valid for the editor's schema; a client can write any Yjs content.
- An update that is logged but then refused by Yrs keeps its revision and is not sent to others; its author is told `invalid`.
- `assets` table exists but nothing writes to it yet.

## Not verified

- Real Vietnamese IME input (only simulated).
- JWT mode through the UI.
- Exports opened in Microsoft Excel or Google Sheets.
- Use by anyone other than the developer.
