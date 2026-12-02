// Shared steps for the text editor's browser tests.

import { expect, type Browser, type Page } from "@playwright/test";

export async function newDoc(page: Page, name = "Tài liệu thử", markdown?: string): Promise<string> {
  const res = await page.request.post("/api/docs", { data: { name, kind: "text", markdown } });
  expect(res.ok()).toBeTruthy();
  return (await res.json()).id;
}

export async function open(browser: Browser, id: string, user: string): Promise<Page> {
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.goto(`/d/${id}?user=${encodeURIComponent(user)}`);
  await expect(page.locator(".doc-body")).toBeVisible();
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  return page;
}

export const body = (p: Page) => p.locator(".doc-body");
export const saved = (p: Page) => expect(p.locator(".save-state")).toContainText("Đã lưu");

/** The document as the editor holds it, for exact checks. */
export const docJson = (p: Page) => p.evaluate(() => (document.querySelector(".ProseMirror") as unknown as { editor: { getJSON(): unknown } }).editor.getJSON());
