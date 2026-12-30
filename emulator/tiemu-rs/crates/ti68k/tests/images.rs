//! Purpose: Check ROM detection and the reset SSP and PC for every image kind.
//! Rationale: A wrong model or a wrong vector sends AMS into unmapped memory.
//! Assumptions: A synthetic header is enough; these tests do not include a real ROM.
//! Constraints: Flash markers are searched from offset 0x12000. TI-92 vectors stay at offset 0.
//! Reference: plans/20261216_185306_tiemu-rs.md

use m68k::Core;
use ti68k::{load, reset_cpu, Hardware, ImageError, Model};

fn put_be32(buf: &mut [u8], offset: usize, value: u32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

fn flash_dump(id: u32, gate: u32, len: u16, msb: u8, ssp: u32, pc: u32) -> Vec<u8> {
    let marker = 0x1_2000;
    let mut rom = vec![0xff; marker + 12];
    rom[0x05] = msb;
    rom[0x65] = 0;
    put_be32(&mut rom, 0x104, 0x108);
    rom[0x108] = (len >> 8) as u8;
    rom[0x109] = len as u8;
    put_be32(&mut rom, 0x10a, id);
    put_be32(&mut rom, 0x108 + 22, gate);
    rom[marker..marker + 4].copy_from_slice(&[0xcc; 4]);
    put_be32(&mut rom, marker + 4, ssp);
    put_be32(&mut rom, marker + 8, pc);
    rom
}

fn img(calc: u8, hw: u8, msb: u8, flash: u8, version: &[u8; 5], payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0; 0x40 + payload.len()];
    bytes[..16].copy_from_slice(b"TiEmu img v2.00\0");
    bytes[0x10..0x14].copy_from_slice(&2u32.to_le_bytes());
    bytes[0x14..0x18].copy_from_slice(&0x40u32.to_le_bytes());
    bytes[0x18] = calc;
    bytes[0x19..0x1e].copy_from_slice(version);
    bytes[0x1e] = flash;
    bytes[0x20..0x24].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes[0x24] = hw;
    bytes[0x25] = msb;
    bytes[0x40..].copy_from_slice(payload);
    bytes
}

#[test]
fn raw_ti89_flash_resets_from_the_marker() {
    let dump = flash_dump(3, 2, 24, 0x20, 0x0004_0000, 0x0020_0080);
    let loaded = load(&dump).unwrap();
    assert_eq!(loaded.machine.layout().model, Model::Ti89);
    assert_eq!(loaded.machine.hardware(), Hardware::Hw2);
    assert!(loaded.machine.is_flash());
    assert_eq!(loaded.machine.layout().rom_base, 0x20_0000);
    let mut cpu = Core::new();
    let mut machine = loaded.machine;
    reset_cpu(&mut machine, &mut cpu).unwrap();
    assert_eq!(cpu.a[7], 0x0004_0000);
    assert_eq!(cpu.ssp, 0x0004_0000);
    assert_eq!(cpu.usp, 0);
    assert_eq!(cpu.pc(), 0x0020_0080);
    assert_eq!(cpu.sr, 0x2700);
}

#[test]
fn short_parameter_block_is_hardware_1() {
    let dump = flash_dump(3, 2, 6, 0x20, 0x0004_0000, 0x0020_0080);
    let loaded = load(&dump).unwrap();
    assert_eq!(loaded.machine.hardware(), Hardware::Hw1);
}

#[test]
fn patched_v200_base_is_a_ti92_plus() {
    let dump = flash_dump(8, 2, 24, 0x40, 0x0004_0000, 0x0020_0080);
    let loaded = load(&dump).unwrap();
    assert_eq!(loaded.machine.layout().model, Model::Ti92p);
    assert_eq!(loaded.machine.layout().rom_base, 0x40_0000);
}

#[test]
fn titanium_gate_array_selects_hardware_4() {
    let dump = flash_dump(9, 4, 24, 0x80, 0x0004_0000, 0x0080_0100);
    let loaded = load(&dump).unwrap();
    assert_eq!(loaded.machine.layout().model, Model::Ti89t);
    assert_eq!(loaded.machine.hardware(), Hardware::Hw4);
    assert_eq!(loaded.machine.layout().rom_size, 4 * 1024 * 1024);
    assert_eq!(loaded.machine.rom()[0x1_2000], 0xcc);
    assert_eq!(loaded.machine.rom().last(), Some(&0xff));
}

