# PP Office

A self-hosted, Google-Workspace-style office suite for people and agents. Today: **spreadsheets** and **documents**. Written in Rust; the same core runs on the server and, as WebAssembly, in the browser.

The source of truth is the native workbook (an operation log and snapshots in SQLite), not an `.xlsx` file. There are no file locks: people and agents send the same operations and the server puts them in one order.

## Quick start

```sh
cd web && bun install && bun run wasm && bun run build   # build the web client
cd .. && cargo run --release -p pp-office-server         # http://127.0.0.1:8787
```

Without `PP_OFFICE_SECRET` or `PP_OFFICE_API_KEY` the server is **open**: anyone who can reach it can read and edit every workbook. Development only; an open server refuses to listen beyond loopback unless `PP_OFFICE_ALLOW_OPEN=1`.

## Deploy

Docker and compose, with daily backups: [deployment](docs/code-standard/deployment.md).

## Documentation

Start at [docs/SUMMARY.md](docs/SUMMARY.md). Progress and plans: [milestones](docs/project-pdr/milestones.md); limits and risks: [known gaps](docs/project-pdr/known-gaps.md).

## License

[GNU Affero General Public License v3.0](LICENSE). If you run a modified
pp-office as a service for other people, you must offer them its source.
The vendored crates in `vendor/` and the bundled fonts keep their own licences.
