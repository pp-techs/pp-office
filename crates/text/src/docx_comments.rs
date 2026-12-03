//! Comment threads in `.docx`. Word keeps each message as a comment of its own
//! in `word/comments.xml`; `commentsExtended.xml` says which answers which and
//! which threads are done. All messages of a thread cover the same text.

use std::collections::HashMap;

use roxmltree::Document;

use crate::edit::{Message, Thread};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
/// A file cannot bring any number of comments.
const MAX_COMMENTS: usize = 5000;

pub const REL_COMMENTS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
pub const REL_EXTENDED: &str = "http://schemas.microsoft.com/office/2011/relationships/commentsExtended";
pub const TYPE_COMMENTS: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml";
pub const TYPE_EXTENDED: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml";

fn esc(s: &str) -> String {
    s.chars().filter(|c| *c >= ' ' || matches!(c, '\n' | '\t')).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `2026-12-03T10:00:00Z` from milliseconds since 1970.
fn date(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rest) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468;
    let (era, doe) = (z.div_euclid(146097), z.rem_euclid(146097));
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Milliseconds since 1970 of such a date; 0 when it cannot be read. A date
/// without a zone is taken as UTC.
fn millis(text: &str) -> i64 {
    let part = |from: usize, to: usize| text.get(from..to).and_then(|p| p.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d)) = (part(0, 4), part(5, 7), part(8, 10)) else { return 0 };
    let y = y - i64::from(m <= 2);
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    let time = part(11, 13).unwrap_or(0) * 3600 + part(14, 16).unwrap_or(0) * 60 + part(17, 19).unwrap_or(0);
    (days * 86400 + time) * 1000
}

/// What marks a stretch of a commented run while the body is being written.
/// Text is escaped, so it can never look like this.
pub fn wrap(thread: &str, runs: &str) -> String {
    let id: String = thread.chars().filter(char::is_ascii_alphanumeric).collect();
    format!("<?s {id}?>{runs}<?e {id}?>")
}

pub struct Parts {
    pub body: String,
    /// `comments.xml` and `commentsExtended.xml`, when any thread has text.
    pub files: Option<(String, String)>,
    /// Threads whose text is gone: Word has nowhere to put them.
    pub orphans: usize,
}

