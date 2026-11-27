use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Instant;

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Margin, RichText,
    ScrollArea, Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2,
};
use pulldown_cmark::Alignment;

use crate::highlighter::SyntaxHighlighter;
use crate::markdown::{AlertKind, Block, Inline, ListItem};
use crate::math::{build_math_shapes, measure_math, parse_latex};
use crate::theme::GitHubPalette;

pub enum RenderAction {
    OpenUrl(String),
    JumpToAnchor(String),
    CopyCode { id: u64, code: String },
    ToggleTask { offset: Range<usize>, checked: bool },
}

enum CachedImage {
    Loaded {
        texture: TextureHandle,
        size: [usize; 2],
    },
    Failed,
}

#[derive(Default)]
pub struct ImageCache {
    entries: HashMap<String, CachedImage>,
}

impl ImageCache {
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    fn get_or_load_local(
        &mut self,
        ctx: &egui::Context,
        url: &str,
        base_dir: Option<&Path>,
    ) -> Option<(&TextureHandle, [usize; 2])> {
        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("data:") {
            return None;
        }

        let resolved: PathBuf = {
            let p = Path::new(url);
            if p.is_absolute() {
                p.to_path_buf()
            } else if let Some(dir) = base_dir {
                dir.join(p)
            } else {
                p.to_path_buf()
            }
        };

        let key = resolved.to_string_lossy().to_string();
        if !self.entries.contains_key(&key) {
            let entry = match image::open(&resolved) {
                Ok(dyn_img) => {
                    let rgba = dyn_img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    let tex = ctx.load_texture(
                        format!("md_img_{key}"),
                        color_img,
                        TextureOptions::LINEAR,
                    );
                    CachedImage::Loaded { texture: tex, size }
                }
                Err(_) => CachedImage::Failed,
            };
            self.entries.insert(key.clone(), entry);
        }

        match self.entries.get(&key) {
            Some(CachedImage::Loaded { texture, size }) => Some((texture, *size)),
            _ => None,
        }
    }
}

pub struct RenderContext<'a> {
    pub palette: &'a GitHubPalette,
    pub highlighter: &'a mut SyntaxHighlighter,
    pub images: &'a mut ImageCache,
    pub base_dir: Option<&'a Path>,
    pub zoom: f32,
    pub search_query: &'a str,
    pub scroll_to_anchor: &'a mut Option<String>,
    pub copied_code_id: Option<(u64, Instant)>,
    pub actions: Vec<RenderAction>,
    pub block_counter: u64,
}

impl<'a> RenderContext<'a> {
    fn base_font_size(&self) -> f32 {
        15.5 * self.zoom
    }

    fn bold_family(&self) -> FontFamily {
        FontFamily::Name("Bold".into())
    }

    fn next_id(&mut self) -> u64 {
        self.block_counter += 1;
        self.block_counter
    }
}

pub fn render_document(ui: &mut Ui, blocks: &[Block], rctx: &mut RenderContext<'_>) {
    if blocks.is_empty() {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("Empty document")
                    .size(15.0 * rctx.zoom)
                    .color(rctx.palette.fg_muted),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("Switch to Split or Write mode to start writing Markdown, or open a .md file.")
                    .size(13.0 * rctx.zoom)
                    .color(rctx.palette.fg_muted),
            );
        });
        return;
    }

    for (idx, block) in blocks.iter().enumerate() {
        render_block(ui, block, rctx, 0);
        if idx + 1 < blocks.len() {
            ui.add_space(10.0 * rctx.zoom);
        }
    }
}

fn render_block(ui: &mut Ui, block: &Block, rctx: &mut RenderContext<'_>, depth: usize) {
    match block {
        Block::Heading {
            level,
            anchor,
            inlines,
        } => render_heading(ui, *level, anchor, inlines, rctx),
        Block::Paragraph(inlines) => render_paragraph(ui, inlines, rctx, false),
        Block::CodeBlock { lang, code } => render_code_block(ui, lang, code, rctx),
        Block::BlockQuote { alert, blocks } => render_blockquote(ui, *alert, blocks, rctx, depth),
        Block::List {
            ordered,
            start,
            items,
        } => render_list(ui, *ordered, *start, items, rctx, depth),
        Block::Table {
            alignments,
            headers,
            rows,
        } => render_table(ui, alignments, headers, rows, rctx),
        Block::ThematicBreak => render_hr(ui, rctx),
        Block::MathBlock(expr) => render_math_block(ui, expr, rctx),
        Block::Details { summary, blocks } => {
            let id = rctx.next_id();
            egui::CollapsingHeader::new(
                RichText::new(summary)
                    .family(rctx.bold_family())
                    .size(rctx.base_font_size())
                    .color(rctx.palette.fg_default),
            )
            .id_salt(("details", id))
            .show(ui, |ui| {
                ui.add_space(4.0);
                for (i, b) in blocks.iter().enumerate() {
                    render_block(ui, b, rctx, depth + 1);
                    if i + 1 < blocks.len() {
                        ui.add_space(8.0 * rctx.zoom);
                    }
                }
            });
        }
        Block::HtmlBlock(raw) => {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                Frame::new()
                    .fill(rctx.palette.bg_subtle)
                    .stroke(Stroke::new(1.0, rctx.palette.border_muted))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(trimmed)
                                .monospace()
                                .size(12.5 * rctx.zoom)
                                .color(rctx.palette.fg_muted),
                        );
                    });
            }
        }
        Block::FootnoteDefinition { label, blocks } => {
            ui.horizontal_top(|ui| {
                ui.label(
                    RichText::new(format!("[^{label}]:"))
                        .family(rctx.bold_family())
                        .size(13.0 * rctx.zoom)
                        .color(rctx.palette.accent_fg),
                );
                ui.vertical(|ui| {
                    for b in blocks {
                        render_block(ui, b, rctx, depth + 1);
                    }
                });
            });
        }
    }
}

