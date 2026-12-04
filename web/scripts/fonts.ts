// Writes src/fonts.css (@font-face for the self-hosted families, from the
// @fontsource packages) and src/fonts-catalog.ts. Run `bun run fonts` after
// changing the list below.

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";

type Category = "sans" | "serif" | "mono" | "display" | "handwriting";

// [name, package, category, offered in the menus]
const LIST: [string, string, Category, boolean][] = [
  ["Be Vietnam Pro", "be-vietnam-pro", "sans", true],
  ["Barlow", "barlow", "sans", true],
  ["Comfortaa", "comfortaa", "display", true],
  ["Dancing Script", "dancing-script", "handwriting", true],
  ["EB Garamond", "eb-garamond", "serif", true],
  ["Fira Sans", "fira-sans", "sans", true],
  ["IBM Plex Mono", "ibm-plex-mono", "mono", true],
  ["IBM Plex Sans", "ibm-plex-sans", "sans", true],
  ["Inconsolata", "inconsolata", "mono", true],
  ["Inter", "inter", "sans", true],
  ["Josefin Sans", "josefin-sans", "sans", true],
  ["Lobster", "lobster", "display", true],
  ["Lora", "lora", "serif", true],
  ["Merriweather", "merriweather", "serif", true],
  ["Montserrat", "montserrat", "sans", true],
  ["Mulish", "mulish", "sans", true],
  ["Noto Sans", "noto-sans", "sans", true],
  ["Noto Serif", "noto-serif", "serif", true],
  ["Nunito", "nunito", "sans", true],
  ["Open Sans", "open-sans", "sans", true],
  ["Oswald", "oswald", "sans", true],
  ["Pacifico", "pacifico", "handwriting", true],
  ["Playfair Display", "playfair-display", "serif", true],
  ["Quicksand", "quicksand", "sans", true],
  ["Raleway", "raleway", "sans", true],
  ["Roboto", "roboto", "sans", true],
  ["Roboto Mono", "roboto-mono", "mono", true],
  ["Source Sans 3", "source-sans-3", "sans", true],
  ["Source Serif 4", "source-serif-4", "serif", true],
  ["Work Sans", "work-sans", "sans", true],
  // Same widths as fonts that cannot be shipped; used where those are missing.
  ["Arimo", "arimo", "sans", false],
  ["Tinos", "tinos", "serif", false],
  ["Cousine", "cousine", "mono", false],
  ["Carlito", "carlito", "sans", false],
  ["Caladea", "caladea", "serif", false],
];

const WEIGHTS = [300, 400, 500, 600, 700, 800];
const SUBSETS = ["latin", "latin-ext", "vietnamese"];

let css = "/* Written by scripts/fonts.ts. */\n";
const catalog: string[] = [];
// The fonts' licence asks to travel with them: served beside the page.
let licences = "";
for (const [name, id, category, offered] of LIST) {
  const dir = `node_modules/@fontsource/${id}`;
  const meta = JSON.parse(readFileSync(`${dir}/metadata.json`, "utf8"));
  const ranges = JSON.parse(readFileSync(`${dir}/unicode.json`, "utf8"));
  licences += `==== ${name} ====\n${readFileSync(`${dir}/LICENSE`, "utf8").trim()}\n\n`;
  const weights = WEIGHTS.filter((w) => meta.weights.includes(w));
  for (const weight of weights)
    for (const style of meta.styles as string[])
      for (const subset of SUBSETS) {
        const file = `${id}-${subset}-${weight}-${style}.woff2`;
        if (!existsSync(`${dir}/files/${file}`)) continue;
        css += `@font-face{font-family:"${name}";font-style:${style};font-weight:${weight};font-display:swap;src:url("../${dir}/files/${file}") format("woff2");unicode-range:${ranges[subset]}}\n`;
      }
  if (offered) catalog.push(`  { name: "${name}", category: "${category}", weights: [${weights.join(", ")}] },`);
}

writeFileSync("src/fonts.css", css);
mkdirSync("public", { recursive: true });
writeFileSync("public/font-licenses.txt", licences);
writeFileSync(
  "src/fonts-catalog.ts",
  `// Written by scripts/fonts.ts.

export type FontCategory = "sans" | "serif" | "mono" | "display" | "handwriting";

export const CATALOG: { name: string; category: FontCategory; weights: number[] }[] = [
${catalog.join("\n")}
];
`,
);
