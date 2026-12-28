//! The dottedlines window. Finds the data folder and starts the app.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod advice;
mod app;
mod bar;
mod charts;
mod custom;
mod diplomacy;
mod firms;
mod forces;
mod government;
mod hud;
mod lab;
mod map_gl;
mod menu;
mod military;
mod nation;
mod overlay;
mod plans;
mod play;
mod provinces;
mod spies;
mod style;
mod symbols;
mod view;

use std::path::PathBuf;

/// The folder that holds `data`, `mods` and `saves`: next to the program when
/// it is installed, or the repository when it runs from source.
fn root() -> PathBuf {
    let exe = std::env::current_exe().ok();
    let beside = exe.as_deref().and_then(|e| e.parent()).map(PathBuf::from);
    let source = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    [beside, std::env::current_dir().ok(), Some(source)]
        .into_iter()
        .flatten()
        .find(|p| p.join("data/rules.toml").is_file())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("dottedlines")
            .with_inner_size([1440.0, 860.0])
            .with_min_inner_size([1000.0, 640.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "dottedlines",
        options,
        Box::new(|cc| {
            style::apply(&cc.egui_ctx);
            Ok(Box::new(app::App::new(root())))
        }),
    )
}
