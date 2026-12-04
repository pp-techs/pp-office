import { expect, test } from "bun:test";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { en } from "../src/i18n/en";

const walk = (dir: string): string[] =>
  readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return name === "wasm" || name === "i18n" ? [] : walk(path);
    return /\.tsx?$/.test(name) ? [path] : [];
  });

// Every `t("…")` in the sources.
const used = walk(join(import.meta.dir, "../src")).flatMap((file) =>
  [...readFileSync(file, "utf8").matchAll(/(?<![\w.])t\(("(?:[^"\\\n]|\\.)*")/g)].map((m) => JSON.parse(m[1]) as string),
);

test("every string has its English, and no English is left over", () => {
  expect(used.length).toBeGreaterThan(500);
  expect(used.filter((s) => !(s in en))).toEqual([]);
  expect(Object.keys(en).filter((s) => !used.includes(s))).toEqual([]);
});

test("each translation takes the same number of arguments", () => {
  const holes = (s: string) => s.split("{}").length;
  expect(Object.entries(en).filter(([vi, e]) => holes(vi) !== holes(e))).toEqual([]);
});
