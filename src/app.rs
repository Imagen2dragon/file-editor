use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use egui::{
    Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, IconData,
    Id, Key, KeyboardShortcut, Margin, Modifiers, RichText, ScrollArea, Sense, Stroke, TextEdit,
    Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId,
};

use crate::export::render_github_html;
use crate::highlighter::SyntaxHighlighter;
use crate::renderer::{RenderAction, RenderContext, count_search_matches, render_document};
use crate::tab::{DocumentTab, FolderNode, PendingAction, SidebarTab, ViewMode, WindowState};
use crate::theme::{GitHubPalette, ThemeMode};

pub fn load_app_icon() -> Option<IconData> {
    let bytes = include_bytes!("../assets/logo.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

pub struct AppCore {
    windows: Vec<WindowState>,
    next_id: u64,
    theme_mode: ThemeMode,
    recent_files: Vec<PathBuf>,
    highlighter: SyntaxHighlighter,
    app_icon: Option<Arc<IconData>>,
}

impl AppCore {
    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn find_window_mut(&mut self, win_id: u64) -> Option<&mut WindowState> {
        self.windows.iter_mut().find(|w| w.id == win_id)
    }

    fn push_recent(&mut self, path: PathBuf) {
        self.recent_files.retain(|p| p != &path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(12);
        save_recent_files(&self.recent_files);
    }

    fn open_paths_in_window(&mut self, win_id: u64, paths: &[PathBuf]) {
        let mut opened_tabs = Vec::new();
        let mut errors = Vec::new();
        let mut existing_match: Option<usize> = None;
        let mut workspace_dirs: Vec<PathBuf> = Vec::new();
        let mut expanded_paths: Vec<PathBuf> = Vec::new();

        for p in paths {
            if p.is_dir() {
                let abs_dir = fs::canonicalize(p).unwrap_or_else(|_| p.clone());
                let readme = abs_dir.join("README.md");
                if readme.is_file() {
                    expanded_paths.push(readme);
                }
                workspace_dirs.push(abs_dir);
            } else {
                expanded_paths.push(p.clone());
            }
        }

        for p in &expanded_paths {
            let abs = fs::canonicalize(p).unwrap_or_else(|_| p.clone());
            // Check if already open in this window
            if let Some(win) = self.windows.iter().find(|w| w.id == win_id) {
                if let Some(idx) = win
                    .tabs
                    .iter()
                    .position(|t| t.current_path.as_ref() == Some(&abs))
                {
                    existing_match = Some(idx);
                    continue;
                }
            }

            let tab_id = self.alloc_id();
            match DocumentTab::from_file(tab_id, p) {
                Ok(tab) => {
                    if let Some(path) = tab.current_path.clone() {
                        self.push_recent(path);
                    }
                    opened_tabs.push(tab);
                }
                Err(err) => {
                    errors.push(format!("{}: {err}", p.display()));
                }
            }
        }

        if let Some(win) = self.find_window_mut(win_id) {
            if let Some(dir) = workspace_dirs.into_iter().last() {
                let name = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| dir.to_string_lossy().to_string());
                win.set_workspace(dir);
                win.set_toast(format!("Opened folder {name}"));
            }

            if !opened_tabs.is_empty() {
                // If only the initial untouched demo/untitled tab exists and isn't dirty, replace it?
                // Keep welcome demo if user didn't replace, or replace clean Untitled tab.
                let replace_clean_untitled = win.tabs.len() == 1
                    && win.tabs[0].current_path.is_none()
                    && !win.tabs[0].is_dirty()
                    && win.tabs[0].title() == "Untitled.md"
                    && win.tabs[0].source.starts_with("# New Document");

                let count = opened_tabs.len();
                if replace_clean_untitled {
                    win.tabs = opened_tabs;
                    win.active_tab = 0;
                } else {
                    let first_new = win.tabs.len();
                    win.tabs.extend(opened_tabs);
                    win.active_tab = first_new;
                }
                win.images.clear();
                if count == 1 {
                    let name = win.active().title();
                    win.set_toast(format!("Opened {name}"));
                } else {
                    win.set_toast(format!("Opened {count} files"));
                }
            } else if let Some(idx) = existing_match {
                win.active_tab = idx;
                let name = win.active().title();
                win.set_toast(format!("Switched to {name}"));
            }

            if !errors.is_empty() {
                win.set_toast(format!("Failed to open: {}", errors.join("; ")));
            }
        }
    }

    fn spawn_new_window(&mut self, tabs: Vec<DocumentTab>, view_mode: ViewMode) -> u64 {
        let win_id = self.alloc_id();
        let win = WindowState::new(win_id, false, tabs, view_mode);
        self.windows.push(win);
        win_id
    }

    fn visible_window_count(&self) -> usize {
        self.windows.iter().filter(|w| !w.hidden_root).count()
    }
}

pub struct GhmdApp {
    core: Arc<Mutex<AppCore>>,
    root_win_id: u64,
}

impl GhmdApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_paths: Vec<PathBuf>) -> Self {
        configure_fonts(&cc.egui_ctx);

        let recent_files = load_recent_files();
        let app_icon = load_app_icon().map(Arc::new);
        let saved_theme = load_theme_pref();

        let mut core = AppCore {
            windows: Vec::new(),
            next_id: 1,
            theme_mode: saved_theme,
            recent_files,
            highlighter: SyntaxHighlighter::new(),
            app_icon,
        };

        let mut initial_tabs = Vec::new();
        let mut initial_folder: Option<PathBuf> = None;
        for p in &initial_paths {
            if p.is_dir() {
                let abs = fs::canonicalize(p).unwrap_or_else(|_| p.clone());
                let readme = abs.join("README.md");
                if readme.is_file() {
                    let tab_id = core.alloc_id();
                    if let Ok(tab) = DocumentTab::from_file(tab_id, &readme) {
                        if let Some(r_abs) = tab.current_path.clone() {
                            core.push_recent(r_abs);
                        }
                        initial_tabs.push(tab);
                    }
                }
                initial_folder = Some(abs);
            } else {
                let tab_id = core.alloc_id();
                if let Ok(tab) = DocumentTab::from_file(tab_id, p) {
                    if let Some(abs) = tab.current_path.clone() {
                        core.push_recent(abs);
                    }
                    initial_tabs.push(tab);
                }
            }
        }
        if initial_tabs.is_empty() {
            let tab_id = core.alloc_id();
            initial_tabs.push(DocumentTab::new_welcome(tab_id));
        }

        let root_win_id = core.alloc_id();
        let mut root_win = WindowState::new(root_win_id, true, initial_tabs, ViewMode::Reader);
        if let Some(dir) = initial_folder {
            root_win.set_workspace(dir);
        }
        core.windows.push(root_win);

        Self {
            core: Arc::new(Mutex::new(core)),
            root_win_id,
        }
    }
}

impl eframe::App for GhmdApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 1. Render root window if not hidden
        let root_hidden = {
            let guard = self.core.lock().expect("AppCore lock");
            guard
                .windows
                .iter()
                .find(|w| w.id == self.root_win_id)
                .map(|w| w.hidden_root)
                .unwrap_or(true)
        };

        if !root_hidden {
            render_window_ui(&self.core, self.root_win_id, ctx);
        }

        // 2. Snapshot secondary windows and spawn deferred viewports
        let (secondary, app_icon, visible_count) = {
            let guard = self.core.lock().expect("AppCore lock");
            let sec: Vec<(u64, ViewportId, String)> = guard
                .windows
                .iter()
                .filter(|w| !w.is_root)
                .map(|w| {
                    let tab = w.active();
                    let title = if tab.is_dirty() {
                        format!("{}* — GHMD", tab.title())
                    } else {
                        format!("{} — GHMD", tab.title())
                    };
                    (w.id, w.viewport_id, title)
                })
                .collect();
            (sec, guard.app_icon.clone(), guard.visible_window_count())
        };

        if visible_count == 0 {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        for (win_id, vp_id, title) in secondary {
            let mut builder = ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([1180.0, 780.0])
                .with_min_inner_size([720.0, 500.0])
                .with_drag_and_drop(true);
            if let Some(icon) = app_icon.clone() {
                builder = builder.with_icon(icon);
            }

            let core_clone = Arc::clone(&self.core);
            ctx.show_viewport_deferred(vp_id, builder, move |vp_ctx, _class| {
                render_window_ui(&core_clone, win_id, vp_ctx);
            });
        }
    }
}

enum DeferredUiCommand {
    OpenFilesDialog { in_new_window: bool },
    OpenFolderDialog,
    ExportHtml,
    SaveActive,
    SaveActiveAs,
    SaveAllAndExecute(PendingAction),
    OpenNewWindow,
    MoveTabToNewWindow(usize),
    DuplicateTab(usize),
    InsertSnippet(String),
}

