use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use egui::{TextureHandle, ViewportId};

use crate::markdown::{ParsedDocument, parse_markdown};
use crate::renderer::ImageCache;
use crate::sample::WELCOME_README;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Reader,
    Split,
    Write,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Outline,
    Files,
}

#[derive(Debug, Clone)]
pub enum FolderNode {
    Dir {
        name: String,
        path: PathBuf,
        children: Vec<FolderNode>,
    },
    File {
        name: String,
        path: PathBuf,
    },
}

#[derive(Debug, Clone)]
pub enum PendingAction {
    CloseTab(usize),
    CloseWindow,
    ReloadTab(usize),
}

pub struct DocumentTab {
    pub id: u64,
    pub current_path: Option<PathBuf>,
    pub source: String,
    pub saved_source: String,
    pub parsed: ParsedDocument,
    pub scroll_to_anchor: Option<String>,
    pub last_modified: Option<SystemTime>,
}

impl DocumentTab {
    pub fn new_welcome(id: u64) -> Self {
        let source = WELCOME_README.to_string();
        let parsed = parse_markdown(&source);
        Self {
            id,
            current_path: None,
            saved_source: source.clone(),
            source,
            parsed,
            scroll_to_anchor: None,
            last_modified: None,
        }
    }

    pub fn new_empty(id: u64) -> Self {
        let source = "# New Document\n\nStart writing Markdown here...\n".to_string();
        let parsed = parse_markdown(&source);
        Self {
            id,
            current_path: None,
            saved_source: source.clone(),
            source,
            parsed,
            scroll_to_anchor: None,
            last_modified: None,
        }
    }

    pub fn from_file(id: u64, path: &Path) -> Result<Self, String> {
        let content = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let last_modified = fs::metadata(&abs).and_then(|m| m.modified()).ok();
        let parsed = parse_markdown(&content);
        Ok(Self {
            id,
            current_path: Some(abs),
            saved_source: content.clone(),
            source: content,
            parsed,
            scroll_to_anchor: None,
            last_modified,
        })
    }

    pub fn is_dirty(&self) -> bool {
        self.source != self.saved_source
    }

    pub fn title(&self) -> String {
        self.current_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled.md".to_string())
    }

    pub fn reparse(&mut self) {
        self.parsed = parse_markdown(&self.source);
    }

    pub fn save(&mut self) -> Result<Option<PathBuf>, String> {
        if let Some(path) = self.current_path.clone() {
            fs::write(&path, &self.source).map_err(|e| e.to_string())?;
            self.saved_source = self.source.clone();
            self.last_modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
            Ok(Some(path))
        } else {
            self.save_as()
        }
    }

    pub fn save_as(&mut self) -> Result<Option<PathBuf>, String> {
        let default_name = self
            .current_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "README.md".to_string());

        let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("Markdown", &["md", "markdown", "txt"])
            .save_file()
        else {
            return Ok(None);
        };

        fs::write(&path, &self.source).map_err(|e| e.to_string())?;
        let abs = fs::canonicalize(&path).unwrap_or(path);
        self.last_modified = fs::metadata(&abs).and_then(|m| m.modified()).ok();
        self.current_path = Some(abs.clone());
        self.saved_source = self.source.clone();
        Ok(Some(abs))
    }
}

pub struct WindowState {
    pub id: u64,
    pub viewport_id: ViewportId,
    pub is_root: bool,
    pub hidden_root: bool,
    pub tabs: Vec<DocumentTab>,
    pub closed_tabs: Vec<DocumentTab>,
    pub active_tab: usize,
    pub view_mode: ViewMode,
    pub show_sidebar: bool,
    pub show_help: bool,
    pub sidebar_tab: SidebarTab,
    pub workspace_root: Option<PathBuf>,
    pub workspace_tree: Vec<FolderNode>,
    pub show_find: bool,
    pub show_replace: bool,
    pub focus_find_input: bool,
    pub search_query: String,
    pub replace_query: String,
    pub zoom: f32,
    pub auto_reload: bool,
    pub last_watch_check: Instant,
    pub images: ImageCache,
    pub logo_texture: Option<TextureHandle>,
    pub fonts_configured: bool,
    pub theme_applied_dark: Option<bool>,
    pub last_title: String,
    pub copied_code_id: Option<(u64, Instant)>,
    pub status_toast: Option<(String, Instant)>,
    pub pending_action: Option<PendingAction>,
    pub allow_close: bool,
}

