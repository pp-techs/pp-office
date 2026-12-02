import { expect, test } from "@playwright/test";

test("a workbook still opens in the spreadsheet editor and saves a typed cell", async ({ page }) => {
  const res = await page.request.post("/api/docs", { data: { name: "Bảng thử" } });
  const { id, kind } = await res.json();
  expect(kind).toBe("sheet");
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.keyboard.type("Xin chào");
  await page.keyboard.press("Enter");
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await expect
    .poll(async () => (await (await page.request.get(`/api/docs/${id}/range?ref=A1`)).json()).values?.[0]?.[0])
    .toBe("Xin chào");
});
