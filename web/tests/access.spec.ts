// Read, comment and write, enforced by a server that takes signed tokens.
import { spawn, type ChildProcess } from "node:child_process";
import { createHmac } from "node:crypto";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type APIRequestContext, type Page } from "@playwright/test";

const port = Number(process.env.PP_E2E_PORT ?? 8797) + 1;
const base = `http://127.0.0.1:${port}`;
const secret = "e2e-secret";
const key = { authorization: "Bearer e2e-key" };
let server: ChildProcess;

test.describe.configure({ mode: "serial" });

test.beforeAll(async () => {
  server = spawn("../target/release/pp-office-server", [], {
    env: { PP_OFFICE_ADDR: `127.0.0.1:${port}`, PP_OFFICE_DATA: mkdtempSync(join(tmpdir(), "pp-access-")), PP_OFFICE_WEB_DIR: "dist", PP_OFFICE_SECRET: secret, PP_OFFICE_API_KEY: "e2e-key" },
  });
  await expect.poll(() => fetch(`${base}/api/health`).then((r) => r.ok, () => false)).toBe(true);
});
test.afterAll(() => void server.kill());

function token(name: string, mode?: string): string {
  const part = (v: unknown) => Buffer.from(JSON.stringify(v)).toString("base64url");
  const body = `${part({ alg: "HS256", typ: "JWT" })}.${part({ sub: name, name, mode, exp: Math.floor(Date.now() / 1000) + 600 })}`;
  return `${body}.${createHmac("sha256", secret).update(body).digest("base64url")}`;
}
const bearer = (name: string, mode?: string) => ({ authorization: `Bearer ${token(name, mode)}` });

async function create(request: APIRequestContext, data: object): Promise<string> {
  return (await (await request.post(`${base}/api/docs`, { headers: key, data })).json()).id;
}

async function openAs(page: Page, id: string, name: string, mode: string) {
  await page.goto(`${base}/d/${id}?token=${token(name, mode)}`);
}

test("workbook: each level does what it may and no more", async ({ request }) => {
  const id = await create(request, { name: "Quyền" });
  const post = (mode: string | undefined, ops: object[]) => request.post(`${base}/api/docs/${id}/ops`, { headers: bearer("Binh", mode), data: { ops } });
  const sheets = (await (await request.get(`${base}/api/docs/${id}`, { headers: key })).json()).sheets;
  const sheet = sheets[0].id;
  const comment = (author: string, value: object | null = { anchor: { r: 1, c: 1 }, items: [{ author, text: "xem lại", ts: 1 }] }) => [{ t: "extra", sheet, kind: "comment", id: "c1", value }];
  const cell = [{ t: "input", sheet, cells: [[1, 1, "x"]] }];

  expect((await request.get(`${base}/api/docs/${id}`, { headers: bearer("Binh") })).status()).toBe(200);
  expect((await post(undefined, cell)).status()).toBe(403);
  expect((await post("ro", comment("Binh"))).status()).toBe(403);
  expect((await post("comment", cell)).status()).toBe(422);
  expect((await post("comment", comment("An"))).status()).toBe(422);
  expect((await post("comment", comment("Binh"))).status()).toBe(200);
  expect((await post("comment", comment("Binh", null))).status()).toBe(422);
  expect((await post("comment", [...comment("Binh"), ...cell])).status()).toBe(422);
  expect((await post("write", cell)).status()).toBe(200);
});

test("text: a commenter comments through the API and changes nothing else", async ({ request }) => {
  const id = await create(request, { name: "Quyền", kind: "text", markdown: "Một đoạn văn." });
  const edit = (mode: string, edits: object[]) => request.post(`${base}/api/docs/${id}/edit`, { headers: bearer("Binh", mode), data: { edits } });
  expect((await edit("ro", [{ op: "comment", find: "đoạn", text: "?" }])).status()).toBe(403);
  expect((await edit("comment", [{ op: "append", markdown: "thêm" }])).status()).toBe(422);
  expect((await edit("comment", [{ op: "comment", find: "đoạn", text: "?" }])).status()).toBe(200);
  expect((await edit("comment", [{ op: "replaceText", find: "Một", replace: "Hai" }])).status()).toBe(422);
});

