import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { ALL_FONTS, CATALOG, stack, SUBSTITUTE, weightsOf } from "../src/fonts";

test("a font is followed by its stand-in and its kind", () => {
  expect(stack("Calibri")).toBe('"Calibri", Carlito, Arial, Arimo, sans-serif');
  expect(stack("Cambria")).toBe('"Cambria", Caladea, "Times New Roman", Tinos, serif');
  expect(stack("Lora")).toBe('"Lora", "Times New Roman", Tinos, serif');
  expect(stack('x"; color: red')).toBe('"x color: red", Arial, Arimo, sans-serif');
});

test("every stand-in and offered family has its faces", () => {
  const css = readFileSync(new URL("../src/fonts.css", import.meta.url), "utf8");
  for (const name of [...Object.values(SUBSTITUTE), ...CATALOG.map((f) => f.name)]) expect(css).toContain(`font-family:"${name}"`);
  expect(new Set(ALL_FONTS.map((f) => f.name)).size).toBe(ALL_FONTS.length);
});

test("the server knows the same families with weights", () => {
  const rust = readFileSync(new URL("../../crates/text/src/model.rs", import.meta.url), "utf8");
  const list = /WEIGHTED_FONTS: &\[&str\] = &\[([^\]]*)\]/.exec(rust)![1]!;
  const server = [...list.matchAll(/"([^"]+)"/g)].map((m) => m[1]).sort();
  expect(server).toEqual(CATALOG.map((f) => f.name).filter((n) => weightsOf(n).length).sort());
});
