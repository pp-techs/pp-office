# `.xlsx` interchange

`.xlsx` is an import and export format, never the stored document.

- Import: IronCalc reads cells, formulas, styles, tables and conditional formatting into the model; `crates/core/src/xlsx_objects.rs` then reads what the library does not and turns it into sheet objects.
- Export: IronCalc writes the package; `xlsx_objects.rs` rewrites it, adding XML and parts for the sheet objects.

## Carried by `xlsx_objects.rs`

| Object | Import | Export |
| ------ | ------ | ------ |
| Images | drawing anchors (one-cell, two-cell, absolute); PNG, JPEG, GIF, WebP, BMP, SVG | one-cell anchors; SVG is skipped |
| Comments | threaded comments with replies, authors, times and resolved; else legacy notes (no timestamp) | threaded comments plus a note for older programs; one thread per cell (open threads joined, else the last resolved) |
| Data validation | list (typed or from a range), checkbox, whole, decimal, text length, date; also Excel's `x14` extension | same, as standard `dataValidation` |
| Filter | the sheet's `autoFilter`, value lists | same |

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
