// Insert > page number: the total number of pages, in a header or footer.

import { expect, test } from "@playwright/test";
import { body, newDoc, open, saved } from "./docs";

test("a footer shows how many pages there are, and keeps it in .docx", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "Trang một");
  const a = await open(browser, id, "An");
  await body(a).locator("p").click();
  await a.keyboard.press("End");
  await a.keyboard.press("ControlOrMeta+Enter");
  await a.keyboard.type("Trang hai");
  await a.getByRole("menuitem", { name: "Chèn", exact: true }).click();
  await a.getByRole("menuitem", { name: "Số trang", exact: true }).hover();
  await a.getByRole("menuitem", { name: "Tổng số trang ở chân trang" }).click();
  await body(a).click();
  await expect(a.locator(".page-footer .page-count")).toHaveText(["2", "2"]);
  await saved(a);
  const docx = await a.request.get(`/api/docs/${id}/export.docx`);
  expect(docx.ok()).toBe(true);
  const back = await (await a.request.post("/api/docs/import?name=lai.docx", { data: await docx.body(), headers: { "content-type": "application/octet-stream" } })).json();
  expect(JSON.stringify(back.report ?? [])).not.toContain("total page");
  const b = await open(browser, back.id, "An");
  await expect(b.locator(".page-footer .page-count").first()).toHaveText("2");
});
