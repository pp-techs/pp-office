// Paper, margins (millimetres) and page colour, kept in the document's `page`
// map so the server prints and exports with them (crates/text/src/lib.rs
// `TextDoc::page`).

import { t } from "../i18n";
import type * as Y from "yjs";

export interface PageSetup {
  width: number;
  height: number;
  top: number;
  right: number;
  bottom: number;
  left: number;
  /** `#rrggbb`; null is white. */
  color: string | null;
  /** Whether the first page has a header and footer of its own. */
  firstPage: boolean;
  /** Whether even pages have a header and footer of their own. */
  evenPages: boolean;
}

export const DEFAULT_PAGE: PageSetup = { width: 210, height: 297, top: 25.4, right: 25.4, bottom: 25.4, left: 25.4, color: null, firstPage: false, evenPages: false };

/** Paper a person can type in, in millimetres. */
export const PAPER_MIN = 50;
export const PAPER_MAX = 1000;
/** The narrowest the text between the margins may get. */
export const MIN_TEXT = 20;

export const PAPERS: { label: string; width: number; height: number }[] = [
  { label: t("A4 (21 × 29,7 cm)"), width: 210, height: 297 },
  { label: t("A5 (14,8 × 21 cm)"), width: 148, height: 210 },
  { label: t("A3 (29,7 × 42 cm)"), width: 297, height: 420 },
  { label: t("Letter (21,6 × 27,9 cm)"), width: 215.9, height: 279.4 },
  { label: t("Legal (21,6 × 35,6 cm)"), width: 215.9, height: 355.6 },
];

const KEYS = ["width", "height", "top", "right", "bottom", "left"] as const;

export function readPage(doc: Y.Doc): PageSetup {
  const map = doc.getMap<unknown>("page");
  const out = { ...DEFAULT_PAGE };
  for (const k of KEYS) {
    const v = map.get(k);
    if (typeof v === "number" && Number.isFinite(v) && v >= 0 && v < 2000) out[k] = v;
  }
  if (out.width < 50 || out.height < 50) return { ...DEFAULT_PAGE };
  out.firstPage = map.get("firstPage") === true;
  out.evenPages = map.get("evenPages") === true;
  const c = map.get("color");
  out.color = typeof c === "string" && /^#[0-9a-f]{6}$/i.test(c) && c.toLowerCase() !== "#ffffff" ? c.toLowerCase() : null;
  return out;
}

export function writePage(doc: Y.Doc, setup: PageSetup) {
  const map = doc.getMap<unknown>("page");
  doc.transact(() => {
    for (const k of KEYS) if (map.get(k) !== setup[k]) map.set(k, setup[k]);
    const c = setup.color && setup.color.toLowerCase() !== "#ffffff" ? setup.color.toLowerCase() : null;
    if (c && map.get("color") !== c) map.set("color", c);
    else if (!c && map.has("color")) map.delete("color");
    if ((map.get("firstPage") === true) !== setup.firstPage) map.set("firstPage", setup.firstPage);
    if ((map.get("evenPages") === true) !== setup.evenPages) map.set("evenPages", setup.evenPages);
  });
}

export function watchPage(doc: Y.Doc, onChange: (setup: PageSetup) => void) {
  const map = doc.getMap<unknown>("page");
  const fire = () => onChange(readPage(doc));
  fire();
  map.observe(fire);
  return () => map.unobserve(fire);
}

/** Millimetres to CSS pixels. */
export const px = (mm: number) => (mm * 96) / 25.4;
