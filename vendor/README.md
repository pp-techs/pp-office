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

To upgrade: replace the directory with the new release and re-apply these.

## `ironcalc` 0.9.1 (xlsx import/export)

- `src/import/tables.rs`: a table with `displayName` but no `name` is read
  instead of failing the whole file.
- `src/import/util.rs`: `indexed="65"` (system background) is white, not black.
- `tests/` removed.
- `src/import/util.rs`: `get_number` reads "1.0" as 1 (frozen panes from Google Sheets).
- `src/import/worksheets.rs`: a comment with an empty `<t>` no longer panics.
