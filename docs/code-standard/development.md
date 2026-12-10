# Development

## Requirements

Rust (tested with 1.97.1) with the `wasm32-unknown-unknown` target, and Bun (tested with 1.4.5). `wasm-pack` comes from the web dev dependencies.

## Build and run

```sh
cd web && bun install && bun run wasm && bun run build
cd .. && cargo run --release -p pp-office-server     # http://127.0.0.1:8787
```

The web client is built with Vite+ (`vp`), which needs Node 22.18+, 24.11+ or 26+ besides Bun.

Web development: `cd web && bun run dev` (port 5183, proxies `/api` and `/mcp`; set `PP_OFFICE_SERVER` to point elsewhere). After changing `crates/core` or `crates/wasm`, run `bun run wasm` again. After rebuilding the server, restart it and reload the page.

Stop a server by its process id. Pattern-based `pkill` can hit another instance.

## Test

```sh
cargo test --workspace --release --features pp-office-core/xlsx
SEEDS=40 cargo test -p pp-office-core --release      # more random cases
cd web && bun run build                              # type check and schema check
cd web && bun run test                               # web unit tests (web/unit)
cd web && bun scripts/schema.ts --write              # after changing the editor's schema
cd web && bun scripts/text-fixture.ts                # regenerate the Yjs fixture after a yjs upgrade
cargo test -p pp-office-text --features docx         # .docx tests (included in --workspace via the server)
THUMB_OUT=/tmp/thumbs cargo test -p pp-office-thumb --release   # also write the sample thumbnails, to look at
cd web && bun scripts/thumb-fonts.ts                 # rewrite the thumbnail fonts after a @fontsource upgrade
```

Browser tests (Playwright) run against the release server and `web/dist`, on port 8797 with a temporary data directory:

```sh
cd web && bunx playwright install chromium            # once
cargo build --release -p pp-office-server && cd web && bun run build && bun run test:e2e
```

Use a separate `PP_OFFICE_ADDR` and `PP_OFFICE_DATA` for experiments so real data is not touched.

## Configuration

| Variable | Default | Meaning |
| -------- | ------- | ------- |
| `PP_OFFICE_ADDR` | `127.0.0.1:8787` | listen address |
| `PP_OFFICE_DATA` | `data` | data directory (SQLite) |
| `PP_OFFICE_WEB_DIR` | `web/dist` | built web client |
| `PP_OFFICE_SECRET` | – | HS256 secret for host-signed tokens |
| `PP_OFFICE_API_KEY` | – | static key for agents and services |
| `PP_OFFICE_EMBED_ORIGINS` | – | origins that may frame the editor; unset, any |
| `PP_OFFICE_ALLOW_OPEN` | – | allow a server without credentials to listen beyond loopback |
| `PP_OFFICE_FULLFSYNC` | – | `F_FULLFSYNC` on every write (macOS) |

## Backup and restore

```sh
PP_OFFICE_DATA=data pp-office-server backup /somewhere/pp-office-2026-12-03.db   # safe while the server runs
```

The file must not exist yet. It holds every document, its history and images.

To restore: stop the server, move the old `data/` aside, create an empty `data/`, copy the backup to `data/pp-office.db`, start the server. Do not leave an old `pp-office.db-wal` beside the restored file.

## Data safety

`data/` holds company content and is ignored by git. Do not commit it or real workbooks used for testing.