fn render_window_ui(core: &Arc<Mutex<AppCore>>, win_id: u64, ctx: &egui::Context) {
    // Configure fonts & read theme once per window context
    let (theme_mode, should_apply_theme, need_fonts) = {
        let mut guard = core.lock().expect("AppCore lock");
        let mode = guard.theme_mode;
        let Some(win) = guard.find_window_mut(win_id) else {
            return;
        };
        let need_fonts = !win.fonts_configured;
        if need_fonts {
            win.fonts_configured = true;
        }
        if win.logo_texture.is_none() {
            win.logo_texture = load_logo_texture(ctx);
        }
        let apply = win.theme_applied_dark != Some(mode.is_dark());
        if apply {
            win.theme_applied_dark = Some(mode.is_dark());
        }
        (mode, apply, need_fonts)
    };

    if need_fonts {
        configure_fonts(ctx);
    }

    let palette = GitHubPalette::from_mode(theme_mode);
    if should_apply_theme {
        palette.apply_to_ctx(ctx);
    }

    // Handle dropped files on this window
    let dropped_paths: Vec<PathBuf> = ctx.input(|i| {
        i.raw.dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect()
    });
    if !dropped_paths.is_empty() {
        let mut guard = core.lock().expect("AppCore lock");
        guard.open_paths_in_window(win_id, &dropped_paths);
    }

    // Handle OS window close button
    if ctx.input(|i| i.viewport().close_requested()) {
        let mut guard = core.lock().expect("AppCore lock");
        if let Some(win) = guard.find_window_mut(win_id) {
            if win.has_dirty_tabs() && !win.allow_close {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                win.pending_action = Some(PendingAction::CloseWindow);
            } else {
                win.allow_close = true;
            }
        }
    }

    // Check if window should close now
    let closing_now = {
        let guard = core.lock().expect("AppCore lock");
        guard
            .windows
            .iter()
            .find(|w| w.id == win_id)
            .map(|w| w.allow_close)
            .unwrap_or(false)
    };
    if closing_now {
        let mut guard = core.lock().expect("AppCore lock");
        let is_root = guard
            .windows
            .iter()
            .find(|w| w.id == win_id)
            .map(|w| w.is_root)
            .unwrap_or(false);

        if is_root {
            let other_windows = guard.windows.iter().any(|w| !w.is_root);
            if other_windows {
                if let Some(win) = guard.find_window_mut(win_id) {
                    win.hidden_root = true;
                    win.allow_close = false;
                }
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            } else {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        } else {
            guard.windows.retain(|w| w.id != win_id);
            let remaining_visible = guard.visible_window_count();
            ctx.send_viewport_cmd(ViewportCommand::Close);
            if remaining_visible == 0 {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            } else {
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        }
        return;
    }

    // Collect deferred commands so we never hold Mutex during file dialogs
    let mut deferred_cmds: Vec<DeferredUiCommand> = Vec::new();
    let mut render_actions: Vec<RenderAction> = Vec::new();

    // Shortcuts & main UI pass inside Mutex lock
    {
        let mut guard = core.lock().expect("AppCore lock");

        let AppCore {
            windows,
            next_id,
            theme_mode,
            recent_files,
            highlighter,
            ..
        } = &mut *guard;

        let total_windows = windows.iter().filter(|w| !w.hidden_root).count();
        let Some(win) = windows.iter_mut().find(|w| w.id == win_id) else {
            return;
        };

        // Update OS window title only when changed to avoid redundant viewport repaints
        {
            let tab = win.active();
            let title = if tab.is_dirty() {
                format!("{}* — GHMD", tab.title())
            } else {
                format!("{} — GHMD", tab.title())
            };
            if win.last_title != title {
                win.last_title = title.clone();
                ctx.send_viewport_cmd(ViewportCommand::Title(title));
            }
        }

        // Poll external file modifications for auto-reload
        poll_auto_reload(ctx, win);

        // Keyboard shortcuts
        handle_window_shortcuts(ctx, win, next_id, total_windows, &mut deferred_cmds);

        // 1. Browser-style Tab Bar at top
        render_tab_bar(
            ctx,
            win,
            next_id,
            &palette,
            total_windows,
            &mut deferred_cmds,
        );

        // 2. Action Toolbar
        render_toolbar(
            ctx,
            win,
            next_id,
            theme_mode,
            recent_files,
            &palette,
            &mut deferred_cmds,
        );

        // 3. Find & Replace bar
        render_find_bar(ctx, win, &palette);

        // 4. Status bar
        render_status_bar(ctx, win, total_windows, &palette);

        // 5. Left Sidebar (Outline / Files)
        render_sidebar_panel(
            ctx,
            win,
            next_id,
            recent_files,
            &palette,
            &mut deferred_cmds,
        );

        // 6. Split editor left pane
        if win.view_mode == ViewMode::Split {
            let max_w = (ctx.screen_rect().width() * 0.65).max(320.0);
            egui::SidePanel::left(Id::new(("split_editor_panel", win.id)))
                .resizable(true)
                .default_width((ctx.screen_rect().width() * 0.42).clamp(320.0, 620.0))
                .min_width(260.0)
                .max_width(max_w)
                .frame(
                    Frame::new()
                        .fill(palette.bg_canvas)
                        .stroke(Stroke::new(1.0, palette.border_default)),
                )
                .show(ctx, |ui| {
                    ui.set_max_width(ui.available_width());
                    render_editor_pane(ui, win, &palette, &mut deferred_cmds);
                });
        }

        // 7. Central Panel
        egui::CentralPanel::default()
            .frame(Frame::new().fill(palette.bg_app))
            .show(ctx, |ui| match win.view_mode {
                ViewMode::Reader => {
                    render_actions = render_readme_preview(ui, win, highlighter, &palette, true);
                }
                ViewMode::Split => {
                    render_actions = render_readme_preview(ui, win, highlighter, &palette, false);
                }
                ViewMode::Write => {
                    Frame::new()
                        .fill(palette.bg_canvas)
                        .inner_margin(Margin::symmetric(8, 8))
                        .show(ui, |ui| {
                            render_editor_pane(ui, win, &palette, &mut deferred_cmds);
                        });
                }
            });

        // 8. Unsaved-changes modal, Shortcuts modal, and Drag-and-Drop overlay
        render_pending_modal(ctx, win, next_id, total_windows, &mut deferred_cmds);
        render_shortcuts_modal(ctx, win, &palette);
        render_drop_overlay(ctx, &palette);
    }

    // Apply render actions (link clicks, code copy, task toggle, local .md links)
    if !render_actions.is_empty() {
        apply_render_actions(core, win_id, ctx, render_actions);
    }

    // Execute deferred commands outside the Mutex lock (safe for native file dialogs & spawning windows)
    for cmd in deferred_cmds {
        match cmd {
            DeferredUiCommand::OpenFilesDialog { in_new_window } => {
                if let Some(paths) = rfd::FileDialog::new()
                    .add_filter("Markdown", &["md", "markdown", "mdown", "mkd", "txt"])
                    .pick_files()
                {
                    if !paths.is_empty() {
                        let mut guard = core.lock().expect("AppCore lock");
                        if in_new_window {
                            let new_id = guard.spawn_new_window(Vec::new(), ViewMode::Reader);
                            guard.open_paths_in_window(new_id, &paths);
                            ctx.request_repaint_of(ViewportId::ROOT);
                        } else {
                            guard.open_paths_in_window(win_id, &paths);
                        }
                    }
                }
            }
            DeferredUiCommand::OpenFolderDialog => {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    let mut guard = core.lock().expect("AppCore lock");
                    guard.open_paths_in_window(win_id, &[folder]);
                }
            }
            DeferredUiCommand::ExportHtml => {
                let (title, source, dark) = {
                    let guard = core.lock().expect("AppCore lock");
                    let Some(win) = guard.windows.iter().find(|w| w.id == win_id) else {
                        continue;
                    };
                    (
                        win.active().title(),
                        win.active().source.clone(),
                        guard.theme_mode.is_dark(),
                    )
                };
                let default_html = format!("{}.html", title.trim_end_matches(".md"));
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name(&default_html)
                    .add_filter("HTML Document", &["html", "htm"])
                    .save_file()
                {
                    let html = render_github_html(&title, &source, dark);
                    let mut guard = core.lock().expect("AppCore lock");
                    if let Some(win) = guard.find_window_mut(win_id) {
                        match fs::write(&path, html) {
                            Ok(_) => {
                                let name = path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_else(|| "export.html".to_string());
                                win.set_toast(format!("Exported {name}"));
                            }
                            Err(err) => win.set_toast(format!("Export failed: {err}")),
                        }
                    }
                }
            }
            DeferredUiCommand::SaveActive => {
                let mut guard = core.lock().expect("AppCore lock");
                let Some(win) = guard.find_window_mut(win_id) else {
                    continue;
                };
                // If active tab has path, save directly under lock; otherwise drop lock for Save As dialog
                let has_path = win.active().current_path.is_some();
                if has_path {
                    match win.active_mut().save() {
                        Ok(Some(_)) => {
                            let name = win.active().title();
                            win.set_toast(format!("Saved {name}"));
                        }
                        Ok(None) => {}
                        Err(err) => win.set_toast(format!("Save failed: {err}")),
                    }
                } else {
                    let source = win.active().source.clone();
                    drop(guard);
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("README.md")
                        .add_filter("Markdown", &["md", "markdown", "txt"])
                        .save_file()
                    {
                        if let Err(err) = fs::write(&path, &source) {
                            let mut guard = core.lock().expect("AppCore lock");
                            if let Some(win) = guard.find_window_mut(win_id) {
                                win.set_toast(format!("Save failed: {err}"));
                            }
                        } else {
                            let abs = fs::canonicalize(&path).unwrap_or(path);
                            let mut guard = core.lock().expect("AppCore lock");
                            guard.push_recent(abs.clone());
                            if let Some(win) = guard.find_window_mut(win_id) {
                                let tab = win.active_mut();
                                tab.current_path = Some(abs);
                                tab.saved_source = source;
                                let name = tab.title();
                                win.set_toast(format!("Saved {name}"));
                            }
                        }
                    }
                }
            }
            DeferredUiCommand::SaveActiveAs => {
                let (default_name, source) = {
                    let guard = core.lock().expect("AppCore lock");
                    let Some(win) = guard.windows.iter().find(|w| w.id == win_id) else {
                        continue;
                    };
                    (win.active().title(), win.active().source.clone())
                };
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name(&default_name)
                    .add_filter("Markdown", &["md", "markdown", "txt"])
                    .save_file()
                {
                    if let Err(err) = fs::write(&path, &source) {
                        let mut guard = core.lock().expect("AppCore lock");
                        if let Some(win) = guard.find_window_mut(win_id) {
                            win.set_toast(format!("Save failed: {err}"));
                        }
                    } else {
                        let abs = fs::canonicalize(&path).unwrap_or(path);
                        let mut guard = core.lock().expect("AppCore lock");
                        guard.push_recent(abs.clone());
                        if let Some(win) = guard.find_window_mut(win_id) {
                            let tab = win.active_mut();
                            tab.current_path = Some(abs);
                            tab.saved_source = source;
                            let name = tab.title();
                            win.set_toast(format!("Saved {name}"));
                        }
                    }
                }
            }
            DeferredUiCommand::SaveAllAndExecute(action) => {
                let mut guard = core.lock().expect("AppCore lock");
                let mut saved_paths = Vec::new();
                let mut all_ok = true;

                if let Some(win) = guard.find_window_mut(win_id) {
                    match &action {
                        PendingAction::CloseTab(idx) | PendingAction::ReloadTab(idx) => {
                            let idx = *idx;
                            if let Some(tab) = win.tabs.get_mut(idx) {
                                match tab.save() {
                                    Ok(Some(p)) => saved_paths.push(p),
                                    Ok(None) => all_ok = false,
                                    Err(err) => {
                                        win.set_toast(format!("Save failed: {err}"));
                                        all_ok = false;
                                    }
                                }
                            }
                        }
                        PendingAction::CloseWindow => {
                            for tab in &mut win.tabs {
                                if tab.is_dirty() {
                                    match tab.save() {
                                        Ok(Some(p)) => saved_paths.push(p),
                                        Ok(None) => {
                                            all_ok = false;
                                            break;
                                        }
                                        Err(err) => {
                                            win.set_toast(format!("Save failed: {err}"));
                                            all_ok = false;
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                for p in saved_paths {
                    guard.push_recent(p);
                }

                if all_ok {
                    let total_windows = guard.windows.iter().filter(|w| !w.hidden_root).count();
                    let AppCore {
                        windows, next_id, ..
                    } = &mut *guard;
                    if let Some(win) = windows.iter_mut().find(|w| w.id == win_id) {
                        win.pending_action = None;
                        perform_pending_action(win, action, next_id, total_windows);
                    }
                }
            }
            DeferredUiCommand::OpenNewWindow => {
                let mut guard = core.lock().expect("AppCore lock");
                let tab_id = guard.alloc_id();
                let tab = DocumentTab::new_empty(tab_id);
                guard.spawn_new_window(vec![tab], ViewMode::Split);
                ctx.request_repaint_of(ViewportId::ROOT);
            }
            DeferredUiCommand::MoveTabToNewWindow(idx) => {
                let mut guard = core.lock().expect("AppCore lock");
                let can_move = guard
                    .windows
                    .iter()
                    .find(|w| w.id == win_id)
                    .is_some_and(|w| w.tabs.len() > 1 && idx < w.tabs.len());
                if can_move {
                    let view_mode;
                    let moved_tab;
                    {
                        let win = guard.find_window_mut(win_id).unwrap();
                        view_mode = win.view_mode;
                        moved_tab = win.tabs.remove(idx);
                        if win.active_tab >= win.tabs.len() {
                            win.active_tab = win.tabs.len() - 1;
                        }
                    }
                    guard.spawn_new_window(vec![moved_tab], view_mode);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
            }
            DeferredUiCommand::DuplicateTab(idx) => {
                let mut guard = core.lock().expect("AppCore lock");
                let new_id = guard.alloc_id();
                if let Some(win) = guard.find_window_mut(win_id) {
                    if let Some(src) = win.tabs.get(idx) {
                        let dup = DocumentTab {
                            id: new_id,
                            current_path: src.current_path.clone(),
                            source: src.source.clone(),
                            saved_source: src.saved_source.clone(),
                            parsed: src.parsed.clone(),
                            scroll_to_anchor: None,
                            last_modified: src.last_modified,
                        };
                        win.tabs.insert(idx + 1, dup);
                        win.active_tab = idx + 1;
                    }
                }
            }
            DeferredUiCommand::InsertSnippet(snippet) => {
                let mut guard = core.lock().expect("AppCore lock");
                if let Some(win) = guard.find_window_mut(win_id) {
                    insert_snippet_into_active(ctx, win, &snippet);
                }
            }
        }
    }
}

fn poll_auto_reload(ctx: &egui::Context, win: &mut WindowState) {
    if !win.auto_reload {
        return;
    }
    if win.active().current_path.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }
    if win.last_watch_check.elapsed().as_secs_f32() < 1.0 {
        return;
    }
    win.last_watch_check = Instant::now();

    let idx = win.active_tab.min(win.tabs.len().saturating_sub(1));
    let Some(tab) = win.tabs.get_mut(idx) else {
        return;
    };
    if tab.is_dirty() {
        return;
    }
    let Some(path) = tab.current_path.clone() else {
        return;
    };
    let Ok(meta) = fs::metadata(&path) else {
        return;
    };
    let Ok(modified) = meta.modified() else {
        return;
    };
    if tab.last_modified.is_some_and(|prev| modified > prev) {
        let id = tab.id;
        if let Ok(reloaded) = DocumentTab::from_file(id, &path) {
            let name = reloaded.title();
            *tab = reloaded;
            win.images.clear();
            win.set_toast(format!("Auto-reloaded {name}"));
        }
    }
}

fn handle_window_shortcuts(
    ctx: &egui::Context,
    win: &mut WindowState,
    next_id: &mut u64,
    total_windows: usize,
    deferred_cmds: &mut Vec<DeferredUiCommand>,
) {
    let open_sc = KeyboardShortcut::new(Modifiers::CTRL, Key::O);
    let open_folder_sc = KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::O);
    let save_sc = KeyboardShortcut::new(Modifiers::CTRL, Key::S);
    let save_as_sc = KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::S);
    let export_sc = KeyboardShortcut::new(Modifiers::CTRL, Key::E);
    let new_tab_sc = KeyboardShortcut::new(Modifiers::CTRL, Key::T);
    let reopen_tab_sc = KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::T);
    let new_file_sc = KeyboardShortcut::new(Modifiers::CTRL, Key::N);
    let new_win_sc = KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::N);
    let close_tab_sc = KeyboardShortcut::new(Modifiers::CTRL, Key::W);
    let find_sc = KeyboardShortcut::new(Modifiers::CTRL, Key::F);
    let replace_sc = KeyboardShortcut::new(Modifiers::CTRL, Key::H);
    let reload_sc = KeyboardShortcut::new(Modifiers::CTRL, Key::R);

    if ctx.input_mut(|i| i.consume_shortcut(&new_win_sc)) {
        deferred_cmds.push(DeferredUiCommand::OpenNewWindow);
    } else if ctx.input_mut(|i| i.consume_shortcut(&reopen_tab_sc)) {
        reopen_last_closed_tab(win);
    } else if ctx.input_mut(|i| i.consume_shortcut(&open_folder_sc)) {
        deferred_cmds.push(DeferredUiCommand::OpenFolderDialog);
    } else if ctx.input_mut(|i| i.consume_shortcut(&save_as_sc)) {
        deferred_cmds.push(DeferredUiCommand::SaveActiveAs);
    } else if ctx.input_mut(|i| i.consume_shortcut(&save_sc)) {
        deferred_cmds.push(DeferredUiCommand::SaveActive);
    } else if ctx.input_mut(|i| i.consume_shortcut(&export_sc)) {
        deferred_cmds.push(DeferredUiCommand::ExportHtml);
    } else if ctx.input_mut(|i| i.consume_shortcut(&open_sc)) {
        deferred_cmds.push(DeferredUiCommand::OpenFilesDialog {
            in_new_window: false,
        });
    } else if ctx.input_mut(|i| i.consume_shortcut(&new_tab_sc) || i.consume_shortcut(&new_file_sc))
    {
        let id = *next_id;
        *next_id += 1;
        win.tabs.push(DocumentTab::new_empty(id));
        win.active_tab = win.tabs.len() - 1;
        win.view_mode = ViewMode::Split;
    } else if ctx.input_mut(|i| i.consume_shortcut(&close_tab_sc)) {
        request_close_tab(win, win.active_tab, next_id, total_windows);
    } else if ctx.input_mut(|i| i.consume_shortcut(&replace_sc)) {
        win.show_find = true;
        win.show_replace = true;
        win.focus_find_input = true;
    } else if ctx.input_mut(|i| i.consume_shortcut(&find_sc)) {
        win.show_find = true;
        win.focus_find_input = true;
    } else if ctx.input_mut(|i| i.consume_shortcut(&reload_sc)) {
        let idx = win.active_tab;
        if win.tabs[idx].current_path.is_some() {
            if win.tabs[idx].is_dirty() {
                win.pending_action = Some(PendingAction::ReloadTab(idx));
            } else {
                perform_pending_action(win, PendingAction::ReloadTab(idx), next_id, total_windows);
            }
        }
    }

    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::F1) {
            win.show_help = !win.show_help;
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            if win.show_help {
                win.show_help = false;
            } else if win.show_find {
                win.show_find = false;
                win.show_replace = false;
                win.search_query.clear();
            }
        }
        if i.consume_key(Modifiers::CTRL, Key::Num1) {
            win.view_mode = ViewMode::Reader;
        }
        if i.consume_key(Modifiers::CTRL, Key::Num2) {
            win.view_mode = ViewMode::Split;
        }
        if i.consume_key(Modifiers::CTRL, Key::Num3) {
            win.view_mode = ViewMode::Write;
        }
        if i.consume_key(Modifiers::CTRL, Key::Equals) || i.consume_key(Modifiers::CTRL, Key::Plus)
        {
            win.zoom = (win.zoom + 0.1).min(1.8);
        }
        if i.consume_key(Modifiers::CTRL, Key::Minus) {
            win.zoom = (win.zoom - 0.1).max(0.7);
        }
        if i.consume_key(Modifiers::CTRL, Key::Num0) {
            win.zoom = 1.0;
        }
        if i.consume_key(Modifiers::CTRL, Key::Tab) && !win.tabs.is_empty() {
            win.active_tab = (win.active_tab + 1) % win.tabs.len();
        }
    });
}

fn request_close_tab(
    win: &mut WindowState,
    idx: usize,
    next_id: &mut u64,
    total_windows: usize,
) {
    if idx >= win.tabs.len() {
        return;
    }
    if win.tabs[idx].is_dirty() {
        win.pending_action = Some(PendingAction::CloseTab(idx));
    } else {
        perform_pending_action(win, PendingAction::CloseTab(idx), next_id, total_windows);
    }
}

fn reopen_last_closed_tab(win: &mut WindowState) -> bool {
    if let Some(tab) = win.closed_tabs.pop() {
        let name = tab.title();
        win.tabs.push(tab);
        win.active_tab = win.tabs.len() - 1;
        win.set_toast(format!("Reopened {name}"));
        true
    } else {
        win.set_toast("No closed tabs to reopen");
        false
    }
}

fn perform_pending_action(
    win: &mut WindowState,
    action: PendingAction,
    next_id: &mut u64,
    total_windows: usize,
) {
    match action {
        PendingAction::CloseTab(idx) => {
            if idx < win.tabs.len() {
                if win.tabs.len() == 1 {
                    if total_windows > 1 {
                        win.allow_close = true;
                    } else {
                        let id = *next_id;
                        *next_id += 1;
                        let old = std::mem::replace(&mut win.tabs[0], DocumentTab::new_empty(id));
                        win.closed_tabs.push(old);
                        if win.closed_tabs.len() > 20 {
                            win.closed_tabs.remove(0);
                        }
                        win.active_tab = 0;
                    }
                } else {
                    let removed = win.tabs.remove(idx);
                    win.closed_tabs.push(removed);
                    if win.closed_tabs.len() > 20 {
                        win.closed_tabs.remove(0);
                    }
                    if win.active_tab >= win.tabs.len() {
                        win.active_tab = win.tabs.len() - 1;
                    }
                }
            }
        }
        PendingAction::CloseWindow => {
            win.allow_close = true;
        }
        PendingAction::ReloadTab(idx) => {
            if let Some(tab) = win.tabs.get_mut(idx) {
                if let Some(path) = tab.current_path.clone() {
                    let id = tab.id;
                    if let Ok(reloaded) = DocumentTab::from_file(id, &path) {
                        *tab = reloaded;
                        win.images.clear();
                        win.set_toast("Reloaded from disk");
                    }
                }
            }
        }
    }
}

fn render_tab_bar(
    ctx: &egui::Context,
    win: &mut WindowState,
    next_id: &mut u64,
    palette: &GitHubPalette,
    total_windows: usize,
    deferred_cmds: &mut Vec<DeferredUiCommand>,
) {
    egui::TopBottomPanel::top(Id::new(("tab_bar", win.id)))
        .frame(
            Frame::new()
                .fill(palette.bg_inset)
                .stroke(Stroke::new(1.0, palette.border_muted))
                .inner_margin(Margin::symmetric(10, 5)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);

                if let Some(tex) = &win.logo_texture {
                    ui.add(
                        egui::Image::new((tex.id(), Vec2::splat(19.0)))
                            .corner_radius(CornerRadius::same(4)),
                    );
                }
                ui.label(
                    RichText::new("GHMD")
                        .family(FontFamily::Name("Bold".into()))
                        .size(14.0)
                        .color(palette.fg_default),
                );
                ui.add_space(4.0);

                let mut switch_to: Option<usize> = None;
                let mut close_idx: Option<usize> = None;
                let mut move_idx: Option<usize> = None;
                let mut dup_idx: Option<usize> = None;
                let mut close_others_idx: Option<usize> = None;

                let tab_count = win.tabs.len();

                ScrollArea::horizontal()
                    .id_salt(("tabs_scroll", win.id))
                    .max_width((ui.available_width() - 160.0).max(160.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (idx, tab) in win.tabs.iter().enumerate() {
                                let is_active = idx == win.active_tab;
                                let title = if tab.is_dirty() {
                                    format!("{} *", tab.title())
                                } else {
                                    tab.title()
                                };
                                let hover_path = tab
                                    .current_path
                                    .as_ref()
                                    .map(|p| p.to_string_lossy().to_string())
                                    .unwrap_or_else(|| title.clone());

                                let tab_frame = Frame::new()
                                    .fill(if is_active {
                                        palette.bg_canvas
                                    } else {
                                        palette.bg_subtle
                                    })
                                    .stroke(Stroke::new(
                                        1.0,
                                        if is_active {
                                            palette.accent_fg
                                        } else {
                                            palette.border_default
                                        },
                                    ))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(9, 4));

                                let inner = tab_frame.show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let lbl = ui.add(
                                            egui::Label::new(
                                                RichText::new(&title)
                                                    .size(12.5)
                                                    .family(if is_active {
                                                        FontFamily::Name("Bold".into())
                                                    } else {
                                                        FontFamily::Proportional
                                                    })
                                                    .color(if is_active {
                                                        palette.fg_default
                                                    } else {
                                                        palette.fg_muted
                                                    }),
                                            )
                                            .sense(Sense::click()),
                                        );
                                        if lbl.clicked() {
                                            switch_to = Some(idx);
                                        }
                                        if lbl.middle_clicked() {
                                            close_idx = Some(idx);
                                        }

                                        let close_btn = ui.add(
                                            egui::Button::new(
                                                RichText::new("×")
                                                    .size(13.0)
                                                    .color(palette.fg_muted),
                                            )
                                            .frame(false),
                                        );
                                        if close_btn.on_hover_text("Close tab (Ctrl+W)").clicked() {
                                            close_idx = Some(idx);
                                        }

                                        lbl
                                    })
                                    .inner
                                });

                                let tab_resp = inner.inner.on_hover_text(hover_path);
                                tab_resp.context_menu(|ui| {
                                    if tab_count > 1 && ui.button("Move to New Window").clicked() {
                                        move_idx = Some(idx);
                                        ui.close_menu();
                                    }
                                    if ui.button("Duplicate Tab").clicked() {
                                        dup_idx = Some(idx);
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("Close Tab").clicked() {
                                        close_idx = Some(idx);
                                        ui.close_menu();
                                    }
                                    if tab_count > 1 && ui.button("Close Other Tabs").clicked() {
                                        close_others_idx = Some(idx);
                                        ui.close_menu();
                                    }
                                });
                            }
                        });
                    });

                if let Some(idx) = switch_to {
                    win.active_tab = idx;
                }
                if let Some(idx) = close_idx {
                    request_close_tab(win, idx, next_id, total_windows);
                }
                if let Some(idx) = move_idx {
                    deferred_cmds.push(DeferredUiCommand::MoveTabToNewWindow(idx));
                }
                if let Some(idx) = dup_idx {
                    deferred_cmds.push(DeferredUiCommand::DuplicateTab(idx));
                }
                if let Some(keep) = close_others_idx {
                    let mut i = win.tabs.len();
                    while i > 0 {
                        i -= 1;
                        if i != keep && !win.tabs[i].is_dirty() {
                            win.tabs.remove(i);
                            if win.active_tab > i {
                                win.active_tab -= 1;
                            }
                        }
                    }
                }

                if ui
                    .button("+")
                    .on_hover_text("New Tab (Ctrl+T)")
                    .clicked()
                {
                    let id = *next_id;
                    *next_id += 1;
                    win.tabs.push(DocumentTab::new_empty(id));
                    win.active_tab = win.tabs.len() - 1;
                    win.view_mode = ViewMode::Split;
                }

                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button("🗖 New Window")
                        .on_hover_text("Open a new GHMD browser window (Ctrl+Shift+N)")
                        .clicked()
                    {
                        deferred_cmds.push(DeferredUiCommand::OpenNewWindow);
                    }
                });
            });
        });
}