#[test]
fn raw_ti92_eprom_uses_the_vectors_at_the_start() {
    let mut rom = vec![0xff; 0x1_2020];
    rom[0x05] = 0x40;
    rom[0x65] = 0x01;
    put_be32(&mut rom, 0, 0x0004_2000);
    put_be32(&mut rom, 4, 0x0040_0100);
    rom[0x1_2000..0x1_2000 + 13].copy_from_slice(b"2.08\0AB/CD/EF");
    let loaded = load(&rom).unwrap();
    assert_eq!(loaded.machine.layout().model, Model::Ti92);
    assert_eq!(loaded.version, "2.08");
    assert_eq!(loaded.machine.layout().ram_size, 256 * 1024);
    assert!(!loaded.machine.is_flash());
    assert_eq!(loaded.machine.hardware(), Hardware::Hw1);
    let mut cpu = Core::new();
    let mut machine = loaded.machine;
    reset_cpu(&mut machine, &mut cpu).unwrap();
    assert_eq!(cpu.a[7], 0x0004_2000);
    assert_eq!(cpu.pc(), 0x0040_0100);
}

#[test]
fn unknown_version_stays_on_the_ti92_v1_map() {
    let mut rom = vec![0xff; 0x1_2020];
    rom[0x05] = 0x20;
    rom[0x65] = 0x01;
    let loaded = load(&rom).unwrap();
    assert_eq!(loaded.version, "?.??");
    assert_eq!(loaded.machine.layout().ram_size, 128 * 1024);
    assert_eq!(loaded.machine.layout().rom_base, 0x20_0000);
}

#[test]
fn missing_flash_marker_has_no_reset_vector() {
    let mut dump = flash_dump(3, 2, 24, 0x20, 0, 0);
    dump[0x1_2000..0x1_2004].fill(0xff);
    let loaded = load(&dump).unwrap();
    let mut cpu = Core::new();
    let mut machine = loaded.machine;
    assert_eq!(
        reset_cpu(&mut machine, &mut cpu),
        Err(ImageError::NoResetVector)
    );
}

#[test]
fn img_v2_header_selects_the_model() {
    let payload = flash_dump(3, 2, 24, 0x20, 0x0004_0000, 0x0020_0080);
    let file = img(2, 3, 0x20, 2, b"2.09\0", &payload);
    let loaded = load(&file).unwrap();
    assert_eq!(loaded.machine.layout().model, Model::Ti89);
    assert_eq!(loaded.machine.hardware(), Hardware::Hw3);
    assert_eq!(loaded.version, "2.09");
    let mut cpu = Core::new();
    let mut machine = loaded.machine;
    reset_cpu(&mut machine, &mut cpu).unwrap();
    assert_eq!(cpu.pc(), 0x0020_0080);
}

#[test]
fn img_v2_ti92_version_picks_the_ram_size() {
    let mut payload = vec![0xff; 16];
    put_be32(&mut payload, 0, 0x0002_0000);
    put_be32(&mut payload, 4, 0x0040_0000);
    let v2 = img(1, 1, 0x40, 0, b"2.05\0", &payload);
    let loaded = load(&v2).unwrap();
    assert_eq!(loaded.machine.layout().ram_size, 256 * 1024);
    let v1 = img(1, 1, 0x20, 0, b"1.12\0", &payload);
    let loaded = load(&v1).unwrap();
    assert_eq!(loaded.machine.layout().ram_size, 128 * 1024);
}

#[test]
fn rejects_a_short_dump_and_a_bad_header() {
    assert!(matches!(load(&[0; 100]), Err(ImageError::TooSmall)));
    let mut bad = vec![0; 0x40];
    bad[..16].copy_from_slice(b"TiEmu img v2.00\0");
    bad[0x10..0x14].copy_from_slice(&1u32.to_le_bytes());
    assert!(matches!(load(&bad), Err(ImageError::BadImage)));
    let dump = flash_dump(0, 2, 24, 0x20, 0, 0);
    assert!(matches!(load(&dump), Err(ImageError::BadImage)));
}

#[test]
fn eight_mib_dump_is_truncated_to_four() {
    let mut dump = vec![0xff; 8 * 1024 * 1024];
    let head = flash_dump(8, 2, 24, 0x20, 0x0004_0000, 0x0020_0100);
    dump[..head.len()].copy_from_slice(&head);
    let loaded = load(&dump).unwrap();
    assert_eq!(loaded.machine.layout().model, Model::V200);
    assert_eq!(loaded.machine.rom().len(), 4 * 1024 * 1024);
}
