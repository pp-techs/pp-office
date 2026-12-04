// The self-hosted fonts and the font menu.

import { expect, test } from "@playwright/test";
import { body, newDoc, open, saved } from "./docs";

test("every font is offered, and a weight reaches the document", async ({ browser, page }) => {
  const id = await newDoc(page);
  const a = await open(browser, id, "An");
  await body(a).click();
  await a.keyboard.type("Tiếng Việt");
  await a.keyboard.press("ControlOrMeta+a");
  const fonts = a.getByRole("button", { name: "Phông chữ" });

  await fonts.click();
  await a.getByRole("menuitem", { name: "Lora" }).hover();
  await a.getByRole("menuitem", { name: "Medium" }).click();
  const span = body(a).locator("p span").first();
  await expect(span).toHaveCSS("font-family", /^Lora, /);
  await expect(span).toHaveCSS("font-weight", "500");
  // The face itself arrives from this server, Vietnamese included.
  await expect.poll(() => a.evaluate(() => document.fonts.check('500 14px "Lora"', "ế"))).toBe(true);
  await saved(a);
  expect(await (await a.request.get(`/api/docs/${id}/export.html`)).text()).toContain("font-family:Lora;font-weight:500;");

  await a.keyboard.press("ControlOrMeta+b");
  await expect(body(a).locator("p strong")).toBeVisible();
  await expect(body(a).getByText("Tiếng Việt")).toHaveCSS("font-weight", "700");
});

test("a click on a family with weights takes the normal one", async ({ browser, page }) => {
  const a = await open(browser, await newDoc(page), "An");
  await body(a).click();
  await a.keyboard.type("Hợp đồng");
  await a.keyboard.press("ControlOrMeta+a");
  const fonts = a.getByRole("button", { name: "Phông chữ" });
  await fonts.click();
  await a.getByRole("menuitem", { name: "Lora", exact: true }).click();
  await expect(a.getByRole("menu")).toHaveCount(0);
  await expect(fonts).toHaveText("Lora");
  const span = body(a).locator("p span").first();
  await expect(span).toHaveCSS("font-family", /^Lora, /);
  await expect(span).toHaveCSS("font-weight", "400");
  // The keyboard is back on the page.
  await expect(body(a)).toBeFocused();
});

test("a new sheet is in Arial", async ({ page }) => {
  const { id } = await (await page.request.post("/api/docs", { data: { kind: "sheet" } })).json();
  await page.goto(`/d/${id}`);
  await expect(page.getByRole("button", { name: "Phông chữ" })).toHaveText("Arial");
});