fn render_heading(
    ui: &mut Ui,
    level: u8,
    anchor: &str,
    inlines: &[Inline],
    rctx: &mut RenderContext<'_>,
) {
    let base = rctx.base_font_size();
    let (scale, color) = match level {
        1 => (2.0, rctx.palette.fg_default),
        2 => (1.5, rctx.palette.fg_default),
        3 => (1.25, rctx.palette.fg_default),
        4 => (1.0, rctx.palette.fg_default),
        5 => (0.875, rctx.palette.fg_default),
        _ => (0.85, rctx.palette.fg_muted),
    };

    if level <= 2 {
        ui.add_space(8.0 * rctx.zoom);
    } else {
        ui.add_space(4.0 * rctx.zoom);
    }

    let font_size = base * scale;
    let resp = render_inline_text(
        ui,
        inlines,
        rctx,
        InlineStyle {
            font_size,
            color,
            bold: true,
            italic: false,
            strike: false,
        },
    );

    if let Some(target) = rctx.scroll_to_anchor.as_deref() {
        if target == anchor {
            ui.scroll_to_rect(resp.rect, Some(Align::TOP));
            *rctx.scroll_to_anchor = None;
        }
    }

    if level == 1 || level == 2 {
        ui.add_space(4.0 * rctx.zoom);
        let avail = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(avail, 1.0), Sense::hover());
        ui.painter().hline(
            rect.x_range(),
            rect.center().y,
            Stroke::new(1.0, rctx.palette.border_muted),
        );
        ui.add_space(4.0 * rctx.zoom);
    }
}

fn render_paragraph(ui: &mut Ui, inlines: &[Inline], rctx: &mut RenderContext<'_>, muted: bool) {
    let color = if muted {
        rctx.palette.fg_muted
    } else {
        rctx.palette.fg_default
    };
    let style = InlineStyle {
        font_size: rctx.base_font_size(),
        color,
        bold: false,
        italic: false,
        strike: false,
    };

    // Split into text runs vs standalone/inline images (or linked images such as badges).
    let has_images = inlines.iter().any(contains_image);
    let has_math = inlines.iter().any(contains_math);
    if !has_images && !has_math {
        render_inline_text(ui, inlines, rctx, style);
        return;
    }

    if !has_images && has_math {
        render_inlines_with_math(ui, inlines, rctx, style);
        return;
    }

    // Group pure-text runs and image items so badge rows render horizontally while prose wraps.
    let mut text_buf: Vec<Inline> = Vec::new();
    let mut img_buf: Vec<(String, String, Option<String>)> = Vec::new();

    let flush_text = |buf: &mut Vec<Inline>, ui: &mut Ui, rctx: &mut RenderContext<'_>| {
        if !buf.is_empty() {
            render_inline_text(ui, buf, rctx, style);
            buf.clear();
        }
    };

    let flush_imgs =
        |imgs: &mut Vec<(String, String, Option<String>)>, ui: &mut Ui, rctx: &mut RenderContext<'_>| {
            if imgs.is_empty() {
                return;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for (img_url, alt, link_url) in imgs.drain(..) {
                    render_image_item(ui, &img_url, &alt, link_url.as_deref(), rctx);
                }
            });
        };

    for item in inlines {
        match item {
            Inline::Image { url, alt, .. } => {
                flush_text(&mut text_buf, ui, rctx);
                img_buf.push((url.clone(), alt.clone(), None));
            }
            Inline::Link { url, content, .. } if is_image_only(content) => {
                flush_text(&mut text_buf, ui, rctx);
                for c in content {
                    if let Inline::Image {
                        url: img_url, alt, ..
                    } = c
                    {
                        let label = if alt.is_empty() {
                            "badge".to_string()
                        } else {
                            alt.clone()
                        };
                        img_buf.push((img_url.clone(), label, Some(url.clone())));
                    }
                }
            }
            Inline::SoftBreak | Inline::HardBreak if !img_buf.is_empty() && text_buf.is_empty() => {
                // Keep consecutive badge/image rows clean
            }
            other => {
                flush_imgs(&mut img_buf, ui, rctx);
                text_buf.push(other.clone());
            }
        }
    }
    flush_imgs(&mut img_buf, ui, rctx);
    flush_text(&mut text_buf, ui, rctx);
}

