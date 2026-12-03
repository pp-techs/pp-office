//! A Model Context Protocol endpoint: the workbooks as tools an agent calls.
//!
//! JSON-RPC over HTTP POST (the stateless part of "streamable HTTP"): every
//! request gets its answer in the response.

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use pp_office_core::ops::Op;
use pp_office_core::Doc;
use serde_json::{json, Value};

use crate::api::{self, App};
use crate::auth::Identity;

fn tools() -> Value {
    json!([
        {
            "name": "list_workbooks",
            "description": "List the spreadsheets (workbooks) with their ids.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "create_workbook",
            "description": "Create an empty spreadsheet. Returns its id.",
            "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}
        },
        {
            "name": "get_workbook",
            "description": "A workbook's sheets (name, id, used rows and columns) and current revision.",
            "inputSchema": {"type": "object", "properties": {"workbook": {"type": "string", "description": "Workbook id"}}, "required": ["workbook"]}
        },
        {
            "name": "read_range",
            "description": "Read cells. Returns values (numbers, strings, booleans, null) as rows, the formulas keyed by cell, and optionally the text people see. People may be editing at the same time; this is the latest state.",
            "inputSchema": {"type": "object", "properties": {
                "workbook": {"type": "string"},
                "range": {"type": "string", "description": "A1 notation, e.g. 'Sheet1!A1:D20', 'B:B', '2:5'. Without a sheet name the first sheet is used."},
                "formatted": {"type": "boolean", "description": "Also return the displayed text of each cell"}
            }, "required": ["workbook", "range"]}
        },
        {
            "name": "write_range",
            "description": "Write a block of values starting at the top-left cell of `range`. A string starting with '=' is a formula; other strings are text; numbers and booleans are stored as such; null empties a cell. Written as one atomic edit that people editing see at once; nothing is locked.",
            "inputSchema": {"type": "object", "properties": {
                "workbook": {"type": "string"},
                "range": {"type": "string", "description": "Top-left cell, e.g. 'Sheet1!B2'"},
                "values": {"type": "array", "items": {"type": "array", "items": {}}, "description": "Rows of cells"},
                "parse": {"type": "boolean", "description": "Interpret strings as typed by a person ('12' becomes a number, '2025-01-31' a date)"}
            }, "required": ["workbook", "range", "values"]}
        },
        {
            "name": "apply_ops",
            "description": "Apply edit operations atomically. Sheets are named by numeric id (see get_workbook). Examples: {\"t\":\"insertRows\",\"sheet\":1,\"at\":3,\"n\":2}, {\"t\":\"style\",\"sheet\":1,\"rect\":{\"r1\":1,\"c1\":1,\"r2\":1,\"c2\":5},\"path\":\"font.b\",\"value\":\"true\"}, {\"t\":\"addSheet\",\"name\":\"Q3\"}, {\"t\":\"clear\",\"sheet\":1,\"rect\":{...},\"what\":\"contents\"}, {\"t\":\"merge\",...,\"mode\":\"all\"}, {\"t\":\"sort\",\"sheet\":1,\"rect\":{...},\"keys\":[{\"col\":2,\"desc\":true}]}, {\"t\":\"colWidth\",\"sheet\":1,\"from\":1,\"to\":3,\"width\":160}, {\"t\":\"freeze\",\"sheet\":1,\"rows\":1}. Rows and columns are 1-based.",
            "inputSchema": {"type": "object", "properties": {
                "workbook": {"type": "string"},
                "ops": {"type": "array", "items": {"type": "object"}}
            }, "required": ["workbook", "ops"]}
        },
        {
            "name": "list_documents",
            "description": "List the text documents (word processing) with their ids.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "create_document",
            "description": "Create a text document, optionally with Markdown content. Returns its id.",
            "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}, "markdown": {"type": "string"}}, "required": ["name"]}
        },
        {
            "name": "read_document",
            "description": "Read a text document. format 'markdown' (default) returns the whole document as Markdown; 'blocks' returns its top-level blocks, each with an id to use in edit_document, its type and its Markdown. Comment threads are included. People may be editing at the same time; this is the latest state.",
            "inputSchema": {"type": "object", "properties": {
                "document": {"type": "string", "description": "Document id"},
                "format": {"type": "string", "enum": ["markdown", "blocks"]}
            }, "required": ["document"]}
        },
        {
            "name": "edit_document",
            "description": "Edit a text document. All edits apply together or not at all, and people editing see them at once; nothing is locked. Content is Markdown (GitHub tables and task lists; <u> underline, <mark> highlight). Edits: {\"op\":\"append\",\"markdown\"}, {\"op\":\"insert\",\"after\":blockId|null (start),\"markdown\"}, {\"op\":\"replace\",\"block\":blockId,\"markdown\"}, {\"op\":\"delete\",\"block\":blockId}, {\"op\":\"replaceText\",\"find\",\"replace\",\"all\"?} (keeps formatting; best for small changes), {\"op\":\"comment\",\"find\",\"text\"} (comment on the first match), {\"op\":\"reply\",\"thread\",\"text\"}, {\"op\":\"resolve\",\"thread\",\"resolved\"?}. Block ids come from read_document with format 'blocks'; read again after replacing a block. Give a 'key' to make a retry safe.",
            "inputSchema": {"type": "object", "properties": {
                "document": {"type": "string"},
                "edits": {"type": "array", "items": {"type": "object"}},
                "key": {"type": "string", "description": "Idempotency key: the same key is applied once"}
            }, "required": ["document", "edits"]}
        },
        {
            "name": "export_csv",
            "description": "A sheet as CSV text, as people see it.",
            "inputSchema": {"type": "object", "properties": {"workbook": {"type": "string"}, "sheet": {"type": "string", "description": "Sheet name; the first sheet when absent"}}, "required": ["workbook"]}
        }
    ])
}

