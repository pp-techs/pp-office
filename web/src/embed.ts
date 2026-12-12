// Taking the token from a host page instead of the address.
//
// The host frames `/d/{id}?embed=<its origin>`. This page says
// `{type: "pp-office:ready"}` and the host answers
// `{type: "pp-office:token", token}`, again whenever it has a newer token.
// When the document's name changes this page says
// `{type: "pp-office:renamed", id, name}`.
// It may also say `{type: "pp-office:theme", theme}` (theme.ts), at any time,
// and `{type: "pp-office:host", share?, home?, inbox?, people?: [{id, name}]}`:
// whether it has a sharing dialog, whether it has somewhere to go back to, how
// many notifications are unread (a number at all means it has an inbox), and who
// can be mentioned. With an inbox this page shows a bell that says
// `{type: "pp-office:inbox", id, rect: {top, left, width, height}}`, the
// button's place in this frame, for the host to open its list there. It also says `{type: "pp-office:share", id}` when its
// Share button is pressed, `{type: "pp-office:home", id}` when its logo is, and
// `{type: "pp-office:mention", id, people: [id], text}` when a comment names
// people. Who may do what, and who is told, stays the host's decision.
//
// Saving: this page says `{type: "pp-office:save-state", id, state, pending}`
// whenever it changes (`state`: "saved", "saving", "connecting", "offline";
// `pending`: edits the server has not confirmed), and again when asked with
// `{type: "pp-office:save-state?"}`. A host that removes the frame while
// `pending > 0` should ask first; the edits are kept in this origin's storage
// and sent the next time the document opens, but only there.
//
// Tokens: a minute before the token expires, and every 15 s after until a
// newer one comes, this page says `{type: "pp-office:token-request"}`.

import { useEffect, useRef, useSyncExternalStore } from "react";
import { setToken } from "./sync";
import { applyTheme } from "./theme";

/** The origin of the page framing this one, when it said so. */
function hostOrigin(): string | null {
  const host = new URLSearchParams(location.search).get("embed");
  return host && window.parent !== window ? host : null;
}

export interface Person {
  id: string;
  name: string;
}

let offered: { share: boolean; home: boolean; inbox: number | null; people: Person[] } = { share: false, home: false, inbox: null, people: [] };
const listeners = new Set<() => void>();
const subscribe = (listener: () => void) => (listeners.add(listener), () => void listeners.delete(listener));

function takeOffer(data: { share?: unknown; home?: unknown; inbox?: unknown; people?: unknown }) {
  const people = Array.isArray(data.people) ? data.people.filter((p): p is Person => typeof p?.id === "string" && typeof p?.name === "string" && p.name !== "") : offered.people;
  const flag = (value: unknown, old: boolean) => (typeof value === "boolean" ? value : old);
  const inbox = typeof data.inbox === "number" ? data.inbox : offered.inbox;
  offered = { share: flag(data.share, offered.share), home: flag(data.home, offered.home), inbox, people };
  listeners.forEach((l) => l());
}

export const usePeople = () => useSyncExternalStore(subscribe, () => offered.people);
export const useCanShare = () => useSyncExternalStore(subscribe, () => offered.share);
export const useCanGoHome = () => useSyncExternalStore(subscribe, () => offered.home);
/** Unread notifications at the host; null when it has no inbox. */
export const useInbox = () => useSyncExternalStore(subscribe, () => offered.inbox);

/** The document this page shows: `/d/{id}`. */
const documentId = () => decodeURIComponent(location.pathname.split("/").pop() ?? "");

function tellHost(message: object) {
  const host = hostOrigin();
  if (host) window.parent.postMessage(message, host);
}

export type SaveStateName = "saved" | "saving" | "connecting" | "offline";

let saveState: { id: string; state: SaveStateName; pending: number } | null = null;

/** Tells the host whether everything is on the server. A hook: call it on every render. */
export function useReportSaveState(id: string, state: SaveStateName | null, pending: number) {
  useEffect(() => {
    if (!state) return;
    if (saveState && saveState.id === id && saveState.state === state && saveState.pending === pending) return;
    saveState = { id, state, pending };
    tellHost({ type: "pp-office:save-state", ...saveState });
  }, [id, state, pending]);
}

/** When `token` (a JWT) stops being valid, in ms since the epoch; null if it does not say. */
export function expiryOf(token: string): number | null {
  try {
    const part = token.split(".")[1];
    if (!part) return null;
    const json = JSON.parse(atob(part.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(part.length / 4) * 4, "=")));
    return typeof json.exp === "number" ? json.exp * 1000 : null;
  } catch {
    return null;
  }
}

let renewal: number | null = null;

/** Asks the host for a newer token shortly before this one runs out. */
function askBeforeExpiry(token: string) {
  if (renewal != null) clearTimeout(renewal);
  renewal = null;
  const exp = expiryOf(token);
  if (exp == null) return;
  const ask = () => {
    tellHost({ type: "pp-office:token-request" });
    renewal = window.setTimeout(ask, 15_000);
  };
  renewal = window.setTimeout(ask, Math.max(0, exp - Date.now() - 60_000));
}

export const askToShare = () => tellHost({ type: "pp-office:share", id: documentId() });

export const askToGoHome = () => tellHost({ type: "pp-office:home", id: documentId() });

export const askForInbox = ({ top, left, width, height }: DOMRect) => tellHost({ type: "pp-office:inbox", id: documentId(), rect: { top, left, width, height } });

/** Tells the host whom a comment just written names. */
export function reportMentions(text: string) {
  // The whole name has to be there: "@An" is not in "@Anh".
  const named = offered.people.filter((p) => {
    for (let i = text.indexOf(`@${p.name}`); i >= 0; i = text.indexOf(`@${p.name}`, i + 1)) {
      if (!/[\p{L}\p{N}]/u.test(text.charAt(i + p.name.length + 1))) return true;
    }
    return false;
  });
  if (named.length) tellHost({ type: "pp-office:mention", id: documentId(), people: named.map((p) => p.id), text: text.slice(0, 500) });
}

/** Tells the host each new name; not the one the document opened with. A hook,
 * so call it on every render. `null` says there is nothing to compare. */
export function useReportName(id: string, name: string | null) {
  const known = useRef<string | null>(null);
  useEffect(() => {
    if (!name) return;
    const host = hostOrigin();
    if (host && known.current !== null && known.current !== name) window.parent.postMessage({ type: "pp-office:renamed", id, name }, host);
    known.current = name;
  }, [id, name]);
}

/** Resolves once there is a token to start with; at once when not embedded. */
export function embedded(): Promise<void> {
  const host = hostOrigin();
  if (!host) return Promise.resolve();
  return new Promise((resolve) => {
    window.addEventListener("message", (ev) => {
      // Only the framing page, and only from the origin it was named as.
      if (ev.source !== window.parent || ev.origin !== host) return;
      if (ev.data?.type === "pp-office:theme") return applyTheme(ev.data.theme);
      if (ev.data?.type === "pp-office:host") return takeOffer(ev.data);
      if (ev.data?.type === "pp-office:save-state?") return saveState && tellHost({ type: "pp-office:save-state", ...saveState });
      if (ev.data?.type !== "pp-office:token" || typeof ev.data.token !== "string") return;
      setToken(ev.data.token);
      askBeforeExpiry(ev.data.token);
      resolve();
    });
    window.parent.postMessage({ type: "pp-office:ready" }, host);
  });
}
