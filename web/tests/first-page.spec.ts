// A first page with a header and footer of its own.

import { expect, test } from "@playwright/test";
import { body, newDoc, open, saved } from "./docs";

test("the first page can have its own header, kept in .docx", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "Trang một");
  const a = await open(browser, id, "An");
  await body(a).locator("p").click();
  await a.keyboard.press("End");
  await a.keyboard.press("ControlOrMeta+Enter");
  await a.keyboard.type("Trang hai");

  const menu = async (item: string) => {
    await a.getByRole("menuitem", { name: "Chèn", exact: true }).click();
    await a.getByRole("menuitem", { name: "Đầu trang và chân trang" }).hover();
    await a.getByRole("menuitem", { name: item, exact: true }).click();
  };
  await menu("Đầu trang");
  await expect(a.getByRole("textbox", { name: "Đầu trang" })).toBeFocused();
  await a.keyboard.type("Mọi trang");
  await a.keyboard.press("Escape");
  const headers = a.locator(".page-header");
  await expect(headers).toHaveText(["Mọi trang", "Mọi trang"]);

  await a.getByRole("menuitem", { name: "Chèn", exact: true }).click();
  await a.getByRole("menuitem", { name: "Đầu trang và chân trang" }).hover();
  await a.getByText("Khác biệt ở trang đầu tiên").click();
  await expect(headers).toHaveText(["", "Mọi trang"]);
  await headers.first().dblclick();
  await a.keyboard.type("Bìa");
  await a.keyboard.press("Escape");
  await expect(headers).toHaveText(["Bìa", "Mọi trang"]);
  await saved(a);

  const docx = await a.request.get(`/api/docs/${id}/export.docx`);
  const back = await (await a.request.post("/api/docs/import?name=lai.docx", { data: await docx.body(), headers: { "content-type": "application/octet-stream" } })).json();
  expect(JSON.stringify(back.report ?? [])).not.toContain("first-page");
  const b = await open(browser, back.id, "An");
  await expect(b.locator(".page-header")).toHaveText(["Bìa", "Mọi trang"]);
});

test("even pages can have a footer of their own", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "Một");
  const a = await open(browser, id, "An");
  await body(a).locator("p").click();
  await a.keyboard.press("End");
  for (const text of ["Hai", "Ba"]) {
    await a.keyboard.press("ControlOrMeta+Enter");
    await a.keyboard.type(text);
  }
  const menu = async (item: string) => {
    await a.getByRole("menuitem", { name: "Chèn", exact: true }).click();
    await a.getByRole("menuitem", { name: "Đầu trang và chân trang" }).hover();
    await a.locator('[role^="menuitem"]').filter({ hasText: new RegExp(`^${item}$`) }).click();
  };
  await menu("Chân trang");
  await expect(a.getByRole("textbox", { name: "Chân trang" })).toBeFocused();
  await a.keyboard.type("Lẻ");
  await a.keyboard.press("Escape");
  await menu("Khác biệt ở trang chẵn và lẻ");
  const footers = a.locator(".page-footer");
  await expect(footers).toHaveText(["Lẻ", "", "Lẻ"]);
  await footers.nth(1).dblclick();
  await a.keyboard.type("Chẵn");
  await a.keyboard.press("Escape");
  await expect(footers).toHaveText(["Lẻ", "Chẵn", "Lẻ"]);
});
