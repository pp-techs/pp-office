# `.xlsx` interchange

`.xlsx` is an import and export format, never the stored document.

- Import: IronCalc reads cells, formulas, styles, tables and conditional formatting into the model; `crates/core/src/xlsx_objects.rs` then reads what the library does not and turns it into sheet objects.
  - Conditional formatting is read from the main list and from Excel's `x14` extension, where OnlyOffice and WPS write every rule (text, cell value, blanks, errors, duplicates, formulas, icon sets, data bars).
  - Formulas written before dynamic arrays get the automatic `@` in scalar positions, except inside an argument that Excel evaluated as an array (SUMPRODUCT, SUMX2MY2, SUMX2PY2, SUMXMY2, MMULT, MDETERM, MINVERSE, LOOKUP's vectors): `SUMPRODUCT(--ISNUMBER(SEARCH("S",C9:AF9)))` counts the cells, as in Excel.
- Export: IronCalc writes the package; `xlsx_objects.rs` rewrites it, adding XML and parts for the sheet objects.

## Carried by `xlsx_objects.rs`

| Object | Import | Export |
| ------ | ------ | ------ |
| Images | drawing anchors (one-cell, two-cell, absolute); PNG, JPEG, GIF, WebP, BMP, SVG | one-cell anchors; SVG is skipped |
| Comments | threaded comments with replies, authors, times and resolved; else legacy notes (no timestamp) | threaded comments plus a note for older programs; one thread per cell (open threads joined, else the last resolved) |
| Data validation | list (typed or from a range), checkbox, whole, decimal, text length, date; also Excel's `x14` extension | same, as standard `dataValidation` |
| Filter | the sheet's `autoFilter`, value lists | same |
| Formatting of parts of a cell's text | runs of rich shared strings: bold, italic, underline, strikethrough, RGB colour, size, font (a `rich` object) | rich shared strings, while the cell still holds the same text |

A `rich` object is dropped from view as soon as the cell's text changes; copying, filling or sorting does not take it along, and it cannot be edited. Theme and indexed run colours become the cell's colour.

## Row heights on import

A row whose wrapped or multi-line text needs more room than the file's height is made taller (up to 400 px), as Google Sheets does on opening. Widths are estimated, merged cells are left alone, and the new height is what an export writes.

## Not carried

- Charts, Excel tables (read by the library, lost on export), macros.
- A resolved thread on a cell that also has an open one (export). Programs that know only notes show resolved threads as notes.
- Input prompts without a rule, custom-formula and time validations, bounds that are not constants.
- Filter conditions that are not value lists (custom, colour, top-N, date groups), sort state.
- On export: typed lists longer than 255 characters or with a comma inside a value.

Anything not carried is dropped **silently**; there is no import or export report yet.

## Limits

Import accepts at most 64 MB per request, 8 MB per image, 40 MB of images, and 5000 sheet objects per workbook.

## Verification status

A round-trip test is in `crates/core/tests/xlsx.rs`. Exports of real company workbooks were checked with two independent readers (openpyxl, `officecli validate`). They have **not** been opened in Microsoft Excel or Google Sheets.
