// The list of functions offered while a formula's name is being typed.

import { functionNames } from "../wasm/pp_office";

const SHOWN = 8;
let names: string[] | null = null;

/** The half-typed name that ends at the caret of a formula, if there is one. */
function typedName(text: string, caret: number): string | null {
  if (!text.startsWith("=")) return null;
  const before = text.slice(0, caret);
  // Inside quotes the letters are text.
  if (before.split('"').length % 2 === 0) return null;
  if (/^[A-Za-z0-9_.]/.test(text.slice(caret))) return null;
  const m = /[=(,;+\-*/^&<>{\s]([A-Za-z][A-Za-z0-9_.]*)$/.exec(before);
  // TRUE and FALSE are values; Enter after them must still finish the cell.
  return m && !/^(true|false)$/i.test(m[1]) ? m[1].toUpperCase() : null;
}

export class FunctionHelp {
  private el = document.createElement("div");
  private matches: string[] = [];
  private active = 0;
  private typed = 0;

  constructor(parent: HTMLElement, private accept: (name: string, typed: number) => void) {
    this.el.className = "function-help";
    this.el.setAttribute("role", "listbox");
    this.el.hidden = true;
    parent.append(this.el);
  }

  /** Looks at what is being typed; `anchor` is the box the list hangs under. */
  update(text: string, caret: number, anchor: HTMLElement) {
    const typed = typedName(text, caret);
    names ??= (functionNames() as string[]).sort();
    this.matches = typed ? names.filter((n) => n.startsWith(typed)).slice(0, SHOWN) : [];
    if (this.matches.length === 0) return this.hide();
    this.typed = typed!.length;
    this.active = 0;
    this.el.style.left = `${anchor.offsetLeft}px`;
    this.el.style.top = `${anchor.offsetTop + anchor.offsetHeight + 2}px`;
    this.el.hidden = false;
    this.render();
  }

  hide() {
    this.el.hidden = true;
  }

  remove() {
    this.el.remove();
  }

  /** Whether the key was meant for the list, and so is spent. */
  key(e: KeyboardEvent): boolean {
    if (this.el.hidden || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return false;
    const n = this.matches.length;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      this.active = (this.active + (e.key === "ArrowDown" ? 1 : n - 1)) % n;
      this.render();
    } else if (e.key === "Tab" || e.key === "Enter") this.pick(this.active);
    else if (e.key === "Escape") this.hide();
    else return false;
    e.preventDefault();
    e.stopPropagation();
    return true;
  }

  private pick(i: number) {
    this.hide();
    this.accept(this.matches[i], this.typed);
  }

  private render() {
    this.el.replaceChildren(
      ...this.matches.map((name, i) => {
        const row = document.createElement("div");
        row.setAttribute("role", "option");
        row.setAttribute("aria-selected", String(i === this.active));
        row.textContent = name;
        // Before the editor can lose the keyboard.
        row.addEventListener("mousedown", (e) => {
          e.preventDefault();
          this.pick(i);
        });
        return row;
      }),
    );
  }
}