fn render_toolbar(
    ctx: &egui::Context,
    win: &mut WindowState,
    next_id: &mut u64,
    theme_mode: &mut ThemeMode,
    recent_files: &mut Vec<PathBuf>,
    palette: &GitHubPalette,
    deferred_cmds: &mut Vec<DeferredUiCommand>,
) {
    egui::TopBottomPanel::top(Id::new(("top_toolbar", win.id)))
        .frame(
            Frame::new()
                .fill(palette.bg_subtle)
                .stroke(Stroke::new(1.0, palette.border_default))
                .inner_margin(Margin::symmetric(12, 7)),
        )
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(7.0, 6.0);

                if ui
                    .button("Open Files...")
                    .on_hover_text("Select one or multiple .md files (Ctrl+O)")
                    .clicked()
                {
                    deferred_cmds.push(DeferredUiCommand::OpenFilesDialog {
                        in_new_window: false,
                    });
                }

                if ui
                    .button("Open Folder...")
                    .on_hover_text("Open a folder/repository to browse .md files (Ctrl+Shift+O)")
                    .clicked()
                {
                    deferred_cmds.push(DeferredUiCommand::OpenFolderDialog);
                }

                if ui
                    .button("Open in New Window...")
                    .on_hover_text("Pick one or multiple .md files to open in a new window")
                    .clicked()
                {
                    deferred_cmds.push(DeferredUiCommand::OpenFilesDialog {
                        in_new_window: true,
                    });
                }

                let is_dirty = win.active().is_dirty();
                let save_text = if is_dirty { "Save*" } else { "Save" };
                let save_btn = egui::Button::new(RichText::new(save_text).color(if is_dirty {
                    palette.btn_primary_fg
                } else {
                    palette.fg_default
                }))
                .fill(if is_dirty {
                    palette.btn_primary_bg
                } else {
                    palette.bg_subtle
                });
                if ui.add(save_btn).on_hover_text("Save active tab (Ctrl+S)").clicked() {
                    deferred_cmds.push(DeferredUiCommand::SaveActive);
                }

                if ui
                    .button("Save As")
                    .on_hover_text("Save As (Ctrl+Shift+S)")
                    .clicked()
                {
                    deferred_cmds.push(DeferredUiCommand::SaveActiveAs);
                }

                if ui
                    .button("Export HTML")
                    .on_hover_text("Export GitHub-styled standalone HTML (Ctrl+E)")
                    .clicked()
                {
                    deferred_cmds.push(DeferredUiCommand::ExportHtml);
                }

                let mut recent_to_open: Option<PathBuf> = None;
                ui.menu_button("Recent ▾", |ui| {
                    if recent_files.is_empty() {
                        ui.label(
                            RichText::new("No recent files")
                                .color(palette.fg_muted)
                                .size(12.5),
                        );
                    } else {
                        for p in recent_files.iter() {
                            let label = p
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| p.to_string_lossy().to_string());
                            if ui
                                .button(&label)
                                .on_hover_text(p.to_string_lossy())
                                .clicked()
                            {
                                recent_to_open = Some(p.clone());
                                ui.close_menu();
                            }
                        }
                    }
                });
                if let Some(p) = recent_to_open {
                    let abs = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
                    if let Some(existing_idx) = win
                        .tabs
                        .iter()
                        .position(|t| t.current_path.as_ref() == Some(&abs))
                    {
                        win.active_tab = existing_idx;
                    } else {
                        let tab_id = *next_id;
                        *next_id += 1;
                        match DocumentTab::from_file(tab_id, &p) {
                            Ok(tab) => {
                                if let Some(path) = tab.current_path.clone() {
                                    recent_files.retain(|r| r != &path);
                                    recent_files.insert(0, path);
                                    recent_files.truncate(12);
                                    save_recent_files(recent_files);
                                }
                                win.tabs.push(tab);
                                win.active_tab = win.tabs.len() - 1;
                                win.set_toast(format!("Opened {}", win.active().title()));
                            }
                            Err(err) => win.set_toast(format!("Open failed: {err}")),
                        }
                    }
                }

                ui.separator();

                // Mode segmented buttons
                Frame::new()
                    .fill(palette.bg_canvas)
                    .stroke(Stroke::new(1.0, palette.border_default))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(3, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (mode, label, tip) in [
                                (ViewMode::Reader, "📖 Reader", "Reader mode (Ctrl+1)"),
                                (ViewMode::Split, "◫ Split", "Split editor & preview (Ctrl+2)"),
                                (ViewMode::Write, "✏ Write", "Editor only (Ctrl+3)"),
                            ] {
                                let selected = win.view_mode == mode;
                                let btn = egui::Button::new(
                                    RichText::new(label).size(13.0).color(if selected {
                                        palette.fg_default
                                    } else {
                                        palette.fg_muted
                                    }),
                                )
                                .fill(if selected {
                                    palette.accent_subtle
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(if selected {
                                    Stroke::new(1.0, palette.accent_fg)
                                } else {
                                    Stroke::NONE
                                })
                                .corner_radius(CornerRadius::same(4));

                                if ui.add(btn).on_hover_text(tip).clicked() {
                                    win.view_mode = mode;
                                }
                            }
                        });
                    });

                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .selectable_label(win.show_help, "?")
                        .on_hover_text("Keyboard shortcuts & help (F1)")
                        .clicked()
                    {
                        win.show_help = !win.show_help;
                    }

                    let theme_label = match *theme_mode {
                        ThemeMode::Light => "🌙 Dark",
                        ThemeMode::Dark => "☀ Light",
                    };
                    if ui
                        .button(theme_label)
                        .on_hover_text("Switch GitHub Light / Dark theme")
                        .clicked()
                    {
                        *theme_mode = theme_mode.toggle();
                        win.theme_applied_dark = None;
                        save_theme_pref(*theme_mode);
                    }

                    if ui
                        .selectable_label(win.auto_reload, "🔄 Auto")
                        .on_hover_text("Auto-reload clean files when changed on disk")
                        .clicked()
                    {
                        win.auto_reload = !win.auto_reload;
                    }

                    if ui
                        .button(format!("{}%", (win.zoom * 100.0).round() as i32))
                        .on_hover_text("Reset zoom (Ctrl+0)")
                        .clicked()
                    {
                        win.zoom = 1.0;
                    }
                    if ui.button("+").on_hover_text("Zoom in (Ctrl+=)").clicked() {
                        win.zoom = (win.zoom + 0.1).min(1.8);
                    }
                    if ui.button("-").on_hover_text("Zoom out (Ctrl+-)").clicked() {
                        win.zoom = (win.zoom - 0.1).max(0.7);
                    }

                    if ui
                        .selectable_label(win.show_find, "🔍 Find")
                        .on_hover_text("Find / Replace in active tab (Ctrl+F / Ctrl+H)")
                        .clicked()
                    {
                        win.show_find = !win.show_find;
                        if win.show_find {
                            win.focus_find_input = true;
                        } else {
                            win.search_query.clear();
                            win.show_replace = false;
                        }
                    }

                    if ui
                        .selectable_label(win.show_sidebar, "☰ Sidebar")
                        .on_hover_text("Toggle Outline & Folder Files sidebar")
                        .clicked()
                    {
                        win.show_sidebar = !win.show_sidebar;
                    }
                });
            });
        });
}

