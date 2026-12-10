// Writes the fonts the server draws thumbnails with (`crates/thumb/fonts`),
// unpacked from the same @fontsource packages the editor ships: the Rust font
// reader takes TrueType, the packages have WOFF.
//
//   bun scripts/thumb-fonts.ts

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { inflateSync } from "node:zlib";

const FAMILIES = ["arimo", "tinos", "cousine"];
const SUBSETS = ["latin", "latin-ext", "vietnamese"];
const WEIGHTS = [400, 700];

const root = join(import.meta.dir, "..");
const out = join(root, "..", "crates", "thumb", "fonts");

/** The TrueType file inside a WOFF 1 file: the same tables, uncompressed. */
function unpack(woff: Buffer): Buffer {
  if (woff.toString("latin1", 0, 4) !== "wOFF") throw new Error("not a WOFF file");
  const count = woff.readUInt16BE(12);
  const tables = Array.from({ length: count }, (_, i) => {
    const at = 44 + i * 20;
    const offset = woff.readUInt32BE(at + 4);
    const packed = woff.readUInt32BE(at + 8);
    const length = woff.readUInt32BE(at + 12);
    const data = woff.subarray(offset, offset + packed);
    return { tag: woff.subarray(at, at + 4), checksum: woff.readUInt32BE(at + 16), data: packed < length ? inflateSync(data) : data };
  });

  const power = 2 ** Math.floor(Math.log2(count));
  const head = Buffer.alloc(12 + count * 16);
  woff.copy(head, 0, 4, 8);
  head.writeUInt16BE(count, 4);
  head.writeUInt16BE(power * 16, 6);
  head.writeUInt16BE(Math.log2(power), 8);
  head.writeUInt16BE(count * 16 - power * 16, 10);

  const body: Buffer[] = [];
  let offset = head.length;
  tables.forEach((t, i) => {
    const at = 12 + i * 16;
    t.tag.copy(head, at);
    head.writeUInt32BE(t.checksum, at + 4);
    head.writeUInt32BE(offset, at + 8);
    head.writeUInt32BE(t.data.length, at + 12);
    const padded = Buffer.alloc((t.data.length + 3) & ~3);
    t.data.copy(padded);
    body.push(padded);
    offset += padded.length;
  });
  return Buffer.concat([head, ...body]);
}

mkdirSync(out, { recursive: true });
const licenses: string[] = [];
for (const family of FAMILIES) {
  const from = join(root, "node_modules", "@fontsource", family);
  for (const subset of SUBSETS) {
    for (const weight of WEIGHTS) {
      const font = unpack(readFileSync(join(from, "files", `${family}-${subset}-${weight}-normal.woff`)));
      writeFileSync(join(out, `${family}-${subset}-${weight}.ttf`), font);
    }
  }
  licenses.push(`== ${family} ==\n\n${readFileSync(join(from, "LICENSE"), "utf8").trim()}\n`);
}
writeFileSync(join(out, "LICENSE.txt"), licenses.join("\n"));
console.log(`wrote ${FAMILIES.length * SUBSETS.length * WEIGHTS.length} fonts to ${out}`);
