// Insert > pivot table: totals by group on a new sheet, kept up to date.

import { expect, test } from "@playwright/test";

test("a pivot table totals a column by group and follows later edits", async ({ page }) => {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  const rows = [["Vùng", "Tiền"], ["Nam", "10"], ["Bắc", "5"], ["Nam", "7"]];
  const cells = rows.flatMap((row, r) => row.map((v, c) => [r + 1, c + 1, v]));
  const send = async (ops: object[]) => expect((await page.request.post(`/api/docs/${id}/ops`, { data: { ops } })).ok()).toBe(true);
  await send([{ t: "input", sheet: 1, cells }]);
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  await page.getByText("Chèn", { exact: true }).click();
  await page.getByRole("menuitem", { name: "Bảng tổng hợp" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Nhóm theo").selectOption({ label: "Vùng" });
  await dialog.getByLabel("Giá trị").selectOption({ label: "Tiền" });
  await dialog.getByRole("button", { name: "Tạo" }).click();
  const made = async () => {
    const doc = await (await page.request.get(`/api/docs/${id}`)).json();
    const name = doc.sheets[1]?.name;
    return name ? (await (await page.request.get(`/api/docs/${id}/range?ref=${encodeURIComponent(`'${name}'!A1:B4`)}`)).json()).values : null;
  };
  await expect.poll(made).toEqual([["Vùng", "SUM: Tiền"], ["Bắc", 5], ["Nam", 17], ["Tổng cộng", 22]]);
  await send([{ t: "input", sheet: 1, cells: [[3, 2, "100"]] }]);
  await expect.poll(made).toEqual([["Vùng", "SUM: Tiền"], ["Bắc", 100], ["Nam", 17], ["Tổng cộng", 117]]);
});