fn render_find_bar(ctx: &egui::Context, win: &mut WindowState, palette: &GitHubPalette) {
    if !win.show_find {
        return;
    }
    egui::TopBottomPanel::top(Id::new(("find_bar", win.id)))
        .frame(
            Frame::new()
                .fill(palette.bg_canvas)
                .stroke(Stroke::new(1.0, palette.border_muted))
                .inner_margin(Margin::symmetric(12, 6)),
        )
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Find:").color(palette.fg_muted).size(13.0));
                let resp = ui.add(
                    TextEdit::singleline(&mut win.search_query)
                        .desired_width(220.0)
                        .hint_text("Search text in active tab..."),
                );
                if win.focus_find_input {
                    resp.request_focus();
                    win.focus_find_input = false;
                }

                let matches = count_search_matches(&win.active().source, &win.search_query);
                if !win.search_query.trim().is_empty() {
                    ui.label(
                        RichText::new(format!("{matches} match(es)"))
                            .size(12.5)
                            .color(palette.fg_muted),
                    );
                }

                if win.view_mode != ViewMode::Reader
                    && ui
                        .selectable_label(win.show_replace, "⇄ Replace")
                        .on_hover_text("Toggle Replace (Ctrl+H)")
                        .clicked()
                {
                    win.show_replace = !win.show_replace;
                }

                if win.show_replace && win.view_mode != ViewMode::Reader {
                    ui.add(
                        TextEdit::singleline(&mut win.replace_query)
                            .desired_width(180.0)
                            .hint_text("Replace with..."),
                    );
                    let query = win.search_query.clone();
                    let repl = win.replace_query.clone();
                    if ui.button("Replace 1").clicked() && !query.is_empty() {
                        let tab = win.active_mut();
                        if let Some(pos) = tab.source.find(&query) {
                            tab.source.replace_range(pos..pos + query.len(), &repl);
                            tab.reparse();
                            win.set_toast("Replaced 1 occurrence");
                        }
                    }
                    if ui.button("Replace All").clicked() && !query.is_empty() {
                        let count = win.active().source.matches(&query).count();
                        if count > 0 {
                            let tab = win.active_mut();
                            tab.source = tab.source.replace(&query, &repl);
                            tab.reparse();
                            win.set_toast(format!("Replaced {count} occurrence(s)"));
                        }
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("✕").on_hover_text("Close (Esc)").clicked() {
                        win.show_find = false;
                        win.show_replace = false;
                        win.search_query.clear();
                    }
                });
            });
        });
}

