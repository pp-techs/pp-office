// Typing a formula offers the functions that could be meant.

import { expect, test, type Page } from "@playwright/test";

async function sheet(page: Page) {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  return id as string;
}

const values = (page: Page, id: string, ref: string) => async () => (await (await page.request.get(`/api/docs/${id}/range?ref=${ref}`)).json()).values;

test("a half-typed name is completed from the list with the keyboard", async ({ page }) => {
  const id = await sheet(page);
  const list = page.getByRole("listbox");
  await page.keyboard.type("=countu");
  await expect(list.getByRole("option")).toHaveText(["COUNTUNIQUE"]);
  await page.keyboard.press("Tab");
  await expect(list).toBeHidden();
  await page.keyboard.type('1,2,2)');
  await page.keyboard.press("Enter");
  await expect.poll(values(page, id, "A1")).toEqual([[2]]);
});

test("arrows choose, Escape closes the list and keeps the text", async ({ page }) => {
  const id = await sheet(page);
  const list = page.getByRole("listbox");
  await page.keyboard.type("=1+su");
  await expect(list.getByRole("option").first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowDown");
  await expect(list.getByRole("option").nth(1)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Escape");
  await expect(list).toBeHidden();
  await page.keyboard.type("m(2,3)");
  await page.keyboard.press("Enter");
  await expect.poll(values(page, id, "A1")).toEqual([[6]]);
});

test("nothing is offered for plain text or inside a string", async ({ page }) => {
  await sheet(page);
  const list = page.getByRole("listbox");
  await page.keyboard.type("sum");
  await expect(list).toBeHidden();
  await page.keyboard.press("Escape");
  await page.keyboard.type('="su');
  await expect(list).toBeHidden();
});

test("the formula bar offers the same list", async ({ page }) => {
  const id = await sheet(page);
  const bar = page.getByRole("textbox", { name: "Thanh công thức" });
  const list = page.getByRole("listbox");
  await bar.click();
  await bar.pressSequentially("=countu");
  await expect(list.getByRole("option")).toHaveText(["COUNTUNIQUE"]);
  // The list hangs where it can be seen and clicked, over the grid.
  await list.getByRole("option").click();
  await expect(list).toBeHidden();
  await expect(bar).toHaveValue("=COUNTUNIQUE(");
  await bar.pressSequentially("1,2,2)");
  await bar.press("Enter");
  await expect.poll(values(page, id, "A1")).toEqual([[2]]);
});
