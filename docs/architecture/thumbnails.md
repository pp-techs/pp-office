# Thumbnails

A host that lists documents (PP Hub) shows a small picture of each. PP Office makes and keeps them, because only it knows when a document changes: the host holds a pointer, not the content. The HTTP contract is in [http-and-agent-api.md](../codebase/http-and-agent-api.md#thumbnails).

## Drawn on the server

`crates/thumb` draws the picture in Rust from the document the server already holds.

| Considered | Why not |
| ---------- | ------- |
| The editor captures the page and uploads it | documents made or changed only by imports, agents or MCP have no picture, or an old one, until somebody opens them; needs an upload route that trusts a browser's picture, and screen capture of a text document is fragile |
| The host exports `.docx`/`.xlsx`, converts to PDF and rasterises | depends on an office converter, two conversions lose formatting, and the host still cannot tell when to do it again |

At 640 pixels the shape of a page matters more than exact layout, so a small renderer is enough: no browser, no external program, a few milliseconds per document.

## What is drawn

- **Text document**: the first page in its paper's proportions (A4 is 453×640): page colour, margins, header and footer, headings, paragraphs with their formatting, lists, tables, quotes, code, pictures, table of contents. Sizes follow the editor's stylesheet; line breaking is simpler than a browser's.
- **Workbook**: a 16:9 picture (640×360), the shape of a card in a file list, of the first visible sheet without row and column headers. It starts at the first row and column with text or a picture (looked for in the first 100 rows and 50 columns) and shows 440 to 1120 CSS pixels across, depending on how wide the first 20 rows of content are. Charts are not drawn. Drawn: pictures, widths, heights, merges, fills, borders, fonts, number formats, conditional formatting, checkboxes. Which sheet somebody has open is a matter for their browser and is not stored.

Text uses the bundled Arimo, Tinos and Cousine (the widths of Arial, Times New Roman and Courier New), with the Vietnamese subsets; every other family is drawn with the one of its kind. The fonts are built into the server, so the machine needs none. `web/scripts/thumb-fonts.ts` writes them from the editor's `@fontsource` packages.

## When

Nothing is drawn when a document is edited. A request for a thumbnail compares the stored picture's revision with the document's:

```
GET thumbnail ─► stored picture current? ── yes ─► send it (or 304)
                        │ no
                        ▼
                 draw on a task of its own (two at a time)
                        │
     nothing stored: wait for it          something stored: wait up to 2 s,
                                          then send the old one
```

An open document is read from its room (a workbook is drawn on the room's thread, which takes milliseconds); a closed one is loaded from disk without opening a room. A new version of the renderer (`pp_office_thumb::VERSION`) makes every stored picture old.

## Storage

Table `thumbnails`, one row per document: revision, renderer version, PNG (a few kilobytes). A picture never replaces one of a later revision. Deleting a document deletes its row. A copy of a document gets its own picture the first time it is asked for.

## Bounds

A document's content is untrusted: nesting depth, table size, pictures decoded (count, dimensions, memory) and glyphs drawn are all limited.
