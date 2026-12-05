// A .csv picked on the home page opens as a workbook.

import { expect, test } from "@playwright/test";

test("importing a CSV file makes a workbook named after it", async ({ page }) => {
  await page.goto("/?user=An");
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: /Nhập/ }).click();
  await (await chooser).setFiles({ name: "Doanh thu.csv", mimeType: "text/csv", buffer: Buffer.from("Tháng,Tiền\n1,100\n2,250\n,=SUM(B2:B3)\n") });
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  const id = new URL(page.url()).pathname.split("/").pop()!;
  const range = await (await page.request.get(`/api/docs/${id}/range?ref=A1:B4`)).json();
  expect(range.values).toEqual([["Tháng", "Tiền"], [1, 100], [2, 250], [null, 350]]);
  expect((await (await page.request.get(`/api/docs/${id}`)).json()).name).toBe("Doanh thu");
});
