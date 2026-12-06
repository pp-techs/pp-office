// A table wider than the text would make the browser shrink the whole page to
// fit it when printing: smaller type and thin margins. Such a table is
// narrowed for the printing only, as Google Docs fits it.

/** Narrows every table wider than `room` (CSS pixels, the text's width on paper); the returned function puts them back. */
export function fitTablesForPrint(root: HTMLElement, room: number): () => void {
  const undo: (() => void)[] = [];
  for (const table of root.querySelectorAll<HTMLElement>(".tableWrapper > table")) {
    const width = table.offsetWidth;
    if (room > 0 && width > room + 1) {
      const before = table.style.zoom;
      table.style.zoom = String(room / width);
      undo.push(() => (table.style.zoom = before));
    }
  }
  return () => undo.forEach((f) => f());
}
