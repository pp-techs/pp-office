// Data > split text to columns.

import { expect, test } from "@playwright/test";

test("splitting a column writes the pieces to the right", async ({ page }) => {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const cells = [[1, 1, "Bùi, An, Huế"], [2, 1, "Lê, Bình"], [3, 1, "một"]];
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops: [{ t: "input", sheet: 1, cells }] } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.getByLabel("Ô hoặc dải ô").fill("A1:A3");
  await page.getByLabel("Ô hoặc dải ô").press("Enter");
  await page.getByText("Dữ liệu", { exact: true }).click();
  await page.getByRole("menuitem", { name: "Tách văn bản thành cột" }).click();
  await expect
    .poll(async () => (await (await page.request.get(`/api/docs/${id}/range?ref=A1:C3`)).json()).values)
    .toEqual([["Bùi", "An", "Huế"], ["Lê", "Bình", null], ["một", null, null]]);
});
