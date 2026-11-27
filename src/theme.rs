use egui::{Color32, Stroke, Visuals};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }

    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GitHubPalette {
    pub mode: ThemeMode,
    pub bg_app: Color32,
    pub bg_canvas: Color32,
    pub bg_subtle: Color32,
    pub bg_inset: Color32,
    pub border_default: Color32,
    pub border_muted: Color32,
    pub fg_default: Color32,
    pub fg_muted: Color32,
    pub accent_fg: Color32,
    pub accent_subtle: Color32,
    pub inline_code_bg: Color32,
    pub code_block_bg: Color32,
    pub blockquote_border: Color32,
    pub table_alt_bg: Color32,
    pub search_highlight_bg: Color32,
    pub search_highlight_fg: Color32,
    pub alert_note: Color32,
    pub alert_tip: Color32,
    pub alert_important: Color32,
    pub alert_warning: Color32,
    pub alert_caution: Color32,
    pub btn_primary_bg: Color32,
    pub btn_primary_fg: Color32,
}

impl GitHubPalette {
    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self::light(),
            ThemeMode::Dark => Self::dark(),
        }
    }

    pub fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            bg_app: Color32::from_rgb(246, 248, 250),          // #f6f8fa
            bg_canvas: Color32::from_rgb(255, 255, 255),       // #ffffff
            bg_subtle: Color32::from_rgb(246, 248, 250),       // #f6f8fa
            bg_inset: Color32::from_rgb(239, 242, 245),        // #eff2f5
            border_default: Color32::from_rgb(208, 215, 222),  // #d0d7de
            border_muted: Color32::from_rgb(216, 222, 228),    // #d8dee4
            fg_default: Color32::from_rgb(31, 35, 40),         // #1f2328
            fg_muted: Color32::from_rgb(99, 108, 118),         // #636c76
            accent_fg: Color32::from_rgb(9, 105, 218),         // #0969da
            accent_subtle: Color32::from_rgba_premultiplied(9, 105, 218, 24),
            inline_code_bg: Color32::from_rgba_unmultiplied(175, 184, 193, 56),
            code_block_bg: Color32::from_rgb(246, 248, 250),   // #f6f8fa
            blockquote_border: Color32::from_rgb(208, 215, 222),
            table_alt_bg: Color32::from_rgb(246, 248, 250),
            search_highlight_bg: Color32::from_rgb(255, 248, 197),
            search_highlight_fg: Color32::from_rgb(31, 35, 40),
            alert_note: Color32::from_rgb(9, 105, 218),        // #0969da
            alert_tip: Color32::from_rgb(26, 127, 55),         // #1a7f37
            alert_important: Color32::from_rgb(130, 80, 223),  // #8250df
            alert_warning: Color32::from_rgb(154, 103, 0),     // #9a6700
            alert_caution: Color32::from_rgb(207, 34, 46),     // #cf222e
            btn_primary_bg: Color32::from_rgb(31, 136, 61),    // #1f883d
            btn_primary_fg: Color32::WHITE,
        }
    }

    pub fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            bg_app: Color32::from_rgb(1, 4, 9),                // #010409
            bg_canvas: Color32::from_rgb(13, 17, 23),          // #0d1117
            bg_subtle: Color32::from_rgb(22, 27, 34),          // #161b22
            bg_inset: Color32::from_rgb(1, 4, 9),              // #010409
            border_default: Color32::from_rgb(48, 54, 61),     // #30363d
            border_muted: Color32::from_rgb(33, 38, 45),       // #21262d
            fg_default: Color32::from_rgb(230, 237, 243),      // #e6edf3
            fg_muted: Color32::from_rgb(139, 148, 158),        // #8b949e
            accent_fg: Color32::from_rgb(68, 147, 248),        // #4493f8
            accent_subtle: Color32::from_rgba_premultiplied(56, 139, 253, 35),
            inline_code_bg: Color32::from_rgba_unmultiplied(110, 118, 129, 90),
            code_block_bg: Color32::from_rgb(22, 27, 34),      // #161b22
            blockquote_border: Color32::from_rgb(61, 68, 77),  // #3d444d
            table_alt_bg: Color32::from_rgb(22, 27, 34),       // #161b22
            search_highlight_bg: Color32::from_rgb(187, 128, 9),
            search_highlight_fg: Color32::WHITE,
            alert_note: Color32::from_rgb(68, 147, 248),       // #4493f8
            alert_tip: Color32::from_rgb(63, 185, 80),         // #3fb950
            alert_important: Color32::from_rgb(171, 125, 248), // #ab7df8
            alert_warning: Color32::from_rgb(210, 153, 34),    // #d29922
            alert_caution: Color32::from_rgb(248, 81, 73),     // #f85149
            btn_primary_bg: Color32::from_rgb(35, 134, 54),    // #238636
            btn_primary_fg: Color32::WHITE,
        }
    }

    pub fn apply_to_ctx(&self, ctx: &egui::Context) {
        let mut visuals = match self.mode {
            ThemeMode::Light => Visuals::light(),
            ThemeMode::Dark => Visuals::dark(),
        };

        visuals.panel_fill = self.bg_canvas;
        visuals.window_fill = self.bg_subtle;
        visuals.extreme_bg_color = self.bg_inset;
        visuals.faint_bg_color = self.bg_subtle;
        visuals.code_bg_color = self.inline_code_bg;
        visuals.hyperlink_color = self.accent_fg;
        visuals.override_text_color = Some(self.fg_default);
        visuals.window_stroke = Stroke::new(1.0, self.border_default);

        visuals.widgets.noninteractive.bg_fill = self.bg_subtle;
        visuals.widgets.noninteractive.weak_bg_fill = self.bg_subtle;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border_default);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.fg_default);

        visuals.widgets.inactive.bg_fill = self.bg_subtle;
        visuals.widgets.inactive.weak_bg_fill = self.bg_subtle;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.border_default);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.fg_default);

        visuals.widgets.hovered.bg_fill = self.bg_inset;
        visuals.widgets.hovered.weak_bg_fill = self.bg_inset;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent_fg);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.fg_default);

        visuals.widgets.active.bg_fill = self.accent_subtle;
        visuals.widgets.active.weak_bg_fill = self.accent_subtle;
        visuals.widgets.active.bg_stroke = Stroke::new(1.5, self.accent_fg);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.fg_default);

        visuals.selection.bg_fill = self.accent_subtle;
        visuals.selection.stroke = Stroke::new(1.0, self.accent_fg);

        ctx.set_visuals(visuals);
    }
}