fn render_sidebar_panel(
    ctx: &egui::Context,
    win: &mut WindowState,
    next_id: &mut u64,
    recent_files: &mut Vec<PathBuf>,
    palette: &GitHubPalette,
    deferred_cmds: &mut Vec<DeferredUiCommand>,
) {
    if !win.show_sidebar || win.view_mode == ViewMode::Write {
        return;
    }

    egui::SidePanel::left(Id::new(("toc_sidebar", win.id)))
        .resizable(true)
        .default_width(245.0)
        .min_width(175.0)
        .max_width(380.0)
        .frame(
            Frame::new()
                .fill(palette.bg_subtle)
                .inner_margin(Margin::symmetric(12, 10)),
        )
        .show(ctx, |ui| {
            ui.set_max_width(ui.available_width());

            ui.horizontal(|ui| {
                if ui
                    .selectable_label(win.sidebar_tab == SidebarTab::Outline, "📑 Outline")
                    .clicked()
                {
                    win.sidebar_tab = SidebarTab::Outline;
                }
                if ui
                    .selectable_label(win.sidebar_tab == SidebarTab::Files, "📁 Files")
                    .clicked()
                {
                    win.sidebar_tab = SidebarTab::Files;
                }
            });
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            match win.sidebar_tab {
                SidebarTab::Outline => {
                    ScrollArea::vertical()
                        .id_salt(("toc_scroll", win.id))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_max_width(ui.available_width());
                            let toc = &win.active().parsed.toc;
                            if toc.is_empty() {
                                ui.label(
                                    RichText::new("No headings found")
                                        .size(12.5)
                                        .color(palette.fg_muted),
                                );
                                return;
                            }

                            let mut jump_to: Option<String> = None;
                            for entry in toc {
                                let indent = ((entry.level.saturating_sub(1)) as f32) * 12.0;
                                let text_w = (ui.available_width() - indent - 4.0).max(40.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(indent);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(text_w, 0.0),
                                        egui::Layout::top_down(Align::Min),
                                        |ui| {
                                            let resp = ui.add(
                                                egui::Label::new(
                                                    RichText::new(&entry.title)
                                                        .size(13.0)
                                                        .color(if entry.level == 1 {
                                                            palette.fg_default
                                                        } else {
                                                            palette.fg_muted
                                                        }),
                                                )
                                                .wrap()
                                                .sense(Sense::click()),
                                            );
                                            if resp.hovered() {
                                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            if resp.clicked() {
                                                jump_to = Some(entry.anchor.clone());
                                            }
                                        },
                                    );
                                });
                                ui.add_space(3.0);
                            }
                            if let Some(anchor) = jump_to {
                                win.active_mut().scroll_to_anchor = Some(anchor);
                            }
                        });
                }
                SidebarTab::Files => {
                    if let Some(root) = win.workspace_root.clone() {
                        let folder_name = root
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| root.to_string_lossy().to_string());
                        ui.horizontal(|ui| {
                            let label_w = (ui.available_width() - 32.0).max(60.0);
                            ui.allocate_ui(Vec2::new(label_w, 0.0), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&folder_name)
                                            .family(FontFamily::Name("Bold".into()))
                                            .size(13.0)
                                            .color(palette.fg_default),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("↻").on_hover_text("Refresh file tree").clicked() {
                                    win.set_workspace(root.clone());
                                }
                            });
                        });
                        ui.add_space(4.0);

                        let tree = win.workspace_tree.clone();
                        let active_path = win.active().current_path.clone();
                        let mut clicked_file: Option<PathBuf> = None;

                        ScrollArea::vertical()
                            .id_salt(("files_scroll", win.id))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_max_width(ui.available_width());
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                                if tree.is_empty() {
                                    ui.label(
                                        RichText::new("No Markdown files found in this folder")
                                            .size(12.5)
                                            .color(palette.fg_muted),
                                    );
                                } else {
                                    render_folder_nodes(
                                        ui,
                                        &tree,
                                        active_path.as_deref(),
                                        palette,
                                        &mut clicked_file,
                                    );
                                }
                            });

                        if let Some(p) = clicked_file {
                            let abs = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
                            if let Some(existing_idx) = win
                                .tabs
                                .iter()
                                .position(|t| t.current_path.as_ref() == Some(&abs))
                            {
                                win.active_tab = existing_idx;
                            } else {
                                let tab_id = *next_id;
                                *next_id += 1;
                                match DocumentTab::from_file(tab_id, &p) {
                                    Ok(tab) => {
                                        if let Some(path) = tab.current_path.clone() {
                                            recent_files.retain(|r| r != &path);
                                            recent_files.insert(0, path);
                                            recent_files.truncate(12);
                                            save_recent_files(recent_files);
                                        }
                                        win.tabs.push(tab);
                                        win.active_tab = win.tabs.len() - 1;
                                        win.set_toast(format!("Opened {}", win.active().title()));
                                    }
                                    Err(err) => win.set_toast(format!("Open failed: {err}")),
                                }
                            }
                        }
                    } else {
                        ui.vertical_centered(|ui| {
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new("No folder opened")
                                    .size(13.0)
                                    .color(palette.fg_muted),
                            );
                            ui.add_space(8.0);
                            if ui.button("📁 Open Folder...").clicked() {
                                deferred_cmds.push(DeferredUiCommand::OpenFolderDialog);
                            }
                        });
                    }
                }
            }
        });
}

