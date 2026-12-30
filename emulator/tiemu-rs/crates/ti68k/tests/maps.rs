//! Purpose: Check ghosting and unmapped reads for every TI-68k memory map.
//! Rationale: A ROM boots only when RAM and flash aliases match the calculator.
//! Assumptions: Fresh RAM is zero and fresh ROM is 0xFF. IO bytes start at zero.
//! Constraints: These tests do not run flash commands or ASIC side effects.
//! Reference: plans/20261216_185306_tiemu-rs.md

use m68k::Bus;
use ti68k::{Hardware, Layout, Machine, Model, Ti92Revision};

fn machine(layout: Layout) -> Machine {
    Machine::new(layout)
}

fn program(mac: &mut Machine, addr: u32, value: u8) {
    mac.write8(addr, 0x50);
    mac.write8(addr, 0x10);
    mac.write8(addr, 0x10);
    mac.write8(addr, value);
    mac.write8(addr, 0xff);
    mac.write8(addr, 0xff);
}

#[test]
fn ti89_ram_and_rom_ghost_and_unmapped_is_0x14() {
    let mut mac = machine(Model::Ti89.layout());
    mac.write8(0x0000_0010, 0xab);
    assert_eq!(mac.read8(0x04_0010), 0xab);
    assert_eq!(mac.read8(0x1c_0010), 0xab);
    program(&mut mac, 0x22_0010, 0x5a);
    assert_eq!(mac.read8(0x42_0010), 0x5a);
    assert_eq!(mac.read8(0x22_0010), 0x5a);
    assert_eq!(mac.read8(0x20_0000), 0xff);
    assert_eq!(mac.read8(0x80_0000), 0x14);
    assert_eq!(mac.read16(0x80_0000), 0x1414);
    assert_eq!(mac.read32(0xc0_0000), 0x1414_1414);
    mac.write8(0x80_0000, 0xff);
    assert_eq!(mac.read8(0x80_0000), 0x14);
}

#[test]
fn ti89_io_windows() {
    let mut mac = machine(Model::Ti89.layout());
    mac.write8(0x60_0005, 0x3c);
    assert_eq!(mac.read8(0x60_0025), 0x3c);
    assert_eq!(mac.read8(0x6f_0005), 0x3c);
    mac.write8(0x70_0001, 0x77);
    assert_eq!(mac.read8(0x70_0001), 0x77);
    assert_eq!(mac.read8(0x70_0020), 0x14);
    assert_eq!(mac.read8(0x71_0000), 0x14);
}

#[test]
fn titanium_mirrors_ram_three_times_and_places_flash_at_8mb() {
    let mut mac = machine(Model::Ti89t.layout());
    mac.write8(0x00_0120, 0x42);
    assert_eq!(mac.read8(0x20_0120), 0x42);
    assert_eq!(mac.read8(0x40_0120), 0x42);
    assert_eq!(mac.read8(0x10_0000), 0x14);
    program(&mut mac, 0x82_2004, 0x99);
    assert_eq!(mac.read8(0x82_2004), 0x99);
    assert_eq!(mac.read8(0x20_0004), 0);
    mac.write8(0x70_00ff, 0x11);
    assert_eq!(mac.read8(0x70_00ff), 0x11);
    assert_eq!(mac.read8(0x70_0100), 0x14);
    mac.write8(0x71_0002, 0x22);
    assert_eq!(mac.read8(0x71_0002), 0x22);
    assert_eq!(mac.layout().io2_size, 256);
    assert_eq!(mac.layout().io3_size, 256);
    assert_eq!(mac.layout().lcd_width, 160);
}

#[test]
fn v200_rom_uses_an_offset_and_is_four_megabytes() {
    let mut mac = machine(Model::V200.layout());
    assert_eq!(mac.read8(0x20_0000), 0xff);
    program(&mut mac, 0x22_0000, 0x11);
    program(&mut mac, 0x5f_ffff, 0x22);
    assert_eq!(mac.read8(0x22_0000), 0x11);
    assert_eq!(mac.read8(0x5f_ffff), 0x22);
    assert_eq!(mac.read8(0x20_0000), 0xff);
    assert_eq!(mac.read8(0x60_0000), 0x04);
    assert_eq!(mac.layout().rom_size, 4 * 1024 * 1024);
    assert_eq!(mac.layout().lcd_width, 240);
}

#[test]
fn ti92_v1_and_v2_use_different_rom_windows() {
    let mut v1 = machine(Layout::ti92(Ti92Revision::V1));
    v1.write8(0x0000, 0x7e);
    assert_eq!(v1.read8(0x02_0000), 0x7e);
    v1.write8(0x20_0000, 0x31);
    assert_eq!(v1.read8(0x30_0000), 0x31);
    assert_eq!(v1.read8(0x40_0000), 0x14);
    assert_eq!(v1.read8(0x70_0000), 0x14);
    assert!(!v1.layout().hardware_protection);
    v1.set_ram_size(256 * 1024);
    v1.write8(0x02_0000, 0x55);
    assert_eq!(v1.read8(0x0000), 0x7e);
    assert_eq!(v1.read8(0x02_0000), 0x55);

    let mut v2 = machine(Layout::ti92(Ti92Revision::V2));
    v2.write8(0x40_0010, 0x66);
    assert_eq!(v2.read8(0x40_0010), 0x66);
    assert_eq!(v2.read8(0x20_0010), 0x14);
    assert_eq!(v2.layout().ram_size, 256 * 1024);
    assert_eq!(v2.layout().rom_base, 0x40_0000);
}

#[test]
fn ti92_plus_mirrors_two_megabytes_of_rom_across_four() {
    let mut mac = machine(Model::Ti92p.layout());
    program(&mut mac, 0x22_0008, 0x44);
    assert_eq!(mac.read8(0x42_0008), 0x44);
    assert_eq!(mac.layout().rom_base, 0x40_0000);
    assert_eq!(mac.layout().lcd_height, 128);
    assert!(mac.layout().hardware_protection);
}

#[test]
fn clocks_follow_the_asic_generation() {
    assert_eq!(Hardware::Hw1.clocks().cycles_per_slice, 300_000);
    assert_eq!(Hardware::Hw1.clocks().asic_period, 427);
    assert_eq!(Hardware::Hw2.clocks().cycles_per_slice, 360_000);
    assert_eq!(Hardware::Hw3.clocks().asic_period, 732);
    assert_eq!(Hardware::Hw4.clocks().cpu_hz, 16_000_000);
    assert_eq!(Hardware::Hw4.clocks().asic_period, 977);
    assert_eq!(Model::Ti92.default_hardware(), Hardware::Hw1);
    assert_eq!(Model::Ti89t.default_hardware(), Hardware::Hw3);
    assert_eq!(Model::V200.default_hardware(), Hardware::Hw2);
}
