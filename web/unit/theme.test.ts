import { expect, test } from "bun:test";
import { applyTheme } from "../src/theme";

test("only known names with plain values reach the page", () => {
  globalThis.CSS = { supports: (_p: string, v: string) => v !== "nonsense" } as typeof CSS;
  const set = new Map<string, string>([["--line", "red"]]);
  const style = { setProperty: (k: string, v: string) => set.set(k, v), removeProperty: (k: string) => set.delete(k) } as unknown as CSSStyleDeclaration;
  applyTheme({ brand: "#123456", line: null, hover: "nonsense", radius: "var(--x)", font: "url(a)", other: "red", toString: "red" }, style);
  expect([...set]).toEqual([["--brand", "#123456"]]);
});

test("shadcn's names set the editor's variables", () => {
  const set: Record<string, string> = {};
  globalThis.CSS = { supports: () => true } as unknown as typeof CSS;
  applyTheme({ background: "#000", foreground: "#fff", popover: "#111" }, { setProperty: (k: string, v: string) => (set[k] = v) } as unknown as CSSStyleDeclaration, () => {});
  expect(set).toEqual({ "--bg": "#000", "--text": "#fff", "--surface": "#111" });
});
