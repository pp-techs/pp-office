//! Edits made on the server: by agents over HTTP and MCP, and imports.
//!
//! An edit is never applied to the room's document directly, because an update
//! must be written down before it touches the document. Edits are made on a
//! copy instead, and what changed is returned as one Yjs update that goes
//! through the room like any other.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use yrs::types::text::YChange;
use yrs::types::Attrs;
use yrs::updates::decoder::Decode;
use yrs::{Any, Array, ArrayPrelim, Doc, In, Map, MapPrelim, MapRef, Options, Out, ReadTxn, StateVector, Text, Transact, TransactionMut, Update, XmlFragment, XmlFragmentRef, XmlOut, XmlTextRef};

use crate::{markdown, yjs, TextDoc, FIELD};

/// The Yjs client id of edits made on the server. Every copy edits on top of
/// the whole current state, so one id never produces two conflicting items.
const SERVER_CLIENT: u64 = 0x7f00_0001;

#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Edit {
    /// Markdown added at the end.
    Append { markdown: String },
    /// Markdown added after a block (by id), or at the start when `after` is absent.
    Insert {
        #[serde(default)]
        after: Option<String>,
        markdown: String,
    },
    /// A block replaced by Markdown (one or more blocks).
    Replace { block: String, markdown: String },
    Delete { block: String },
    /// Text replaced wherever it appears inside a run of text, keeping its formatting.
    ReplaceText {
        find: String,
        replace: String,
        #[serde(default)]
        all: bool,
    },
    /// A comment thread on the first place `find` appears.
    Comment { find: String, text: String },
    Reply { thread: String, text: String },
    Resolve {
        thread: String,
        #[serde(default = "yes")]
        resolved: bool,
    },
}

fn yes() -> bool {
    true
}

/// A comment thread as the editor stores it (`web/src/text/comments.ts`).
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Thread {
    pub id: String,
    pub quote: String,
    pub author: String,
    pub ts: i64,
    pub resolved: bool,
    pub messages: Vec<Message>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Message {
    pub id: String,
    pub author: String,
    pub ts: i64,
    pub text: String,
}

fn get<'a>(m: &'a HashMap<String, Any>, k: &str) -> Option<&'a Any> {
    m.get(k)
}

fn any_string(v: Option<&Any>) -> String {
    match v {
        Some(Any::String(s)) => s.to_string(),
        _ => String::new(),
    }
}