fn contains_image(inline: &Inline) -> bool {
    match inline {
        Inline::Image { .. } => true,
        Inline::Link { content, .. }
        | Inline::Strong(content)
        | Inline::Emphasis(content)
        | Inline::Strikethrough(content) => content.iter().any(contains_image),
        _ => false,
    }
}

fn contains_math(inline: &Inline) -> bool {
    match inline {
        Inline::InlineMath(_) | Inline::DisplayMath(_) => true,
        Inline::Link { content, .. }
        | Inline::Strong(content)
        | Inline::Emphasis(content)
        | Inline::Strikethrough(content) => content.iter().any(contains_math),
        _ => false,
    }
}

fn render_inlines_with_math(
    ui: &mut Ui,
    inlines: &[Inline],
    rctx: &mut RenderContext<'_>,
    style: InlineStyle,
) {
    let mut text_buf: Vec<Inline> = Vec::new();
    let mut has_any_display = inlines.iter().any(|i| matches!(i, Inline::DisplayMath(_)));

    if has_any_display {
        for item in inlines {
            match item {
                Inline::DisplayMath(expr) => {
                    if !text_buf.is_empty() {
                        render_inlines_with_math(ui, &text_buf, rctx, style);
                        text_buf.clear();
                    }
                    ui.add_space(4.0);
                    render_math_block(ui, expr, rctx);
                    ui.add_space(4.0);
                }
                other => text_buf.push(other.clone()),
            }
        }
        if !text_buf.is_empty() {
            render_inlines_with_math(ui, &text_buf, rctx, style);
        }
        return;
    }

    let _ = &mut has_any_display;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(2.0, 4.0);
        for item in inlines {
            match item {
                Inline::InlineMath(expr) => {
                    if !text_buf.is_empty() {
                        render_inline_text_compact(ui, &text_buf, rctx, style);
                        text_buf.clear();
                    }
                    render_inline_math_widget(ui, expr, rctx, style.font_size, style.color);
                }
                other => text_buf.push(other.clone()),
            }
        }
        if !text_buf.is_empty() {
            render_inline_text_compact(ui, &text_buf, rctx, style);
        }
    });
}

fn render_inline_text_compact(
    ui: &mut Ui,
    inlines: &[Inline],
    rctx: &mut RenderContext<'_>,
    style: InlineStyle,
) {
    let avail = ui.available_width().max(40.0);
    let builder = build_inline_job(inlines, rctx, style, avail);
    let links = builder.links;

    let galley = ui.fonts(|f| f.layout_job(builder.job));
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::click());
    ui.painter().galley(rect.min, galley.clone(), style.color);

    if !links.is_empty() {
        if let Some(pos) = resp.hover_pos() {
            let rel = pos - rect.min;
            let cursor = galley.cursor_from_pos(rel);
            if let Some((_, url, title)) = links
                .iter()
                .find(|(range, _, _)| range.contains(&cursor.ccursor.index))
            {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                let url_clone = url.clone();
                let tip = if title.is_empty() {
                    url_clone.clone()
                } else {
                    format!("{title}\n{url_clone}")
                };
                if resp.clicked() {
                    if let Some(anchor) = url_clone.strip_prefix('#') {
                        rctx.actions
                            .push(RenderAction::JumpToAnchor(anchor.to_string()));
                    } else {
                        rctx.actions.push(RenderAction::OpenUrl(url_clone));
                    }
                }
                resp.clone().on_hover_text(tip);
            }
        }
    }
}

fn render_inline_math_widget(
    ui: &mut Ui,
    expr: &str,
    rctx: &RenderContext<'_>,
    font_size: f32,
    color: Color32,
) {
    let ast = parse_latex(expr.trim());
    let math_sz = font_size * 1.02;
    let metrics = ui.fonts(|f| measure_math(&ast, f, math_sz, false));
    let pad_x = 4.0;
    let pad_y = 2.0;
    let total_size = Vec2::new(metrics.width + pad_x * 2.0, metrics.height() + pad_y * 2.0);
    let (rect, resp) = ui.allocate_exact_size(total_size, Sense::hover());

    ui.painter().rect_filled(
        rect,
        CornerRadius::same(4),
        rctx.palette.inline_code_bg,
    );
    let baseline_y = rect.top() + pad_y + metrics.ascent;
    let shapes = ui.fonts(|f| {
        build_math_shapes(
            &ast,
            f,
            rect.left() + pad_x,
            baseline_y,
            math_sz,
            color,
            false,
        )
    });
    ui.painter().extend(shapes);

    resp.on_hover_text(format!("LaTeX: {expr}"));
}

