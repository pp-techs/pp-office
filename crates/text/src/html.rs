//! A document as a standalone HTML page (`export.html`).

use crate::model::{Block, Cell, Inline, Layout, ListKind, Marks, PageSetup};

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
    if m.superscript {
        s = format!("<sup>{s}</sup>");
    }
    if m.subscript {
        s = format!("<sub>{s}</sub>");
    }
    let mut style = String::new();
    if let Some(c) = &m.color {
        style.push_str(&format!("color:{};", esc(c)));
    }
    if let Some(f) = &m.font_family {
        style.push_str(&format!("font-family:{};", esc(&f.replace(';', ""))));
    }
    if let (Some(w), false) = (m.font_weight, m.bold) {
        style.push_str(&format!("font-weight:{w};"));
    }
    if let Some(pt) = m.font_size {
        style.push_str(&format!("font-size:{pt}pt;"));
    }
    if !style.is_empty() {
        s = format!("<span style=\"{style}\">{s}</span>");
    }
    if let Some(href) = m.link.as_deref().and_then(safe_href) {
        s = format!("<a href=\"{}\">{s}</a>", esc(href));
    }
    s
}

fn inlines(v: &[Inline], image: &dyn Fn(&str) -> String) -> String {
    v.iter()
        .map(|i| match i {
            Inline::Text(t, m) => run(t, m),
            Inline::Break => "<br>".into(),
            Inline::PageNumber => "<span class=\"page-number\"></span>".into(),
            Inline::PageCount => "<span class=\"page-count\"></span>".into(),
            Inline::Image { src, alt, width, .. } => {
                let width = width.map(|w| format!(" width=\"{w}\"")).unwrap_or_default();
                format!("<img src=\"{}\" alt=\"{}\"{width}>", esc(&image(src)), esc(alt.as_deref().unwrap_or("")))
            }
        })
        .collect()
}

/// The `style` attribute of a paragraph or heading.
/// Word's and Google Docs' line spacing is a multiple of the font's own line
/// height, about 1.15 em for Arial and Times New Roman; CSS's is of the size.
pub const LINE_FACTOR: f64 = 1.15;

fn css_line(v: f64) -> f64 {
    (v * LINE_FACTOR * 1000.0).round() / 1000.0
}

