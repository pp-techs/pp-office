# Text documents (Docs)

Status: D1–D4 built (2026-12-02): server, collaborative editor, comments, history, agent API and `.docx`. D5 (2026-12-03): Google-Docs-like editor (menu bar, formatting, page setup). See [milestones.md](../project-pdr/milestones.md).

## Model

A text document is a **Yjs document**. Its content is the XML fragment `default`, shaped the way Tiptap's collaboration binding (`@tiptap/y-tiptap`) writes it:

- one element per editor node, named after it (`paragraph`, `heading`, `bulletList`, `orderedList`, `taskList`, `listItem`, `taskItem`, `blockquote`, `codeBlock`, `horizontalRule`, `image`, `inlineImage` (a picture in the line, beside text or other pictures; a `.docx` or Markdown picture alone in its paragraph stays an `image`), `table`, `tableRow`, `tableHeader`, `tableCell`, `hardBreak`, `pageBreak`, `tableOfContents` (an empty block; its entries are worked out from the headings), `pageNumber` (inline)), with node attributes as element attributes holding JSON values (`level` stays a number);
- paragraph and heading layout as attributes: `textAlign`, `lineHeight` (a multiple), `spaceBefore`, `spaceAfter`, `indent` (points, where the lines start), `firstLine` (points from `indent` for the first line; negative is hanging), `indentRight` (points); `image` has `width`, `height` (CSS pixels); `table` has `borderless: true`, `borderColor` (`#rrggbb`), `borderWidth` (points); cells (`tableCell`, `tableHeader`) have `colwidth` (an array of CSS pixels, one per column the cell spans), `background` (`#rrggbb`), `verticalAlign` (`middle` or `bottom`);
- text as `XmlText` whose formatting attributes are the marks: `bold: {}`, `italic`, `underline`, `strike`, `code`, `superscript`, `subscript`, `link: {href}`, `textStyle: {color, fontFamily, fontSize: "13pt"}`, `highlight: {color}`, `comment: {id}`. Two overlapping marks of one type get a `--hash` suffix, which the reader strips.
- the page in `Y.Map("page")`: `width`, `height`, `top`, `right`, `bottom`, `left` in millimetres (A4 with 25.4 mm margins when absent). It sets the editor's page width and margins, the print `@page` rule, `export.html` and the `.docx` section.
- the header and footer every page shows in the XML fragments `header` and `footer`, shaped like `default`. An empty one (or one holding only an empty paragraph) is no header. Print and `export.html` show them as `@page` margin boxes (text and the page number, in the box the first paragraph's alignment names); `.docx` writes them as the section's default header and footer parts.

A new document always holds one empty paragraph. Without it the first keystroke would create the paragraph, and undoing that keystroke would remove it, after which redo left an extra empty paragraph.

The browser edits with Yjs (JavaScript) through Tiptap; the server holds the same state with Yrs (`crates/text`). Yjs and Yrs share the v1 binary update format, so replicas converge without the server transforming anything. Unlike workbooks, the browser does **not** run the Rust core for text documents.

`crates/text/src/model.rs` is the plain Rust view of a document (`Block`, `Inline`, `Marks`) that Markdown, HTML and `.docx` go through. `yjs.rs` reads and writes it. The browser's binding **deletes** content that does not fit the editor schema, so `model::normalize` runs before anything is written: a list item starts with a paragraph, a table cell holds at least one block and no table, a quote is not empty, a heading level is 1–6.

## Ordering and durability

The rules are the workbook rules ([sync-and-storage.md](sync-and-storage.md)):

```
browser (Tiptap + Yjs) ─ws: {"t":"update","u":base64}─┐
                                                       ├─► room thread (TextRoom: Yrs Doc + rev) ─► SQLite
agent (HTTP / MCP edits, imports) ─────────────────────┘
```

- Every update gets the next revision and is written to `ops.bin` **before** it is applied, acknowledged or broadcast. If the write fails nothing has changed and the author is told `storage`.
- There is no base revision and nothing to rebase: an update means the same thing whatever it follows. A client keeps unacknowledged updates and sends them again after reconnecting; the room recognises a client id (`cid`) it has seen, and applying a Yjs update twice changes nothing.
- An empty update is acknowledged with the current revision and not logged.
- Replay applies the logged updates in order; one that Yrs refuses is skipped the same way live and on replay, so both reach the same state.
- Snapshots (every 500 revisions and on close) are the whole state as one Yjs update. History, named versions and copies of a revision work as for workbooks; a copy takes the original's images.
- Limits: 4 MB per update. Images go in the `assets` table, not inside the document.

## Joining

The client loads `GET /docs/{id}/snapshot` (header `x-rev`), then opens `ws?since=rev`. `welcome` carries `kind` and the updates logged since, each as `{"rev","u","cid","name"}`. A client more than 5000 revisions behind is told to reload.

Presence uses the existing `presence` frame and is never stored: `sel` is `{client, aw}`, where `aw` is a base64 Yjs awareness update (cursor, selection, name, colour) that `CollaborationCaret` draws.

## Editor (`web/src`)

- `text-sync.ts`: `TextSession` loads the snapshot, joins the socket, batches local updates for 40 ms into one merged update, keeps them until acknowledged and resends them on `welcome`. It also opens a past revision read-only (`frozen`).
- `text/extensions.ts`: Tiptap 3 with StarterKit (its own undo off), text style, colour, font family and size, highlight, alignment, task lists, tables, resizable images, placeholder, character count, `Collaboration` and `CollaborationCaret`, plus the `comment` mark. Image `src` is stored as `asset:<hash>` and shown from `/docs/{id}/assets/{hash}`.
- `text/format.ts`: superscript and subscript marks, paragraph layout (line spacing, space before and after, indent in 36 pt steps, first-line and hanging indents, right indent; in a list, indent nests), changing text case (Định dạng › Văn bản › Viết hoa; keeps the formatting and the selection), the page break node, tables (lines, cell fill and alignment, column widths: every column gets its drawn width before one is dragged, so the grid stays whole), a font family that falls back to serif or sans-serif when the font is missing, and Google Docs shortcuts (`Ctrl+.`/`Ctrl+,`, `Ctrl+Shift+.`/`,` size, `Ctrl+]`/`[` indent, `Ctrl+Alt+0…6` styles, `Ctrl+Shift+7/8/9` lists, `Ctrl+Enter` page break). `text/keys.ts`: Tab, redo with `Ctrl+Y`, clear formatting (keeps links and comments), Backspace into a table, Home and End to the edges of the line on screen (Chromium on a Mac scrolls the page instead). `text/toc.ts`: the table of contents (Chèn › Mục lục), a block listing the top-level headings as they are, with the page each starts on in print layout; a click goes to the heading. `text/headers.ts` and `ui/page-frames.tsx`: headers, footers and page numbers. In print layout every sheet shows a copy of each in its margins; a double click (or Chèn › Đầu trang và chân trang, Chèn › Số trang) edits the part right there, in an editor of its own bound to its fragment, and the toolbar works on it; Escape or a click in the body goes back. A page number shows the number of the sheet it is on. `text/paint.ts`: paint format. `text/page.ts`: the page map (`width`, `height`, `top`, `right`, `bottom`, `left` in millimetres; `color` as `#rrggbb`, absent for white). `ui/text-ruler.tsx`: the ruler above the page, lined up with the sheet; its handles drag the left and right margins (whole millimetres) and the left, first-line and right indents of the paragraphs at the caret, or move a quarter centimetre with the arrow keys; a guide line follows a drag down the page. In print layout a vertical ruler beside the sheet in the middle of the window drags its top and bottom margins. Xem › Hiện thước kẻ hides both. `text/pages.ts`: print layout. After each layout it measures the top-level blocks (list items one by one) and puts a widget before the first block that would cross a page's bottom: the rest of the page, its bottom margin, a grey band, the next top margin. A page break ends its page the same way. Nothing goes into the document; a block taller than a page is not split. Off on narrow screens and from Xem › Bố cục in (kept per browser).
- Look: Google Docs' defaults, Arial 11 pt, lines at 1.15, no space between paragraphs, headings H1 20 pt … H6 11 pt italic grey, not bold, list text half an inch in. Line spacing counts, as in Word and Google Docs, in the font's own line height (about 1.15 em, `LINE_FACTOR`), so "1.15" is CSS `line-height: 1.3225`. `.docx` export and `export.html` use the same defaults.
- Undo is Yjs's `UndoManager`: only the person's own edits, merged when typed within 500 ms.
- `ui/text-editor.tsx`: title (rename), connection state, people present, comments and history panels, images by paste, drop or toolbar (upload to `assets`), `Ctrl+K` link, `Ctrl+Alt+M` comment, word count, zoom (kept per browser). Print CSS hides the chrome so the browser's "Save as PDF" gives a clean document on the document's paper.
- `ui/text-menus.tsx`: the menu bar (Tệp: new, open, import, download `.docx`/`.md`/`.html`/PDF, version history, page setup, print; Chỉnh sửa: undo, redo, select all, find and replace; Xem: zoom, outline, comments, full screen; Chèn: image, table, rule, link, comment, special characters, page break, table of contents, headers and footers, page numbers, code block; Định dạng: text, paragraph styles, alignment and indent, line and paragraph spacing, lists, table, quote, clear formatting; Công cụ: word count; Trợ giúp: shortcuts). `ui/text-toolbar.tsx`: undo, redo, print, paint format, zoom, style, font, size − n +, bold, italic, underline, colours, link, comment, image, table, alignment, spacing, lists, indent, clear formatting. `ui/text-dialogs.tsx`: indentation options (left, right, special: first line or hanging, in cm, as Google Docs counts them), page setup (paper from a list or typed in, 5–100 cm a side; orientation; margins in cm; page colour), custom spacing and table properties (line width and colour, cell fill, vertical alignment, column width in cm; from the toolbar when the caret is in a table, Định dạng › Bảng, or right-click in a table).
- `ui/text-tools.tsx` with `text/find.ts`: find and replace (`Ctrl+F`, `Ctrl+Shift+H`; matches across formatting within a paragraph, from the caret on, case option; replace keeps the formatting; replace-all is one undo step; matches are decorations, so nobody else sees them), the outline of headings (Xem › Hiện dàn ý, kept per browser), word count (`Ctrl+Shift+C`, for the selection too), special characters, the link bubble (open in a new tab, change, remove), the list of shortcuts (`Ctrl+/`).

## Comments

A comment is the mark `comment{id}` on the text (marks do not overlap; a new comment over commented text replaces the mark) plus a thread in `Y.Map("comments")`: `{quote, author, ts, resolved, messages: Y.Array<{id, author, ts, text}>}`. Because both live in the Yjs document they merge, undo and travel with history like the text. Deleting all commented text leaves an orphan thread, shown as such in the panel.

## Agents

Agents do not need to know Yjs. An edit is made on a **copy** of the document (Yrs client id `0x7f000001`), and the difference is sent through the room as one ordinary update, so it is written down before it applies. A request's edits apply all together or not at all.

- `GET /docs/{id}/content?format=markdown|blocks`: Markdown of the whole document, or `[{id, type, markdown}]` per top-level block, both with `comments`. A block id is the Yjs id of its element (`<client>-<clock>`): stable while the block exists, gone when it is replaced.
- `POST /docs/{id}/edit` `{"edits":[…], "key"?}`: `append`, `insert` (`after` a block id, or at the start), `replace` a block, `delete` a block, `replaceText` (`find`, `replace`, `all`; keeps formatting), `comment` (`find`, `text`), `reply` (`thread`, `text`), `resolve` (`thread`, `resolved`). Content is Markdown (GFM tables, task lists, `<u>`, `<mark>`). A repeated `key` is answered with the revision it got and not applied again.
- MCP: `list_documents`, `create_document`, `read_document`, `edit_document`.

The node and mark names must stay identical between the Tiptap schema and the Rust reader and writer; `tests/schema.rs` checks the server against `tests/fixtures/schema.json`, made from the Tiptap schema by `web/scripts/schema.ts` (part of the web build); `tests/fixtures/yjs.json` (written by real Yjs and y-tiptap) and the Playwright tests cover the stored layout.

## Interchange

- **Markdown** (`export.md`, agent input): round trips headings, inline marks, links, lists (nested, ordered with start, tasks), quotes, code, rules, images, tables. Neighbouring lists of one kind alternate markers (`-`/`*`, `.`/`)`) so they stay apart. Text colour, alignment and cell spans have no Markdown form.
- **HTML** (`export.html`): standalone page with images inlined as data URIs; links other than `http`, `https`, `mailto`, `tel` are dropped.
- **`.docx`** (`crates/text/src/docx.rs`, feature `docx`): see below.

### `.docx`

Import is `POST /docs/import` with a `.docx` name (or a zip holding `word/document.xml`); export is `GET /docs/{id}/export.docx`. Both return a **report** of what did not carry: the import answer has `report`, the export the `x-report` header (JSON), and the editor shows it in a banner.

| Carried | How |
| ------- | --- |
| Headings | paragraph styles named `heading N`, `Title`/`Subtitle`, or an outline level |
| Bold, italic, underline, strike, colour, highlight, code, superscript, subscript | run properties; highlight names map to colours; monospace fonts mean code |
| Font, size, colour | the run's own, else the paragraph style's, else the document defaults (theme fonts resolved). Headings take their Word style's look (size, bold, italic, colour), as Google Docs imports them. What the editor shows anyway (Arial, 11 pt and black in a paragraph, the level's size in a heading) is left unsaid. Highlight `white` or `none` marks nothing |
| Paragraph spacing and indent | `spacing` (before, after, proportional line) from the paragraph, its style, else `docDefaults` (Word's own default: single lines, no space); `ind` left/start, right/end, firstLine, hanging (outside lists). Values equal to the editor's defaults are dropped, except a heading's space |
| Page breaks | `w:br type=page`, `pageBreakBefore`, a section ending on a new page |
| Paper and margins | the last section's `pgSz` and `pgMar` |
| Headers, footers, page numbers | the last section's default `headerReference`/`footerReference` parts; `PAGE` fields (simple or complex) stay page numbers, other fields keep their shown result |
| Table of contents | a `Table of Contents` document part (`sdt`) becomes the editor's; export writes one with the entries filled in and Word's `TOC` field, so Word can update it |
| Page colour | `w:background` (export also writes `displayBackgroundShape` so Word shows it) |
| Borderless tables | table borders `nil`/`none`/white (own, else the table style's), or every cell hiding its borders |
| Table lines | the table's own `tblBorders`, else its style's: width and colour (1 pt black, the default, is left unsaid) |
| Column widths, cell fill and alignment | `tblGrid` (kept unless the columns are equal across a page-wide table), `shd` fill, `vAlign`. Export writes a fixed grid when every column has a width |
| Image size | `wp:extent` |
| Links | external hyperlinks; internal bookmarks keep their text |
| Lists | numbering (own or from the paragraph style): bullet vs numbered, start, nesting by level; items starting with ☐/☑/☒ become task items |
| Quotes, code blocks | paragraph styles with "quote" or "code" in the name; neighbouring paragraphs join |
| Tables | cells, header rows, `gridSpan`, `vMerge`; a table inside a cell becomes text |
| Images | PNG, JPEG, GIF, WebP stored as assets (8 MB each, 40 MB per file) |
| Alignment, line breaks, tabs, tracked insertions, other fields' results | kept |

Comment threads go both ways (`docx_comments.rs`): each message is a Word comment, replies and resolved state are in `commentsExtended.xml`, and authors are plain names from the file. Where two threads cover the same text only one keeps its mark (reported). Comments in headers and footers are dropped. A comment on a point (an empty range, or one over spaces only) takes the word before it, or else the one after (on an empty line, the first word of the next line with text), so it has text to mark and to go back out with.

A part whose elements nest more than 128 deep (Word's tables in tables stay far below) is refused: `cannot read this file as .docx: bad XML: elements nested too deeply`. The parser recurses once per level, and a file nesting thousands would abort the server.

Reported and left out: footnotes, endnotes, section page counts (kept as their text), column breaks, equations, text boxes, shapes, tracked deletions, EMF/WMF/TIFF images. On export: comments whose text is gone, WebP images and images from other sites (written as links). A Word list that continues its numbering across other paragraphs imports as separate lists each counting from their own start.

Export writes styles Word knows (`Heading1`…, `Quote`, `Code`, `ListParagraph`, `Hyperlink`, `TableGrid`) with Google Docs' defaults, one numbering instance per list, the document's paper and margins, and images at their stored size (else their pixel size) capped at the text width. Checked with `officecli validate` and `pandoc`; not yet opened in Word or LibreOffice.

## Testing

- `crates/text/tests/sync.rs`: concurrent clients converge, the log replays to the same document, a failed write changes nothing, bad and empty updates, updates written by JavaScript Yjs (`tests/fixtures/yjs.json`, made by `web/scripts/text-fixture.ts`).
- `tests/convert.rs`: Markdown round trip through the Yjs layout, formatting not spilling into the next run, invalid shapes made valid, agent edits and comments, HTML escaping, indents, the table of contents, headers and footers (also without a page map) and their `@page` boxes.
- `tests/docx.rs` (`--features docx`): round trip, spans, formatting (fonts, sizes, spacing, page breaks, image sizes, borderless tables, paper), what is reported, hand-written packages with what Word writes (styles by name, numbering from styles, fields, tracked changes, merged cells, headers and footers with page fields, `docDefaults`, theme fonts, borderless letterhead tables), indents, the table of contents. `PP_DOCX_OUT=dir` writes samples for other tools.
- `web/tests/text.spec.ts`, `agent.spec.ts` (Playwright): two browsers editing with carets, undo of own edits only, comments, history, images, restart without loss, agent edits showing live, MCP, downloads, `.docx` out and back in.
- `web/tests/text-keys.spec.ts`: Google Docs habits (Tab, links from the caret, resolved comments, clear formatting, tables, trailing paragraphs, redo). `text-format.spec.ts`: defaults, font and size, superscript, spacing and indent, page breaks, borderless tables, image resize, page setup, paint format, the menu bar, formatting through `.docx`; each checked as far as the server's export. `text-basics.spec.ts`: text case, the table of contents (entries keep up, page numbers, going to a heading), headers, footers and page numbers (every sheet, editing in place, the toolbar, exports, `.docx` out and back in). `text-tools.spec.ts`: find and replace, outline, word count, special characters, link bubble, shortcuts. `text-pages.spec.ts`: print layout (text flows onto the next sheet, `Ctrl+Enter`, zoom, page setup, turning it off), the rulers and indentation options and table formatting (default lines, properties dialog through the export, dragging a column, the right-click menu).
