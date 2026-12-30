//! Motorola 68000 interpreter.
//!
//! The execution engine lives in the sibling modules. This crate has no TI types.

#![forbid(unsafe_code)]

mod alu;
mod bus;
mod cpu;
mod disasm;

pub use bus::{Bus, RamBus};
pub use cpu::{Core, CoreState};
pub use disasm::{disassemble, Insn};

pub const ADDR_MASK: u32 = 0x00ff_ffff;
