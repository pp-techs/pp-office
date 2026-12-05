// Find and replace by regular expression in a sheet.

import { expect, test } from "@playwright/test";

test("a regular expression finds cells and replaces with its groups", async ({ page }) => {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const cells = [[1, 1, "AB-12"], [2, 1, "không mã"], [3, 1, "cd-345"]];
  expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops: [{ t: "input", sheet: 1, cells }] } })).ok()).toBe(true);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.press("ControlOrMeta+h");
  const box = page.getByRole("search");
  await box.getByLabel("Biểu thức chính quy").check();
  await box.getByLabel("Tìm", { exact: true }).fill("([a-z]+)-(\\d+)");
  await expect(box.locator(".find-count")).toHaveText("–/2");
  await box.getByLabel("Thay bằng").fill("$2/$1");
  await box.getByRole("button", { name: "Thay tất cả" }).click();
  await expect
    .poll(async () => (await (await page.request.get(`/api/docs/${id}/range?ref=A1:A3`)).json()).values)
    .toEqual([["12/AB"], ["không mã"], ["345/cd"]]);
});
