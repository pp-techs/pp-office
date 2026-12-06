// File > Print on a document: what is wider than the paper must not shrink the page.

import { expect, test } from "@playwright/test";

test("a table wider than the text is narrowed for printing and put back after", async ({ page }) => {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "text" } })).json();
  await page.goto(`/d/${id}`);
  const body = page.getByRole("textbox", { name: "Nội dung tài liệu" });
  await body.click();
  await page.keyboard.press("ControlOrMeta+Alt+t").catch(() => {});
  // A table from the menu, then made wider than the page the way an old import was.
  await page.getByRole("menuitem", { name: "Chèn" }).click();
  await page.getByRole("menuitem", { name: /^Bảng/ }).click();
  await page.getByRole("menuitem").first().click().catch(() => {});
  const table = page.locator(".doc-body .tableWrapper > table").first();
  await expect(table).toBeVisible();
  await table.evaluate((t) => (t.style.width = "1500px"));
  const result = await page.evaluate(async () => {
    const wrapper = document.querySelector(".doc-body .tableWrapper") as HTMLElement;
    const table = wrapper.querySelector("table") as HTMLElement;
    window.dispatchEvent(new Event("beforeprint"));
    const during = { zoom: table.style.zoom, fits: table.getBoundingClientRect().width <= ((210 - 2 * 25.4) * 96) / 25.4 + 1 };
    window.dispatchEvent(new Event("afterprint"));
    return { during, after: table.style.zoom };
  });
  expect(Number(result.during.zoom)).toBeLessThan(1);
  expect(result.during.fits).toBe(true);
  expect(result.after).toBe("");
});
