# Conventions

## Invariants — do not break

1. **Every change to a workbook is an `Op`** sent through a room. Never mutate stored state another way.
2. **Applying is deterministic.** Server and browser must reach the same state from the same operations: no clocks, randomness or environment inside `Doc::apply`.
3. **A transaction is all or nothing**, and persisted before it is acknowledged.
4. **Address sheets by id.**
5. Logged operations are replayed later: change the meaning or serialized shape of an existing `Op` only with a migration. New fields need serde defaults.
6. Never take an untrusted size or path from a file or request without a bound.

## Adding an operation

1. Variant in `ops.rs` (serde tag `t`, camelCase); include it in `Op::sheet()`.
2. `doc.rs`: `validate`, `exec`, and an undo path (`preimage` for region edits, otherwise `plan_inverse`/`finish_inverse`).
3. `transform.rs`: how it moves across row/column insertion and removal.
4. `tests/gen.rs`: generate it, then run the convergence test with many seeds.
5. Web: send it from `commands.ts`; extend the MCP `apply_ops` description if agents should use it.

## Adding a sheet object

Prefer `Op::Extra` with a new `kind` over a new operation. Put `rect` or `anchor` at the top of the value so it follows the cells. Add its type to `web/src/extras.ts`, and decide its `.xlsx` behaviour in `xlsx_objects.rs` (with a round-trip test) or record that it is not carried.

## Vendored crates

Keep patches minimal and list every one in `vendor/README.md`.

## Style

- Code, comments and documentation in English. **User-facing web strings in Vietnamese.**
- Comments say why, or what a caller must know.
- The tree is **not** `rustfmt`-formatted: do not run `cargo fmt` over it inside a feature change. Match the surrounding style.
- TypeScript is `strict`; `bun run build` type-checks.
- Wire and JSON names are camelCase.