impl WindowState {
    pub fn new(id: u64, is_root: bool, tabs: Vec<DocumentTab>, view_mode: ViewMode) -> Self {
        let viewport_id = if is_root {
            ViewportId::ROOT
        } else {
            ViewportId::from_hash_of(("ghmd_window", id))
        };

        Self {
            id,
            viewport_id,
            is_root,
            hidden_root: false,
            tabs,
            closed_tabs: Vec::new(),
            active_tab: 0,
            view_mode,
            show_sidebar: true,
            show_help: false,
            sidebar_tab: SidebarTab::Outline,
            workspace_root: None,
            workspace_tree: Vec::new(),
            show_find: false,
            show_replace: false,
            focus_find_input: false,
            search_query: String::new(),
            replace_query: String::new(),
            zoom: 1.0,
            auto_reload: true,
            last_watch_check: Instant::now(),
            images: ImageCache::default(),
            logo_texture: None,
            fonts_configured: false,
            theme_applied_dark: None,
            last_title: String::new(),
            copied_code_id: None,
            status_toast: None,
            pending_action: None,
            allow_close: false,
        }
    }

    pub fn active(&self) -> &DocumentTab {
        let idx = self.active_tab.min(self.tabs.len().saturating_sub(1));
        &self.tabs[idx]
    }

    pub fn active_mut(&mut self) -> &mut DocumentTab {
        let idx = self.active_tab.min(self.tabs.len().saturating_sub(1));
        self.active_tab = idx;
        &mut self.tabs[idx]
    }

    pub fn has_dirty_tabs(&self) -> bool {
        self.tabs.iter().any(|t| t.is_dirty())
    }

    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), Instant::now()));
    }

    pub fn set_workspace(&mut self, root: PathBuf) {
        let tree = scan_markdown_tree(&root, 0, &mut 0);
        self.workspace_root = Some(root);
        self.workspace_tree = tree;
        self.show_sidebar = true;
        self.sidebar_tab = SidebarTab::Files;
    }
}

pub fn scan_markdown_tree(dir: &Path, depth: usize, total_entries: &mut usize) -> Vec<FolderNode> {
    if depth > 6 || *total_entries > 600 {
        return Vec::new();
    }
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for entry in read_dir.flatten() {
        if *total_entries > 600 {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || matches!(name.as_str(), "target" | "node_modules" | "dist") {
            continue;
        }
        if path.is_dir() {
            let children = scan_markdown_tree(&path, depth + 1, total_entries);
            if !children.is_empty() {
                *total_entries += 1;
                dirs.push(FolderNode::Dir {
                    name,
                    path,
                    children,
                });
            }
        } else if is_markdown_file(&path) {
            *total_entries += 1;
            files.push(FolderNode::File { name, path });
        }
    }

    dirs.sort_by(|a, b| node_name(a).to_lowercase().cmp(&node_name(b).to_lowercase()));
    files.sort_by(|a, b| node_name(a).to_lowercase().cmp(&node_name(b).to_lowercase()));
    dirs.extend(files);
    dirs
}

fn node_name(node: &FolderNode) -> &str {
    match node {
        FolderNode::Dir { name, .. } | FolderNode::File { name, .. } => name,
    }
}

pub fn is_markdown_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "md" | "markdown" | "mdown" | "mkd" | "mdx" | "txt"
            )
        })
        .unwrap_or(false)
}
