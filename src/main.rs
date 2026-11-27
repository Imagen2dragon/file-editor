#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod export;
mod highlighter;
mod markdown;
mod math;
mod renderer;
mod sample;
mod tab;
mod theme;

use std::path::PathBuf;
use std::sync::Arc;

use app::{GhmdApp, load_app_icon};

fn main() -> eframe::Result {
    let initial_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1240.0, 820.0])
        .with_min_inner_size([720.0, 500.0])
        .with_drag_and_drop(true);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "GHMD",
        options,
        Box::new(move |cc| Ok(Box::new(GhmdApp::new(cc, initial_paths)))),
    )
}