fn render_folder_nodes(
    ui: &mut Ui,
    nodes: &[FolderNode],
    active_path: Option<&std::path::Path>,
    palette: &GitHubPalette,
    clicked_file: &mut Option<PathBuf>,
) {
    for node in nodes {
        match node {
            FolderNode::Dir {
                name,
                path,
                children,
            } => {
                egui::CollapsingHeader::new(
                    RichText::new(format!("📁 {name}"))
                        .size(12.5)
                        .color(palette.fg_default),
                )
                .id_salt(("dir_node", path))
                .default_open(true)
                .show(ui, |ui| {
                    render_folder_nodes(ui, children, active_path, palette, clicked_file);
                });
            }
            FolderNode::File { name, path } => {
                let is_active = active_path
                    .and_then(|a| fs::canonicalize(a).ok())
                    .zip(fs::canonicalize(path).ok())
                    .is_some_and(|(a, b)| a == b);
                let resp = ui
                    .selectable_label(
                        is_active,
                        RichText::new(format!("📄 {name}"))
                            .size(12.5)
                            .color(if is_active {
                                palette.accent_fg
                            } else {
                                palette.fg_default
                            }),
                    )
                    .on_hover_text(path.to_string_lossy());
                if resp.clicked() {
                    *clicked_file = Some(path.clone());
                }
            }
        }
    }
}

fn render_status_bar(
    ctx: &egui::Context,
    win: &WindowState,
    total_windows: usize,
    palette: &GitHubPalette,
) {
    egui::TopBottomPanel::bottom(Id::new(("status_bar", win.id)))
        .frame(
            Frame::new()
                .fill(palette.bg_subtle)
                .stroke(Stroke::new(1.0, palette.border_muted))
                .inner_margin(Margin::symmetric(12, 5)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let tab = win.active();
                let path_str = tab
                    .current_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Unsaved buffer (Demo / Untitled)".to_string());
                ui.label(RichText::new(path_str).size(12.0).color(palette.fg_muted));

                if let Some((msg, t)) = &win.status_toast {
                    if t.elapsed().as_secs_f32() < 3.5 {
                        ui.separator();
                        ui.label(RichText::new(msg).size(12.0).color(palette.accent_fg));
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let mins = (tab.parsed.word_count / 200).max(1);
                    ui.label(
                        RichText::new(format!(
                            "{} tab(s)  •  {} win(s)  •  {} lines  •  {} words  •  ~{} min read  •  Drop multiple .md files",
                            win.tabs.len(),
                            total_windows,
                            tab.parsed.line_count,
                            tab.parsed.word_count,
                            mins
                        ))
                        .size(12.0)
                        .color(palette.fg_muted),
                    );
                });
            });
        });
}

