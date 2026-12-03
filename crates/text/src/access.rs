//! Whether an update does no more than comment: start threads, add messages of
//! one's own, resolve and reopen, and mark the text a new thread is about.
//! A Yjs update cannot be read as a list of intentions, so it is applied to a
//! copy and the two documents are compared.

use std::collections::{BTreeMap, BTreeSet};

use yrs::types::text::YChange;
use yrs::types::ToJson;
use yrs::{Any, Map, Out, ReadTxn, Text, Transact, Xml, XmlFragment, XmlOut};

use crate::{yjs, TextDoc, FIELD, FOOTER, HEADER, PAGE};

const REFUSED: &str = "you may only comment";
const COMMENTS: &str = "comments";

/// A fragment's content: its structure and formatting without comment marks,
/// and the comment marks of every character.
#[derive(Default, PartialEq)]
struct Shape {
    content: Vec<String>,
    marks: Vec<BTreeSet<String>>,
}

fn walk<T: ReadTxn>(txn: &T, node: XmlOut, shape: &mut Shape) {
    match node {
        XmlOut::Element(el) => {
            let attrs: BTreeMap<String, String> = el.attributes(txn).map(|(k, v)| (k.to_string(), v.to_string(txn))).collect();
            shape.content.push(format!("<{} {} {attrs:?}", yjs::element_id(&el), el.tag()));
            for child in el.children(txn) {
                walk(txn, child, shape);
            }
            shape.content.push(">".into());
        }
        XmlOut::Text(text) => {
            for run in text.diff(txn, YChange::identity) {
                let mut format = BTreeMap::new();
                let mut comments = BTreeSet::new();
                for (key, value) in run.attributes.iter().flat_map(|a| a.iter()) {
                    if matches!(value, Any::Null | Any::Undefined) {
                        continue;
                    }
                    if key.split("--").next() == Some("comment") {
                        if let Any::Map(m) = value {
                            if let Some(Any::String(id)) = m.get("id") {
                                comments.insert(id.to_string());
                                continue;
                            }
                        }
                    }
                    format.insert(key.to_string(), format!("{value:?}"));
                }
                match &run.insert {
                    Out::Any(Any::String(s)) => {
                        for c in s.chars() {
                            shape.content.push(format!("{c}{format:?}"));
                            shape.marks.push(comments.clone());
                        }
                    }
                    other => shape.content.push(format!("{}{format:?}", other.clone().to_string(txn))),
                }
            }
        }
        XmlOut::Fragment(fragment) => {
            for child in fragment.children(txn) {
                walk(txn, child, shape);
            }
        }
    }
}

fn shape(doc: &TextDoc, name: &str) -> Shape {
    let txn = doc.yrs().transact();
    let mut shape = Shape::default();
    if let Some(fragment) = txn.get_xml_fragment(name) {
        for child in fragment.children(&txn) {
            walk(&txn, child, &mut shape);
        }
    }
    shape
}

fn page(doc: &TextDoc) -> Any {
    let txn = doc.yrs().transact();
    match txn.get_map(PAGE) {
        Some(map) if map.len(&txn) > 0 => map.to_json(&txn),
        _ => Any::Null,
    }
}

type Threads = BTreeMap<String, BTreeMap<String, Any>>;

fn threads(doc: &TextDoc) -> Result<Threads, String> {
    let txn = doc.yrs().transact();
    let Some(comments) = txn.get_map(COMMENTS) else { return Ok(Threads::new()) };
    comments
        .iter(&txn)
        .map(|(id, value)| {
            let Out::YMap(thread) = value else { return Err(REFUSED.to_string()) };
            let fields = thread.iter(&txn).map(|(k, v)| (k.to_string(), v.to_json(&txn))).collect();
            Ok((id.to_string(), fields))
        })
        .collect()
}

fn messages(thread: &BTreeMap<String, Any>) -> &[Any] {
    match thread.get("messages") {
        Some(Any::Array(a)) => a,
        _ => &[],
    }
}

fn text_of<'a>(value: Option<&'a Any>) -> Option<&'a str> {
    match value {
        Some(Any::String(s)) => Some(s),
        _ => None,
    }
}

fn own_message(message: &Any, author: &str) -> bool {
    let Any::Map(m) = message else { return false };
    text_of(m.get("author")) == Some(author) && text_of(m.get("text")).is_some() && m.keys().all(|k| ["id", "author", "ts", "text"].contains(&k.as_str()))
}

/// `Ok` when `update`, applied to `doc`, only comments in the name of `author`.
pub fn comment_only(doc: &TextDoc, update: &[u8], author: &str) -> Result<(), String> {
    let refused = || Err(REFUSED.to_string());
    let after = TextDoc::from_snapshot(&doc.snapshot())?;
    after.apply(crate::decode(update).map_err(|e| e.to_string())?)?;
    {
        let txn = after.yrs().transact();
        // An update waiting for others would take effect later, unchecked.
        if txn.store().pending_update().is_some() || txn.store().pending_ds().is_some() {
            return refused();
        }
        if txn.root_refs().any(|(name, _)| ![FIELD, HEADER, FOOTER, PAGE, COMMENTS].contains(&name)) {
            return refused();
        }
    }
    if page(doc) != page(&after) || shape(doc, HEADER) != shape(&after, HEADER) || shape(doc, FOOTER) != shape(&after, FOOTER) {
        return refused();
    }

    let (old, new) = (threads(doc)?, threads(&after)?);
    if old.keys().any(|id| !new.contains_key(id)) {
        return refused();
    }
    for (id, thread) in &new {
        if thread.keys().any(|k| !["quote", "author", "ts", "resolved", "messages"].contains(&k.as_str())) {
            return refused();
        }
        if !matches!(thread.get("resolved"), Some(Any::Bool(_))) {
            return refused();
        }
        let kept = match old.get(id) {
            Some(before) => {
                if ["quote", "author", "ts"].iter().any(|k| before.get(*k) != thread.get(*k)) {
                    return refused();
                }
                messages(before)
            }
            None if text_of(thread.get("author")) != Some(author) || messages(thread).is_empty() => return refused(),
            None => &[],
        };
        let now = messages(thread);
        if !now.starts_with(kept) || !now[kept.len()..].iter().all(|m| own_message(m, author)) {
            return refused();
        }
    }

    let (before, now) = (shape(doc, FIELD), shape(&after, FIELD));
    if before.content != now.content {
        return refused();
    }
    // Marks already there stay; added ones belong to one's own threads.
    for (was, is) in before.marks.iter().zip(&now.marks) {
        if !was.is_subset(is) || is.difference(was).any(|id| new.get(id).and_then(|t| text_of(t.get("author"))) != Some(author)) {
            return refused();
        }
    }
    Ok(())
}
