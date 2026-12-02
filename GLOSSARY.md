# PP Office

A self-hosted office suite where people and agents edit the same documents live. The native document is the source of truth; Office files only come in and go out.

## Documents

**Document**:
Anything the suite stores and people open by link; it is either a workbook or a text document.
_Avoid_: File

**Workbook**:
A document of spreadsheets, edited in Sheets.
_Avoid_: Spreadsheet file, sheet (a sheet is one tab of a workbook)

**Text document**:
A document of formatted text, edited in Docs.
_Avoid_: Doc, word file

**Sheets**, **Docs**:
The two editors of the suite. "Docs" is never the project's documentation folder.

## Text documents

**Block**:
A top-level piece of a text document (paragraph, heading, list, table, image, …) that agents address by its id.
_Avoid_: Node, element

**Comment thread**:
A discussion anchored to a span of text, with replies and a resolved state.
_Avoid_: Note, annotation

**Print layout**:
How a text document is shown by default: sheets of the page setup's paper with a grey band between them; text that does not fit goes onto the next sheet. Worked out in the browser, never stored.
_Avoid_: Pagination (for the stored document)

**Pageless**:
The other way to see a text document (Xem › Bố cục in off, and on phones): one continuous sheet, no page boundaries on screen.

**Page setup**:
The paper size, orientation, margins and page colour a text document is printed and exported with.

**Header / footer**:
The text every page of a text document shows in its top or bottom margin, the same on all pages; it may hold a page number. Kept with the document, not in its body.
_Avoid_: Running head, margin text

**Page number**:
A field in a header, footer or the body that shows the number of the page it is printed on.

**Table of contents**:
A block that lists a text document's headings, kept up to date by itself; only the block is stored.
_Avoid_: Index, outline (the outline is the side panel of headings)

**Page break**:
A mark in a text document that starts a new page when printed or exported.

**Suggesting mode**:
Editing where changes are kept as suggestions that someone accepts or rejects. Planned, not built.
_Avoid_: Track changes (that is Word's name for it)

**Interchange report**:
The list of what an import or export of an Office file could not carry.
_Avoid_: Warnings, conversion log
