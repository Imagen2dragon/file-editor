use std::ops::Range;

use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl AlertKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Note => "Note",
            Self::Tip => "Tip",
            Self::Important => "Important",
            Self::Warning => "Warning",
            Self::Caution => "Caution",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Note => "ⓘ",
            Self::Tip => "💡",
            Self::Important => "❗",
            Self::Warning => "⚠",
            Self::Caution => "⛔",
        }
    }

    fn from_marker(s: &str) -> Option<Self> {
        match s.trim() {
            "[!NOTE]" => Some(Self::Note),
            "[!TIP]" => Some(Self::Tip),
            "[!IMPORTANT]" => Some(Self::Important),
            "[!WARNING]" => Some(Self::Warning),
            "[!CAUTION]" => Some(Self::Caution),
            _ => None,
        }
    }
}

impl From<BlockQuoteKind> for AlertKind {
    fn from(value: BlockQuoteKind) -> Self {
        match value {
            BlockQuoteKind::Note => Self::Note,
            BlockQuoteKind::Tip => Self::Tip,
            BlockQuoteKind::Important => Self::Important,
            BlockQuoteKind::Warning => Self::Warning,
            BlockQuoteKind::Caution => Self::Caution,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Inline {
    Text(String),
    Code(String),
    Strong(Vec<Inline>),
    Emphasis(Vec<Inline>),
    Strikethrough(Vec<Inline>),
    Link {
        url: String,
        title: String,
        content: Vec<Inline>,
    },
    Image {
        url: String,
        alt: String,
        title: String,
    },
    SoftBreak,
    HardBreak,
    FootnoteReference(String),
    InlineMath(String),
    DisplayMath(String),
}

#[derive(Debug, Clone)]
pub struct ListItem {
    pub checked: Option<bool>,
    /// Byte offset of `[ ]` / `[x]` marker in source markdown, if this is a task list item.
    pub marker_offset: Option<Range<usize>>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone)]
pub enum Block {
    Heading {
        level: u8,
        anchor: String,
        inlines: Vec<Inline>,
    },
    Paragraph(Vec<Inline>),
    CodeBlock {
        lang: String,
        code: String,
    },
    BlockQuote {
        alert: Option<AlertKind>,
        blocks: Vec<Block>,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<ListItem>,
    },
    Table {
        alignments: Vec<Alignment>,
        headers: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    ThematicBreak,
    MathBlock(String),
    Details {
        summary: String,
        blocks: Vec<Block>,
    },
    HtmlBlock(String),
    FootnoteDefinition {
        label: String,
        blocks: Vec<Block>,
    },
}

#[derive(Debug, Clone)]
pub struct TocEntry {
    pub level: u8,
    pub title: String,
    pub anchor: String,
}

#[derive(Debug, Clone)]
pub struct ParsedDocument {
    pub blocks: Vec<Block>,
    pub toc: Vec<TocEntry>,
    pub word_count: usize,
    pub line_count: usize,
}

pub fn parse_markdown(input: &str) -> ParsedDocument {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    options.insert(Options::ENABLE_GFM);
    options.insert(Options::ENABLE_MATH);

    let events: Vec<(Event<'_>, Range<usize>)> =
        Parser::new_ext(input, options).into_offset_iter().collect();

    let mut builder = AstBuilder::new(&events);
    let raw_blocks = builder.parse_blocks(None);
    let blocks = post_process_blocks(raw_blocks);

    let mut toc = Vec::new();
    collect_toc(&blocks, &mut toc);

    let word_count = input.split_whitespace().count();
    let line_count = input.lines().count().max(1);

    ParsedDocument {
        blocks,
        toc,
        word_count,
        line_count,
    }
}

pub fn heading_to_anchor(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == ' ' || ch == '-' || ch == '_' {
            out.push('-');
        }
    }
    out
}

pub fn plain_text_of_inlines(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for item in inlines {
        match item {
            Inline::Text(t) | Inline::Code(t) => out.push_str(t),
            Inline::Strong(c)
            | Inline::Emphasis(c)
            | Inline::Strikethrough(c)
            | Inline::Link { content: c, .. } => out.push_str(&plain_text_of_inlines(c)),
            Inline::Image { alt, .. } => out.push_str(alt),
            Inline::SoftBreak | Inline::HardBreak => out.push(' '),
            Inline::FootnoteReference(r) => {
                out.push('[');
                out.push_str(r);
                out.push(']');
            }
            Inline::InlineMath(m) | Inline::DisplayMath(m) => out.push_str(m),
        }
    }
    out
}

fn collect_toc(blocks: &[Block], toc: &mut Vec<TocEntry>) {
    for b in blocks {
        match b {
            Block::Heading {
                level,
                anchor,
                inlines,
            } => {
                toc.push(TocEntry {
                    level: *level,
                    title: plain_text_of_inlines(inlines),
                    anchor: anchor.clone(),
                });
            }
            Block::BlockQuote { blocks, .. } | Block::Details { blocks, .. } => {
                collect_toc(blocks, toc);
            }
            _ => {}
        }
    }
}

struct AstBuilder<'a> {
    events: &'a [(Event<'a>, Range<usize>)],
    pos: usize,
}