fn any_i64(v: Option<&Any>) -> i64 {
    match v {
        Some(Any::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        _ => 0,
    }
}

fn out_any(v: Option<Out>) -> Option<Any> {
    match v {
        Some(Out::Any(a)) => Some(a),
        _ => None,
    }
}

pub fn read_threads<T: ReadTxn>(txn: &T, comments: &MapRef) -> Vec<Thread> {
    let mut out = Vec::new();
    for (id, value) in comments.iter(txn) {
        let Out::YMap(t) = value else { continue };
        let messages = match t.get(txn, "messages") {
            Some(Out::YArray(a)) => a
                .iter(txn)
                .filter_map(|m| match m {
                    Out::Any(Any::Map(m)) => Some(Message { id: any_string(get(&m, "id")), author: any_string(get(&m, "author")), ts: any_i64(get(&m, "ts")), text: any_string(get(&m, "text")) }),
                    _ => None,
                })
                .collect(),
            _ => vec![],
        };
        out.push(Thread {
            id: id.to_string(),
            quote: any_string(out_any(t.get(txn, "quote")).as_ref()),
            author: any_string(out_any(t.get(txn, "author")).as_ref()),
            ts: any_i64(out_any(t.get(txn, "ts")).as_ref()),
            resolved: matches!(out_any(t.get(txn, "resolved")), Some(Any::Bool(true))),
            messages,
        });
    }
    out.sort_by(|a, b| a.ts.cmp(&b.ts).then(a.id.cmp(&b.id)));
    out
}

fn message(id: &str, author: &str, ts: i64, text: &str) -> Any {
    let mut m = HashMap::new();
    m.insert("id".to_string(), Any::String(id.into()));
    m.insert("author".to_string(), Any::String(author.into()));
    m.insert("ts".to_string(), Any::Number(yrs::Number::Int(ts)));
    m.insert("text".to_string(), Any::String(text.into()));
    Any::Map(Arc::new(m))
}

/// Puts threads into the `comments` map.
pub(crate) fn write_threads(doc: &Doc, threads: &[Thread]) {
    let comments = doc.get_or_insert_map("comments");
    let mut txn = doc.transact_mut();
    for t in threads {
        let messages: Vec<Any> = t.messages.iter().map(|m| message(&m.id, &m.author, m.ts, &m.text)).collect();
        comments.insert(&mut txn, t.id.as_str(), thread(&t.quote, &t.author, t.ts, t.resolved, messages));
    }
}

fn thread(quote: &str, author: &str, ts: i64, resolved: bool, messages: Vec<Any>) -> MapPrelim {
    MapPrelim::from([
        ("quote", In::Any(Any::String(quote.into()))),
        ("author", In::Any(Any::String(author.into()))),
        ("ts", In::Any(Any::Number(yrs::Number::Int(ts)))),
        ("resolved", In::Any(Any::Bool(resolved))),
        ("messages", In::Array(ArrayPrelim::from(messages))),
    ])
}

/// Every run of text in the document, in reading order.
fn texts<T: ReadTxn>(txn: &T, fragment: &XmlFragmentRef) -> Vec<XmlTextRef> {
    fragment
        .successors(txn)
        .filter_map(|n| match n {
            XmlOut::Text(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// A run's plain text and the formatting at each byte where it changes.
fn spans<T: ReadTxn>(txn: &T, text: &XmlTextRef) -> (String, Vec<(usize, Attrs)>) {
    let mut s = String::new();
    let mut at = Vec::new();
    for d in text.diff(txn, YChange::identity) {
        if let Out::Any(Any::String(chunk)) = &d.insert {
            at.push((s.len(), d.attributes.map(|a| *a).unwrap_or_default()));
            s.push_str(chunk);
        }
    }
    (s, at)
}

fn attrs_at(spans: &[(usize, Attrs)], pos: usize) -> Attrs {
    spans.iter().rev().find(|(start, _)| *start <= pos).map(|(_, a)| a.clone()).unwrap_or_default()
}

fn find_block<T: ReadTxn>(txn: &T, fragment: &XmlFragmentRef, id: &str) -> Option<u32> {
    fragment.children(txn).position(|c| matches!(&c, XmlOut::Element(e) if yjs::element_id(e) == id)).map(|i| i as u32)
}

struct Ctx<'a> {
    author: &'a str,
    now: i64,
    new_id: &'a mut dyn FnMut() -> String,
}

fn apply_one(txn: &mut TransactionMut, fragment: &XmlFragmentRef, comments: &MapRef, edit: &Edit, cx: &mut Ctx) -> Result<(), String> {
    let block = |txn: &TransactionMut, id: &str| find_block(txn, fragment, id).ok_or_else(|| format!("no block with id '{id}'; read the document again for current ids"));
    match edit {
        Edit::Append { markdown } => {
            let at = fragment.len(txn);
            yjs::write(txn, fragment, at, markdown::parse(markdown));
        }
        Edit::Insert { after, markdown } => {
            let at = match after {
                Some(id) => block(txn, id)? + 1,
                None => 0,
            };
            yjs::write(txn, fragment, at, markdown::parse(markdown));
        }
        Edit::Replace { block: id, markdown } => {
            let at = block(txn, id)?;
            fragment.remove_range(txn, at, 1);
            yjs::write(txn, fragment, at, markdown::parse(markdown));
        }
        Edit::Delete { block: id } => {
            let at = block(txn, id)?;
            fragment.remove_range(txn, at, 1);
        }
        Edit::ReplaceText { find, replace, all } => {
            if find.is_empty() {
                return Err("'find' is empty".into());
            }
            let mut count = 0;
            'outer: for text in texts(txn, fragment) {
                let (s, at) = spans(txn, &text);
                let hits: Vec<usize> = s.match_indices(find.as_str()).map(|(i, _)| i).collect();
                // From the end, so earlier positions stay valid.
                let hits: Vec<usize> = if *all { hits } else { hits.into_iter().take(1).collect() };
                for &pos in hits.iter().rev() {
                    let attrs = attrs_at(&at, pos);
                    text.remove_range(txn, pos as u32, find.len() as u32);
                    if !replace.is_empty() {
                        text.insert_with_attributes(txn, pos as u32, replace, attrs);
                    }
                    count += 1;
                }
                if count > 0 && !*all {
                    break 'outer;
                }
            }
            if count == 0 {
                return Err(format!("text not found: '{find}'"));
            }
        }
        Edit::Comment { find, text: body } => {
            if find.is_empty() || body.trim().is_empty() {
                return Err("a comment needs 'find' and 'text'".into());
            }
            let id = (cx.new_id)();
            let mut placed = false;
            for text in texts(txn, fragment) {
                let (s, _) = spans(txn, &text);
                if let Some(pos) = s.find(find.as_str()) {
                    let mut mark = HashMap::new();
                    mark.insert("id".to_string(), Any::String(id.as_str().into()));
                    let mut attrs = Attrs::new();
                    attrs.insert("comment".into(), Any::Map(Arc::new(mark)));
                    text.format(txn, pos as u32, find.len() as u32, attrs);
                    placed = true;
                    break;
                }
            }
            if !placed {
                return Err(format!("text not found: '{find}'"));
            }
            let quote: String = find.chars().take(500).collect();
            let first = message(&(cx.new_id)(), cx.author, cx.now, body.trim());
            comments.insert(txn, id.as_str(), thread(&quote, cx.author, cx.now, false, vec![first]));
        }
        Edit::Reply { thread, text } => {
            let Some(Out::YMap(t)) = comments.get(txn, thread) else { return Err(format!("no comment thread '{thread}'")) };
            let Some(Out::YArray(messages)) = t.get(txn, "messages") else { return Err(format!("comment thread '{thread}' has no messages")) };
            let m = message(&(cx.new_id)(), cx.author, cx.now, text.trim());
            messages.push_back(txn, m);
        }
        Edit::Resolve { thread, resolved } => {
            let Some(Out::YMap(t)) = comments.get(txn, thread) else { return Err(format!("no comment thread '{thread}'")) };
            t.insert(txn, "resolved", *resolved);
        }
    }
    Ok(())
}

/// Makes `edits` on a copy of `doc` and returns them as one Yjs update, or
/// `None` when they change nothing. Nothing is made if one edit fails.
pub fn update_for(doc: &TextDoc, edits: &[Edit], author: &str, now: i64, new_id: &mut dyn FnMut() -> String) -> Result<Option<Vec<u8>>, String> {
    let copy = Doc::with_options(Options::with_client_id(yrs::block::ClientID::new(SERVER_CLIENT)));
    let fragment = copy.get_or_insert_xml_fragment(FIELD);
    let comments = copy.get_or_insert_map("comments");
    {
        let update = Update::decode_v1(&doc.snapshot()).map_err(|e| e.to_string())?;
        copy.transact_mut().apply_update(update).map_err(|e| e.to_string())?;
    }
    let before: StateVector = copy.transact().state_vector();
    let deleted_before = copy.transact().snapshot().delete_set;
    {
        let mut txn = copy.transact_mut();
        let mut cx = Ctx { author, now, new_id };
        for (i, edit) in edits.iter().enumerate() {
            apply_one(&mut txn, &fragment, &comments, edit, &mut cx).map_err(|e| if edits.len() > 1 { format!("edit {}: {e}", i + 1) } else { e })?;
        }
    }
    let txn = copy.transact();
    if txn.state_vector() == before && txn.snapshot().delete_set == deleted_before {
        return Ok(None);
    }
    Ok(Some(txn.encode_diff_v1(&before)))
}
