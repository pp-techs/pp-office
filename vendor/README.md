# Vendored crates

## ironcalc_base 0.9.1 (MIT OR Apache-2.0)

The spreadsheet engine, vendored so pp-office can reach a few internals.
Local changes, all in `src/user_model/common.rs` under the
"pp-office additions" marker:

- `UserModel::model_mut` — mutable access to the inner `Model`.
- `UserModel::history_depth`, `clear_history`.
- `UserModel::revert_external_diffs` — apply a flushed diff list in reverse.
- `UserModel::is_evaluation_paused`.
- `update_style` accepts the `font.name` path.

To upgrade: replace the directory with the new release and re-apply these.

## `ironcalc` 0.9.1 (xlsx import/export)

- `src/import/tables.rs`: a table with `displayName` but no `name` is read
  instead of failing the whole file.
- `src/import/util.rs`: `indexed="65"` (system background) is white, not black.
- `tests/` removed.
- `src/import/util.rs`: `get_number` reads "1.0" as 1 (frozen panes from Google Sheets).
- `src/import/worksheets.rs`: a comment with an empty `<t>` no longer panics.
