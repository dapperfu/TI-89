//! Purpose: Start the tiemu-rs window.
//! Rationale: The desktop crate is the eframe front end for the calculator core.
//! Assumptions: A display is present when the binary is launched. Tests do not open one.
//! Constraints: The process exits when the window cannot be created.
//! Reference: plans/20261216_185306_tiemu-rs.md

#![forbid(unsafe_code)]

mod app;
mod debug;
mod host;
mod keys;
mod skin;

fn main() {
    if let Err(err) = app::run() {
        eprintln!("tiemu-rs: {err}");
        std::process::exit(1);
    }
}
