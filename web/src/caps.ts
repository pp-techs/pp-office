// What the person may do beyond the open document, asked once at the start.
// The server enforces it; this only keeps the menus honest.

import { api } from "./sync";

export const caps = { admin: true, download: true };

export async function loadCaps(): Promise<void> {
  try {
    const me = await api<{ admin: boolean; download: boolean }>("/me");
    caps.admin = me.admin;
    caps.download = me.download;
  } catch {
    /* without credentials the page says so when it opens something */
  }
}
