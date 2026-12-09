# `.xlsx` interchange

`.xlsx` is an import and export format, never the stored document.

- Import: IronCalc reads cells, formulas, styles, tables and conditional formatting into the model; `crates/core/src/xlsx_objects.rs` then reads what the library does not and turns it into sheet objects.
  - Conditional formatting is read from the main list and from Excel's `x14` extension, where OnlyOffice and WPS write every rule (text, cell value, blanks, errors, duplicates, formulas, icon sets, data bars).
  - Formulas written before dynamic arrays get the automatic `@` in scalar positions, except inside an argument that Excel evaluated as an array (SUMPRODUCT, SUMX2MY2, SUMX2PY2, SUMXMY2, MMULT, MDETERM, MINVERSE, LOOKUP's vectors): `SUMPRODUCT(--ISNUMBER(SEARCH("S",C9:AF9)))` counts the cells, as in Excel.
  - A cell or a row may leave out `r` (it is the one after the last); ISO Strict workbooks (`purl.oclc.org/ooxml` namespaces) are read; fonts and differential formats inside `mc:AlternateContent` (Hancom Office) are read from their `Fallback`; a cell style may have no name.
  - Every part of `styles.xml` is optional: a file without `<cellStyleXfs>`, `<cellStyles>` or the others opens with the defaults.
  - A font that does not say its size or name has the first font's; when no font names itself, the theme's body or heading typeface (its `scheme`), else Calibri.
  - Border lines keep their style, the finest (`hair`) included; `dashed`, `dashDot` and `dashDotDot` become thin lines.
  - A cell with a type but no value (`<c t="n"/>`, as many exports write for formatted blanks) is an empty cell with its format, not 0.
  - Google Sheets writes an array result (IMPORTRANGE, FILTER, QUERY…) as `IFERROR(__xludf.DUMMYFUNCTION("…"), first value)` in its first cell and a `"COMPUTED_VALUE"` fragment in each other cell. Those fragments become the values the file saved, as Google and Excel show them; the first cell stays a formula.
- Export: IronCalc's own errors are written as Excel's (`#CIRC!` as `#REF!`, as Google Sheets shows a circular reference; `#ERROR!` as `#VALUE!`; `#N/IMPL` as `#NAME?`).
- Export: IronCalc writes the package; `xlsx_objects.rs` rewrites it, adding XML and parts for the sheet objects.

## Carried by `xlsx_objects.rs`

| Object | Import | Export |
| ------ | ------ | ------ |
| Images | drawing anchors (one-cell, two-cell, absolute), drawn inside the box as `fillRect` insets say (a cropped picture, `srcRect`, is shown whole); PNG, JPEG, GIF, WebP, BMP, SVG | one-cell anchors; SVG is skipped |
| Charts | column, bar, line, area (stacked or not), pie, doughnut, scatter, and their 3D variants as the flat type; the title (its text, a cell, or Excel's automatic one); series down columns or along rows | one-cell anchor in the same drawing as the pictures; one series per column (per row with `byRow`), names and labels as references, cached values, title, type and stacking |
| Comments | threaded comments with replies, authors, times and resolved; else legacy notes (no timestamp) | threaded comments plus a note for older programs; one thread per cell (open threads joined, else the last resolved) |
| Data validation | list (typed or from a range), checkbox, whole, decimal, text length, date; also Excel's `x14` extension | same, as standard `dataValidation` |
| Filter | the sheet's `autoFilter`, value lists | same |
| Formatting of parts of a cell's text | runs of rich shared strings, and of inline strings (`inlineStr`) in the sheet itself: bold, italic, underline, strikethrough, RGB colour, size, font (a `rich` object) | rich shared strings, while the cell still holds the same text; editing the cell in the sheet carries the runs with the text, and formatting a selected part (bold, italic, underline, strikethrough, colour, size, font) makes runs (`web/src/grid/rich-edit.ts`) |
| Tables | range, display name, header and totals row counts, column names, totals functions and labels, style options, whether it has filter buttons (a `table` object) | same; a column is named by its header cell |

A chart is drawn from one range of its own sheet (`rect`): one series per column, names on the first row (`headerRow`), labels in the first column (`labelCol`); with `byRow`, which Excel's charts often need, the range is read across, so series are rows, names are in the first column and labels on the first row. A chart is imported only when its series fit that: all on the chart's sheet, each one range, side by side in order, every name just before its values and the labels (or scatter x values) just before the first series. The look (colours, axes, legend, data labels, fonts) is the page's own on import and Excel's default on export.

A `rich` object is dropped from view as soon as the cell's text changes; copying, filling or sorting does not take it along, and it cannot be edited. Theme and indexed run colours become the cell's colour.

### Tables

A table is kept as a `table` object, so it moves and grows with inserted, removed and moved rows and columns and goes when its sheet is deleted. A duplicated sheet has no tables, and a workbook imported before tables were kept has none to export. On export:

- Names are made unique across the workbook in any case, and apart from defined names: a second `Sales` is written `Sales_2`. Ids are numbered afresh.
- A table is left out when it has no data row left, or shares cells with a merged range or an earlier table. A sheet filter that overlaps a table is left out; the table's own filter buttons stay.
- Only Excel's built-in style names (`TableStyleLight1`…`TableStyleDark11`) are written. A style the file defined itself, as Google Sheets does for every table, is not carried, and the table is written with no style; cells keep their own formatting.
- Not carried: filter conditions inside a table (its hidden rows stay hidden), calculated column formulas, per-table and per-column formats (`dxfId`), custom totals formulas as column metadata (the cell keeps its formula).

Structured references (`Table1[Amount]`, `Table1[[#This Row],[Amount]]`, `[#Headers]`…) are turned into cell references when a formula is read, and exported that way: `SUM(Table1[Amount])` becomes `SUM($B$2:$B$10)`. The formula keeps its value, but no longer reads as a table reference or grows with the table.

The library's own copy of each table (`workbook.tables`), which reads structured references typed later, is set on import and never updated. After rows or columns are inserted or removed, a new formula naming the table reads its old cells; after the sheet is renamed or deleted, the formula does not parse. SUBTOTAL also reads it to tell filtered rows from hidden ones. Export does not use it.

## Number locale

A workbook made in Google Sheets or Excel set to Vietnamese wrote `1.234,5`: `TEXT(x,"#,##0")` gave `2.535`, and `"3,3"*1000` gave 3300. The engine has two locales: the formula syntax, always `en` (`=SUM(A1,B1)`, `=3.5*2`), and a **number locale**, `en` or `vi`, kept in the workbook (`settings/numberLocale` on sheet 0, see [sync-and-storage.md](sync-and-storage.md#operations)) and changed in File > Number format.

The number locale is used for the displayed text of cells (formats and `General`), `TEXT`, and text read as a number inside a formula: arithmetic on text, `VALUE`, functions that take numbers, and the numbers and dates in criteria (`COUNTIF`, `SUMIFS`, `DSUM`…). In `vi`, text is read the Vietnamese way first and the English way after it, so `"2.48%"` is still a number, while `"1.000"` is a thousand.

On import the file's stored results of formulas are the evidence. The workbook is computed in `en` and compared with them; when some differ in a way the locale could explain (the file has text with digits, or a number where `en` gives `#VALUE!`) it is computed again in `vi`, and `vi` is kept when at least two more cells agree and none that agreed in `en` stops agreeing. Formulas with `TODAY`, `NOW`, `RAND`, `RANDBETWEEN` or `RANDARRAY` are not counted. A Vietnamese workbook whose formulas do not depend on the locale gives no evidence and imports as `en`.

Export does not depend on it: numbers are stored raw and formats and formulas in English; only the stored results are the ones computed in the workbook's locale.

## Row heights on import

A row whose wrapped or multi-line text needs more room than the file's height is made taller (up to 400 px), as Google Sheets does on opening. Widths are estimated, merged cells are left alone, and the new height is what an export writes.

## Not carried

- Charts the page cannot draw as Excel did: combo charts and charts with a second axis (several chart groups), radar, bubble, stock, surface, bar-of-pie and Excel 2016 charts (waterfall, funnel, sunburst...), chart sheets, series on another sheet or not side by side in one range, series of several areas, multi-level labels, labels or values typed into the chart, a scatter without x values. Series names typed into the chart are read as no names. "100% stacked" becomes stacked.
- Macros.
- Files protected by a password and Office 97-2003 files (`.doc`, `.xls`, the same OLE container): import refuses them and says so; they are not converted.
- A resolved thread on a cell that also has an open one (export). Programs that know only notes show resolved threads as notes.
- Input prompts without a rule, custom-formula and time validations, bounds that are not constants.
- Filter conditions that are not value lists (custom, colour, top-N, date groups), sort state.
- On export: typed lists longer than 255 characters or with a comma inside a value.

Anything not carried is dropped **silently**; there is no import or export report yet.

## Limits

Import accepts at most 64 MB per request, 8 MB per image, 40 MB of images, and 5000 sheet objects (charts included) per workbook. A part of the workbook (drawing, chart, comments, table) whose elements nest more than 128 deep is skipped, as if it were unreadable: the parser recurses once per level, and a file nesting thousands would abort the server.

## Verification status

A round-trip test is in `crates/core/tests/xlsx.rs` (run with `cargo test -p pp-office-core --features xlsx`). Exports of real company workbooks were checked with two independent readers (openpyxl, `officecli validate`). They have **not** been opened in Microsoft Excel or Google Sheets.

Charts, on 16 charts in 3 real workbooks: the 12 pies (series along a row) are imported, exported, read back by openpyxl with their references, pass `officecli validate`, and import again unchanged; the 4 combo charts (columns with a line) are left out.