impl<'a> AstBuilder<'a> {
    fn new(events: &'a [(Event<'a>, Range<usize>)]) -> Self {
        Self { events, pos: 0 }
    }

    fn next(&mut self) -> Option<(&'a Event<'a>, &'a Range<usize>)> {
        let item = self.events.get(self.pos)?;
        self.pos += 1;
        Some((&item.0, &item.1))
    }

    fn parse_blocks(&mut self, stop_at: Option<TagEnd>) -> Vec<Block> {
        let mut blocks = Vec::new();
        while let Some((ev, _range)) = self.next() {
            if let Some(stop) = stop_at {
                if matches!(ev, Event::End(end) if *end == stop) {
                    break;
                }
            }

            match ev {
                Event::Start(Tag::Heading { level, id, .. }) => {
                    let lvl = match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        HeadingLevel::H3 => 3,
                        HeadingLevel::H4 => 4,
                        HeadingLevel::H5 => 5,
                        HeadingLevel::H6 => 6,
                    };
                    let inlines = self.parse_inlines(TagEnd::Heading(*level));
                    let anchor = id
                        .as_ref()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| heading_to_anchor(&plain_text_of_inlines(&inlines)));
                    blocks.push(Block::Heading {
                        level: lvl,
                        anchor,
                        inlines,
                    });
                }
                Event::Start(Tag::Paragraph) => {
                    let inlines = self.parse_inlines(TagEnd::Paragraph);
                    if inlines.len() == 1 {
                        if let Inline::DisplayMath(expr) = &inlines[0] {
                            blocks.push(Block::MathBlock(expr.clone()));
                            continue;
                        }
                    }
                    if !inlines.is_empty() {
                        blocks.push(Block::Paragraph(inlines));
                    }
                }
                Event::DisplayMath(expr) => {
                    blocks.push(Block::MathBlock(expr.to_string()));
                }
                Event::Start(Tag::CodeBlock(kind)) => {
                    let lang = match kind {
                        CodeBlockKind::Fenced(info) => info
                            .split_whitespace()
                            .next()
                            .unwrap_or("")
                            .to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    let code = self.collect_code_block();
                    if lang.eq_ignore_ascii_case("math") {
                        blocks.push(Block::MathBlock(code));
                    } else {
                        blocks.push(Block::CodeBlock { lang, code });
                    }
                }
                Event::Start(Tag::BlockQuote(kind)) => {
                    let mut alert = kind.map(AlertKind::from);
                    let mut inner = self.parse_blocks(Some(TagEnd::BlockQuote(*kind)));
                    if alert.is_none() {
                        alert = extract_fallback_alert(&mut inner);
                    }
                    blocks.push(Block::BlockQuote {
                        alert,
                        blocks: inner,
                    });
                }
                Event::Start(Tag::List(start)) => {
                    let ordered = start.is_some();
                    let start_num = start.unwrap_or(1);
                    let items = self.parse_list_items(ordered);
                    blocks.push(Block::List {
                        ordered,
                        start: start_num,
                        items,
                    });
                }
                Event::Start(Tag::Table(alignments)) => {
                    let alignments = alignments.clone();
                    let (headers, rows) = self.parse_table();
                    blocks.push(Block::Table {
                        alignments,
                        headers,
                        rows,
                    });
                }
                Event::Start(Tag::FootnoteDefinition(label)) => {
                    let label = label.to_string();
                    let inner = self.parse_blocks(Some(TagEnd::FootnoteDefinition));
                    blocks.push(Block::FootnoteDefinition {
                        label,
                        blocks: inner,
                    });
                }
                Event::Start(Tag::HtmlBlock) => {
                    let html = self.collect_html_block();
                    blocks.push(Block::HtmlBlock(html));
                }
                Event::Html(html) => {
                    blocks.push(Block::HtmlBlock(html.to_string()));
                }
                Event::Rule => {
                    blocks.push(Block::ThematicBreak);
                }
                Event::Start(Tag::MetadataBlock(kind)) => {
                    // Skip YAML/TOML frontmatter cleanly
                    let _ = self.parse_blocks(Some(TagEnd::MetadataBlock(*kind)));
                }
                _ => {}
            }
        }
        blocks
    }

    fn parse_inlines(&mut self, stop_at: TagEnd) -> Vec<Inline> {
        let mut inlines = Vec::new();
        while let Some((ev, _range)) = self.next() {
            if matches!(ev, Event::End(end) if *end == stop_at) {
                break;
            }
            match ev {
                Event::Text(t) => push_text(&mut inlines, t),
                Event::Code(c) => inlines.push(Inline::Code(c.to_string())),
                Event::SoftBreak => inlines.push(Inline::SoftBreak),
                Event::HardBreak => inlines.push(Inline::HardBreak),
                Event::FootnoteReference(r) => {
                    inlines.push(Inline::FootnoteReference(r.to_string()))
                }
                Event::InlineMath(expr) => inlines.push(Inline::InlineMath(expr.to_string())),
                Event::DisplayMath(expr) => inlines.push(Inline::DisplayMath(expr.to_string())),
                Event::Start(Tag::Strong) => {
                    let content = self.parse_inlines(TagEnd::Strong);
                    inlines.push(Inline::Strong(content));
                }
                Event::Start(Tag::Emphasis) => {
                    let content = self.parse_inlines(TagEnd::Emphasis);
                    inlines.push(Inline::Emphasis(content));
                }
                Event::Start(Tag::Strikethrough) => {
                    let content = self.parse_inlines(TagEnd::Strikethrough);
                    inlines.push(Inline::Strikethrough(content));
                }
                Event::Start(Tag::Link {
                    dest_url, title, ..
                }) => {
                    let url = dest_url.to_string();
                    let title = title.to_string();
                    let content = self.parse_inlines(TagEnd::Link);
                    inlines.push(Inline::Link {
                        url,
                        title,
                        content,
                    });
                }
                Event::Start(Tag::Image {
                    dest_url, title, ..
                }) => {
                    let url = dest_url.to_string();
                    let title = title.to_string();
                    let alt_inlines = self.parse_inlines(TagEnd::Image);
                    let alt = plain_text_of_inlines(&alt_inlines);
                    inlines.push(Inline::Image { url, alt, title });
                }
                Event::InlineHtml(html) => {
                    let trimmed = html.trim();
                    if trimmed.eq_ignore_ascii_case("<br>")
                        || trimmed.eq_ignore_ascii_case("<br/>")
                        || trimmed.eq_ignore_ascii_case("<br />")
                    {
                        inlines.push(Inline::HardBreak);
                    } else if let Some(img) = try_parse_img_tag(trimmed) {
                        inlines.push(img);
                    }
                }
                _ => {}
            }
        }
        inlines
    }

    fn collect_code_block(&mut self) -> String {
        let mut code = String::new();
        while let Some((ev, _)) = self.next() {
            match ev {
                Event::End(TagEnd::CodeBlock) => break,
                Event::Text(t) => code.push_str(t),
                _ => {}
            }
        }
        if code.ends_with('\n') {
            code.pop();
        }
        code
    }

    fn collect_html_block(&mut self) -> String {
        let mut html = String::new();
        while let Some((ev, _)) = self.next() {
            match ev {
                Event::End(TagEnd::HtmlBlock) => break,
                Event::Html(t) | Event::Text(t) => html.push_str(t),
                _ => {}
            }
        }
        html
    }

    fn parse_list_items(&mut self, ordered: bool) -> Vec<ListItem> {
        let mut items = Vec::new();
        while let Some((ev, _)) = self.next() {
            match ev {
                Event::End(TagEnd::List(is_ord)) if *is_ord == ordered => break,
                Event::Start(Tag::Item) => {
                    items.push(self.parse_single_list_item());
                }
                _ => {}
            }
        }
        items
    }

    fn parse_single_list_item(&mut self) -> ListItem {
        let mut checked = None;
        let mut marker_offset = None;
        let mut blocks = Vec::new();
        let mut loose_inlines = Vec::new();

        while let Some((ev, range)) = self.next() {
            match ev {
                Event::End(TagEnd::Item) => break,
                Event::TaskListMarker(is_checked) => {
                    checked = Some(*is_checked);
                    marker_offset = Some(range.clone());
                }
                Event::Text(t) => push_text(&mut loose_inlines, t),
                Event::Code(c) => loose_inlines.push(Inline::Code(c.to_string())),
                Event::SoftBreak => loose_inlines.push(Inline::SoftBreak),
                Event::HardBreak => loose_inlines.push(Inline::HardBreak),
                Event::InlineMath(expr) => loose_inlines.push(Inline::InlineMath(expr.to_string())),
                Event::DisplayMath(expr) => loose_inlines.push(Inline::DisplayMath(expr.to_string())),
                Event::Start(Tag::Strong) => {
                    let c = self.parse_inlines(TagEnd::Strong);
                    loose_inlines.push(Inline::Strong(c));
                }
                Event::Start(Tag::Emphasis) => {
                    let c = self.parse_inlines(TagEnd::Emphasis);
                    loose_inlines.push(Inline::Emphasis(c));
                }
                Event::Start(Tag::Strikethrough) => {
                    let c = self.parse_inlines(TagEnd::Strikethrough);
                    loose_inlines.push(Inline::Strikethrough(c));
                }
                Event::Start(Tag::Link {
                    dest_url, title, ..
                }) => {
                    let url = dest_url.to_string();
                    let title = title.to_string();
                    let content = self.parse_inlines(TagEnd::Link);
                    loose_inlines.push(Inline::Link {
                        url,
                        title,
                        content,
                    });
                }
                Event::Start(Tag::Image {
                    dest_url, title, ..
                }) => {
                    let url = dest_url.to_string();
                    let title = title.to_string();
                    let alt_inlines = self.parse_inlines(TagEnd::Image);
                    let alt = plain_text_of_inlines(&alt_inlines);
                    loose_inlines.push(Inline::Image { url, alt, title });
                }
                Event::Start(Tag::Paragraph) => {
                    if !loose_inlines.is_empty() {
                        blocks.push(Block::Paragraph(std::mem::take(&mut loose_inlines)));
                    }
                    let inlines = self.parse_inlines(TagEnd::Paragraph);
                    if !inlines.is_empty() {
                        blocks.push(Block::Paragraph(inlines));
                    }
                }
                Event::Start(Tag::List(start)) => {
                    if !loose_inlines.is_empty() {
                        blocks.push(Block::Paragraph(std::mem::take(&mut loose_inlines)));
                    }
                    let ordered = start.is_some();
                    let start_num = start.unwrap_or(1);
                    let sub_items = self.parse_list_items(ordered);
                    blocks.push(Block::List {
                        ordered,
                        start: start_num,
                        items: sub_items,
                    });
                }
                Event::Start(Tag::CodeBlock(kind)) => {
                    if !loose_inlines.is_empty() {
                        blocks.push(Block::Paragraph(std::mem::take(&mut loose_inlines)));
                    }
                    let lang = match kind {
                        CodeBlockKind::Fenced(info) => info
                            .split_whitespace()
                            .next()
                            .unwrap_or("")
                            .to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    let code = self.collect_code_block();
                    blocks.push(Block::CodeBlock { lang, code });
                }
                Event::Start(Tag::BlockQuote(kind)) => {
                    if !loose_inlines.is_empty() {
                        blocks.push(Block::Paragraph(std::mem::take(&mut loose_inlines)));
                    }
                    let mut alert = kind.map(AlertKind::from);
                    let mut inner = self.parse_blocks(Some(TagEnd::BlockQuote(*kind)));
                    if alert.is_none() {
                        alert = extract_fallback_alert(&mut inner);
                    }
                    blocks.push(Block::BlockQuote {
                        alert,
                        blocks: inner,
                    });
                }
                _ => {}
            }
        }

        if !loose_inlines.is_empty() {
            blocks.push(Block::Paragraph(loose_inlines));
        }

        ListItem {
            checked,
            marker_offset,
            blocks,
        }
    }

    fn parse_table(&mut self) -> (Vec<Vec<Inline>>, Vec<Vec<Vec<Inline>>>) {
        let mut headers = Vec::new();
        let mut rows = Vec::new();

        while let Some((ev, _)) = self.next() {
            match ev {
                Event::End(TagEnd::Table) => break,
                Event::Start(Tag::TableHead) => {
                    headers = self.parse_table_row(TagEnd::TableHead);
                }
                Event::Start(Tag::TableRow) => {
                    rows.push(self.parse_table_row(TagEnd::TableRow));
                }
                _ => {}
            }
        }

        (headers, rows)
    }

    fn parse_table_row(&mut self, end_tag: TagEnd) -> Vec<Vec<Inline>> {
        let mut cells = Vec::new();
        while let Some((ev, _)) = self.next() {
            if matches!(ev, Event::End(e) if *e == end_tag) {
                break;
            }
            if matches!(ev, Event::Start(Tag::TableCell)) {
                cells.push(self.parse_inlines(TagEnd::TableCell));
            }
        }
        cells
    }
}

