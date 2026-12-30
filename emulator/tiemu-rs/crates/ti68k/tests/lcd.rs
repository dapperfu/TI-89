//! Purpose: Check that the LCD plane reads the top-left of the 240-dot RAM image.
//! Rationale: The window paints this buffer, so the bit order has to match the ASIC.
//! Assumptions: Hardware 2 starts with the plane at $4C00 and the screen enabled.
//! Constraints: The read does not go through the IO or protection path.
//! Reference: plans/20261216_185306_tiemu-rs.md

use m68k::Bus;
use ti68k::{Machine, Model};

#[test]
fn top_left_bit_is_the_first_pixel() {
    let mut machine = Machine::new(Model::Ti89.layout());
    machine.write8(0x4c00, 0x80);
    let plane = machine.lcd_plane();
    assert_eq!(plane.len(), 160 * 100);
    assert_eq!(plane[0], 255);
    assert_eq!(plane[1], 0);
    machine.write8(0x4c00 + 30, 0x01);
    let plane = machine.lcd_plane();
    assert_eq!(plane[160 + 7], 255);
}

#[test]
fn two_planes_for_equal_time_make_mid_gray() {
    let mut machine = Machine::new(Model::Ti89.layout());
    machine.write8(0x4c00, 0x80);
    machine.advance(1_000);
    machine.write8(0x70_0017, 1);
    machine.advance(1_000);
    let frame = machine.lcd_frame();
    assert_eq!(frame[0], 127);
    assert_eq!(frame[1], 0);
}
