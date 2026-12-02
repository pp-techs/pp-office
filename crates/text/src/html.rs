//! A document as a standalone HTML page (`export.html`).

use crate::model::{Block, Cell, Inline, ListKind, Marks};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Only addresses that cannot run script are kept as links.
fn safe_href(href: &str) -> Option<&str> {
    let lower = href.trim().to_ascii_lowercase();
    let scheme = lower.split(':').next().unwrap_or("");
    if lower.contains(':') && !["http", "https", "mailto", "tel"].contains(&scheme) {
        return None;
    }
    Some(href)
}

fn run(text: &str, m: &Marks) -> String {
    let mut s = esc(text);
    if m.code {
        s = format!("<code>{s}</code>");
    }
    if m.bold {
        s = format!("<strong>{s}</strong>");
    }
    if m.italic {
        s = format!("<em>{s}</em>");
    }
    if m.underline {
        s = format!("<u>{s}</u>");
    }
    if m.strike {
        s = format!("<s>{s}</s>");
    }
    if let Some(c) = &m.highlight {
        s = format!("<mark style=\"background-color:{}\">{s}</mark>", esc(c));
    } else if m.highlight_plain {
        s = format!("<mark>{s}</mark>");
    }
    if let Some(c) = &m.color {
        s = format!("<span style=\"color:{}\">{s}</span>", esc(c));
    }
    if let Some(href) = m.link.as_deref().and_then(safe_href) {
        s = format!("<a href=\"{}\">{s}</a>", esc(href));
    }
    s
}

fn inlines(v: &[Inline]) -> String {
    v.iter()
        .map(|i| match i {
            Inline::Text(t, m) => run(t, m),
            Inline::Break => "<br>".into(),
        })
        .collect()
}

fn align(a: &Option<String>) -> String {
    match a.as_deref() {
        Some(a @ ("center" | "right" | "justify")) => format!(" style=\"text-align:{a}\""),
        _ => String::new(),
    }
}

fn cell(c: &Cell, image: &dyn Fn(&str) -> String) -> String {
    let tag = if c.header { "th" } else { "td" };
    let mut attrs = String::new();
    if c.colspan > 1 {
        attrs.push_str(&format!(" colspan=\"{}\"", c.colspan));
    }
    if c.rowspan > 1 {
        attrs.push_str(&format!(" rowspan=\"{}\"", c.rowspan));
    }
    format!("<{tag}{attrs}>{}</{tag}>", blocks(&c.blocks, image))
}

/// `image` turns a stored `src` into one the page can show.
pub fn blocks(v: &[Block], image: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    for b in v {
        out.push_str(&match b {
            Block::Paragraph { align: a, inlines: i } => format!("<p{}>{}</p>\n", align(a), inlines(i)),
            Block::Heading { level, align: a, inlines: i } => format!("<h{level}{}>{}</h{level}>\n", align(a), inlines(i)),
            Block::List { kind, items } => {
                let (open, close) = match kind {
                    ListKind::Bullet => ("<ul>".to_string(), "</ul>"),
                    ListKind::Ordered(1) => ("<ol>".to_string(), "</ol>"),
                    ListKind::Ordered(n) => (format!("<ol start=\"{n}\">"), "</ol>"),
                    ListKind::Task => ("<ul class=\"tasks\">".to_string(), "</ul>"),
                };
                let items: String = items
                    .iter()
                    .map(|it| {
                        let check = if *kind == ListKind::Task { format!("<input type=\"checkbox\" disabled{}> ", if it.checked { " checked" } else { "" }) } else { String::new() };
                        format!("<li>{check}{}</li>", blocks(&it.blocks, image))
                    })
                    .collect();
                format!("{open}{items}{close}\n")
            }
            Block::Quote(inner) => format!("<blockquote>{}</blockquote>\n", blocks(inner, image)),
            Block::Code { language, text } => {
                let class = language.as_ref().map(|l| format!(" class=\"language-{}\"", esc(l))).unwrap_or_default();
                format!("<pre><code{class}>{}</code></pre>\n", esc(text))
            }
            Block::Rule => "<hr>\n".into(),
            Block::Image { src, alt, title } => {
                let title = title.as_ref().map(|t| format!(" title=\"{}\"", esc(t))).unwrap_or_default();
                format!("<p><img src=\"{}\" alt=\"{}\"{title}></p>\n", esc(&image(src)), esc(alt.as_deref().unwrap_or("")))
            }
            Block::Table(rows) => {
                let rows: String = rows.iter().map(|r| format!("<tr>{}</tr>", r.iter().map(|c| cell(c, image)).collect::<String>())).collect();
                format!("<table>{rows}</table>\n")
            }
            Block::Other(_) => String::new(),
        });
    }
    out
}

pub fn page(title: &str, v: &[Block], image: &dyn Fn(&str) -> String) -> String {
    format!(
        "<!doctype html>\n<html lang=\"vi\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>\nbody{{max-width:800px;margin:40px auto;padding:0 16px;font:16px/1.55 Georgia,'Times New Roman',serif;color:#1b1b1b}}\nh1,h2,h3,h4,h5,h6{{font-family:system-ui,sans-serif;line-height:1.25}}\nimg{{max-width:100%;height:auto}}\ntable{{border-collapse:collapse;width:100%}}td,th{{border:1px solid #bbb;padding:5px 8px;vertical-align:top}}th{{background:#f1f3f2;text-align:left}}\nblockquote{{margin:0;padding-left:14px;border-left:3px solid #ccc;color:#555}}\npre{{background:#f4f6f5;padding:10px 14px;white-space:pre-wrap}}ul.tasks{{list-style:none;padding-left:.2em}}\n</style>\n</head>\n<body>\n{}</body>\n</html>\n",
        esc(title),
        blocks(v, image)
    )
}