fn push_text(inlines: &mut Vec<Inline>, text: &str) {
    if let Some(Inline::Text(prev)) = inlines.last_mut() {
        prev.push_str(text);
    } else {
        inlines.push(Inline::Text(text.to_string()));
    }
}

fn extract_fallback_alert(blocks: &mut Vec<Block>) -> Option<AlertKind> {
    let first_para = match blocks.first_mut() {
        Some(Block::Paragraph(inlines)) => inlines,
        _ => return None,
    };
    let first_text = match first_para.first_mut() {
        Some(Inline::Text(t)) => t,
        _ => return None,
    };

    let trimmed = first_text.trim_start();
    for marker in [
        "[!NOTE]",
        "[!TIP]",
        "[!IMPORTANT]",
        "[!WARNING]",
        "[!CAUTION]",
    ] {
        if let Some(rest) = trimmed.strip_prefix(marker) {
            let kind = AlertKind::from_marker(marker)?;
            let remaining = rest.trim_start_matches([' ', '\t', '\n', '\r']).to_string();
            if remaining.is_empty() {
                first_para.remove(0);
                if matches!(
                    first_para.first(),
                    Some(Inline::SoftBreak | Inline::HardBreak)
                ) {
                    first_para.remove(0);
                }
                if first_para.is_empty() {
                    blocks.remove(0);
                }
            } else {
                *first_text = remaining;
            }
            return Some(kind);
        }
    }
    None
}