fn render_readme_preview(
    ui: &mut Ui,
    win: &mut WindowState,
    highlighter: &mut SyntaxHighlighter,
    palette: &GitHubPalette,
    centered: bool,
) -> Vec<RenderAction> {
    let tab_id = win.active().id;
    let filename = win.active().title();
    let dirty = win.active().is_dirty();
    let line_count = win.active().parsed.line_count;
    let word_count = win.active().parsed.word_count;
    let base_dir = win
        .active()
        .current_path
        .as_ref()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf());

    let mut actions = Vec::new();
    let mut switch_to_split = false;

    ScrollArea::vertical()
        .id_salt(("readme_preview_scroll", win.id, tab_id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let avail_w = ui.available_width();
            let card_max_w = if centered { 910.0 } else { avail_w - 16.0 };
            let card_w = (avail_w - 28.0).min(card_max_w).max(260.0);
            let side_pad = ((avail_w - card_w) * 0.5).max(12.0);

            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(side_pad);
                ui.allocate_ui_with_layout(
                    Vec2::new(card_w, 0.0),
                    egui::Layout::top_down(Align::Min),
                    |ui| {
                        Frame::new()
                            .fill(palette.bg_canvas)
                            .stroke(Stroke::new(1.0, palette.border_default))
                            .corner_radius(CornerRadius::same(6))
                            .show(ui, |ui| {
                                ui.set_min_width(card_w);

                                Frame::new()
                                    .fill(palette.bg_subtle)
                                    .inner_margin(Margin::symmetric(16, 10))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let title = if dirty {
                                                format!("📖  {filename} *")
                                            } else {
                                                format!("📖  {filename}")
                                            };
                                            ui.label(
                                                RichText::new(title)
                                                    .family(FontFamily::Name("Bold".into()))
                                                    .size(13.5)
                                                    .color(palette.fg_default),
                                            );

                                            ui.with_layout(
                                                egui::Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if win.view_mode == ViewMode::Reader
                                                        && ui
                                                            .button("✏ Edit")
                                                            .on_hover_text(
                                                                "Open Split Editor (Ctrl+2)",
                                                            )
                                                            .clicked()
                                                    {
                                                        switch_to_split = true;
                                                    }
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{line_count} lines  |  {word_count} words"
                                                        ))
                                                        .size(12.0)
                                                        .color(palette.fg_muted),
                                                    );
                                                },
                                            );
                                        });
                                    });

                                let (sep, _) = ui
                                    .allocate_exact_size(Vec2::new(card_w, 1.0), Sense::hover());
                                ui.painter().hline(
                                    sep.x_range(),
                                    sep.center().y,
                                    Stroke::new(1.0, palette.border_default),
                                );

                                let pad = if card_w > 640.0 { 32 } else { 18 };
                                Frame::new()
                                    .inner_margin(Margin::symmetric(pad, 24))
                                    .show(ui, |ui| {
                                        ui.set_min_width(card_w - (pad as f32 * 2.0));
                                        let zoom = win.zoom;
                                        let search_query = win.search_query.clone();
                                        let copied_code_id = win.copied_code_id;
                                        let idx = win.active_tab.min(win.tabs.len() - 1);
                                        let (tabs, images) = (&mut win.tabs, &mut win.images);
                                        let tab = &mut tabs[idx];

                                        let mut rctx = RenderContext {
                                            palette,
                                            highlighter,
                                            images,
                                            base_dir: base_dir.as_deref(),
                                            zoom,
                                            search_query: &search_query,
                                            scroll_to_anchor: &mut tab.scroll_to_anchor,
                                            copied_code_id,
                                            actions: Vec::new(),
                                            block_counter: 0,
                                        };
                                        render_document(ui, &tab.parsed.blocks, &mut rctx);
                                        actions = rctx.actions;
                                    });
                            });
                    },
                );
            });
            ui.add_space(32.0);
        });

    if switch_to_split {
        win.view_mode = ViewMode::Split;
    }

    actions
}

fn render_editor_pane(
    ui: &mut Ui,
    win: &mut WindowState,
    palette: &GitHubPalette,
    deferred_cmds: &mut Vec<DeferredUiCommand>,
) {
    Frame::new()
        .fill(palette.bg_subtle)
        .stroke(Stroke::new(1.0, palette.border_default))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                ui.label(
                    RichText::new("Insert:")
                        .size(12.0)
                        .color(palette.fg_muted),
                );
                for (label, snippet) in [
                    ("H1", "# Heading\n"),
                    ("H2", "## Section\n"),
                    ("Bold", "**bold**"),
                    ("Italic", "*italic*"),
                    ("Code", "\n```rust\n\n```\n"),
                    ("Link", "[label](https://example.com)"),
                    ("Task", "- [ ] Task item\n"),
                    ("Table", "\n| Column A | Column B |\n| :--- | :--- |\n| Value 1 | Value 2 |\n"),
                    ("$ Math", "$E = mc^2$"),
                    ("$$ Block", "\n$$\n\\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}\n$$\n"),
                    ("Note", "\n> [!NOTE]\n> Helpful note here.\n"),
                ] {
                    if ui.button(label).clicked() {
                        deferred_cmds.push(DeferredUiCommand::InsertSnippet(snippet.to_string()));
                    }
                }
            });
        });

    ui.add_space(4.0);

    let zoom = win.zoom;
    let editor_id = Id::new(("ghmd_markdown_editor", win.id, win.active().id));
    ScrollArea::vertical()
        .id_salt(("editor_scroll", win.id, win.active().id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let tab = win.active_mut();
            let editor = TextEdit::multiline(&mut tab.source)
                .id(editor_id)
                .font(FontId::new(14.0 * zoom, FontFamily::Monospace))
                .desired_width(f32::INFINITY)
                .desired_rows(30)
                .frame(false)
                .margin(Margin::symmetric(14, 12));

            let resp = ui.add(editor);
            if resp.changed() {
                tab.reparse();
            }
        });
}

fn render_pending_modal(
    ctx: &egui::Context,
    win: &mut WindowState,
    next_id: &mut u64,
    total_windows: usize,
    deferred_cmds: &mut Vec<DeferredUiCommand>,
) {
    let Some(pending) = win.pending_action.clone() else {
        return;
    };

    let msg = match &pending {
        PendingAction::CloseTab(idx) => {
            let name = win
                .tabs
                .get(*idx)
                .map(|t| t.title())
                .unwrap_or_else(|| "this tab".to_string());
            format!("Save changes to '{name}' before closing?")
        }
        PendingAction::ReloadTab(idx) => {
            let name = win
                .tabs
                .get(*idx)
                .map(|t| t.title())
                .unwrap_or_else(|| "this tab".to_string());
            format!("Save changes to '{name}' before reloading from disk?")
        }
        PendingAction::CloseWindow => {
            let dirty_count = win.tabs.iter().filter(|t| t.is_dirty()).count();
            format!("Save unsaved changes in {dirty_count} tab(s) before closing this window?")
        }
    };

    egui::Window::new("Unsaved changes")
        .id(Id::new(("unsaved_modal", win.id)))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(msg);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    deferred_cmds.push(DeferredUiCommand::SaveAllAndExecute(pending.clone()));
                }
                if ui.button("Discard").clicked() {
                    win.pending_action = None;
                    perform_pending_action(win, pending.clone(), next_id, total_windows);
                }
                if ui.button("Cancel").clicked() {
                    win.pending_action = None;
                }
            });
        });
}

fn render_shortcuts_modal(ctx: &egui::Context, win: &mut WindowState, palette: &GitHubPalette) {
    if !win.show_help {
        return;
    }
    let mut open = win.show_help;
    egui::Window::new("GHMD Keyboard Shortcuts")
        .id(Id::new(("shortcuts_modal", win.id)))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Grid::new(("shortcuts_grid", win.id))
                .num_columns(2)
                .spacing([20.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    for (keys, desc) in [
                        ("Ctrl + O", "Open one or multiple .md files"),
                        ("Ctrl + Shift + O", "Open a folder / repository"),
                        ("Ctrl + T / Ctrl + W", "New tab / Close tab"),
                        ("Ctrl + Shift + T", "Reopen last closed tab"),
                        ("Ctrl + Shift + N", "Open a new browser window"),
                        ("Ctrl + Tab", "Cycle between open tabs"),
                        ("Ctrl + S / Ctrl + Shift + S", "Save / Save As"),
                        ("Ctrl + E", "Export GitHub-styled HTML"),
                        ("Ctrl + F / Ctrl + H", "Find / Find & Replace"),
                        ("Ctrl + 1 / 2 / 3", "Reader / Split / Write mode"),
                        ("Ctrl + = / - / 0", "Zoom in / out / reset"),
                        ("F1", "Toggle this shortcuts dialog"),
                    ] {
                        ui.label(
                            RichText::new(keys)
                                .monospace()
                                .color(palette.accent_fg),
                        );
                        ui.label(RichText::new(desc).color(palette.fg_default));
                        ui.end_row();
                    }
                });
        });
    win.show_help = open;
}

fn render_drop_overlay(ctx: &egui::Context, palette: &GitHubPalette) {
    let hovering_count = ctx.input(|i| i.raw.hovered_files.len());
    if hovering_count == 0 {
        return;
    }
    let rect = ctx.screen_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        Id::new("ghmd_drop_overlay"),
    ));
    painter.rect_filled(
        rect,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(13, 17, 23, 140),
    );
    let box_rect = egui::Rect::from_center_size(rect.center(), Vec2::new(360.0, 92.0));
    painter.rect_filled(box_rect, CornerRadius::same(10), palette.bg_canvas);
    painter.rect_stroke(
        box_rect,
        CornerRadius::same(10),
        Stroke::new(2.0, palette.accent_fg),
        egui::StrokeKind::Outside,
    );
    let msg = if hovering_count == 1 {
        "Drop .md file or folder to open in GHMD".to_string()
    } else {
        format!("Drop {hovering_count} items to open as tabs in GHMD")
    };
    painter.text(
        box_rect.center(),
        egui::Align2::CENTER_CENTER,
        msg,
        FontId::new(15.0, FontFamily::Name("Bold".into())),
        palette.fg_default,
    );
}

