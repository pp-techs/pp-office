// Writes crates/text/tests/fixtures/yjs.json: updates made by Yjs (JavaScript),
// shaped the way the editor's collaboration binding stores a document, so the
// Rust side can check it reads them the same way.
//
//   cd web && bun scripts/text-fixture.ts
import * as Y from "yjs";

const b64 = (u: Uint8Array) => Buffer.from(u).toString("base64");

const a = new Y.Doc();
a.clientID = 1;
const b = new Y.Doc();
b.clientID = 2;
const updates: string[] = [];
a.on("update", (u: Uint8Array) => updates.push(b64(u)));
b.on("update", (u: Uint8Array) => updates.push(b64(u)));

// A writes a heading and a paragraph with a bold word.
{
  const frag = a.getXmlFragment("default");
  const h = new Y.XmlElement("heading");
  h.setAttribute("level", 1 as unknown as string);
  h.insert(0, [new Y.XmlText("Kế hoạch quý")]);
  const p = new Y.XmlElement("paragraph");
  const t = new Y.XmlText();
  p.insert(0, [t]);
  frag.insert(0, [h, p]);
  t.insert(0, "Việc ");
  t.insert(5, "quan trọng", { bold: {} });
}
Y.applyUpdate(b, Y.encodeStateAsUpdate(a));
updates.length = 0; // the history above is in `base`
const base = b64(Y.encodeStateAsUpdate(a));

// Then both edit the paragraph at once without seeing each other.
const pa = a.getXmlFragment("default").get(1) as Y.XmlElement;
(pa.get(0) as Y.XmlText).insert(0, "Hai ");
const pb = b.getXmlFragment("default").get(1) as Y.XmlElement;
(pb.get(0) as Y.XmlText).insert(15, " nhất");
const list = new Y.XmlElement("bulletList");
b.getXmlFragment("default").insert(2, [list]);

Y.applyUpdate(a, Y.encodeStateAsUpdate(b));
Y.applyUpdate(b, Y.encodeStateAsUpdate(a));
const merged = a.getXmlFragment("default").toString();
if (merged !== b.getXmlFragment("default").toString()) throw new Error("JS replicas differ");

const out = { base, updates, merged, state: b64(Y.encodeStateAsUpdate(a)) };
await Bun.write(new URL("../../crates/text/tests/fixtures/yjs.json", import.meta.url), JSON.stringify(out, null, 2) + "\n");
console.log(merged);