fn try_parse_img_tag(html: &str) -> Option<Inline> {
    let lower = html.to_ascii_lowercase();
    if !lower.starts_with("<img") {
        return None;
    }
    let src = extract_html_attr(html, "src")?;
    let alt = extract_html_attr(html, "alt").unwrap_or_default();
    Some(Inline::Image {
        url: src,
        alt,
        title: String::new(),
    })
}

fn extract_html_attr(html: &str, attr: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let needle_dq = format!("{attr}=\"");
    if let Some(idx) = lower.find(&needle_dq) {
        let start = idx + needle_dq.len();
        if let Some(end) = html[start..].find('"') {
            return Some(html[start..start + end].to_string());
        }
    }
    let needle_sq = format!("{attr}='");
    if let Some(idx) = lower.find(&needle_sq) {
        let start = idx + needle_sq.len();
        if let Some(end) = html[start..].find('\'') {
            return Some(html[start..start + end].to_string());
        }
    }
    None
}

/// Group simple `<details><summary>...</summary> ... </details>` HTML blocks into `Block::Details`
/// and cleanly ignore trivial layout wrapper tags like `<div align="center">` / `</div>`.
fn post_process_blocks(blocks: Vec<Block>) -> Vec<Block> {
    let mut out = Vec::with_capacity(blocks.len());
    let mut i = 0;

    while i < blocks.len() {
        if let Block::HtmlBlock(raw) = &blocks[i] {
            let trimmed = raw.trim();
            let lower = trimmed.to_ascii_lowercase();

            if lower.starts_with("<details") {
                let summary = extract_between(trimmed, "<summary>", "</summary>")
                    .unwrap_or_else(|| "Details".to_string());

                // Find matching </details>
                let mut inner_blocks = Vec::new();
                let mut j = i + 1;
                let mut found_end = false;
                while j < blocks.len() {
                    if let Block::HtmlBlock(end_raw) = &blocks[j] {
                        if end_raw.trim().to_ascii_lowercase().contains("</details>") {
                            found_end = true;
                            j += 1;
                            break;
                        }
                    }
                    inner_blocks.push(blocks[j].clone());
                    j += 1;
                }

                if found_end {
                    out.push(Block::Details {
                        summary: strip_html_tags(&summary),
                        blocks: post_process_blocks(inner_blocks),
                    });
                    i = j;
                    continue;
                }
            }

            if lower == "<hr>" || lower == "<hr/>" || lower == "<hr />" {
                out.push(Block::ThematicBreak);
                i += 1;
                continue;
            }

            // Skip bare layout wrapper tags like <div align="center"> or </div> or <p align="center">
            if is_bare_wrapper_tag(&lower) {
                i += 1;
                continue;
            }

            // Single-line <img ...> block
            if let Some(img) = try_parse_img_tag(trimmed) {
                out.push(Block::Paragraph(vec![img]));
                i += 1;
                continue;
            }
        }

        out.push(blocks[i].clone());
        i += 1;
    }

    out
}

