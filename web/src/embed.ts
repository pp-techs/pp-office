// Taking the token from a host page instead of the address.
//
// The host frames `/d/{id}?embed=<its origin>`. This page says
// `{type: "pp-office:ready"}` and the host answers
// `{type: "pp-office:token", token}`, again whenever it has a newer token.

import { setToken } from "./sync";

/** Resolves once there is a token to start with; at once when not embedded. */
export function embedded(): Promise<void> {
  const host = new URLSearchParams(location.search).get("embed");
  if (!host || window.parent === window) return Promise.resolve();
  return new Promise((resolve) => {
    window.addEventListener("message", (ev) => {
      // Only the framing page, and only from the origin it was named as.
      if (ev.source !== window.parent || ev.origin !== host) return;
      if (ev.data?.type !== "pp-office:token" || typeof ev.data.token !== "string") return;
      setToken(ev.data.token);
      resolve();
    });
    window.parent.postMessage({ type: "pp-office:ready" }, host);
  });
}