fn render_math_block(ui: &mut Ui, expr: &str, rctx: &mut RenderContext<'_>) {
    let block_id = rctx.next_id();
    let is_copied = rctx
        .copied_code_id
        .is_some_and(|(id, t)| id == block_id && t.elapsed().as_secs_f32() < 1.6);

    let trimmed = expr.trim();
    let ast = parse_latex(trimmed);
    let math_sz = (rctx.base_font_size() * 1.18).max(16.0);
    let metrics = ui.fonts(|f| measure_math(&ast, f, math_sz, true));

    Frame::new()
        .fill(rctx.palette.bg_subtle)
        .stroke(Stroke::new(1.0, rctx.palette.border_muted))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("LaTeX")
                        .size(11.0 * rctx.zoom)
                        .color(rctx.palette.fg_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let lbl = if is_copied { "✓ Copied" } else { "Copy LaTeX" };
                    let btn = ui.add(
                        egui::Button::new(
                            RichText::new(lbl)
                                .size(11.0 * rctx.zoom)
                                .color(if is_copied {
                                    rctx.palette.alert_tip
                                } else {
                                    rctx.palette.fg_muted
                                }),
                        )
                        .corner_radius(CornerRadius::same(4)),
                    );
                    if btn.clicked() {
                        rctx.actions.push(RenderAction::CopyCode {
                            id: block_id,
                            code: trimmed.to_string(),
                        });
                    }
                });
            });

            ui.add_space(6.0);

            ScrollArea::horizontal()
                .id_salt(("math_scroll", block_id))
                .show(ui, |ui| {
                    let avail = ui.available_width().max(metrics.width + 16.0);
                    let box_h = (metrics.height() + 14.0).max(32.0);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(avail, box_h), Sense::hover());

                    let start_x = rect.left() + ((avail - metrics.width) * 0.5).max(8.0);
                    let baseline_y = rect.top() + 7.0 + metrics.ascent;
                    let color = rctx.palette.fg_default;

                    let shapes = ui.fonts(|f| {
                        build_math_shapes(
                            &ast,
                            f,
                            start_x,
                            baseline_y,
                            math_sz,
                            color,
                            true,
                        )
                    });
                    ui.painter().extend(shapes);

                    resp.on_hover_text(trimmed);
                });
        });
}

fn is_image_only(content: &[Inline]) -> bool {
    !content.is_empty()
        && content
            .iter()
            .all(|i| matches!(i, Inline::Image { .. } | Inline::SoftBreak))
}

fn render_image_item(
    ui: &mut Ui,
    img_url: &str,
    alt: &str,
    link_url: Option<&str>,
    rctx: &mut RenderContext<'_>,
) {
    if let Some((tex, [w, h])) = rctx.images.get_or_load_local(ui.ctx(), img_url, rctx.base_dir) {
        let max_w = ui.available_width().min(820.0);
        let mut display_w = w as f32;
        let mut display_h = h as f32;
        if display_w > max_w && display_w > 0.0 {
            let ratio = max_w / display_w;
            display_w = max_w;
            display_h *= ratio;
        }
        let img = egui::Image::new((tex.id(), Vec2::new(display_w, display_h)))
            .corner_radius(CornerRadius::same(6));
        let resp = ui.add(img.sense(Sense::click()));
        if resp.hovered() && link_url.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            if let Some(u) = link_url {
                rctx.actions.push(RenderAction::OpenUrl(u.to_string()));
            }
        }
        if !alt.is_empty() {
            resp.on_hover_text(alt);
        }
        return;
    }

    // Remote or missing image fallback pill (shields/badges, remote screenshots)
    let label = if alt.trim().is_empty() {
        img_url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("image")
    } else {
        alt.trim()
    };

    let target = link_url.unwrap_or(img_url);
    let resp = Frame::new()
        .fill(rctx.palette.bg_subtle)
        .stroke(Stroke::new(1.0, rctx.palette.border_default))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!("🖼 {label}"))
                    .size(12.5 * rctx.zoom)
                    .color(rctx.palette.accent_fg),
            );
        })
        .response
        .interact(Sense::click());

    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() {
        rctx.actions.push(RenderAction::OpenUrl(target.to_string()));
    }
    if !alt.is_empty() {
        let tip = if target != img_url {
            format!("{alt}\n{target}")
        } else {
            alt.to_string()
        };
        resp.on_hover_text(tip);
    } else {
        resp.on_hover_text(target);
    }
}