/// Turns the markers in `body` into comment ranges and writes the comments.
pub fn write(mut body: String, threads: &[Thread]) -> Parts {
    let (mut comments, mut extended) = (String::new(), String::new());
    let (mut next, mut orphans) = (0usize, 0);
    for thread in threads {
        let key: String = thread.id.chars().filter(char::is_ascii_alphanumeric).collect();
        let (start, end) = (format!("<?s {key}?>"), format!("<?e {key}?>"));
        let (Some(first), Some(last)) = (body.find(&start), body.rfind(&end)) else {
            orphans += 1;
            continue;
        };
        if thread.messages.is_empty() {
            continue;
        }
        let ids: Vec<usize> = (next..next + thread.messages.len()).collect();
        next += ids.len();
        let open: String = ids.iter().map(|i| format!("<w:commentRangeStart w:id=\"{i}\"/>")).collect();
        let close: String = ids.iter().map(|i| format!("<w:commentRangeEnd w:id=\"{i}\"/><w:r><w:commentReference w:id=\"{i}\"/></w:r>")).collect();
        // The later place first, so the earlier one does not move.
        body.replace_range(last..last + end.len(), &close);
        body.replace_range(first..first + start.len(), &open);
        for (message, id) in thread.messages.iter().zip(&ids) {
            let para = format!("{:08X}", 0x1000_0000 + id);
            let lines: Vec<&str> = message.text.split('\n').collect();
            let paragraphs: String = lines
                .iter()
                .enumerate()
                .map(|(i, line)| {
                    let mark = if i + 1 == lines.len() { format!(" w14:paraId=\"{para}\"") } else { String::new() };
                    format!("<w:p{mark}><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", esc(line))
                })
                .collect();
            let when = if message.ts > 0 { format!(" w:date=\"{}\"", date(message.ts)) } else { String::new() };
            comments.push_str(&format!("<w:comment w:id=\"{id}\" w:author=\"{}\"{when}>{paragraphs}</w:comment>", esc(&message.author)));
            let parent = if *id == ids[0] { String::new() } else { format!(" w15:paraIdParent=\"{:08X}\"", 0x1000_0000 + ids[0]) };
            extended.push_str(&format!("<w15:commentEx w15:paraId=\"{para}\"{parent} w15:done=\"{}\"/>", u8::from(thread.resolved)));
        }
    }
    // Markers that are left over (inside a range, or of no thread) go.
    while let Some(at) = body.find("<?s ").into_iter().chain(body.find("<?e ")).min() {
        let Some(len) = body[at..].find("?>") else { break };
        body.replace_range(at..at + len + 2, "");
    }
    let files = (next > 0).then(|| {
        let head = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
        (
            format!(r#"{head}<w:comments xmlns:w="{W}" xmlns:w14="{W14}" xmlns:mc="{MC}" mc:Ignorable="w14">{comments}</w:comments>"#),
            format!(r#"{head}<w15:commentsEx xmlns:w15="{W15}" xmlns:mc="{MC}" mc:Ignorable="w15">{extended}</w15:commentsEx>"#),
        )
    });
    Parts { body, files, orphans }
}

/// The threads of a file, and which thread each comment id belongs to.
#[derive(Default)]
pub struct Read {
    pub threads: Vec<Thread>,
    pub of: HashMap<String, usize>,
}

pub fn read(comments: &str, extended: Option<&str>, new_id: impl Fn(usize) -> String) -> Read {
    let mut out = Read::default();
    let Ok(doc) = Document::parse(comments) else { return out };
    // paraId -> (parent's paraId, done)
    let mut ex: HashMap<String, (Option<String>, bool)> = HashMap::new();
    if let Some(parsed) = extended.and_then(|x| Document::parse(x).ok()) {
        for n in parsed.descendants().filter(|n| n.tag_name().name() == "commentEx") {
            if let Some(para) = n.attribute((W15, "paraId")) {
                ex.insert(para.to_string(), (n.attribute((W15, "paraIdParent")).map(str::to_string), n.attribute((W15, "done")) == Some("1")));
            }
        }
    }
    let mut by_para: HashMap<String, usize> = HashMap::new();
    for c in doc.root_element().children().filter(|n| n.tag_name().name() == "comment").take(MAX_COMMENTS) {
        let Some(id) = c.attribute((W, "id")) else { continue };
        let paragraphs: Vec<_> = c.descendants().filter(|n| n.tag_name().name() == "p").collect();
        let text = paragraphs
            .iter()
            .map(|p| p.descendants().filter(|n| n.tag_name().name() == "t").filter_map(|n| n.text()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        let para = paragraphs.last().and_then(|p| p.attribute((W14, "paraId"))).map(str::to_string);
        let info = para.as_ref().and_then(|p| ex.get(p));
        let author = c.attribute((W, "author")).unwrap_or("").to_string();
        let ts = c.attribute((W, "date")).map_or(0, millis);
        let parent = info.and_then(|(parent, _)| parent.as_ref()).and_then(|p| by_para.get(p)).copied();
        let index = parent.unwrap_or_else(|| {
            out.threads.push(Thread { id: new_id(out.threads.len()), quote: String::new(), author: author.clone(), ts, resolved: info.is_some_and(|(_, done)| *done), messages: vec![] });
            out.threads.len() - 1
        });
        let message = format!("{}m{}", out.threads[index].id, out.threads[index].messages.len());
        out.threads[index].messages.push(Message { id: message, author, ts, text: text.trim().to_string() });
        if let Some(para) = para {
            by_para.insert(para, index);
        }
        out.of.insert(id.to_string(), index);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::date(0), "1970-01-01T00:00:00Z");
        for ms in [951_782_400_000, 1_796_292_000_000] {
            assert_eq!(super::millis(&super::date(ms)), ms);
        }
        assert_eq!(super::millis("nonsense"), 0);
    }
}
