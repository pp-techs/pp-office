// Taking the token from a host page instead of the address.
//
// The host frames `/d/{id}?embed=<its origin>`. This page says
// `{type: "pp-office:ready"}` and the host answers
// `{type: "pp-office:token", token}`, again whenever it has a newer token.
// When the document's name changes this page says
// `{type: "pp-office:renamed", id, name}`.
// It may also say `{type: "pp-office:theme", theme}` (theme.ts), at any time.

import { useEffect, useRef } from "react";
import { setToken } from "./sync";
import { applyTheme } from "./theme";

/** The origin of the page framing this one, when it said so. */
function hostOrigin(): string | null {
  const host = new URLSearchParams(location.search).get("embed");
  return host && window.parent !== window ? host : null;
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
      if (ev.data?.type !== "pp-office:token" || typeof ev.data.token !== "string") return;
      setToken(ev.data.token);
      resolve();
    });
    window.parent.postMessage({ type: "pp-office:ready" }, host);
  });
}