#[derive(Clone, Copy)]
struct InlineStyle {
    font_size: f32,
    color: Color32,
    bold: bool,
    italic: bool,
    strike: bool,
}

#[derive(Default)]
struct LayoutBuilder {
    job: LayoutJob,
    char_len: usize,
    links: Vec<(Range<usize>, String, String)>,
}

impl LayoutBuilder {
    fn append_text(
        &mut self,
        text: &str,
        fmt: TextFormat,
        link: Option<(&str, &str)>,
        palette: &GitHubPalette,
        search_query: &str,
    ) {
        if text.is_empty() {
            return;
        }
        let start_char = self.char_len;
        let query_lower = search_query.trim().to_ascii_lowercase();

        if query_lower.is_empty() {
            self.job.append(text, 0.0, fmt);
            self.char_len += text.chars().count();
        } else {
            let lower = text.to_ascii_lowercase();
            let mut cursor = 0;
            while let Some(pos) = lower[cursor..].find(&query_lower) {
                let s = cursor + pos;
                let e = s + query_lower.len();
                if s > cursor {
                    let slice = &text[cursor..s];
                    self.job.append(slice, 0.0, fmt.clone());
                    self.char_len += slice.chars().count();
                }
                let matched = &text[s..e];
                let mut hi = fmt.clone();
                hi.background = palette.search_highlight_bg;
                hi.color = palette.search_highlight_fg;
                self.job.append(matched, 0.0, hi);
                self.char_len += matched.chars().count();
                cursor = e;
            }
            if cursor < text.len() {
                let tail = &text[cursor..];
                self.job.append(tail, 0.0, fmt);
                self.char_len += tail.chars().count();
            }
        }

        if let Some((url, title)) = link {
            self.links
                .push((start_char..self.char_len, url.to_string(), title.to_string()));
        }
    }
}

fn build_inline_job(
    inlines: &[Inline],
    rctx: &RenderContext<'_>,
    base_style: InlineStyle,
    max_width: f32,
) -> LayoutBuilder {
    let mut b = LayoutBuilder::default();
    b.job.wrap.max_width = max_width;
    append_inlines(&mut b, inlines, rctx, base_style, None);
    b
}

fn append_inlines(
    b: &mut LayoutBuilder,
    inlines: &[Inline],
    rctx: &RenderContext<'_>,
    style: InlineStyle,
    link: Option<(&str, &str)>,
) {
    for item in inlines {
        match item {
            Inline::Text(t) => {
                let family = if style.bold {
                    rctx.bold_family()
                } else {
                    FontFamily::Proportional
                };
                let underline = if link.is_some() {
                    Stroke::new(1.0, style.color)
                } else {
                    Stroke::NONE
                };
                b.append_text(
                    t,
                    TextFormat {
                        font_id: FontId::new(style.font_size, family),
                        color: style.color,
                        italics: style.italic,
                        strikethrough: if style.strike {
                            Stroke::new(1.2, style.color)
                        } else {
                            Stroke::NONE
                        },
                        underline,
                        ..Default::default()
                    },
                    link,
                    rctx.palette,
                    rctx.search_query,
                );
            }
            Inline::Code(code) => {
                let padded = format!(" {code} ");
                b.append_text(
                    &padded,
                    TextFormat {
                        font_id: FontId::new(style.font_size * 0.88, FontFamily::Monospace),
                        color: if link.is_some() {
                            style.color
                        } else {
                            rctx.palette.fg_default
                        },
                        background: rctx.palette.inline_code_bg,
                        italics: style.italic,
                        strikethrough: if style.strike {
                            Stroke::new(1.2, style.color)
                        } else {
                            Stroke::NONE
                        },
                        ..Default::default()
                    },
                    link,
                    rctx.palette,
                    rctx.search_query,
                );
            }
            Inline::Strong(children) => {
                let mut next = style;
                next.bold = true;
                append_inlines(b, children, rctx, next, link);
            }
            Inline::Emphasis(children) => {
                let mut next = style;
                next.italic = true;
                append_inlines(b, children, rctx, next, link);
            }
            Inline::Strikethrough(children) => {
                let mut next = style;
                next.strike = true;
                append_inlines(b, children, rctx, next, link);
            }
            Inline::Link {
                url,
                title,
                content,
            } => {
                let mut next = style;
                next.color = rctx.palette.accent_fg;
                append_inlines(b, content, rctx, next, Some((url.as_str(), title.as_str())));
            }
            Inline::Image { alt, url, title } => {
                let text = if alt.is_empty() {
                    if title.is_empty() {
                        format!("[{url}]")
                    } else {
                        format!("[{title}]")
                    }
                } else {
                    format!("[{alt}]")
                };
                b.append_text(
                    &text,
                    TextFormat {
                        font_id: FontId::new(style.font_size, FontFamily::Proportional),
                        color: rctx.palette.accent_fg,
                        ..Default::default()
                    },
                    link.or(Some((url.as_str(), title.as_str()))),
                    rctx.palette,
                    rctx.search_query,
                );
            }
            Inline::SoftBreak => {
                b.append_text(
                    " ",
                    TextFormat {
                        font_id: FontId::new(style.font_size, FontFamily::Proportional),
                        color: style.color,
                        ..Default::default()
                    },
                    link,
                    rctx.palette,
                    rctx.search_query,
                );
            }
            Inline::HardBreak => {
                b.append_text(
                    "\n",
                    TextFormat {
                        font_id: FontId::new(style.font_size, FontFamily::Proportional),
                        color: style.color,
                        ..Default::default()
                    },
                    link,
                    rctx.palette,
                    rctx.search_query,
                );
            }
            Inline::FootnoteReference(r) => {
                b.append_text(
                    &format!("[{r}]"),
                    TextFormat {
                        font_id: FontId::new(style.font_size * 0.8, rctx.bold_family()),
                        color: rctx.palette.accent_fg,
                        ..Default::default()
                    },
                    link,
                    rctx.palette,
                    rctx.search_query,
                );
            }
            Inline::InlineMath(expr) | Inline::DisplayMath(expr) => {
                b.append_text(
                    &format!(" {expr} "),
                    TextFormat {
                        font_id: FontId::new(style.font_size * 0.9, FontFamily::Monospace),
                        color: rctx.palette.fg_default,
                        background: rctx.palette.inline_code_bg,
                        ..Default::default()
                    },
                    link,
                    rctx.palette,
                    rctx.search_query,
                );
            }
        }
    }
}

