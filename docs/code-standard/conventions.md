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

## Adding a text editor command

A command with a shortcut or a button is one entry of `web/src/text/commands.ts`: label, keys, who binds them, the access it needs and what it does. Menus, toolbar, keys and the shortcut list read it; `bun run test` fails on two commands with one shortcut.

## Changing the text document schema

A node, mark or attribute of the editor has to be read, written and converted by the server.

1. Web: the extension; `FORMATTING` or `CONTENT_MARKS` (`text/keys.ts`) for a mark. A paragraph length goes in `layoutAttributes` (`text/format.ts`), which paint format follows.
2. `bun scripts/schema.ts --write`, then `cargo test -p pp-office-text --features docx`: `tests/schema.rs` fails until `model.rs` and `yjs.rs` carry it (a paragraph length is one row of `LAYOUT`, a mark also goes in `MARKS`).
3. Decide what Markdown, HTML and `.docx` do with it. A new "left out" message is a `Left` variant, `fixtures/report.json` and words in `text/report.ts`.

## Changing how thumbnails look

Raise `VERSION` in `crates/thumb/src/lib.rs`, so that stored pictures are drawn again.

## Adding a sheet object

Prefer `Op::Extra` with a new `kind` over a new operation. Put `rect` or `anchor` at the top of the value so it follows the cells. Add its type to `web/src/extras.ts`, and decide its `.xlsx` behaviour in `xlsx_objects.rs` (with a round-trip test) or record that it is not carried.

## Vendored crates

Keep patches minimal and list every one in `vendor/README.md`.

## Style

- Code, comments and documentation in English. **User-facing web strings in Vietnamese.**
- Comments say why, or what a caller must know.
- The tree is **not** `rustfmt`-formatted: do not run `cargo fmt` over it inside a feature change. Match the surrounding style.
- Web strings: write Vietnamese inside `t("…")` (`web/src/i18n`), with `{}` for each value, and add the English to `en.ts`; `bun run test` fails when one is missing. New colours go through the variables in `styles.css`, with a dark value.
- UI outside the sheet and the page uses shadcn components (`web/src/components/ui`, Base UI, `tw:` prefix); style them by variant there, not with CSS in `styles.css`. Add one with `bunx shadcn add`.
- Fonts are self-hosted from `@fontsource` packages: the list is in `web/scripts/fonts.ts` (`bun run fonts` writes `fonts.css`, `fonts-catalog.ts` and the licences); a family with more than normal and bold also goes in `WEIGHTED_FONTS` (`crates/text/src/model.rs`). Documents keep only a family's name; `stack()` (`web/src/fonts.ts`) says what draws it.
- TypeScript file names are kebab-case (`text-editor.tsx`); the names inside them keep their usual case.
- TypeScript is `strict`; `bun run build` type-checks.
- Styles: new markup may use Tailwind utilities with the `tw:` prefix and the app's tokens (`tw:bg-surface`, `tw:text-muted`); existing rules stay in `styles.css` until their component is reworked. Preflight is off (`web/src/tailwind.css`).
- Wire and JSON names are camelCase.