fn arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key).and_then(|v| v.as_str()).ok_or_else(|| format!("missing '{key}'"))
}

async fn call(app: &App, who: &Identity, name: &str, args: &Value) -> Result<Value, String> {
    let need_read = |doc: &str| if who.may_read(doc) { Ok(()) } else { Err("no access to this workbook".to_string()) };
    let need_write = |doc: &str| if who.may_write(doc) { Ok(()) } else { Err("no write access to this workbook".to_string()) };
    let need_comment = |doc: &str| if who.may_comment(doc) { Ok(()) } else { Err("no access to comment on this document".to_string()) };
    let access = who.access;
    match name {
        "list_workbooks" => {
            if !who.admin {
                return Err("not allowed".into());
            }
            // Text documents get their own tools; these are the workbooks.
            let docs: Vec<_> = app.rooms.store().list()?.into_iter().filter(|d| d.kind == crate::store::Kind::Sheet).collect();
            Ok(json!(docs))
        }
        "create_workbook" => {
            if !who.admin {
                return Err("not allowed".into());
            }
            let name = arg(args, "name")?;
            api::create_sheet(app, name, Doc::new(name)?)
        }
        "get_workbook" => {
            let doc = arg(args, "workbook")?;
            need_read(doc)?;
            app.rooms.with(doc, |s| s.sheet().map(|d| json!({"rev": s.rev(), "name": d.name(), "sheets": d.sheets_json()["sheets"]}))).await?
        }
        "read_range" => {
            let doc = arg(args, "workbook")?;
            need_read(doc)?;
            let range = arg(args, "range")?.to_string();
            let formatted = args.get("formatted").and_then(|v| v.as_bool()).unwrap_or(false);
            app.rooms
                .with(doc, move |s| {
                    let (named, rect) = pp_office_core::a1::parse_ref(&range).ok_or_else(|| format!("cannot read '{range}' as a range"))?;
                    let d = s.sheet()?;
                    let sid = match named {
                        Some(n) => d.sheet_id_by_name(&n).ok_or_else(|| format!("no sheet named '{n}'"))?,
                        None => d.sheet_id_at(0).ok_or("the workbook has no sheet")?,
                    };
                    let mut v = d.range_json(sid, &rect, formatted);
                    v["rev"] = json!(s.rev());
                    Ok::<Value, String>(v)
                })
                .await?
        }
        "write_range" => {
            let doc = arg(args, "workbook")?;
            need_write(doc)?;
            let range = arg(args, "range")?.to_string();
            let values: Vec<Vec<Value>> = serde_json::from_value(args.get("values").cloned().unwrap_or(Value::Null)).map_err(|e| format!("'values' must be rows of cells: {e}"))?;
            let parse = args.get("parse").and_then(|v| v.as_bool()).unwrap_or(false);
            let author = who.name.clone();
            app.rooms
                .with(doc, move |s| {
                    let ops = api::values_to_ops(s.sheet()?, &range, None, &values, parse)?;
                    if ops.is_empty() {
                        return Err("no values".to_string());
                    }
                    api::apply_ops(s, &author, None, ops).map_err(|e| e.to_string())
                })
                .await?
        }
        "apply_ops" => {
            let doc = arg(args, "workbook")?;
            need_comment(doc)?;
            let ops: Vec<Op> = serde_json::from_value(args.get("ops").cloned().unwrap_or(Value::Null)).map_err(|e| format!("invalid ops: {e}"))?;
            if ops.is_empty() {
                return Err("no ops".into());
            }
            let author = who.name.clone();
            app.rooms.with(doc, move |s| api::apply_ops_as(s, &author, access, None, ops).map_err(|e| e.to_string())).await?
        }
        "list_documents" => {
            if !who.admin {
                return Err("not allowed".into());
            }
            let docs: Vec<_> = app.rooms.store().list()?.into_iter().filter(|d| d.kind == crate::store::Kind::Text).collect();
            Ok(json!(docs))
        }
        "create_document" => {
            if !who.admin {
                return Err("not allowed".into());
            }
            let name = arg(args, "name")?;
            let md = args.get("markdown").and_then(|v| v.as_str()).unwrap_or("");
            api::create_doc(app, name, crate::store::Kind::Text, &pp_office_text::TextDoc::from_markdown(md).snapshot())
        }
        "read_document" => {
            let doc = arg(args, "document")?;
            need_read(doc)?;
            let format = args.get("format").and_then(|v| v.as_str()).unwrap_or("markdown").to_string();
            app.rooms.with(doc, move |s| api::text_content(s, &format)).await?
        }
        "edit_document" => {
            let doc = arg(args, "document")?;
            need_comment(doc)?;
            let edits: Vec<pp_office_text::Edit> = serde_json::from_value(args.get("edits").cloned().unwrap_or(Value::Null)).map_err(|e| format!("invalid edits: {e}"))?;
            let key = args.get("key").and_then(|v| v.as_str()).map(str::to_string);
            let author = who.name.clone();
            app.rooms.with(doc, move |s| api::apply_text_edits(s, &author, access, &edits, key.as_deref())).await?
        }
        "export_csv" => {
            let doc = arg(args, "workbook")?;
            need_read(doc)?;
            let sheet = args.get("sheet").and_then(|v| v.as_str()).map(str::to_string);
            app.rooms
                .with(doc, move |s| {
                    let d = s.sheet()?;
                    let sid = match sheet.as_deref() {
                        Some(n) => d.sheet_id_by_name(n).ok_or_else(|| format!("no sheet named '{n}'"))?,
                        None => d.sheet_id_at(0).ok_or("the workbook has no sheet")?,
                    };
                    Ok::<Value, String>(json!(d.csv(sid)))
                })
                .await?
        }
        other => Err(format!("unknown tool '{other}'")),
    }
}

pub async fn handle(State(app): State<App>, headers: HeaderMap, Query(q): Query<std::collections::HashMap<String, String>>, Json(req): Json<Value>) -> Response {
    let who = match app.who(&headers, &q) {
        Ok(w) => w,
        Err(e) => return e.into_response(),
    };
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(json!({}));
    // A notification has no id and gets no answer.
    let Some(id) = id else { return StatusCode::ACCEPTED.into_response() };
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "pp-office", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Spreadsheets (workbooks) and text documents that people and agents edit together. Reads return the latest state; writes are atomic edits that everyone sees immediately. Nothing is ever locked. Text documents are read and written as Markdown."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools()})),
        "tools/call" => {
            let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            Ok(match call(&app, &who, name, &args).await {
                Ok(v) => json!({"content": [{"type": "text", "text": v.to_string()}], "structuredContent": if v.is_object() { v } else { json!({"result": v}) }}),
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            })
        }
        _ => Err((-32601, format!("method not found: {method}"))),
    };
    let body = match result {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
    };
    Json(body).into_response()
}
