//! Purpose: Check a synthetic program and the ROM-backed boot slice.
//! Rationale: The window should not be the first place a reset vector is executed.
//! Assumptions: Owned ROM dumps are optional and live in TIEMU_RS_ROM_DIR.
//! Constraints: The ROM boot test stays ignored so CI can run without those dumps.
//! Reference: plans/20261216_185306_tiemu-rs.md

use std::path::PathBuf;

use m68k::Core;
use ti68k::{load, reset_cpu, run_slice, Machine, Model};

fn put_be32(buf: &mut [u8], offset: usize, value: u32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

fn pc_in_rom(machine: &Machine, pc: u32) -> bool {
    let layout = machine.layout();
    match layout.model {
        Model::Ti89 | Model::Ti92p | Model::V200 => (0x20_0000..0x60_0000).contains(&pc),
        Model::Ti89t => (0x80_0000..0xc0_0000).contains(&pc),
        Model::Ti92 => {
            let end = layout.rom_base + 0x20_0000;
            (layout.rom_base..end).contains(&pc)
        }
    }
}

#[test]
fn synthetic_ti92_program_runs_inside_one_slice() {
    let mut rom = vec![0xff; 512];
    rom[0x05] = 0x20;
    rom[0x65] = 0x01;
    put_be32(&mut rom, 0, 0x0000_4000);
    put_be32(&mut rom, 4, 0x0020_0008);
    rom[8..12].copy_from_slice(&[0x70, 0x01, 0x60, 0xfe]);
    let loaded = load(&rom).unwrap();
    let mut machine = loaded.machine;
    let mut cpu = Core::new();
    reset_cpu(&mut machine, &mut cpu).unwrap();
    let elapsed = run_slice(&mut machine, &mut cpu);
    assert!(elapsed >= machine.hardware().clocks().cycles_per_slice);
    assert!(!cpu.halted);
    assert_eq!(cpu.d[0], 1);
    assert_eq!(cpu.pc(), 0x0020_000a);
}

#[test]
#[ignore = "set TIEMU_RS_ROM_DIR to a directory of owned ROM dumps"]
fn rom_dir_runs_two_seconds_with_the_lcd_on() {
    let dir = std::env::var("TIEMU_RS_ROM_DIR").expect("TIEMU_RS_ROM_DIR");
    for name in ["ti89.rom", "ti89t.rom", "ti92.rom", "ti92p.rom", "v200.rom"] {
        let path = PathBuf::from(&dir).join(name);
        let bytes = std::fs::read(&path).unwrap_or_else(|err| panic!("{name}: {err}"));
        let loaded = load(&bytes).unwrap_or_else(|err| panic!("{name}: {err:?}"));
        let mut machine = loaded.machine;
        let mut cpu = Core::new();
        reset_cpu(&mut machine, &mut cpu).unwrap_or_else(|err| panic!("{name}: {err:?}"));
        for _ in 0..(2000 / 30) {
            run_slice(&mut machine, &mut cpu);
            assert!(!cpu.halted, "{name} halted at {:06x}", cpu.pc());
        }
        assert!(machine.screen_on(), "{name} left the LCD off");
        assert!(
            pc_in_rom(&machine, cpu.pc()),
            "{name} left the ROM at {:06x}",
            cpu.pc()
        );
    }
}