test("text editor: a commenter adds a comment others receive, a reader cannot", async ({ page, request, browser }) => {
  const id = await create(request, { name: "Quyền", kind: "text", markdown: "Một đoạn văn cần góp ý." });
  await openAs(page, id, "Binh", "comment");
  await expect(page.getByText("Chỉ nhận xét")).toBeVisible();
  await expect(page.locator(".doc-body")).toHaveAttribute("contenteditable", "false");
  await page.locator(".doc-body p").first().selectText();
  await page.keyboard.press("ControlOrMeta+Alt+m");
  await page.keyboard.type("Sửa câu này");
  await page.keyboard.press("ControlOrMeta+Enter");
  const read = async () => (await (await request.get(`${base}/api/docs/${id}/content`, { headers: key })).json());
  await expect.poll(async () => (await read()).comments[0]?.messages[0]?.text).toBe("Sửa câu này");
  await page.getByLabel("Trả lời").fill("thêm ý");
  await page.getByLabel("Trả lời").press("Enter");
  await expect.poll(async () => (await read()).comments[0]?.messages.length).toBe(2);
  await expect(page.getByLabel("Xoá nhận xét")).toHaveCount(0);

  const reader = await (await browser.newContext()).newPage();
  await openAs(reader, id, "Chi", "ro");
  await expect(reader.getByText("Chỉ xem")).toBeVisible();
  await expect(reader.locator(".comment-mark")).not.toHaveCount(0);
  await expect(reader.getByLabel("Trả lời")).toHaveCount(0);
  // The menus are there, with what a reader may do; the rest is greyed out.
  await reader.getByRole("menuitem", { name: "Tệp", exact: true }).click();
  await expect(reader.getByRole("menuitem", { name: /Tải xuống/ })).toBeEnabled();
  await expect(reader.getByRole("menuitem", { name: /Thiết lập trang/ })).toHaveAttribute("aria-disabled", "true");
  await reader.keyboard.press("Escape");
  await reader.getByRole("menuitem", { name: "Chèn", exact: true }).click();
  await expect(reader.getByRole("menuitem", { name: /^Nhận xét/ })).toHaveAttribute("aria-disabled", "true");
  await reader.keyboard.press("Escape");
  // A greyed-out row does not open its submenu either.
  await reader.getByRole("menuitem", { name: "Định dạng", exact: true }).click();
  await reader.getByRole("menuitem", { name: /Kiểu đoạn/ }).hover();
  await expect(reader.getByRole("menuitem", { name: /Tiêu đề 1/ })).toHaveCount(0);
  expect((await request.get(`${base}/api/docs/nope/snapshot`, { headers: key })).status()).toBe(404);
});

test("spreadsheet editor: a commenter comments on a cell and cannot type into it", async ({ page, request }) => {
  const id = await create(request, { name: "Quyền" });
  await openAs(page, id, "Binh", "comment");
  await expect(page.getByText("Chỉ nhận xét")).toBeVisible();
  await page.keyboard.type("x");
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Thêm nhận xét (Ctrl+Alt+M)" }).click();
  await page.getByPlaceholder("Viết nhận xét…").fill("kiểm tra ô này");
  await page.getByRole("button", { name: "Nhận xét", exact: true }).last().click();
  await expect(page.getByText("kiểm tra ô này")).toBeVisible();
  await page.reload();
  await page.getByRole("button", { name: "Thêm nhận xét (Ctrl+Alt+M)" }).click();
  await expect(page.getByText("kiểm tra ô này").first()).toBeVisible();
  const range = await (await request.get(`${base}/api/docs/${id}/range?ref=A1:A2`, { headers: key })).json();
  expect(JSON.stringify(range.values)).not.toContain("x");
});
