// Taking the token from a host page instead of the address.
//
// The host frames `/d/{id}?embed=<its origin>`. This page says
// `{type: "pp-office:ready"}` and the host answers
// `{type: "pp-office:token", token}`, again whenever it has a newer token.
// When the document's name changes this page says
// `{type: "pp-office:renamed", id, name}`.
// It may also say `{type: "pp-office:theme", theme}` (theme.ts), at any time,
// and `{type: "pp-office:host", share?, people?: [{id, name}]}`: whether it has
// a sharing dialog and who can be mentioned. This page then says
// `{type: "pp-office:share", id}` when its Share button is pressed, and
// `{type: "pp-office:mention", id, people: [id], text}` when a comment names
// people. Who may do what, and who is told, stays the host's decision.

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

let offered: { share: boolean; people: Person[] } = { share: false, people: [] };
const listeners = new Set<() => void>();
const subscribe = (listener: () => void) => (listeners.add(listener), () => void listeners.delete(listener));

function takeOffer(data: { share?: unknown; people?: unknown }) {
  const people = Array.isArray(data.people) ? data.people.filter((p): p is Person => typeof p?.id === "string" && typeof p?.name === "string" && p.name !== "") : offered.people;
  offered = { share: typeof data.share === "boolean" ? data.share : offered.share, people };
  listeners.forEach((l) => l());
}

export const usePeople = () => useSyncExternalStore(subscribe, () => offered.people);
export const useCanShare = () => useSyncExternalStore(subscribe, () => offered.share);

/** The document this page shows: `/d/{id}`. */
const documentId = () => decodeURIComponent(location.pathname.split("/").pop() ?? "");

function tellHost(message: object) {
  const host = hostOrigin();
  if (host) window.parent.postMessage(message, host);
}

export const askToShare = () => tellHost({ type: "pp-office:share", id: documentId() });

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
      if (ev.data?.type !== "pp-office:token" || typeof ev.data.token !== "string") return;
      setToken(ev.data.token);
      resolve();
    });
    window.parent.postMessage({ type: "pp-office:ready" }, host);
  });
}
