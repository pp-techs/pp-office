// Checks the facts the editor and the server both have to know, so that one
// side cannot change without the other:
//
//   crates/text/tests/fixtures/schema.json  the editor's nodes, marks and their
//     attributes, from the real Tiptap schema; the Rust side is tested against it
//   crates/text/tests/fixtures/report.json  what a .docx import or export can
//     report; the Rust side emits exactly these, src/text/report.ts words them
//
//   cd web && bun scripts/schema.ts           check (part of `bun run build`)
//   cd web && bun scripts/schema.ts --write   after changing the editor's schema
import { getSchema } from "@tiptap/core";
import { extensions } from "../src/text/extensions";
import { CONTENT_MARKS, FORMATTING } from "../src/text/keys";
import { WORDS } from "../src/text/report";
import * as Y from "yjs";

const fixtures = new URL("../../crates/text/tests/fixtures/", import.meta.url);
const fail = (message: string): never => {
  console.error(message);
  process.exit(1);
};

const session = { id: "d", doc: new Y.Doc(), awareness: null, frozen: true } as never;
const schema = getSchema(extensions(session, { name: "", color: "" }));
const attrs = (types: Record<string, { spec: { attrs?: object } }>) =>
  Object.fromEntries(Object.keys(types).sort().map((name) => [name, Object.keys(types[name].spec.attrs ?? {}).sort()]));
const now = JSON.stringify({ nodes: attrs(schema.nodes), marks: attrs(schema.marks) }, null, 2) + "\n";

const file = new URL("schema.json", fixtures);
if (process.argv.includes("--write")) await Bun.write(file, now);
else if ((await Bun.file(file).text()) !== now) fail("The editor's schema changed: run `bun scripts/schema.ts --write`, then `cargo test -p pp-office-text`.");

const sorted = (list: string[]) => JSON.stringify([...list].sort());
const marks = Object.keys(schema.marks);
if (sorted(marks) !== sorted([...FORMATTING, ...CONTENT_MARKS])) fail(`Every mark is formatting or content (src/text/keys.ts): the schema has ${sorted(marks)}.`);

const keys: string[] = await Bun.file(new URL("report.json", fixtures)).json();
if (sorted(keys) !== sorted(Object.keys(WORDS))) {
  const missing = keys.filter((k) => !(k in WORDS));
  const extra = Object.keys(WORDS).filter((k) => !keys.includes(k));
  fail(`src/text/report.ts does not match report.json. Without words: ${missing.join("; ") || "none"}. Never emitted: ${extra.join("; ") || "none"}.`);
}
