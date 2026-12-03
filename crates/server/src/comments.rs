//! What somebody who may only comment is allowed to change in a workbook:
//! start a thread, add messages of their own to one, resolve and reopen. The
//! browser is not trusted with this.

use pp_office_core::{Doc, Op};
use serde_json::{Map, Value};

const REFUSED: &str = "you may only comment";

/// Checks a transaction, already carried to the current revision.
pub fn check(doc: &Doc, author: &str, tx: &[Op]) -> Result<(), String> {
    // Threads as they are after the ops checked so far.
    let mut changed: Vec<(u32, &str, &Value)> = Vec::new();
    for op in tx {
        let Op::Extra { sheet, kind, id, value: Some(value) } = op else { return Err(REFUSED.into()) };
        if kind != "comment" {
            return Err(REFUSED.into());
        }
        let stored = doc.extras_json(Some(*sheet));
        let old = changed
            .iter()
            .rev()
            .find(|(s, i, _)| s == sheet && i == id)
            .map(|(_, _, v)| (*v).clone())
            .or_else(|| stored.as_array()?.iter().find(|e| e["kind"] == "comment" && e["id"] == id.as_str()).map(|e| e["value"].clone()));
        if !allowed(old.as_ref(), value, author) {
            return Err(REFUSED.into());
        }
        changed.push((*sheet, id, value));
    }
    Ok(())
}

fn only_keys(map: &Map<String, Value>, keys: &[&str]) -> bool {
    map.keys().all(|k| keys.contains(&k.as_str()))
}

/// Whether a thread may go from `old` to `new`: its place and its messages
/// stay, and every added message carries the author's own name.
fn allowed(old: Option<&Value>, new: &Value, author: &str) -> bool {
    let Some(thread) = new.as_object() else { return false };
    if !only_keys(thread, &["anchor", "items", "resolved"]) || !thread.get("resolved").map_or(true, Value::is_boolean) {
        return false;
    }
    let anchored = thread.get("anchor").is_some_and(|a| a["r"].is_i64() && a["c"].is_i64());
    let Some(items) = thread.get("items").and_then(Value::as_array) else { return false };
    let kept: &[Value] = match old {
        Some(old) if old.get("anchor") != thread.get("anchor") => return false,
        Some(old) => old["items"].as_array().map_or(&[], Vec::as_slice),
        None if items.is_empty() => return false,
        None => &[],
    };
    anchored
        && items.starts_with(kept)
        && items[kept.len()..].iter().all(|m| {
            m.as_object().is_some_and(|m| only_keys(m, &["author", "text", "ts"])) && m["author"] == author && m["text"].is_string()
        })
}

#[cfg(test)]
mod tests {
    use super::allowed;
    use serde_json::json;

    #[test]
    fn a_commenter_only_adds_their_own_words() {
        let an = json!({"author": "An", "text": "a", "ts": 1});
        let binh = json!({"author": "Binh", "text": "b", "ts": 2});
        let thread = |items: serde_json::Value| json!({"anchor": {"r": 1, "c": 1}, "items": items});
        let old = thread(json!([an]));
        assert!(allowed(None, &thread(json!([binh])), "Binh"));
        assert!(allowed(Some(&old), &thread(json!([an, binh])), "Binh"));
        assert!(allowed(Some(&old), &json!({"anchor": {"r": 1, "c": 1}, "items": [an], "resolved": true}), "Binh"));
        assert!(!allowed(None, &thread(json!([an])), "Binh"), "in another's name");
        assert!(!allowed(Some(&old), &thread(json!([binh])), "Binh"), "removes a message");
        assert!(!allowed(Some(&old), &thread(json!([{"author": "An", "text": "changed", "ts": 1}])), "Binh"));
        assert!(!allowed(Some(&old), &json!({"anchor": {"r": 2, "c": 1}, "items": [an]}), "Binh"), "moves the thread");
        assert!(!allowed(None, &thread(json!([])), "Binh"));
    }
}
