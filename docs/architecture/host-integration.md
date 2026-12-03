# Host integration

PP Office is meant to run alone or inside a host application (the first one planned is PP Hub, a drive written in Go).

## Implemented today

- **No user store.** The host signs an HS256 JWT with the shared secret: `sub`, `name`, `exp` (required), `doc` (one workbook; absent or `*` means all), `mode` (`write` or `rw`, `comment`, otherwise read-only, also when absent), `admin` (create, list, import, delete).
- A static API key for server-side callers, with `X-User` naming the author.
- Credentials arrive as `Authorization: Bearer` or `?token=`.
- Embedding: frame `/d/{id}?embed=<host origin>`. The editor posts `{type: "pp-office:ready"}`; the host answers `{type: "pp-office:token", token}` and posts a newer one before the old expires. The token stays out of the frame's address, but the editor's own API and socket requests still carry `?token=`.
- A socket closes when its token expires and reopens with the newest one. To take access away, stop issuing tokens: it ends within one token lifetime, so keep it short (minutes). There is no immediate revocation.
- `PP_OFFICE_EMBED_ORIGINS` (space or comma separated) limits which pages may frame the editor; unset, any page may.
- With neither secret nor key configured the server is **open** to anyone who can reach it.

### Access levels

| `mode` | May |
| ------ | --- |
| `read` (`ro`, absent, unknown) | open, read, export, see history |
| `comment` | also start threads, add messages under its own name, resolve and reopen |
| `write` (`rw`) | everything on the document, including deleting threads |

The server enforces this on the socket, the HTTP API and MCP. A commenter cannot edit or delete a message or thread, its own included. `admin` is separate: it covers create, list, import, delete and copy whatever the `mode`. The API key has `write` and `admin`.

## Proposed contract (not built)

Status: proposed on 2026-12-02; not yet confirmed as a decision.

Principle: **the host decides permissions, PP Office enforces them.** The contract is HTTP, not a Rust interface, and stays only as large as the first host needs.

| Concern | Host | PP Office |
| ------- | ---- | --------- |
| Login, users, groups | owns | trusts signed tokens |
| Sharing | dialog and storage of who may do what | enforces on every read and write |
| Folders, tags, file search, trash | owns | only needs a workbook id |
| `@` mentions | provides people and sends notifications | suggestion box, emits an event |
| Protected ranges and sheets | says which groups a user is in | stores and enforces |
| Comments, version history | — | owns |
| Backup | schedules and stores | provides a consistent copy of its data |

Four parts:

1. Token, host → office (basic version exists).
2. Management API: create, copy, delete, import, export, revoke open sessions (partly exists).
3. Webhooks: edited, renamed, commented, mentioned (missing).
4. Embedding: open inside the host's frame, host supplies the share button and people list (missing).

## How a drive stores a workbook

The drive keeps a pointer entry (`type`, workbook id, name, folder, permissions), not a file, as Google Drive does for Google Sheets.

- Open: the PP Office editor. Preview: the same, read-only.
- Download: export `.xlsx` on demand.
- An uploaded `.xlsx` stays an ordinary file. "Open with PP Office" creates a new workbook from it; the two do not sync.
- Backups must copy PP Office data. `.xlsx` exports lose history and some objects.
- A desktop sync client should write a shortcut, not an editable `.xlsx`.
