//! SPDX-License-Identifier: GPL-2.0-or-later
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([560.0, 1060.0])
            .with_min_inner_size([340.0, 420.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "TI-89 Titanium",
        options,
        Box::new(|cc| Ok(Box::new(titanium::app::App::new(cc)))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {}
