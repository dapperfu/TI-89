//! TI-68k calculator machine: memory maps, ASIC, flash, keyboard, and LCD.

#![forbid(unsafe_code)]

mod asic;
mod image;
mod memory;
mod model;
mod run;
mod state;

pub use asic::{Asic, Guard, Key};
pub use image::{from_upgrade, load, os_version, reset_cpu, ImageError, LoadedImage};
pub use m68k::ADDR_MASK;
pub use memory::Machine;
pub use model::{Clocks, Hardware, Layout, Model, Ti92Revision};
pub use run::{run_cycles, run_one, run_slice};
pub use state::{
    load as load_state, load_volatile, save as save_state, save_volatile, StateError,
};
