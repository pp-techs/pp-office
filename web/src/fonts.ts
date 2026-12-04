// The fonts the editors offer. A document keeps only a family's name; how it
// is drawn on this computer is decided here.

import { CATALOG, type FontCategory } from "./fonts-catalog";

export { CATALOG, type FontCategory };

/** Fonts we may not ship: drawn with the computer's own copy. */
const SYSTEM: Record<string, FontCategory> = {
  Arial: "sans",
  Calibri: "sans",
  Cambria: "serif",
  "Comic Sans MS": "handwriting",
  "Courier New": "mono",
  Georgia: "serif",
  Helvetica: "sans",
  Tahoma: "sans",
  "Times New Roman": "serif",
  "Trebuchet MS": "sans",
  Verdana: "sans",
};

/** A shipped font with the same widths, so lines break in the same places. */
export const SUBSTITUTE: Record<string, string> = {
  Arial: "Arimo",
  Calibri: "Carlito",
  Cambria: "Caladea",
  "Courier New": "Cousine",
  Helvetica: "Arimo",
  "Times New Roman": "Tinos",
};

/** What a cell without a font of its own is drawn in; `crates/core`'s
 * `DEFAULT_FONT`. */
export const DEFAULT_SHEET_FONT = "Arial";

/** Every family that can be picked, by name. */
export const ALL_FONTS = [...Object.entries(SYSTEM).map(([name, category]) => ({ name, category })), ...CATALOG].sort((a, b) => a.name.localeCompare(b.name));

const SERIF = /times|serif|cambria|georgia|garamond|book|roman|minion|palatino|mincho|song|ming/i;
const MONO = /mono|courier|consolas|code/i;

function categoryOf(name: string): FontCategory {
  const known = ALL_FONTS.find((f) => f.name === name);
  if (known) return known.category;
  if (MONO.test(name)) return "mono";
  return SERIF.test(name) && !/sans/i.test(name) ? "serif" : "sans";
}

const GENERIC: Record<FontCategory, string> = {
  sans: "Arial, Arimo, sans-serif",
  serif: '"Times New Roman", Tinos, serif',
  mono: '"Courier New", Cousine, monospace',
  display: "Arial, Arimo, sans-serif",
  handwriting: "cursive",
};

/** The CSS `font-family` for a name: itself, its stand-in, then its kind. */
export function stack(name: string): string {
  const f = name.replace(/["';{}<>\\]/g, "");
  const sub = SUBSTITUTE[f];
  return `"${f}", ${sub ? `${sub}, ` : ""}${GENERIC[categoryOf(f)]}`;
}

export const WEIGHT_NAMES: Record<number, string> = { 300: "Light", 400: "Normal", 500: "Medium", 600: "SemiBold", 700: "Bold", 800: "ExtraBold" };

/** The weights worth choosing between: none if it is only normal and bold. */
export function weightsOf(name: string): number[] {
  const w = CATALOG.find((f) => f.name === name)?.weights ?? [];
  return w.some((v) => v !== 400 && v !== 700) ? w : [];
}

// ---- recently picked, kept in this browser ----

const RECENT = "pp-office:fonts-recent";

function read(key: string): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(key) ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

function write(key: string, value: string[]) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Storage is blocked (private mode, a sandboxed frame): not remembered.
  }
}

export const recentFonts = () => read(RECENT).filter((n) => ALL_FONTS.some((f) => f.name === n));
export const rememberFont = (name: string) => write(RECENT, [name, ...read(RECENT).filter((n) => n !== name)].slice(0, 5));

// ---- the canvas ----

const asked = new Set<string>();

/** A canvas does not wait for a web font, and may not even ask for it: load
 * the one a `ctx.font` names. `fontsLoaded` says when to draw again. */
export function ensureFont(font: string) {
  const key = font.replace(/[\d.]+px/, "12px");
  if (asked.has(key) || typeof document === "undefined" || !document.fonts?.load) return;
  asked.add(key);
  void document.fonts.load(key, "AaĂăỆệ").catch(() => asked.delete(key));
}

export function fontsLoaded(fn: () => void): () => void {
  document.fonts?.addEventListener("loadingdone", fn);
  return () => document.fonts?.removeEventListener("loadingdone", fn);
}
