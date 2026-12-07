import { expect, test, type BrowserContext, type Page } from "@playwright/test";
import { body, newDoc } from "./docs";

// Edits the server never confirmed outlive the tab: the next one sends them.

/** The socket of every page in `context` passes nothing of type `t` while `hold` is on. */
async function holdBack(context: BrowserContext, t: string, way: "up" | "down") {
  const state = { hold: false };
  await context.routeWebSocket(/\/ws/, (ws) => {
    const server = ws.connectToServer();
    if (way === "up") ws.onMessage((m) => (state.hold && String(m).includes(`"t":"${t}"`) ? undefined : server.send(m)));
    else server.onMessage((m) => (state.hold && String(m).includes(`"t":"${t}"`) ? undefined : ws.send(m)));
  });
  return state;
}

const rev = async (page: Page, id: string) => (await (await page.request.get(`/api/docs/${id}`)).json()).rev as number;
const a1 = (page: Page, id: string) => async () => (await (await page.request.get(`/api/docs/${id}/range?ref=A1`)).json()).values?.[0]?.[0];

async function openSheet(page: Page, id: string) {
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
}

test("a cell typed while the line was down is saved by the next tab", async ({ browser }) => {
  const context = await browser.newContext();
  const page = await context.newPage();
  const id = (await (await page.request.post("/api/docs", { data: { name: "Bảng thử" } })).json()).id as string;
  const line = await holdBack(context, "op", "up");
  await openSheet(page, id);
  line.hold = true;
  await page.keyboard.type("giữ lại");
  await page.keyboard.press("Enter");
  await expect(page.locator(".save-state")).toContainText("Đang lưu");
  await page.close();
  expect(await a1(page, id)()).toBeFalsy();

  line.hold = false;
  const next = await context.newPage();
  await openSheet(next, id);
  await expect.poll(a1(next, id)).toBe("giữ lại");
  await expect(next.locator(".toast")).toContainText("1 thay đổi");
  await context.close();
});

test("an edit the server had but never confirmed is not applied twice", async ({ browser }) => {
  const context = await browser.newContext();
  const page = await context.newPage();
  const id = (await (await page.request.post("/api/docs", { data: { name: "Bảng thử" } })).json()).id as string;
  const line = await holdBack(context, "ack", "down");
  await openSheet(page, id);
  line.hold = true;
  await page.getByLabel("Ô hoặc dải ô").fill("A1");
  await page.getByLabel("Ô hoặc dải ô").press("Enter");
  await page.keyboard.type("một lần");
  await page.keyboard.press("Enter");
  await expect.poll(a1(page, id)).toBe("một lần");
  const after = await rev(page, id);
  await page.close();

  line.hold = false;
  const next = await context.newPage();
  await openSheet(next, id);
  await expect(next.locator(".save-state")).toContainText("Đã lưu");
  expect(await rev(next, id)).toBe(after);
  await context.close();
});

test("text typed while the line was down is saved by the next tab", async ({ browser }) => {
  const context = await browser.newContext();
  const page = await context.newPage();
  const id = await newDoc(page);
  const line = await holdBack(context, "update", "up");
  await page.goto(`/d/${id}?user=An`);
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  line.hold = true;
  await body(page).click();
  await page.keyboard.type("Không mất chữ nào");
  await expect(page.locator(".save-state")).toContainText("Đang lưu");
  await page.close();

  line.hold = false;
  const next = await context.newPage();
  await next.goto(`/d/${id}?user=An`);
  await expect(body(next)).toContainText("Không mất chữ nào");
  await expect(next.locator(".save-state")).toContainText("Đã lưu");
  const md = await (await next.request.get(`/api/docs/${id}/content?format=markdown`)).json();
  expect(JSON.stringify(md)).toContain("Không mất chữ nào");
  await context.close();
});
