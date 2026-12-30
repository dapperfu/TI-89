//! What a web page can ask of the calculator: open a file, send programs, and see how that went.
//!
//! The page and the window share one thread but not one owner, so requests wait here until the
//! next frame picks them up. SPDX-License-Identifier: GPL-2.0-or-later

use std::cell::RefCell;

/// A file's name and contents.
pub type File = (String, Vec<u8>);

/// How the calculator and the last batch of programs are doing.
#[derive(Clone, Default)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(getter_with_clone))]
pub struct Status {
    /// The running OS, empty until the calculator has started.
    pub os: String,
    /// TI's own OS is running, which the TI-BASIC programs need.
    pub ams: bool,
    /// Programs in the current or last batch.
    pub total: usize,
    pub sent: usize,
    /// One line for each program that did not arrive.
    pub failed: Vec<String>,
}

impl Status {
    pub fn left(&self) -> usize {
        self.total - self.sent - self.failed.len()
    }
}

#[derive(Default)]
struct Desk {
    open: Vec<File>,
    send: Vec<File>,
    status: Status,
}

thread_local! {
    static DESK: RefCell<Desk> = RefCell::default();
}

/// Files to open and programs to send since the last call.
pub fn take() -> (Vec<File>, Vec<File>) {
    DESK.with_borrow_mut(|d| (std::mem::take(&mut d.open), std::mem::take(&mut d.send)))
}

/// Queue programs, as a page would.
pub fn send(files: Vec<File>) {
    DESK.with_borrow_mut(|d| d.send.extend(files));
}

pub fn publish(status: &Status) {
    DESK.with_borrow_mut(|d| d.status.clone_from(status));
}

#[cfg(target_arch = "wasm32")]
mod js {
    use super::{Status, DESK};
    use wasm_bindgen::prelude::wasm_bindgen;

    /// Open any file as if it had been dropped on the calculator. An OS asks before it installs.
    #[wasm_bindgen(js_name = openFile)]
    pub fn open_file(name: String, bytes: Vec<u8>) {
        DESK.with_borrow_mut(|d| d.open.push((name, bytes)));
    }

    /// Queue one program. The queue waits for TI's OS to be running and idle.
    #[wasm_bindgen(js_name = sendProgram)]
    pub fn send_program(name: String, bytes: Vec<u8>) {
        DESK.with_borrow_mut(|d| d.send.push((name, bytes)));
    }

    #[wasm_bindgen]
    pub fn status() -> Status {
        DESK.with_borrow(|d| d.status.clone())
    }
}