fn para_style(a: &Option<String>, l: &Layout) -> String {
    let mut s = String::new();
    if let Some(a @ ("center" | "right" | "justify")) = a.as_deref() {
        s.push_str(&format!("text-align:{a};"));
    }
    if let Some(v) = l.line_height {
        s.push_str(&format!("line-height:{};", css_line(v)));
    }
    if let Some(v) = l.space_before {
        s.push_str(&format!("margin-top:{v}pt;"));
    }
    if let Some(v) = l.space_after {
        s.push_str(&format!("margin-bottom:{v}pt;"));
    }
    if let Some(v) = l.indent {
        s.push_str(&format!("margin-left:{v}pt;"));
    }
    if let Some(v) = l.first_line {
        s.push_str(&format!("text-indent:{v}pt;"));
    }
    if let Some(v) = l.indent_right {
        s.push_str(&format!("margin-right:{v}pt;"));
    }
    if s.is_empty() {
        s
    } else {
        format!(" style=\"{s}\"")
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
    let mut style = String::new();
    if !c.width.is_empty() {
        style.push_str(&format!("width:{}px;", c.width.iter().sum::<u32>()));
    }
    if let Some(bg) = &c.background {
        style.push_str(&format!("background:{bg};"));
    }
    if let Some(v) = &c.valign {
        style.push_str(&format!("vertical-align:{v};"));
    }
    if !style.is_empty() {
        attrs.push_str(&format!(" style=\"{}\"", esc(&style)));
    }
    format!("<{tag}{attrs}>{}</{tag}>", blocks(&c.blocks, image))
}

/// `image` turns a stored `src` into one the page can show.
pub fn blocks(v: &[Block], image: &dyn Fn(&str) -> String) -> String {
    render(v, image, false)
}

/// With `top`, the blocks are the whole document: if it has a table of
/// contents, its headings get ids (`h1`, `h2`, … in order) to link to.
fn render(v: &[Block], image: &dyn Fn(&str) -> String, top: bool) -> String {
    let top = top && v.iter().any(|b| matches!(b, Block::Toc));
    let mut out = String::new();
    let mut heading = 0;
    for b in v {
        out.push_str(&match b {
            Block::Paragraph { align: a, layout, inlines: i } => format!("<p{}>{}</p>\n", para_style(a, layout), inlines(i, image)),
            Block::Heading { level, align: a, layout, inlines: i } => {
                let id = if top && !crate::model::plain(i).trim().is_empty() {
                    heading += 1;
                    format!(" id=\"h{heading}\"")
                } else {
                    String::new()
                };
                format!("<h{level}{id}{}>{}</h{level}>\n", para_style(a, layout), inlines(i, image))
            }
            Block::Toc => {
                let entries: String = crate::model::headings(v)
                    .iter()
                    .enumerate()
                    .map(|(n, (level, text))| format!("<p class=\"toc-{level}\"><a href=\"#h{}\">{}</a></p>", n + 1, esc(text)))
                    .collect();
                format!("<nav class=\"toc\">{entries}</nav>\n")
            }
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
            Block::Image { src, alt, title, width, .. } => {
                let title = title.as_ref().map(|t| format!(" title=\"{}\"", esc(t))).unwrap_or_default();
                let width = width.map(|w| format!(" width=\"{w}\"")).unwrap_or_default();
                format!("<p><img src=\"{}\" alt=\"{}\"{title}{width}></p>\n", esc(&image(src)), esc(alt.as_deref().unwrap_or("")))
            }
            Block::PageBreak => "<div class=\"page-break\"></div>\n".into(),
            Block::Table { rows, look } => {
                let rows: String = rows.iter().map(|r| format!("<tr>{}</tr>", r.iter().map(|c| cell(c, image)).collect::<String>())).collect();
                let class = if look.borderless { " class=\"borderless\"" } else { "" };
                let mut style = String::new();
                if let Some(c) = &look.border_color {
                    style.push_str(&format!("--tb-color:{c};"));
                }
                if let Some(w) = look.border_width {
                    style.push_str(&format!("--tb-width:{w}pt;"));
                }
                let style = if style.is_empty() { String::new() } else { format!(" style=\"{}\"", esc(&style)) };
                format!("<table{class}{style}>{rows}</table>\n")
            }
            Block::Other(_) => String::new(),
        });
    }
    out
}

/// The header and footer as the printed page's margin boxes: text only, in
/// the box their first paragraph's alignment points at.
fn margin_boxes(setup: &PageSetup) -> String {
    let out: String = boxes(&setup.header, &setup.footer).into_iter().map(|(name, content)| format!("{name}{{content:{content}}}")).collect();
    // Margin boxes take their font from the page.
    if out.is_empty() && !setup.first_page && !setup.even_pages { out } else { format!(";font:9pt Arial,Helvetica,sans-serif;white-space:pre-wrap;{out}") }
}

/// The rules for a first page and for even pages of their own: the other
/// pages' boxes emptied, then theirs. The first page's comes last, to win.
fn own_page_rules(setup: &PageSetup) -> String {
    let rule = |selector: &str, header: &[Block], footer: &[Block]| {
        let emptied = boxes(&setup.header, &setup.footer).into_iter().map(|(name, _)| format!("{name}{{content:none}}"));
        let own = boxes(header, footer).into_iter().map(|(name, content)| format!("{name}{{content:{content}}}"));
        format!("@page:{selector}{{{}}}\n", emptied.chain(own).collect::<String>())
    };
    let mut out = String::new();
    if setup.even_pages {
        out.push_str(&rule("left", &setup.even_header, &setup.even_footer));
    }
    if setup.first_page {
        out.push_str(&rule("first", &setup.first_header, &setup.first_footer));
    }
    out
}

/// Each margin box the two parts fill, with its CSS content.
fn boxes(header: &[Block], footer: &[Block]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (edge, blocks) in [("top", header), ("bottom", footer)] {
        let mut align = None;
        let mut parts: Vec<String> = vec![];
        let mut text = String::new();
        let flush = |text: &mut String, parts: &mut Vec<String>| {
            if !text.is_empty() {
                parts.push(format!("\"{}\"", css_string(text)));
                text.clear();
            }
        };
        for (i, b) in blocks.iter().enumerate() {
            let (Block::Paragraph { align: a, inlines, .. } | Block::Heading { align: a, inlines, .. }) = b else { continue };
            if i == 0 {
                align = a.clone();
            } else {
                text.push('\n');
            }
            for inline in inlines {
                match inline {
                    Inline::Text(t, _) => text.push_str(t),
                    Inline::Break => text.push('\n'),
                    Inline::PageNumber => {
                        flush(&mut text, &mut parts);
                        parts.push("counter(page)".into());
                    }
                    Inline::PageCount => {
                        flush(&mut text, &mut parts);
                        parts.push("counter(pages)".into());
                    }
                    Inline::Image { .. } => {}
                }
            }
        }
        flush(&mut text, &mut parts);
        if parts.is_empty() {
            continue;
        }
        let side = match align.as_deref() {
            Some("center") => "center",
            Some("right") => "right",
            _ => "left",
        };
        out.push((format!("@{edge}-{side}"), parts.join(" ")));
    }
    out
}

/// Text as the inside of a CSS string, safe inside a style element.
fn css_string(t: &str) -> String {
    let mut out = String::new();
    for c in t.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\A "),
            '<' => out.push_str("\\3C "),
            c => out.push(c),
        }
    }
    out
}

