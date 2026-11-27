use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId};
use syntect::easy::HighlightLines;
use syntect::highlighting::{FontStyle, Style, Theme, ThemeSet};
use syntect::parsing::SyntaxSet;
use syntect::util::LinesWithEndings;

use crate::theme::GitHubPalette;

pub struct SyntaxHighlighter {
    ps: SyntaxSet,
    ts: ThemeSet,
    cache: HashMap<u64, LayoutJob>,
}

impl Default for SyntaxHighlighter {
    fn default() -> Self {
        Self::new()
    }
}

impl SyntaxHighlighter {
    pub fn new() -> Self {
        Self {
            ps: SyntaxSet::load_defaults_newlines(),
            ts: ThemeSet::load_defaults(),
            cache: HashMap::new(),
        }
    }

    pub fn highlight_job(
        &mut self,
        code: &str,
        lang: &str,
        palette: &GitHubPalette,
        font_size: f32,
        search_query: &str,
    ) -> LayoutJob {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        code.hash(&mut hasher);
        lang.hash(&mut hasher);
        palette.mode.is_dark().hash(&mut hasher);
        font_size.to_bits().hash(&mut hasher);
        search_query.hash(&mut hasher);
        let key = hasher.finish();

        if let Some(job) = self.cache.get(&key) {
            return job.clone();
        }

        // Keep cache bounded
        if self.cache.len() > 256 {
            self.cache.clear();
        }

        let job = self.build_layout_job(code, lang, palette, font_size, search_query);
        self.cache.insert(key, job.clone());
        job
    }

    fn pick_theme(&self, is_dark: bool) -> &Theme {
        if is_dark {
            self.ts
                .themes
                .get("base16-ocean.dark")
                .or_else(|| self.ts.themes.get("Solarized (dark)"))
                .or_else(|| self.ts.themes.values().next())
                .expect("syntect default themes should not be empty")
        } else {
            self.ts
                .themes
                .get("InspiredGitHub")
                .or_else(|| self.ts.themes.get("Solarized (light)"))
                .or_else(|| self.ts.themes.values().next())
                .expect("syntect default themes should not be empty")
        }
    }

    fn build_layout_job(
        &self,
        code: &str,
        lang: &str,
        palette: &GitHubPalette,
        font_size: f32,
        search_query: &str,
    ) -> LayoutJob {
        let mut job = LayoutJob::default();
        job.wrap.max_width = f32::INFINITY; // Code blocks scroll horizontally

        let syntax = if lang.is_empty() {
            self.ps.find_syntax_plain_text()
        } else {
            let normalized = normalize_lang(lang);
            self.ps
                .find_syntax_by_token(normalized)
                .or_else(|| self.ps.find_syntax_by_extension(normalized))
                .unwrap_or_else(|| self.ps.find_syntax_plain_text())
        };

        let theme = self.pick_theme(palette.mode.is_dark());
        let mut h = HighlightLines::new(syntax, theme);
        let font_id = FontId::new(font_size, FontFamily::Monospace);

        let query_lower = search_query.trim().to_ascii_lowercase();

        for line in LinesWithEndings::from(code) {
            let ranges = h
                .highlight_line(line, &self.ps)
                .unwrap_or_else(|_| vec![(Style::default(), line)]);

            for (style, text) in ranges {
                let mut fg = Color32::from_rgb(
                    style.foreground.r,
                    style.foreground.g,
                    style.foreground.b,
                );
                if fg == Color32::BLACK && palette.mode.is_dark() {
                    fg = palette.fg_default;
                }

                let italics = style.font_style.contains(FontStyle::ITALIC);
                let underline = if style.font_style.contains(FontStyle::UNDERLINE) {
                    egui::Stroke::new(1.0, fg)
                } else {
                    egui::Stroke::NONE
                };

                if query_lower.is_empty() {
                    job.append(
                        text,
                        0.0,
                        TextFormat {
                            font_id: font_id.clone(),
                            color: fg,
                            italics,
                            underline,
                            ..Default::default()
                        },
                    );
                } else {
                    append_with_search_highlight(
                        &mut job,
                        text,
                        &query_lower,
                        TextFormat {
                            font_id: font_id.clone(),
                            color: fg,
                            italics,
                            underline,
                            ..Default::default()
                        },
                        palette,
                    );
                }
            }
        }

        if job.is_empty() {
            job.append(
                "",
                0.0,
                TextFormat {
                    font_id,
                    color: palette.fg_default,
                    ..Default::default()
                },
            );
        }

        job
    }
}

fn append_with_search_highlight(
    job: &mut LayoutJob,
    text: &str,
    query_lower: &str,
    base_fmt: TextFormat,
    palette: &GitHubPalette,
) {
    let lower = text.to_ascii_lowercase();
    let mut cursor = 0;
    while let Some(pos) = lower[cursor..].find(query_lower) {
        let start = cursor + pos;
        let end = start + query_lower.len();
        if start > cursor {
            job.append(&text[cursor..start], 0.0, base_fmt.clone());
        }
        let mut hi_fmt = base_fmt.clone();
        hi_fmt.background = palette.search_highlight_bg;
        hi_fmt.color = palette.search_highlight_fg;
        job.append(&text[start..end], 0.0, hi_fmt);
        cursor = end;
    }
    if cursor < text.len() {
        job.append(&text[cursor..], 0.0, base_fmt);
    }
}

fn normalize_lang(lang: &str) -> &str {
    match lang.to_ascii_lowercase().as_str() {
        "rs" => "rust",
        "ts" | "tsx" => "js",
        "js" | "jsx" | "mjs" => "js",
        "py" => "python",
        "sh" | "zsh" | "shell" => "bash",
        "yml" => "yaml",
        "md" => "markdown",
        "dockerfile" => "sh",
        "toml" => "ini",
        _ => lang,
    }
}
