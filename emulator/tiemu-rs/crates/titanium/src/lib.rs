//! TI-89 Titanium for the web and the desktop. The machine is TiEmu's, ported to Rust.
//!
//! SPDX-License-Identifier: GPL-2.0-or-later

pub mod app;
pub mod emu;
#[path = "../../tiemu/src/keys.rs"]
pub mod keys;
pub mod pack;
pub mod platform;
pub mod remote;
pub mod shot;
#[path = "../../tiemu/src/skin.rs"]
pub mod skin;
pub mod typing;

use ti68k::Key;

/// TiEmu's "TI-89 Titanium" skin by Iñaki Navarro.
pub const SKIN: &[u8] = include_bytes!("../../../../skins/ti89t.skn");

/// TiEmu's PC keyboard layout for the TI-89.
pub const KEYMAP: &str = include_str!("../../../../skins/ti89.map");

/// Every key on the TI-89 Titanium.
pub const KEYS: [Key; 50] = [
    Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::Second, Key::Shift, Key::Escape, Key::Left,
    Key::Right, Key::Up, Key::Down, Key::Diamond, Key::Alpha, Key::Apps, Key::Home, Key::Mode,
    Key::Catalog, Key::Backspace, Key::Clear, Key::X, Key::Y, Key::Z, Key::T, Key::Power,
    Key::Equals, Key::LParen, Key::RParen, Key::Comma, Key::Divide, Key::Pipe, Key::D7, Key::D8,
    Key::D9, Key::Multiply, Key::Ee, Key::D4, Key::D5, Key::D6, Key::Minus, Key::Store, Key::D1,
    Key::D2, Key::D3, Key::Plus, Key::On, Key::D0, Key::Period, Key::Negate, Key::Enter1,
];

/// Start the calculator in the page's `#calculator` canvas.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use eframe::egui::{Event, Key};
    use wasm_bindgen::JsCast;

    eframe::WebLogger::init(log::LevelFilter::Warn).ok();
    let options = eframe::WebOptions {
        // Browser shortcuts such as reload, zoom, and developer tools keep working.
        should_prevent_default: Box::new(|event| match event {
            Event::Key { key, modifiers, .. } => {
                !(modifiers.command || modifiers.alt || matches!(key, Key::F11 | Key::F12))
            }
            _ => true,
        }),
        ..Default::default()
    };
    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window().and_then(|w| w.document()).expect("a page");
        let canvas = document
            .get_element_by_id("calculator")
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .expect("the #calculator canvas");
        let result = eframe::WebRunner::new()
            .start(canvas, options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
            .await;
        if let Some(status) = document.get_element_by_id("status") {
            match result {
                Ok(()) => status.remove(),
                Err(e) => status.set_text_content(Some(&format!("The calculator could not start: {e:?}"))),
            }
        }
    });
}