fn apply_render_actions(
    core: &Arc<Mutex<AppCore>>,
    win_id: u64,
    ctx: &egui::Context,
    actions: Vec<RenderAction>,
) {
    let mut paths_to_open: Vec<PathBuf> = Vec::new();
    let mut urls_to_open: Vec<String> = Vec::new();

    {
        let mut guard = core.lock().expect("AppCore lock");
        let Some(win) = guard.find_window_mut(win_id) else {
            return;
        };

        for action in actions {
            match action {
                RenderAction::OpenUrl(url) => {
                    if !url.starts_with("http://")
                        && !url.starts_with("https://")
                        && !url.starts_with("mailto:")
                    {
                        if let Some(base) = win
                            .active()
                            .current_path
                            .as_ref()
                            .and_then(|p| p.parent())
                        {
                            let candidate = base.join(&url);
                            if candidate.is_file() {
                                paths_to_open.push(candidate);
                                continue;
                            }
                        }
                    }
                    urls_to_open.push(url);
                }
                RenderAction::JumpToAnchor(anchor) => {
                    win.active_mut().scroll_to_anchor = Some(anchor);
                }
                RenderAction::CopyCode { id, code } => {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        if cb.set_text(code).is_ok() {
                            win.copied_code_id = Some((id, Instant::now()));
                            win.set_toast("Code copied to clipboard");
                        }
                    }
                }
                RenderAction::ToggleTask { offset, checked } => {
                    let tab = win.active_mut();
                    if offset.end <= tab.source.len() {
                        let slice = &tab.source[offset.clone()];
                        if slice == "[ ]" || slice == "[x]" || slice == "[X]" {
                            let replacement = if checked { "[x]" } else { "[ ]" };
                            tab.source.replace_range(offset, replacement);
                            tab.reparse();
                        }
                    }
                }
            }
        }

        if !paths_to_open.is_empty() {
            guard.open_paths_in_window(win_id, &paths_to_open);
        }
    }

    for url in urls_to_open {
        ctx.open_url(egui::OpenUrl::new_tab(url));
    }
}

fn insert_snippet_into_active(ctx: &egui::Context, win: &mut WindowState, snippet: &str) {
    let editor_id = Id::new(("ghmd_markdown_editor", win.id, win.active().id));
    let tab = win.active_mut();
    if let Some(mut state) = TextEdit::load_state(ctx, editor_id) {
        if let Some(range) = state.cursor.char_range() {
            let start_char = range.primary.index.min(range.secondary.index);
            let end_char = range.primary.index.max(range.secondary.index);
            let start_byte = char_to_byte_idx(&tab.source, start_char);
            let end_byte = char_to_byte_idx(&tab.source, end_char);
            tab.source.replace_range(start_byte..end_byte, snippet);
            let new_idx = start_char + snippet.chars().count();
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(new_idx),
            )));
            state.store(ctx, editor_id);
            tab.reparse();
            return;
        }
    }
    if !tab.source.ends_with('\n') && !tab.source.is_empty() {
        tab.source.push('\n');
    }
    tab.source.push_str(snippet);
    tab.reparse();
}

fn load_logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../assets/logo.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("ghmd_brand_logo", color_img, egui::TextureOptions::LINEAR))
}

pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let try_load = |path: &str| -> Option<FontData> { fs::read(path).ok().map(FontData::from_owned) };

    if let Some(regular) = try_load(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert("segoeui".into(), regular.into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoeui".into());
    }

    if let Some(emoji) = try_load(r"C:\Windows\Fonts\seguiemj.ttf") {
        fonts.font_data.insert("seguiemj".into(), emoji.into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("seguiemj".into());
    }

    if let Some(mono) = try_load(r"C:\Windows\Fonts\consola.ttf") {
        fonts.font_data.insert("consola".into(), mono.into());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "consola".into());
    }

    let mut bold_chain = Vec::new();
    if let Some(bold) = try_load(r"C:\Windows\Fonts\segoeuib.ttf") {
        fonts.font_data.insert("segoeuib".into(), bold.into());
        bold_chain.push("segoeuib".into());
    }
    if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
        for name in prop {
            if !bold_chain.contains(name) {
                bold_chain.push(name.clone());
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("Bold".into()), bold_chain);

    ctx.set_fonts(fonts);
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

fn recent_file_store_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("ghmd").join("recent.txt"))
}

fn load_recent_files() -> Vec<PathBuf> {
    let Some(path) = recent_file_store_path() else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .take(12)
        .collect()
}

fn save_recent_files(paths: &[PathBuf]) {
    let Some(path) = recent_file_store_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let content: String = paths
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let _ = fs::write(path, content);
}

fn prefs_store_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("ghmd").join("prefs.txt"))
}

fn load_theme_pref() -> ThemeMode {
    let Some(path) = prefs_store_path() else {
        return ThemeMode::Light;
    };
    match fs::read_to_string(path).as_deref() {
        Ok("dark") => ThemeMode::Dark,
        _ => ThemeMode::Light,
    }
}

fn save_theme_pref(mode: ThemeMode) {
    let Some(path) = prefs_store_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let val = match mode {
        ThemeMode::Dark => "dark",
        ThemeMode::Light => "light",
    };
    let _ = fs::write(path, val);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_multiple_files_and_deduplicates() {
        let dir = std::env::temp_dir().join("ghmd_multi_file_test");
        let _ = fs::create_dir_all(&dir);
        let f1 = dir.join("a.md");
        let f2 = dir.join("b.md");
        fs::write(&f1, "# File A\n").unwrap();
        fs::write(&f2, "# File B\n").unwrap();

        let mut core = AppCore {
            windows: Vec::new(),
            next_id: 1,
            theme_mode: ThemeMode::Light,
            recent_files: Vec::new(),
            highlighter: SyntaxHighlighter::new(),
            app_icon: None,
        };
        let t0 = core.alloc_id();
        let w_id = core.alloc_id();
        core.windows.push(WindowState::new(
            w_id,
            true,
            vec![DocumentTab::new_empty(t0)],
            ViewMode::Reader,
        ));

        core.open_paths_in_window(w_id, &[f1.clone(), f2.clone()]);
        assert_eq!(core.windows[0].tabs.len(), 2);
        assert_eq!(core.windows[0].tabs[0].title(), "a.md");
        assert_eq!(core.windows[0].tabs[1].title(), "b.md");

        // Re-opening f1 should switch to tab 0 instead of adding a duplicate tab
        core.open_paths_in_window(w_id, &[f1]);
        assert_eq!(core.windows[0].tabs.len(), 2);
        assert_eq!(core.windows[0].active_tab, 0);

        // Spawning a second window gives a distinct non-root ViewportId
        let t_new = core.alloc_id();
        let w2_id = core.spawn_new_window(vec![DocumentTab::new_empty(t_new)], ViewMode::Split);
        assert_eq!(core.windows.len(), 2);
        assert_ne!(core.windows[0].viewport_id, core.windows[1].viewport_id);
        assert_eq!(core.windows[1].id, w2_id);

        // Opening a directory sets workspace_tree
        let sub = dir.join("docs");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("guide.md"), "# Guide\n").unwrap();
        core.open_paths_in_window(w_id, &[dir.clone()]);
        assert!(core.windows[0].workspace_root.is_some());
        assert!(!core.windows[0].workspace_tree.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sidebar_long_heading_does_not_overflow_panel_width() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        let palette = GitHubPalette::light();
        palette.apply_to_ctx(&ctx);

        let mut tab = DocumentTab::new_empty(1);
        tab.source = format!(
            "# {}\n\n## {}\n\nBody\n",
            "SuperLongTransformerArchitectureHeadingWithoutBreaks".repeat(3),
            "Another Very Long Heading With Many Words About Transformers And Attention Mechanisms"
        );
        tab.reparse();

        let mut win = WindowState::new(1, true, vec![tab], ViewMode::Reader);
        let mut next_id = 10u64;
        let mut recent = Vec::new();
        let mut cmds = Vec::new();
        let mut central_min_x = 0.0f32;

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            render_sidebar_panel(
                ctx,
                &mut win,
                &mut next_id,
                &mut recent,
                &palette,
                &mut cmds,
            );
            central_min_x = ctx.available_rect().min.x;
        });

        assert!(
            central_min_x <= 246.0,
            "sidebar overflowed past default_width 245.0: central_min_x={central_min_x}"
        );
    }

    #[test]
    fn reopen_closed_tab_restores_tab() {
        let mut t1 = DocumentTab::new_empty(1);
        t1.source = "# First\n".to_string();
        t1.saved_source = t1.source.clone();
        let mut t2 = DocumentTab::new_empty(2);
        t2.source = "# Second\n".to_string();
        t2.saved_source = t2.source.clone();

        let mut win = WindowState::new(1, true, vec![t1, t2], ViewMode::Reader);
        let mut next_id = 10u64;
        request_close_tab(&mut win, 1, &mut next_id, 1);
        assert_eq!(win.tabs.len(), 1);
        assert_eq!(win.closed_tabs.len(), 1);

        assert!(reopen_last_closed_tab(&mut win));
        assert_eq!(win.tabs.len(), 2);
        assert_eq!(win.active_tab, 1);
        assert_eq!(win.active().source, "# Second\n");
    }
}
