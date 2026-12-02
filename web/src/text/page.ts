// Paper and margins, kept in the document's `page` map (millimetres) so the
// server prints and exports with them (crates/text/src/lib.rs `TextDoc::page`).

import type * as Y from "yjs";

export interface PageSetup {
  width: number;
  height: number;
  top: number;
  right: number;
  bottom: number;
  left: number;
}

export const DEFAULT_PAGE: PageSetup = { width: 210, height: 297, top: 25.4, right: 25.4, bottom: 25.4, left: 25.4 };

export const PAPERS: { label: string; width: number; height: number }[] = [
  { label: "A4 (21 × 29,7 cm)", width: 210, height: 297 },
  { label: "A5 (14,8 × 21 cm)", width: 148, height: 210 },
  { label: "A3 (29,7 × 42 cm)", width: 297, height: 420 },
  { label: "Letter (21,6 × 27,9 cm)", width: 215.9, height: 279.4 },
  { label: "Legal (21,6 × 35,6 cm)", width: 215.9, height: 355.6 },
];

const KEYS = ["width", "height", "top", "right", "bottom", "left"] as const;

export function readPage(doc: Y.Doc): PageSetup {
  const map = doc.getMap<number>("page");
  const out = { ...DEFAULT_PAGE };
  for (const k of KEYS) {
    const v = map.get(k);
    if (typeof v === "number" && Number.isFinite(v) && v >= 0 && v < 2000) out[k] = v;
  }
  return out.width < 50 || out.height < 50 ? { ...DEFAULT_PAGE } : out;
}

export function writePage(doc: Y.Doc, setup: PageSetup) {
  const map = doc.getMap<number>("page");
  doc.transact(() => {
    for (const k of KEYS) if (map.get(k) !== setup[k]) map.set(k, setup[k]);
  });
}

export function watchPage(doc: Y.Doc, onChange: (setup: PageSetup) => void) {
  const map = doc.getMap<number>("page");
  const fire = () => onChange(readPage(doc));
  fire();
  map.observe(fire);
  return () => map.unobserve(fire);
}

/** Millimetres to CSS pixels. */
export const px = (mm: number) => (mm * 96) / 25.4;
