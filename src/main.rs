#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod compositor;
mod export;
mod media;
mod model;
mod time;
mod timeline_ops;
mod ui;

use egui::IconData;
use ui::state::OpenCutApp;

fn create_app_icon() -> IconData {
    let png_bytes = include_bytes!("../assets/opencut.png");
    let img = image::load_from_memory(png_bytes)
        .expect("Embedded OpenCut icon PNG should decode")
        .to_rgba8();
    let (width, height) = img.dimensions();
    IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("OpenCut Classic — Native Rust Video Editor")
            .with_inner_size([1440.0, 880.0])
            .with_min_inner_size([1000.0, 640.0])
            .with_drag_and_drop(true)
            .with_icon(create_app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "OpenCut Classic",
        options,
        Box::new(|cc| Ok(Box::new(OpenCutApp::new(cc)))),
    )
}
