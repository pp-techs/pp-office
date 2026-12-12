# Host integration

PP Office is meant to run alone or inside a host application (the first one planned is PP Hub, a drive written in Go).

## Implemented today

- **No user store.** The host signs an HS256 JWT with the shared secret: `sub`, `name`, `exp` (required), `doc` (one workbook; absent or `*` means all), `mode` (`write` or `rw`, `comment`, otherwise read-only, also when absent), `admin` (create, list, import, delete).
- `download: false` refuses the export routes and MCP `export_csv`. The person still reads the content, so copying and printing stay possible.
- A token without `admin` sees no menus for new, import, copy or the document list. `GET /api/me` says what the caller may do.
- `POST /api/docs/{id}/copy` `{name?}` (admin): a new document with the same content and images, without history.
- A static API key for server-side callers, with `X-User` naming the author.
- Thumbnails for a file list: `GET /api/docs/{id}/thumbnail.png`, which the host fetches with the key after checking that its user may see the file ([contract](../codebase/http-and-agent-api.md#thumbnails)).
- Credentials arrive as `Authorization: Bearer` or `?token=`.
- Embedding: frame `/d/{id}?embed=<host origin>`. The editor posts `{type: "pp-office:ready"}`; the host answers `{type: "pp-office:token", token}` and posts a newer one before the old expires. The token stays out of the frame's address, but the editor's own API and socket requests still carry `?token=`.
- A socket closes when its token expires and reopens with the newest one. To take access away, stop issuing tokens: it ends within one token lifetime, so keep it short (minutes). There is no immediate revocation.
- Saving: the editor posts `{type: "pp-office:save-state", id, state, pending}` whenever it changes (`state`: `saved`, `saving`, `connecting`, `offline`; `pending`: edits the server has not confirmed), and again when the host posts `{type: "pp-office:save-state?"}`. Before removing the frame (closing a panel, navigating inside a single-page host), check `pending` and ask the person if it is above 0: the browser's own leave warning does not run for a removed frame. Edits left unsent are kept in the browser and sent the next time the document is opened in the same browser and host.
- Token renewal: a minute before the token's `exp`, and every 15 s after until a newer one arrives, the editor posts `{type: "pp-office:token-request"}`. Answer with `pp-office:token`. Without a valid token the editor stays offline and keeps edits in the browser.
- Rename: when the document's name changes (here, by another person or by an agent) the editor posts `{type: "pp-office:renamed", id, name}`. Every open editor that may see the change posts it, so handle it as idempotent. A host that must not trust the page should read the name from `GET /api/docs/{id}`. Renames made while nobody has it open are not reported.
- Colours: `pp-office:theme` takes shadcn's names (`background`, `foreground`, `popover`, `primary`, `primaryForeground`, `accent`, `mutedForeground`, `border`, `input`, `ring`, `destructive`, `radius`) and the editor's own (`brandInk`, `brandSoft`, `lineStrong`, `hover`, `toolbarBg`, `controlActive`, `font`). `popover` is every raised surface: menus, dialogs, bars.
- Language and light or dark: put `lang=vi|en` and `theme=light|dark` beside `embed` in the frame's address. Without them the editor follows the browser. A theme change can also be sent live as `mode` in `pp-office:theme` (`null` goes back to the system); a language change needs the frame loaded again. The paper and the sheet stay light.
- Theme: the host may post `{type: "pp-office:theme", theme}` at any time; send it before the token to avoid a flash of the default look. Names: `brand`, `brandInk`, `brandSoft`, `line`, `lineStrong`, `hover`, `toolbarBg`, `controlActive`, `radius`, `font`. `null` restores one; unknown names and values CSS refuses are ignored. A font must already be available to the editor's page (an installed one). The grid, the page and dark mode are not themed.
- Sharing and `@` mentions are the host's. It may post `{type: "pp-office:host", share?: boolean, people?: [{id, name}]}`: with `share`, the editor shows a Share button that posts `{type: "pp-office:share", id}`; `people` are offered after `@` in comment boxes, and a comment naming one posts `{type: "pp-office:mention", id, people: [id], text}`. These messages are requests from a page: the host checks who may share, and who may be told, before acting. Comments in document text only; `@` in the body of a document or a cell is plain text.
- Going back is the host's too. With `home: true` in `pp-office:host`, the editor's logo posts `{type: "pp-office:home", id}` and the host decides where to go. Without it the logo opens the editor's own document list for an admin, and does nothing for anyone else.
- So is the inbox. With `inbox: <unread count>` in `pp-office:host`, the title bar shows a bell with that count; pressing it posts `{type: "pp-office:inbox", id, rect: {top, left, width, height}}`, the button's place in the frame, and the host opens its own list there. The editor keeps no notifications itself.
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
3. Webhooks: edited, renamed, commented, mentioned (missing; an open editor reports renames and mentions to its host by message).
4. Embedding: open inside the host's frame, host supplies the share button and people list (exists).

## How a drive stores a workbook

The drive keeps a pointer entry (`type`, workbook id, name, folder, permissions), not a file, as Google Drive does for Google Sheets.

- Open: the PP Office editor. Preview: the same, read-only.
- Download: export `.xlsx` on demand.
- An uploaded `.xlsx` stays an ordinary file. "Open with PP Office" creates a new workbook from it; the two do not sync.
- Backups must copy PP Office data. `.xlsx` exports lose history and some objects.
- A desktop sync client should write a shortcut, not an editable `.xlsx`.

## Revoking access

A token lasts until `exp`. To end it sooner, call `POST /api/revoke` with the API key: `{"sub": "<user>", "doc": "<id>"}` (omit `doc` for every document). Tokens of that user issued up to that moment are refused and their sockets close. Put `iat` in tokens: without it a revoked user is refused for an hour, newer tokens included. `admin` counts only on a `write` token.
