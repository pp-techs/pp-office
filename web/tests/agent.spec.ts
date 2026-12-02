import { expect, test } from "@playwright/test";

const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");

test("what an agent writes shows in the editor, and what people type reads as Markdown", async ({ page, request }) => {
  const md = [
    "# Báo cáo",
    "Doanh thu **tăng** và *ổn định*, xem [chi tiết](https://example.com).",
    "- Một\n- Hai\n  - Hai con",
    "* [x] Xong\n* [ ] Chưa",
    "| Tên | Số |\n| --- | --- |\n| An | 1 |",
    "> Ghi chú",
    "```\nmã\n```",
  ].join("\n\n");
  const made = await (await request.post("/api/docs?user=Trợ lý", { data: { name: "Báo cáo", kind: "text", markdown: md } })).json();
  const id = made.id;
  const asset = await (await request.post(`/api/docs/${id}/assets`, { data: PNG })).json();

  await page.goto(`/d/${id}?user=An`);
  const body = page.locator(".doc-body");
  await expect(body.locator("h1")).toHaveText("Báo cáo");
  await expect(body.locator("strong")).toHaveText("tăng");
  await expect(body.locator("em")).toHaveText("ổn định");
  await expect(body.locator("a")).toHaveAttribute("href", "https://example.com");
  await expect(body.locator(":scope > ul:not([data-type]) > li")).toHaveCount(2);
  await expect(body.getByRole("checkbox", { checked: true })).toHaveCount(1);
  await expect(body.getByRole("checkbox", { checked: false })).toHaveCount(1);
  await expect(body.locator("table td")).toHaveCount(2);
  await expect(body.locator("blockquote")).toHaveText("Ghi chú");
  await expect(body.locator("pre")).toHaveText("mã");
  await expect(page.locator(".save-state")).toContainText("Đã lưu");

  // A person types; the agent reads it as Markdown.
  await body.locator("h1").click();
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Người viết **đậm** ở đây");
  await expect(page.locator(".save-state")).toContainText("Đã lưu");
  const read = await (await request.get(`/api/docs/${id}/content?format=markdown`)).json();
  expect(read.markdown).toContain("# Báo cáo\n\nNgười viết **đậm** ở đây\n\nDoanh thu **tăng**");

  // The agent edits by block id and by text, and comments; the person sees it at once.
  const blocks = (await (await request.get(`/api/docs/${id}/content?format=blocks`)).json()).blocks;
  const quote = blocks.find((b: any) => b.type === "blockquote");
  const edit = (edits: unknown[], key?: string) => request.post(`/api/docs/${id}/edit?user=Trợ lý`, { data: { edits, key } });
  const r1 = await edit(
    [
      { op: "replace", block: quote.id, markdown: "> Ghi chú **mới**" },
      { op: "replaceText", find: "ổn định", replace: "bền vững" },
      { op: "append", markdown: `![Biểu đồ](asset:${asset.hash})` },
      { op: "comment", find: "Doanh thu", text: "Số liệu quý 3?" },
    ],
    "lan-1",
  );
  expect(r1.status()).toBe(200);
  await expect(body.locator("blockquote strong")).toHaveText("mới");
  await expect(body.locator("em")).toHaveText("bền vững");
  await expect(body.locator("img")).toHaveAttribute("src", new RegExp(`/assets/${asset.hash}`));
  await expect(body.locator(".comment-mark")).toHaveText("Doanh thu");
  await page.getByRole("button", { name: "Nhận xét", exact: true }).click();
  await expect(page.locator(".thread")).toContainText("Số liệu quý 3?");
  await expect(page.locator(".thread")).toContainText("Trợ lý");

  // The same key again changes nothing.
  const again = await (await edit([{ op: "append", markdown: "lặp" }], "lan-1")).json();
  expect(again.repeated).toBe(true);
  await expect(body).not.toContainText("lặp");

  // A bad edit is refused whole.
  const bad = await edit([{ op: "append", markdown: "không được" }, { op: "delete", block: "1-1" }]);
  expect(bad.status()).toBe(422);
  await expect(body).not.toContainText("không được");

  // The person's own undo does not take back the agent's edits.
  await body.locator("h1").click();
  await page.keyboard.press("ControlOrMeta+z");
  await expect(body.locator("blockquote strong")).toHaveText("mới");
});

test("MCP tools for text documents", async ({ request }) => {
  const call = async (name: string, args: unknown) => {
    const res = await request.post("/mcp?user=Trợ lý", { data: { jsonrpc: "2.0", id: 1, method: "tools/call", params: { name, arguments: args } } });
    const body = await res.json();
    expect(body.result.isError ?? false, JSON.stringify(body)).toBe(false);
    return body.result.structuredContent;
  };
  const made = await call("create_document", { name: "Từ MCP", markdown: "# Đầu\n\nThân bài." });
  const read = await call("read_document", { document: made.id, format: "blocks" });
  expect(read.blocks.map((b: any) => b.type)).toEqual(["heading", "paragraph"]);
  await call("edit_document", { document: made.id, edits: [{ op: "insert", after: read.blocks[0].id, markdown: "- mục" }] });
  const md = await call("read_document", { document: made.id });
  expect(md.markdown).toBe("# Đầu\n\n- mục\n\nThân bài.");
  const list = await call("list_documents", {});
  expect(list.result.some((d: any) => d.id === made.id)).toBe(true);
  const sheets = await call("list_workbooks", {});
  expect(sheets.result.some((d: any) => d.id === made.id)).toBe(false);
});

test("Markdown and HTML downloads", async ({ request }) => {
  const made = await (await request.post("/api/docs", { data: { name: "Tải về", kind: "text", markdown: "# Xin chào\n\n**đậm**" } })).json();
  const md = await request.get(`/api/docs/${made.id}/export.md`);
  expect(await md.text()).toBe("# Xin chào\n\n**đậm**\n");
  expect(md.headers()["content-disposition"]).toContain("filename*=UTF-8''T%E1%BA%A3i%20v%E1%BB%81.md");
  const html = await (await request.get(`/api/docs/${made.id}/export.html`)).text();
  expect(html).toContain("<h1>Xin chào</h1>");
  expect(html).toContain("<strong>đậm</strong>");
});
