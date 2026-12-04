// What a host page may restyle when it frames the editor. Only these names, and
// plus `mode` ("light" or "dark"); only values CSS accepts for them: nothing here can load a file or add a rule.
// The sheet grid and the page are drawn white whatever the theme.

const COLOR = "color";

const TOKENS: Record<string, [variable: string, property: string]> = {
  // shadcn's names, so a host built with it can pass its own values on.
  background: ["--bg", COLOR],
  foreground: ["--text", COLOR],
  popover: ["--surface", COLOR],
  primary: ["--brand", COLOR],
  primaryForeground: ["--brand-foreground", COLOR],
  accent: ["--hover", COLOR],
  mutedForeground: ["--muted", COLOR],
  border: ["--line", COLOR],
  input: ["--line-strong", COLOR],
  ring: ["--select", COLOR],
  destructive: ["--danger", COLOR],
  // The editor's own.
  brand: ["--brand", COLOR],
  brandInk: ["--brand-ink", COLOR],
  brandSoft: ["--brand-soft", COLOR],
  line: ["--line", COLOR],
  lineStrong: ["--line-strong", COLOR],
  hover: ["--hover", COLOR],
  toolbarBg: ["--toolbar-bg", COLOR],
  controlActive: ["--control-active", COLOR],
  radius: ["--radius", "border-radius"],
  font: ["--font", "font-family"],
};

type Mode = "light" | "dark";
const isMode = (v: unknown): v is Mode => v === "light" || v === "dark";

/** What the address or the host asked for; else the system decides. */
let asked: Mode | null = null;

/** Called once, before the page is drawn: `?theme=`, else the system's. */
export function startTheme() {
  const q = new URLSearchParams(location.search).get("theme");
  asked = isMode(q) ? q : null;
  const system = matchMedia("(prefers-color-scheme: dark)");
  const show = () => (document.documentElement.dataset.theme = asked ?? (system.matches ? "dark" : "light"));
  system.addEventListener("change", show);
  show();
}

function setMode(mode: Mode | null) {
  asked = mode;
  document.documentElement.dataset.theme = mode ?? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
}

/** Sets the names given; `null` puts one back to the editor's own. */
export function applyTheme(theme: unknown, style: CSSStyleDeclaration = document.documentElement.style, mode: (mode: Mode | null) => void = setMode) {
  if (!theme || typeof theme !== "object") return;
  for (const [name, value] of Object.entries(theme)) {
    if (name === "mode" && (isMode(value) || value === null)) mode(value);
    if (!Object.hasOwn(TOKENS, name)) continue;
    const [variable, property] = TOKENS[name];
    if (value === null) style.removeProperty(variable);
    // `var()` passes `supports` whatever it stands for.
    else if (typeof value === "string" && !/var\(|url\(/i.test(value) && CSS.supports(property, value)) style.setProperty(variable, value);
  }
}