pub fn page(title: &str, v: &[Block], setup: &PageSetup, image: &dyn Fn(&str) -> String) -> String {
    format!(
        "<!doctype html>\n<html lang=\"vi\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>\nbody{{max-width:800px;margin:40px auto;padding:0 16px;font:11pt/1.323 Arial,Helvetica,sans-serif;color:#000}}\np{{margin:0}}\nh1,h2,h3,h4,h5,h6{{font-weight:400;line-height:1.323}}h1{{font-size:20pt;margin:20pt 0 6pt}}h2{{font-size:16pt;margin:18pt 0 6pt}}h3{{font-size:14pt;margin:16pt 0 4pt;color:#434343}}h4{{font-size:12pt;margin:14pt 0 4pt;color:#666}}h5{{font-size:11pt;margin:12pt 0 4pt;color:#666}}h6{{font-size:11pt;margin:12pt 0 4pt;color:#666;font-style:italic}}\nimg{{max-width:100%;height:auto}}\ntable{{border-collapse:collapse;width:100%}}td,th{{border:var(--tb-width,1pt) solid var(--tb-color,#000);padding:5px 8px;vertical-align:top}}th{{background:#f1f3f2;text-align:left}}\nblockquote{{margin:0;padding-left:14px;border-left:3px solid #ccc;color:#555}}\npre{{background:#f4f6f5;padding:10px 14px;white-space:pre-wrap}}ul.tasks{{list-style:none;padding-left:.2em}}\ntable.borderless td,table.borderless th{{border:none}}p{{white-space:pre-wrap;tab-size:48px}}\n.page-break{{break-after:page}}\n.toc p{{margin:0}}.toc-2{{padding-left:18pt}}.toc-3{{padding-left:36pt}}.toc-4,.toc-5,.toc-6{{padding-left:54pt}}\n@page{{size:{}mm {}mm;margin:{}mm {}mm {}mm {}mm{}}}\n{}@media print{{body{{max-width:none;margin:0;padding:0}}}}\n{}</style>\n</head>\n<body>\n{}</body>\n</html>\n",
        esc(title),
        setup.width,
        setup.height,
        setup.top,
        setup.right,
        setup.bottom,
        setup.left,
        margin_boxes(setup),
        own_page_rules(setup),
        // The page colour, printed too.
        setup.color.as_deref().map(|c| format!("html{{background:{c};-webkit-print-color-adjust:exact;print-color-adjust:exact}}\n")).unwrap_or_default(),
        render(v, image, true)
    )
}
