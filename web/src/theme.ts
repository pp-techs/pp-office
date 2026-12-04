// What a host page may restyle when it frames the editor. Only these names, and
// only values CSS accepts for them: nothing here can load a file or add a rule.
// The sheet grid and the page are drawn white whatever the theme.

const COLOR = "color";

const TOKENS: Record<string, [variable: string, property: string]> = {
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

/** Sets the names given; `null` puts one back to the editor's own. */
export function applyTheme(theme: unknown, style: CSSStyleDeclaration = document.documentElement.style) {
  if (!theme || typeof theme !== "object") return;
  for (const [name, value] of Object.entries(theme)) {
    if (!Object.hasOwn(TOKENS, name)) continue;
    const [variable, property] = TOKENS[name];
    if (value === null) style.removeProperty(variable);
    // `var()` passes `supports` whatever it stands for.
    else if (typeof value === "string" && !/var\(|url\(/i.test(value) && CSS.supports(property, value)) style.setProperty(variable, value);
  }
}