fn is_bare_wrapper_tag(lower: &str) -> bool {
    let cleaned = lower.trim();
    matches!(
        cleaned,
        "<div>"
            | "</div>"
            | "<p>"
            | "</p>"
            | "<center>"
            | "</center>"
            | "<br>"
            | "<br/>"
            | "<br />"
    ) || (cleaned.starts_with("<div ") && cleaned.ends_with('>') && !cleaned.contains("</"))
        || (cleaned.starts_with("<p ") && cleaned.ends_with('>') && !cleaned.contains("</"))
}

fn extract_between(haystack: &str, start_tag: &str, end_tag: &str) -> Option<String> {
    let lower = haystack.to_ascii_lowercase();
    let s = lower.find(start_tag)? + start_tag.len();
    let e = lower[s..].find(end_tag)?;
    Some(haystack[s..s + e].trim().to_string())
}

fn strip_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_and_toc() {
        let doc = parse_markdown("# Title\n\n## Sub Section\n\n### Deep");
        assert_eq!(doc.toc.len(), 3);
        assert_eq!(doc.toc[0].level, 1);
        assert_eq!(doc.toc[0].title, "Title");
        assert_eq!(doc.toc[1].anchor, "sub-section");
    }

    #[test]
    fn parses_github_alerts() {
        let doc = parse_markdown("> [!NOTE]\n> Important context\n\n> [!WARNING]\n> Care required");
        assert_eq!(doc.blocks.len(), 2);
        assert!(matches!(
            doc.blocks[0],
            Block::BlockQuote {
                alert: Some(AlertKind::Note),
                ..
            }
        ));
        assert!(matches!(
            doc.blocks[1],
            Block::BlockQuote {
                alert: Some(AlertKind::Warning),
                ..
            }
        ));
    }

    #[test]
    fn parses_task_list_with_source_offsets() {
        let src = "- [ ] Todo\n- [x] Done\n";
        let doc = parse_markdown(src);
        let Block::List { items, .. } = &doc.blocks[0] else {
            panic!("expected list");
        };
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].checked, Some(false));
        assert_eq!(items[1].checked, Some(true));
        let off0 = items[0].marker_offset.clone().unwrap();
        let off1 = items[1].marker_offset.clone().unwrap();
        assert_eq!(&src[off0], "[ ]");
        assert_eq!(&src[off1], "[x]");
    }

    #[test]
    fn parses_gfm_table() {
        let src = "| A | B |\n| :--- | ---: |\n| 1 | 2 |\n";
        let doc = parse_markdown(src);
        let Block::Table {
            alignments,
            headers,
            rows,
        } = &doc.blocks[0]
        else {
            panic!("expected table");
        };
        assert_eq!(alignments.len(), 2);
        assert_eq!(headers.len(), 2);
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn parses_details_summary() {
        let src = "<details>\n<summary>Expand me</summary>\n\nHello inside\n\n</details>\n";
        let doc = parse_markdown(src);
        assert!(matches!(
            &doc.blocks[0],
            Block::Details { summary, blocks } if summary == "Expand me" && !blocks.is_empty()
        ));
    }

    #[test]
    fn parses_inline_and_display_latex_math() {
        let src = "Energy is $E = mc^2$.\n\n$$\n\\frac{a}{b}\n$$\n\n```math\n\\sum_{i=1}^n i\n```\n";
        let doc = parse_markdown(src);
        assert!(matches!(&doc.blocks[0], Block::Paragraph(inlines) if inlines.iter().any(|i| matches!(i, Inline::InlineMath(_)))));
        assert!(matches!(&doc.blocks[1], Block::MathBlock(expr) if expr.contains(r"\frac{a}{b}")));
        assert!(matches!(&doc.blocks[2], Block::MathBlock(expr) if expr.contains(r"\sum")));
    }
}
