# HTTP, WebSocket and MCP

Routes are defined in `crates/server/src/main.rs`. All paths below are under `/api` except `/mcp`. Errors are `{"error": "..."}`.

| Method and path | Purpose |
| --------------- | ------- |
| `GET /health` | liveness and version |
| `GET /docs`, `POST /docs` | list (each with `kind`), create (`{"name","kind"?}`; `kind` is `sheet`, the default, or `text`) |
| `POST /docs/import?name=` | body is the `.xlsx` bytes |
| `GET /docs/{id}`, `DELETE /docs/{id}` | metadata, soft delete |
| `GET /docs/{id}/snapshot` | binary state for a replica (`x-kind` header; for text, one Yjs v1 update) |
| `GET /docs/{id}/ws` | live editing |
| `GET /docs/{id}/range?ref=Sheet1!A1:C10` | values and formulas; `format=` adds displayed text |
| `POST /docs/{id}/values` | `{"range","values":[[…]],"sheet"?,"parse"?}` |
| `POST /docs/{id}/ops` | `{"ops":[…],"base"?}`, atomic |
| `GET /docs/{id}/export.xlsx`, `export.csv` | exports |
| `GET /docs/{id}/history`, `POST /docs/{id}/versions` | history, name a version |
| `GET …/versions/{rev}/snapshot`, `POST …/versions/{rev}/copy` | view or copy an old revision |

`range`, `values`, `ops`, `export.xlsx` and `export.csv` are for workbooks; a text document gets `400`. `history`, `versions` and copies work for both kinds.

Writing a value: a string starting with `=` is a formula; other strings stay text unless `parse` is true; `null` empties the cell.

`409` means the `base` revision is too old; `422` an invalid operation.

## WebSocket frames

Client → server: `op` (`id`, `cid`, `base`, `tx`) for workbooks, `update` (`id`, `cid`, `u`: base64 Yjs v1 update) for text documents, `presence`, `ping`.
Server → client: `welcome` (with `kind`; catch-up entries carry `tx` or `u`), `ack`, `op` / `update`, `reject`, `presence`, `peer`, `reload`, `pong`.

## MCP

`POST /mcp`, stateless JSON-RPC. Tools: `list_workbooks`, `create_workbook`, `get_workbook`, `read_range`, `write_range`, `apply_ops`, `export_csv`. They cover workbooks only; `list_workbooks` leaves text documents out. Text document tools come with D3.

HTTP and MCP writes carry no idempotency key: a retried request is applied twice.
