# HTTP, WebSocket and MCP

Routes are defined in `crates/server/src/main.rs`. All paths below are under `/api` except `/mcp`. Errors are `{"error": "..."}`.

| Method and path | Purpose |
| --------------- | ------- |
| `GET /health` | liveness and version |
| `GET /docs`, `POST /docs` | list, create (`{"name"}`) |
| `POST /docs/import?name=` | body is the `.xlsx` bytes |
| `GET /docs/{id}`, `DELETE /docs/{id}` | metadata, soft delete |
| `GET /docs/{id}/snapshot` | binary state for a replica |
| `GET /docs/{id}/ws` | live editing |
| `GET /docs/{id}/range?ref=Sheet1!A1:C10` | values and formulas; `format=` adds displayed text |
| `POST /docs/{id}/values` | `{"range","values":[[…]],"sheet"?,"parse"?}` |
| `POST /docs/{id}/ops` | `{"ops":[…],"base"?}`, atomic |
| `GET /docs/{id}/export.xlsx`, `export.csv` | exports |
| `GET /docs/{id}/history`, `POST /docs/{id}/versions` | history, name a version |
| `GET …/versions/{rev}/snapshot`, `POST …/versions/{rev}/copy` | view or copy an old revision |

Writing a value: a string starting with `=` is a formula; other strings stay text unless `parse` is true; `null` empties the cell.

`409` means the `base` revision is too old; `422` an invalid operation.

## WebSocket frames

Client → server: `op` (`id`, `cid`, `base`, `tx`), `presence`, `ping`.
Server → client: `welcome`, `ack`, `op`, `reject`, `presence`, `peer`, `reload`, `pong`.

## MCP

`POST /mcp`, stateless JSON-RPC. Tools: `list_workbooks`, `create_workbook`, `get_workbook`, `read_range`, `write_range`, `apply_ops`, `export_csv`.

HTTP and MCP writes carry no idempotency key: a retried request is applied twice.
