# Vendored crates

## ironcalc_base 0.9.1 (MIT OR Apache-2.0)

The spreadsheet engine, vendored so pp-office can reach a few internals.
Local changes, all in `src/user_model/common.rs` under the
"pp-office additions" marker:

- `UserModel::model_mut` — mutable access to the inner `Model`.
- `UserModel::history_depth`, `clear_history`.
- `UserModel::revert_external_diffs` — apply a flushed diff list in reverse.
- `UserModel::is_evaluation_paused`.
- `src/actions.rs`: moving rows or columns carries values as they are instead of
  typing their text again (text such as "42" stayed text).
- `move_rows_exact`, `move_columns_exact`: moves that ignore hidden lines.
- `update_style` accepts the `font.name` path.

- Google Sheets functions in `src/functions/google.rs` (SPLIT, JOIN, FLATTEN,
  COUNTUNIQUE, REGEXMATCH, ISEMAIL, ARRAYFORMULA), wired into `functions/mod.rs`
  and `expressions/parser/static_analysis.rs`.
- `QUERY` in `src/functions/query.rs`: select, count/sum/avg/min/max, where,
  group by, order by, limit, offset, label. `like`, `matches`
  and date literals and `+ - * /` are read; `pivot` and `format` are not and give `#VALUE!`.
- `function_names()` is exported for formula autocomplete.
- ROUND, ROUNDUP, ROUNDDOWN accept one argument.
- `expressions/parser/static_analysis.rs`: `is_array_argument` — no automatic `@`
  inside the array arguments of SUMPRODUCT, SUMX2MY2, SUMX2PY2, SUMXMY2, MMULT,
  MDETERM, MINVERSE and LOOKUP's vectors, on import or export (Excel evaluated
  them as arrays before dynamic arrays).
- `src/functions/information/mod.rs`: ISNUMBER, ISTEXT, ISNONTEXT, ISLOGICAL,
  ISBLANK, ISERROR, ISERR, ISNA test each element of a range or an array
  (`is_test`); their static analysis is `scalar_arguments`.
- `src/constants.rs`, `src/worksheet.rs`: sizes in pixels as Excel and Google
  Sheets draw them: a column width unit is 7 px (was 9), a point of row height
  4/3 px (was 1.5625), rounded to whole pixels; a new sheet's columns are 100 px
  and its rows 21 px (were 90 and 25).
- A number locale apart from the formula syntax locale (`Model::number_locale`,
  `set_number_locale`, `get_number_locale` in `src/model.rs`; set in
  `new_empty.rs` and `from_workbook` to the workbook's locale, and follows
  `set_locale` until set on its own; not saved in the workbook). Used by
  `get_formatted_cell_value`, `TEXT` and `VALUE` (`functions/text/common.rs`),
  `cast_number` (`src/cast.rs`; in a locale whose decimal mark is not "." it
  reads that locale first, then English), the criteria of the *IF(S)
  functions (`functions/util.rs` `criterion_number`, `functions/statistical/if_ifs.rs`)
  and of the database functions (`functions/database.rs`).
  `formatter/format.rs`: `parse_plain_number`. Lexer, parser, stringify,
  `move_formula`, cell input (`formula_without_prefix` uses `cast_number_in`
  with the syntax locale) keep `locale`.
- `src/locale/vi.rs`: a Vietnamese locale (CLDR `vi`) built in code and added
  to the map read from `locales.bin` (`src/locale/mod.rs`).

To upgrade: replace the directory with the new release and re-apply these.

## `ironcalc` 0.9.1 (xlsx import/export)

- `src/import/tables.rs`: a table with `displayName` but no `name` is read
  instead of failing the whole file.
- `src/import/util.rs`: `indexed="65"` (system background) is white, not black.
- `tests/` removed.
- `src/import/util.rs`: `get_number` reads "1.0" as 1 (frozen panes from Google Sheets).
- `src/import/worksheets.rs`: a comment with an empty `<t>` no longer panics.
- `src/import/conditional_formatting.rs`: `parse_x14_dxf_rule` reads text,
  `cellIs`, blanks, errors, duplicate and unique rules from the x14 extension,
  where OnlyOffice and WPS write every rule (only `expression` was read).
- `src/import/styles.rs`: font sizes written as decimals (`14.000000`, OnlyOffice)
  are read (`font_size`), they were 11; a border side `style="none"` is no
  border, it was a thin line; border style names are matched in any case
  (`mediumDashed`), `dotted` is read.
- `src/export/styles_util.rs`: border styles are written in the file's camelCase
  (`mediumDashed`, `slantDashDot`).
- `src/import/styles.rs`: every part of `styles.xml` is optional; a file
  without `<cellStyleXfs>`, `<cellStyles>`, `<fonts>`… opens with the defaults
  instead of panicking.
- `src/export/worksheets.rs`: `excel_error` writes IronCalc's own errors as
  Excel ones (`#CIRC!` → `#REF!`, `#ERROR!` → `#VALUE!`, `#N/IMPL` → `#NAME?`).
- `src/import/worksheets.rs`: an `inlineStr` cell with no `<is>` is an empty
  cell with its style, not an empty string.
- `src/import/styles.rs`: `<b val="false"/>`, `<i val="0"/>`, `<strike val="off"/>`
  and `<u val="none"/>` are off (`on`, `underline_on`), in cell and
  conditional formatting fonts; any such element turned the style on.
- `src/import/styles.rs`, `src/import/theme.rs`: a font with no `<sz>` or
  `<name>` takes the first font's; when the first font has no name either, the
  theme's minor or major typeface (`<scheme>`, `ThemeFonts`), else Calibri /
  Calibri Light. Fonts without a name were empty, without a size 11.
- `src/import/worksheets.rs`: a cell with no `<v>`, or an empty one, of type
  `n`, `b`, `e` or `d` and no formula is an empty cell with its style; it was 0
  (or FALSE).
- `src/types.rs` (ironcalc_base), `src/import/styles.rs`, `src/export/styles_util.rs`:
  `BorderStyle::Hair`, Excel's finest line, was read as thin. It is the last
  variant, so bitcode keeps the numbers of models stored before it (nine and
  ten variants pack alike).
- `src/import/sheet_data.rs`: a `<c>` without `r` is the cell after the last in
  its row, and a `<row>` without `r` the row after the last (the schema makes
  both optional; `InlineString.xlsx` from Apache POI has them). Both were an
  error, and an empty row with no `r` too.
- `src/import/xml.rs` (`relationship_id`), `workbook.rs`, `worksheets.rs`: `r:id`
  is read in ISO 29500 Strict's namespace (`purl.oclc.org/ooxml/…`) as well as
  the transitional one; a Strict workbook had no sheets.
- `src/import/worksheets.rs`: a sheet the workbook lists but whose relationship
  is missing is an error, not a panic (`rels[…]`).
- `src/import/styles.rs`: a `cellStyle` without `name` is read (the name is
  optional); a font or a `dxf` inside `mc:AlternateContent` (Hancom Office) is
  the one in `mc:Fallback`, in the same place.
- `src/functions/lookup_and_reference/mod.rs` (ironcalc_base): VLOOKUP and
  HLOOKUP read a table of more than 4096 rows or columns (`$D:$E`) only as far
  as the sheet's last cell, not to the millionth row; 300 such lookups took 13 s
  and a workbook with a few thousand over 90 s. A sorted lookup also ignores
  blank cells at the end of its table: `VLOOKUP(25,A:B,2)` over 10, 20, 30 read
  0 instead of the value for 20.
