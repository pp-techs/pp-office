// Google Docs basics: text case, the table of contents, headers, footers and
// page numbers. Each is checked as far as the server.

import { expect, test, type Page } from "@playwright/test";
import { body, newDoc, open, saved } from "./docs";

const menu = async (p: Page, ...path: string[]) => {
  await p.getByRole("button", { name: path[0], exact: true }).click();
  for (const step of path.slice(1, -1)) await p.getByRole("menuitem", { name: step, exact: true }).hover();
  await p.getByRole("menuitem", { name: path[path.length - 1], exact: true }).click();
};

const markdown = async (p: Page, id: string) => {
  await saved(p);
  return ((await (await p.request.get(`/api/docs/${id}/content`)).json()) as { markdown: string }).markdown;
};

test("text case: upper, title and lower case keep the formatting", async ({ browser, page }) => {
  const id = await newDoc(page, "x", "hợp đồng **lao động** số 5\n\nđoạn khác");
  const a = await open(browser, id, "An");
  const p = body(a).locator("p").first();
  await p.click({ clickCount: 3 });
  await menu(a, "Định dạng", "Văn bản", "Viết hoa", "CHỮ HOA");
  await expect(p).toHaveText("HỢP ĐỒNG LAO ĐỘNG SỐ 5");
  await expect(p.locator("strong")).toHaveText("LAO ĐỘNG");
  // The selection stays, for the next change.
  await menu(a, "Định dạng", "Văn bản", "Viết hoa", "Viết Hoa Chữ Đầu");
  await expect(p).toHaveText("Hợp Đồng Lao Động Số 5");
  await menu(a, "Định dạng", "Văn bản", "Viết hoa", "chữ thường");
  await expect(p).toHaveText("hợp đồng lao động số 5");
  await expect(body(a).locator("p").nth(1)).toHaveText("đoạn khác");
  expect(await markdown(a, id)).toBe("hợp đồng **lao động** số 5\n\nđoạn khác");
  await menu(a, "Định dạng", "Văn bản", "Viết hoa", "CHỮ HOA");
  expect(await markdown(a, id)).toBe("HỢP ĐỒNG **LAO ĐỘNG** SỐ 5\n\nđoạn khác");
  // One step to undo.
  await a.keyboard.press("ControlOrMeta+z");
  await expect(p).toHaveText("hợp đồng lao động số 5");
});