fn render_inline_text(
    ui: &mut Ui,
    inlines: &[Inline],
    rctx: &mut RenderContext<'_>,
    style: InlineStyle,
) -> egui::Response {
    let avail = ui.available_width().max(40.0);
    let builder = build_inline_job(inlines, rctx, style, avail);
    let links = builder.links;

    let galley = ui.fonts(|f| f.layout_job(builder.job));
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::click());
    ui.painter().galley(rect.min, galley.clone(), style.color);

    if !links.is_empty() {
        if let Some(pos) = resp.hover_pos() {
            let rel = pos - rect.min;
            let cursor = galley.cursor_from_pos(rel);
            if let Some((_, url, title)) = links
                .iter()
                .find(|(range, _, _)| range.contains(&cursor.ccursor.index))
            {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                let url_clone = url.clone();
                let tip = if title.is_empty() {
                    url_clone.clone()
                } else {
                    format!("{title}\n{url_clone}")
                };
                if resp.clicked() {
                    if let Some(anchor) = url_clone.strip_prefix('#') {
                        rctx.actions
                            .push(RenderAction::JumpToAnchor(anchor.to_string()));
                    } else {
                        rctx.actions.push(RenderAction::OpenUrl(url_clone));
                    }
                }
                resp.clone().on_hover_text(tip);
            }
        }
    }

    resp
}

fn render_code_block(ui: &mut Ui, lang: &str, code: &str, rctx: &mut RenderContext<'_>) {
    let block_id = rctx.next_id();
    let is_copied = rctx
        .copied_code_id
        .is_some_and(|(id, t)| id == block_id && t.elapsed().as_secs_f32() < 1.6);

    let outer = Frame::new()
        .fill(rctx.palette.code_block_bg)
        .stroke(Stroke::new(1.0, rctx.palette.border_default))
        .corner_radius(CornerRadius::same(6));

    outer.show(ui, |ui| {
        ui.set_min_width(ui.available_width());

        // Subtle GitHub-style code header strip
        let header_frame = Frame::new()
            .fill(rctx.palette.bg_subtle)
            .inner_margin(Margin::symmetric(12, 5));
        header_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                let lang_label = if lang.is_empty() { "text" } else { lang };
                ui.label(
                    RichText::new(lang_label)
                        .monospace()
                        .size(11.5 * rctx.zoom)
                        .color(rctx.palette.fg_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let btn_label = if is_copied { "✓ Copied" } else { "Copy" };
                    let btn = ui.add(
                        egui::Button::new(
                            RichText::new(btn_label)
                                .size(11.5 * rctx.zoom)
                                .color(if is_copied {
                                    rctx.palette.alert_tip
                                } else {
                                    rctx.palette.fg_muted
                                }),
                        )
                        .frame(true)
                        .corner_radius(CornerRadius::same(4)),
                    );
                    if btn.clicked() {
                        rctx.actions.push(RenderAction::CopyCode {
                            id: block_id,
                            code: code.to_string(),
                        });
                    }
                });
            });
        });

        // Divider line between header and code
        let avail = ui.available_width();
        let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 1.0), Sense::hover());
        ui.painter().hline(
            sep_rect.x_range(),
            sep_rect.center().y,
            Stroke::new(1.0, rctx.palette.border_muted),
        );

        let body_frame = Frame::new().inner_margin(Margin::symmetric(14, 10));
        body_frame.show(ui, |ui| {
            let job = rctx.highlighter.highlight_job(
                code,
                lang,
                rctx.palette,
                13.5 * rctx.zoom,
                rctx.search_query,
            );
            ScrollArea::horizontal()
                .id_salt(("code_scroll", block_id))
                .show(ui, |ui| {
                    ui.add(egui::Label::new(job).selectable(true));
                });
        });
    });
}

