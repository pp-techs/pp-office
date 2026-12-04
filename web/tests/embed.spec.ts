// A page that frames the editor: token and theme go in, a new name comes out.
import { expect, test } from "@playwright/test";

test("the host gives a token and a theme, and hears of a rename", async ({ page, request, baseURL }) => {
  const { id } = await (await request.post("/api/docs", { data: { name: "Tên cũ", kind: "text" } })).json();
  await page.goto("/");
  await page.evaluate(
    ([id, origin]) => {
      const frame = document.createElement("iframe");
      frame.style.cssText = "position:fixed;inset:0;width:100%;height:100%";
      (window as unknown as { heard: unknown[] }).heard = [];
      window.addEventListener("message", (ev) => {
        if (ev.data?.type === "pp-office:ready") {
          frame.contentWindow!.postMessage({ type: "pp-office:theme", theme: { toolbarBg: "#ff0000" } }, origin);
          frame.contentWindow!.postMessage({ type: "pp-office:token", token: "t" }, origin);
        } else (window as unknown as { heard: unknown[] }).heard.push(ev.data);
      });
      frame.src = `/d/${id}?embed=${encodeURIComponent(origin)}`;
      document.body.replaceChildren(frame);
    },
    [id, new URL(baseURL!).origin],
  );
  const editor = page.frameLocator("iframe");
  await expect(editor.locator(".toolbar").first()).toHaveCSS("background-color", "rgb(255, 0, 0)");
  const title = editor.getByLabel("Tên tài liệu");
  await title.fill("Tên mới");
  await title.press("Enter");
  await expect.poll(() => page.evaluate(() => (window as unknown as { heard: unknown[] }).heard)).toEqual([{ type: "pp-office:renamed", id, name: "Tên mới" }]);
});

test("the address chooses the language and the theme", async ({ page, request }) => {
  const { id } = await (await request.post("/api/docs", { data: { kind: "text" } })).json();
  await page.goto(`/d/${id}?lang=en&theme=dark`);
  await expect(page.getByLabel("Document name")).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.locator("body")).toHaveCSS("background-color", "rgb(22, 25, 26)");
  await expect(page.locator(".doc-page").first()).toHaveCSS("background-color", "rgb(255, 255, 255)");
});
