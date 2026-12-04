// The editor's language. Vietnamese is what the code is written in; other
// languages look the Vietnamese up. It is fixed for the life of the page (many
// labels are built once): a host changes it by loading the frame again.

import { en } from "./en";

function pick(): "vi" | "en" {
  // Tests and scripts run without a page.
  if (typeof location === "undefined") return "vi";
  // `?lang=` is how a host says it; else the browser's language.
  const asked = new URLSearchParams(location.search).get("lang") || navigator.language || "vi";
  return asked.toLowerCase().startsWith("vi") ? "vi" : "en";
}

export const lang = pick();

/** For dates and numbers. */
export const locale = lang === "vi" ? "vi-VN" : "en-US";

/** `source` in the page's language; each `{}` takes the next argument. */
export function t(source: string, ...args: unknown[]): string {
  let next = 0;
  const text = lang === "vi" ? source : (en[source] ?? source);
  return args.length ? text.replace(/\{\}/g, () => String(args[next++])) : text;
}
