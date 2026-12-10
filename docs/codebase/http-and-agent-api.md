# HTTP, WebSocket and MCP

Routes are defined in `crates/server/src/main.rs`. All paths below are under `/api` except `/mcp`. Errors are `{"error": "..."}`.

| Method and path | Purpose |
| --------------- | ------- |
| `GET /health` | liveness and version |
| `GET /docs`, `POST /docs` | list (each with `kind`), create (`{"name","kind"?,"markdown"?}`; `kind` is `sheet`, the default, or `text`) |
| `POST /docs/import?name=` | body is `.xlsx` or `.docx` bytes (by name, or a zip holding `word/document.xml`); a text document's answer has `report` |
| `GET /docs/{id}`, `PATCH /docs/{id}`, `DELETE /docs/{id}` | metadata, rename (`{"name"}`), soft delete |
| `GET /docs/{id}/thumbnail.png` | picture of either kind for a file list; see [Thumbnails](#thumbnails) |
| `GET /docs/{id}/snapshot` | binary state for a replica (`x-kind` header; for text, one Yjs v1 update) |
| `GET /docs/{id}/ws` | live editing |
| `GET /docs/{id}/range?ref=Sheet1!A1:C10` | values and formulas; `format=` adds displayed text |
| `POST /docs/{id}/values` | `{"range","values":[[…]],"sheet"?,"parse"?}` |
| `POST /docs/{id}/ops` | `{"ops":[…],"base"?}`, atomic |
| `GET /docs/{id}/export.xlsx`, `export.csv` | workbook exports |
| `GET /docs/{id}/content?format=markdown\|blocks` | text document as Markdown, or top-level blocks with ids; both with `comments` |
| `POST /docs/{id}/edit` | `{"edits":[…],"key"?}`, all or nothing; see [text-documents.md](../architecture/text-documents.md#agents) |
| `GET /docs/{id}/export.docx`, `export.md`, `export.html` | text document exports; `.docx` has an `x-report` header |
| `POST /docs/{id}/assets`, `GET /docs/{id}/assets/{hash}` | image upload for a text document (PNG, JPEG, GIF, WebP, 8 MB) → `{"hash","src"}`; served immutable |
| `GET /docs/{id}/history`, `POST /docs/{id}/versions` | history, name a version |
| `GET …/versions/{rev}/snapshot`, `POST …/versions/{rev}/copy` | view or copy an old revision |

`range`, `values`, `ops`, `export.xlsx` and `export.csv` are for workbooks; a text document gets `400`, and the text routes answer `400` for a workbook. `history`, `versions` and copies work for both kinds.

Writing a value: a string starting with `=` is a formula; other strings stay text unless `parse` is true; `null` empties the cell.

Formulas and parsed input are always English (`=SUM(A1,B1)`, `3.5`). Displayed text (`format=`, `formatted`, CSV) follows the workbook's number locale: `{"t":"extra","sheet":0,"kind":"settings","id":"numberLocale","value":"vi"}` writes numbers `1.234,5`; `null` (the default) `1,234.5`. See [xlsx-interchange.md](../architecture/xlsx-interchange.md#number-locale).

Access ([levels](../architecture/host-integration.md#access-levels)): `ops`, `edit`, `apply_ops` and `edit_document` also accept `comment` callers for comment-only changes, otherwise `422`. `snapshot` answers `x-access`.

`409` means the `base` revision is too old; `422` an invalid operation or text edit (the message names the failing edit).

## Thumbnails

`GET /api/docs/{id}/thumbnail.png`, since 0.2.18. Credentials as for any read (the API key, or a token that may read the document, also with `download: false`). How it is made: [thumbnails.md](../architecture/thumbnails.md).

| Answer | When |
| ------ | ---- |
| `200`, `image/png` | long edge 640 px: a text document's first page in its paper's proportions (A4: 453×640), the start of a workbook's content (640×360) |
| `304` | `If-None-Match` has the current `ETag` |
| `404` | no such document, deleted, or it could not be drawn. There is no placeholder picture; show an icon |
| `401`, `403` | as other routes |

`200` and `304` carry `ETag`, `x-rev` (the revision pictured) and `Cache-Control: private, no-cache`.

**Knowing that it changed**: keep the picture with its `ETag` and ask again with `If-None-Match`; an unchanged document answers `304` without being loaded. The address has no version in it, so do not cache it as immutable. The `ETag` is an opaque value; it changes with the revision pictured and with a new renderer.

It is drawn on request, so it exists for documents nobody has opened (new, imported, copied, written by agents). After a change the request draws the new one; if that takes more than 2 seconds it answers with the previous picture and finishes in the background, so a document that had a thumbnail never answers `404` in between.

## WebSocket frames

Client → server: `op` (`id`, `cid`, `base`, `tx`) for workbooks, `update` (`id`, `cid`, `u`: base64 Yjs v1 update) for text documents, `presence`, `ping`.
Server → client: `welcome` (with `kind`; catch-up entries carry `tx` or `u`), `ack`, `op` / `update`, `reject`, `presence`, `peer`, `reload`, `pong`. A `reject` has a `reason` (`read-only`, `comment-only`, `stale`, `invalid`, `storage`, `duplicate`) to branch on and a `detail` for people. `duplicate` answers a workbook transaction whose `cid` the log already has, with the `rev` it got: the client drops its copy once its replica is at that revision. `storage` means nothing was written; clients send the edit again later.

## MCP

`POST /mcp`, stateless JSON-RPC. Workbook tools: `list_workbooks` (text documents left out), `create_workbook`, `get_workbook`, `read_range`, `write_range`, `apply_ops`, `export_csv`. Text document tools: `list_documents`, `create_document` (`name`, `markdown`?), `read_document` (`document`, `format`), `edit_document` (`document`, `edits`, `key`?).

Workbook writes over HTTP and MCP carry no idempotency key: a retried request is applied twice. Text edits take an optional `key`; a repeated key is answered with its revision and not applied again.