fn render_blockquote(
    ui: &mut Ui,
    alert: Option<AlertKind>,
    blocks: &[Block],
    rctx: &mut RenderContext<'_>,
    depth: usize,
) {
    let accent = match alert {
        Some(AlertKind::Note) => rctx.palette.alert_note,
        Some(AlertKind::Tip) => rctx.palette.alert_tip,
        Some(AlertKind::Important) => rctx.palette.alert_important,
        Some(AlertKind::Warning) => rctx.palette.alert_warning,
        Some(AlertKind::Caution) => rctx.palette.alert_caution,
        None => rctx.palette.blockquote_border,
    };

    let bg = if let Some(_) = alert {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 18)
    } else {
        Color32::TRANSPARENT
    };

    let resp = Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin {
            left: 16,
            right: 10,
            top: if alert.is_some() { 8 } else { 2 },
            bottom: if alert.is_some() { 8 } else { 2 },
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if let Some(kind) = alert {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} {}", kind.icon(), kind.label()))
                            .family(rctx.bold_family())
                            .size(14.5 * rctx.zoom)
                            .color(accent),
                    );
                });
                ui.add_space(4.0 * rctx.zoom);
            }

            for (i, b) in blocks.iter().enumerate() {
                if alert.is_none() {
                    if let Block::Paragraph(inlines) = b {
                        render_paragraph(ui, inlines, rctx, true);
                    } else {
                        render_block(ui, b, rctx, depth + 1);
                    }
                } else {
                    render_block(ui, b, rctx, depth + 1);
                }
                if i + 1 < blocks.len() {
                    ui.add_space(6.0 * rctx.zoom);
                }
            }
        });

    let rect = resp.response.rect;
    let bar_x = rect.left() + 2.0;
    ui.painter().line_segment(
        [egui::pos2(bar_x, rect.top()), egui::pos2(bar_x, rect.bottom())],
        Stroke::new(3.5, accent),
    );
}

fn render_list(
    ui: &mut Ui,
    ordered: bool,
    start: u64,
    items: &[ListItem],
    rctx: &mut RenderContext<'_>,
    depth: usize,
) {
    let bullet = match depth % 3 {
        0 => "•",
        1 => "◦",
        _ => "▪",
    };

    for (idx, item) in items.iter().enumerate() {
        ui.horizontal_top(|ui| {
            ui.add_space(10.0 * rctx.zoom);

            if let Some(checked) = item.checked {
                let mut val = checked;
                let cb = ui.checkbox(&mut val, "");
                if cb.changed() {
                    if let Some(offset) = item.marker_offset.clone() {
                        rctx.actions.push(RenderAction::ToggleTask {
                            offset,
                            checked: val,
                        });
                    }
                }
            } else {
                let prefix = if ordered {
                    format!("{}.", start + idx as u64)
                } else {
                    bullet.to_string()
                };
                ui.label(
                    RichText::new(prefix)
                        .size(rctx.base_font_size())
                        .color(rctx.palette.fg_muted),
                );
                ui.add_space(2.0);
            }

            ui.vertical(|ui| {
                for (bi, b) in item.blocks.iter().enumerate() {
                    render_block(ui, b, rctx, depth + 1);
                    if bi + 1 < item.blocks.len() {
                        ui.add_space(4.0 * rctx.zoom);
                    }
                }
            });
        });

        if idx + 1 < items.len() {
            ui.add_space(3.0 * rctx.zoom);
        }
    }
}

