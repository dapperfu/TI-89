//! Purpose: Check that a state file resumes the CPU, the RAM, and the contrast.
//! Rationale: A portable save is only useful if the loaded machine matches the one that was stored.
//! Assumptions: The file is version 1 and little-endian.
//! Constraints: The test does not use a ROM image.
//! Reference: plans/20261216_185306_tiemu-rs.md

use m68k::{Bus, Core};
use ti68k::{load_state, save_state, Machine, Model, StateError};

#[test]
fn a_state_file_restores_the_cpu_and_the_screen() {
    let mut machine = Machine::new(Model::Ti89.layout());
    machine.write8(0x4c00, 0x80);
    machine.write8(0x0060_001d, 12);
    let mut cpu = Core::new();
    cpu.d[0] = 0x42;
    let bytes = save_state(&machine, &cpu);
    let (loaded, cpu) = load_state(&bytes).unwrap();
    assert_eq!(cpu.d[0], 0x42);
    assert_eq!(loaded.contrast(), machine.contrast());
    assert_eq!(loaded.lcd_plane()[0], 255);
    assert_eq!(loaded.layout().model, Model::Ti89);
}

#[test]
fn a_short_file_is_rejected() {
    assert!(matches!(load_state(b"trstate\0"), Err(StateError::Truncated)));
    assert!(matches!(
        load_state(b"nope    xxxx"),
        Err(StateError::BadMagic)
    ));
}