fn render_table(
    ui: &mut Ui,
    alignments: &[Alignment],
    headers: &[Vec<Inline>],
    rows: &[Vec<Vec<Inline>>],
    rctx: &mut RenderContext<'_>,
) {
    let table_id = rctx.next_id();
    let num_cols = headers
        .len()
        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0));
    if num_cols == 0 {
        return;
    }

    let avail = ui.available_width().max(120.0);
    let col_width = ((avail - 4.0) / num_cols as f32).max(90.0);

    Frame::new()
        .fill(rctx.palette.bg_canvas)
        .stroke(Stroke::new(1.0, rctx.palette.border_default))
        .corner_radius(CornerRadius::same(6))
        .show(ui, |ui| {
            ScrollArea::horizontal()
                .id_salt(("table_scroll", table_id))
                .show(ui, |ui| {
                    // Header row
                    Frame::new()
                        .fill(rctx.palette.bg_subtle)
                        .inner_margin(Margin::symmetric(0, 0))
                        .show(ui, |ui| {
                            render_table_row_cells(
                                ui,
                                headers,
                                alignments,
                                num_cols,
                                col_width,
                                true,
                                rctx,
                            );
                        });

                    // Body rows
                    for (r_idx, row) in rows.iter().enumerate() {
                        let line_w = (col_width * num_cols as f32).max(ui.available_width());
                        let (sep, _) =
                            ui.allocate_exact_size(Vec2::new(line_w, 1.0), Sense::hover());
                        ui.painter().hline(
                            sep.x_range(),
                            sep.center().y,
                            Stroke::new(1.0, rctx.palette.border_muted),
                        );

                        let row_fill = if r_idx % 2 == 1 {
                            rctx.palette.table_alt_bg
                        } else {
                            rctx.palette.bg_canvas
                        };
                        Frame::new().fill(row_fill).show(ui, |ui| {
                            render_table_row_cells(
                                ui,
                                row,
                                alignments,
                                num_cols,
                                col_width,
                                false,
                                rctx,
                            );
                        });
                    }
                });
        });
}

fn render_table_row_cells(
    ui: &mut Ui,
    cells: &[Vec<Inline>],
    alignments: &[Alignment],
    num_cols: usize,
    col_width: f32,
    is_header: bool,
    rctx: &mut RenderContext<'_>,
) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for c_idx in 0..num_cols {
            let align = match alignments.get(c_idx).copied().unwrap_or(Alignment::None) {
                Alignment::Center => Align::Center,
                Alignment::Right => Align::Max,
                _ => Align::Min,
            };

            ui.allocate_ui_with_layout(
                Vec2::new(col_width, 0.0),
                egui::Layout::top_down(align),
                |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            if let Some(cell_inlines) = cells.get(c_idx) {
                                if cell_inlines.is_empty() {
                                    ui.label("");
                                } else {
                                    render_inline_text(
                                        ui,
                                        cell_inlines,
                                        rctx,
                                        InlineStyle {
                                            font_size: 14.0 * rctx.zoom,
                                            color: rctx.palette.fg_default,
                                            bold: is_header,
                                            italic: false,
                                            strike: false,
                                        },
                                    );
                                }
                            } else {
                                ui.label("");
                            }
                        });
                },
            );

            if c_idx + 1 < num_cols {
                let h = ui.min_rect().height().max(26.0);
                let (sep, _) = ui.allocate_exact_size(Vec2::new(1.0, h), Sense::hover());
                ui.painter().vline(
                    sep.center().x,
                    sep.y_range(),
                    Stroke::new(1.0, rctx.palette.border_muted),
                );
            }
        }
    });
}

fn render_hr(ui: &mut Ui, rctx: &RenderContext<'_>) {
    ui.add_space(6.0 * rctx.zoom);
    let avail = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail, 3.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, rctx.palette.border_muted);
    ui.add_space(6.0 * rctx.zoom);
}

/// Counts total occurrences of `query` across plain text of the markdown source.
pub fn count_search_matches(source: &str, query: &str) -> usize {
    let q = query.trim();
    if q.is_empty() {
        return 0;
    }
    let lower_src = source.to_ascii_lowercase();
    let lower_q = q.to_ascii_lowercase();
    lower_src.match_indices(&lower_q).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse_markdown;
    use crate::sample::WELCOME_README;
    use crate::theme::GitHubPalette;

    #[test]
    fn renders_welcome_readme_without_hanging() {
        let ctx = egui::Context::default();
        crate::app::configure_fonts(&ctx);
        let doc = parse_markdown(WELCOME_README);
        let palette = GitHubPalette::light();
        let mut highlighter = SyntaxHighlighter::new();
        let mut images = ImageCache::default();
        let mut scroll_to_anchor = None;

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut rctx = RenderContext {
                    palette: &palette,
                    highlighter: &mut highlighter,
                    images: &mut images,
                    base_dir: None,
                    zoom: 1.0,
                    search_query: "",
                    scroll_to_anchor: &mut scroll_to_anchor,
                    copied_code_id: None,
                    actions: Vec::new(),
                    block_counter: 0,
                };
                render_document(ui, &doc.blocks, &mut rctx);
            });
        });
    }
}
