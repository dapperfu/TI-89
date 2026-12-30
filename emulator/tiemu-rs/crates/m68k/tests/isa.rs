//! Purpose: Exercise the 68000 ISA without a calculator ROM.
//! Rationale: Booting AMS depends on shifts, branches, BCD, and the exception model.
//! Assumptions: Reset vectors live at the start of RamBus. Handlers are even addresses.
//! Constraints: Cycle numbers are the M68000 user-manual figures the interpreter publishes.
//! Reference: plans/20261216_185306_tiemu-rs.md

use m68k::{Bus, Core, RamBus};

fn boot(code: &[(u32, u16)]) -> (Core, RamBus) {
    let mut bus = RamBus::new(0x2000);
    bus.poke32(0, 0x1000);
    bus.poke32(4, 0x0400);
    for vector in 2..64 {
        bus.poke32(vector * 4, 0x0800);
    }
    for (addr, word) in code {
        bus.poke16(*addr, *word);
    }
    let mut cpu = Core::new();
    cpu.reset(&mut bus);
    (cpu, bus)
}

fn words(base: u32, values: &[u16]) -> Vec<(u32, u16)> {
    values
        .iter()
        .enumerate()
        .map(|(i, word)| (base + (i as u32) * 2, *word))
        .collect()
}

fn sr_xnzvc(cpu: &Core) -> u16 {
    cpu.sr & 0x1f
}

#[test]
fn moveq_nop_and_flags() {
    let code = words(0x400, &[0x702a, 0x4e71, 0x7000]);
    let (mut cpu, mut bus) = boot(&code);
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.d[0], 0x2a);
    assert_eq!(cpu.pc(), 0x402);
    assert_eq!(sr_xnzvc(&cpu), 0);
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.pc(), 0x404);
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.d[0], 0);
    assert_eq!(sr_xnzvc(&cpu), 0x04);
}

#[test]
fn moveq_sign_extends() {
    let code = words(0x400, &[0x7080]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0], 0xffff_ff80);
    assert_ne!(cpu.sr & 0x08, 0);
}

#[test]
fn add_byte_and_long_flags() {
    let code = words(0x400, &[0xd200, 0xd280]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0xff;
    cpu.d[1] = 0x01;
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.d[1] & 0xff, 0x00);
    assert_eq!(sr_xnzvc(&cpu) & 0x15, 0x15);
    cpu.d[0] = 0x7fff_ffff;
    cpu.d[1] = 1;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.d[1], 0x8000_0000);
    assert_ne!(cpu.sr & 0x02, 0);
    assert_ne!(cpu.sr & 0x08, 0);
}

#[test]
fn addi_byte_carry_and_cmpi() {
    let code = words(0x400, &[0x0600, 0x0001, 0x0c00, 0x0000]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0xff;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.d[0] & 0xff, 0);
    assert_eq!(sr_xnzvc(&cpu) & 0x15, 0x15);
    assert_eq!(cpu.step(&mut bus), 8);
    assert_ne!(cpu.sr & 0x04, 0);
    assert_eq!(cpu.d[0] & 0xff, 0);
}

#[test]
fn addq_to_address_register_skips_flags() {
    let code = words(0x400, &[0x5248]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x10;
    cpu.sr |= 0x1f;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.a[0], 0x11);
    assert_eq!(sr_xnzvc(&cpu), 0x1f);
}

#[test]
fn addx_sticky_zero() {
    let code = words(0x400, &[0x7000, 0xd101]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.step(&mut bus);
    assert_ne!(cpu.sr & 0x04, 0);
    cpu.d[0] = 0x00;
    cpu.d[1] = 0x00;
    cpu.sr |= 0x10;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xff, 0x01);
    assert_eq!(cpu.sr & 0x04, 0);
}

#[test]
fn abcd_decimal() {
    let code = words(0x400, &[0xc101]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0x19;
    cpu.d[1] = 0x01;
    cpu.sr |= 0x04;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xff, 0x20);
    assert_eq!(cpu.sr & 0x11, 0);
    assert_eq!(cpu.sr & 0x04, 0);
}

#[test]
fn sbcd_and_nbcd() {
    let code = words(0x400, &[0x8101, 0x4800]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0x20;
    cpu.d[1] = 0x01;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xff, 0x19);
    cpu.d[0] = 0x00;
    cpu.sr |= 0x10;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xff, 0x99);
    assert_ne!(cpu.sr & 0x11, 0);
}

#[test]
fn logic_and_eor_not() {
    let code = words(0x400, &[0xc041, 0x8240, 0xb141, 0x4600]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0x0ff0;
    cpu.d[1] = 0x00ff;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xffff, 0x00f0);
    cpu.d[0] = 0x0f0f;
    cpu.d[1] = 0x00ff;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[1] & 0xffff, 0x0fff);
    cpu.d[0] = 0x00ff;
    cpu.d[1] = 0x0f0f;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[1] & 0xffff, 0x0ff0);
    cpu.d[0] = 0x0f;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xff, 0xf0);
    assert_eq!(cpu.sr & 0x03, 0);
}

#[test]
fn shifts_and_rotate_through_zero_count() {
    let code = words(0x400, &[0xe348, 0xe300, 0xe230, 0xe308]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0x0001;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.d[0] & 0xffff, 0x0002);
    assert_eq!(cpu.sr & 0x11, 0);
    cpu.d[0] = 0x80;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.d[0] & 0xff, 0x00);
    assert_eq!(sr_xnzvc(&cpu) & 0x17, 0x17);
    cpu.d[0] = 0x01;
    cpu.d[1] = 0;
    cpu.sr |= 0x10;
    assert_eq!(cpu.step(&mut bus), 6);
    assert_eq!(cpu.d[0] & 0xff, 0x01);
    assert_ne!(cpu.sr & 0x01, 0);
    cpu.d[0] = 0x01;
    cpu.sr &= !0x10;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.d[0] & 0xff, 0x02);
    assert_eq!(cpu.sr & 0x11, 0);
}

#[test]
fn mul_and_div() {
    let code = words(0x400, &[0xc0c1, 0xc1c1, 0x80c1]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 6;
    cpu.d[1] = 7;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0], 42);
    cpu.d[0] = 0xffff_fffb;
    cpu.d[1] = 2;
    assert_eq!(cpu.step(&mut bus), 42);
    assert_eq!(cpu.d[0], (-10i32) as u32);
    cpu.d[0] = 100;
    cpu.d[1] = 7;
    let divu = cpu.step(&mut bus);
    assert!((76..=136).contains(&divu), "{divu}");
    assert_eq!(cpu.d[0] & 0xffff, 14);
    assert_eq!((cpu.d[0] >> 16) & 0xffff, 2);
    let code = words(0x400, &[0x80c0]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0;
    cpu.d[1] = 5;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x800);
}

#[test]
fn branches_bsr_and_rts() {
    let code = words(0x400, &[0x6004, 0x7001, 0x4e71, 0x6102, 0x4e71, 0x4e75]);
    let (mut cpu, mut bus) = boot(&code);
    assert_eq!(cpu.step(&mut bus), 10);
    assert_eq!(cpu.pc(), 0x406);
    assert_eq!(cpu.d[0], 0);
    cpu.step(&mut bus);
    assert_eq!(cpu.a[7], 0x0ffc);
    assert_eq!(bus.read32(0x0ffc), 0x408);
    assert_eq!(cpu.pc(), 0x40a);
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.pc(), 0x408);
    let (mut cpu, mut bus) = boot(&words(0x400, &[0x6100, 0x0004, 0x7002, 0x4e75]));
    cpu.step(&mut bus);
    assert_eq!(bus.read32(cpu.a[7]), 0x404);
    assert_eq!(cpu.pc(), 0x406);
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.pc(), 0x404);
}

#[test]
fn bcc_not_taken_and_dbra() {
    let code = words(0x400, &[0x7000, 0x6602, 0x51c8, 0xfffe, 0x7009]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.pc(), 0x404);
    assert_eq!(cpu.d[0], 0);
    cpu.d[0] = 2;
    assert_eq!(cpu.step(&mut bus), 10);
    assert_eq!(cpu.d[0] & 0xffff, 1);
    assert_eq!(cpu.pc(), 0x404);
    assert_eq!(cpu.step(&mut bus), 10);
    assert_eq!(cpu.d[0] & 0xffff, 0);
    assert_eq!(cpu.step(&mut bus), 14);
    assert_eq!(cpu.d[0] & 0xffff, 0xffff);
    assert_eq!(cpu.pc(), 0x408);
}

#[test]
fn scc_true_and_false() {
    let code = words(0x400, &[0x7000, 0x57c0, 0x51c1]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 6);
    assert_eq!(cpu.d[0] & 0xff, 0xff);
    cpu.d[1] = 0xff;
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.d[1] & 0xff, 0x00);
}

#[test]
fn lea_pea_jsr() {
    let code = words(0x400, &[0x43d0, 0x4850, 0x4e90, 0x4e71]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x1234;
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.a[1], 0x1234);
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!(bus.read32(cpu.a[7]), 0x1234);
    cpu.a[0] = 0x40a;
    cpu.step(&mut bus);
    assert_eq!(bus.read32(cpu.a[7]), 0x406);
    assert_eq!(cpu.pc(), 0x40a);
}

#[test]
fn link_unlk_and_a7_byte_step() {
    let code = words(0x400, &[0x4e56, 0xfffc, 0x4e5e, 0x1e1f]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[6] = 0x1111;
    let sp = cpu.a[7];
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(bus.read32(cpu.a[6]), 0x1111);
    assert_eq!(cpu.a[7], cpu.a[6].wrapping_sub(4));
    cpu.step(&mut bus);
    assert_eq!(cpu.a[6], 0x1111);
    assert_eq!(cpu.a[7], sp);
    cpu.a[7] = 0x500;
    bus.poke8(0x500, 0xab);
    cpu.step(&mut bus);
    assert_eq!(cpu.d[7] & 0xff, 0xab);
    assert_eq!(cpu.a[7], 0x502);
}

#[test]
fn movem_round_trip() {
    let code = words(0x400, &[0x4890, 0x0003, 0x4cd8, 0x0001]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x300;
    cpu.d[0] = 0x1111;
    cpu.d[1] = 0x2222;
    cpu.step(&mut bus);
    assert_eq!(bus.read16(0x300), 0x1111);
    assert_eq!(bus.read16(0x302), 0x2222);
    cpu.a[0] = 0x300;
    cpu.d[0] = 0;
    bus.poke32(0x300, 0x89ab_cdef);
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0], 0x89ab_cdef);
    assert_eq!(cpu.a[0], 0x304);
}

#[test]
fn movep_word() {
    let code = words(0x400, &[0x0108, 0x0004]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x600;
    bus.poke8(0x604, 0x12);
    bus.poke8(0x606, 0x34);
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xffff, 0x1234);
}

#[test]
fn bit_ops() {
    let code = words(0x400, &[0x0300, 0x08c0, 0x0000, 0x0880, 0x0000]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0x1;
    cpu.d[1] = 0;
    cpu.step(&mut bus);
    assert_eq!(cpu.sr & 0x04, 0);
    cpu.d[0] = 0;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 1, 1);
    assert_ne!(cpu.sr & 0x04, 0);
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 1, 0);
}

#[test]
fn clr_neg_tst_ext_swap_tas() {
    let code = words(0x400, &[0x4280, 0x4400, 0x4a00, 0x4880, 0x4840, 0x4ac0]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0xffff_ffff;
    assert_eq!(cpu.step(&mut bus), 6);
    assert_eq!(cpu.d[0], 0);
    assert_ne!(cpu.sr & 0x04, 0);
    cpu.d[0] = 1;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xff, 0xff);
    assert_ne!(cpu.sr & 0x19, 0);
    cpu.step(&mut bus);
    assert_ne!(cpu.sr & 0x08, 0);
    cpu.d[0] = 0x80;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xffff, 0xff80);
    cpu.d[0] = 0x1234_5678;
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.d[0], 0x5678_1234);
    cpu.d[0] = 0x01;
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.d[0] & 0xff, 0x81);
    assert_eq!(cpu.sr & 0x04, 0);
}

#[test]
fn chk_trap_and_pass() {
    let code = words(0x400, &[0x4181, 0x4181]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 5;
    cpu.d[1] = 9;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x402);
    cpu.d[0] = 0xffff;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x800);
    assert_ne!(cpu.sr & 0x08, 0);
}

#[test]
fn illegal_line_and_trap() {
    let (mut cpu, mut bus) = boot(&words(0x400, &[0x4afc]));
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x800);
    assert_eq!(bus.read32(cpu.a[7] + 2), 0x400);
    let (mut cpu, mut bus) = boot(&words(0x400, &[0xa000]));
    cpu.step(&mut bus);
    assert_eq!(bus.read32(cpu.a[7] + 2), 0x400);
    let (mut cpu, mut bus) = boot(&words(0x400, &[0xf000]));
    cpu.step(&mut bus);
    assert_eq!(bus.read32(cpu.a[7] + 2), 0x400);
    let (mut cpu, mut bus) = boot(&words(0x400, &[0x4e40]));
    bus.poke32(32 * 4, 0x900);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x900);
    assert_eq!(bus.read32(cpu.a[7] + 2), 0x402);
}

#[test]
fn m68010_opcodes_are_illegal() {
    for opcode in [0x4e74u16, 0x4e7a, 0x42c0] {
        let code = words(0x400, &[opcode]);
        let (mut cpu, mut bus) = boot(&code);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x800, "opcode {opcode:04x}");
    }
}

#[test]
fn stop_wakes_on_interrupt() {
    let code = words(0x400, &[0x4e72, 0x2000]);
    let (mut cpu, mut bus) = boot(&code);
    bus.poke32(30 * 4, 0x700);
    cpu.set_interrupt_level(6);
    assert_eq!(cpu.step(&mut bus), 4);
    assert!(cpu.stopped);
    assert_eq!(cpu.pc(), 0x404);
    assert_eq!(cpu.step(&mut bus), 44);
    assert!(!cpu.stopped);
    assert_eq!(cpu.pc(), 0x700);
    assert_eq!((cpu.sr >> 8) & 7, 6);
}

#[test]
fn level_seven_ignores_the_mask() {
    let code = words(0x400, &[0x4e71]);
    let (mut cpu, mut bus) = boot(&code);
    bus.poke32(31 * 4, 0x700);
    cpu.set_interrupt_level(7);
    assert_eq!(cpu.step(&mut bus), 44);
    assert_eq!(cpu.pc(), 0x700);
    assert_eq!(bus.read32(cpu.a[7] + 2), 0x400);
}

#[test]
fn user_stop_is_privileged() {
    let code = words(0x400, &[0x4e72, 0x2000]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.ssp = cpu.a[7];
    cpu.usp = 0x700;
    cpu.a[7] = cpu.usp;
    cpu.sr = 0;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x800);
    assert_ne!(cpu.sr & 0x2000, 0);
}

#[test]
fn address_error_on_odd_jump() {
    let code = words(0x400, &[0x4ed0]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 1;
    assert_eq!(cpu.step(&mut bus), 50);
    assert_eq!(cpu.pc(), 0x800);
    assert_eq!(cpu.a[7], 0x1000 - 14);
    assert_eq!(bus.read32(cpu.a[7] + 2), 1);
    assert_eq!(bus.read32(cpu.a[7] + 10), 0x402);
    assert_eq!(bus.read16(cpu.a[7]), 0x16);
}

#[test]
fn odd_word_write_raises_address_error() {
    let code = words(0x400, &[0x31c0, 0x0001]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x800);
    assert_eq!(bus.read32(cpu.a[7] + 2) & 1, 1);
    assert_eq!(bus.read16(cpu.a[7]), 0x05);
}

#[test]
fn rte_restores_sr_and_pc() {
    let code = words(0x400, &[0x4e73]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[7] = 0x900;
    bus.poke16(0x900, 0x0000);
    bus.poke32(0x902, 0x600);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x600);
    assert_eq!(cpu.sr & 0x2000, 0);
}

#[test]
fn reset_is_privileged_and_counted() {
    let code = words(0x400, &[0x4e70]);
    let (mut cpu, mut bus) = boot(&code);
    assert_eq!(cpu.step(&mut bus), 132);
    assert_eq!(cpu.reset_pulses, 1);
    assert_eq!(cpu.pc(), 0x402);
}

#[test]
fn cmpm_postincrements_both() {
    let code = words(0x400, &[0xb308]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x300;
    cpu.a[1] = 0x310;
    bus.poke8(0x300, 0x10);
    bus.poke8(0x310, 0x10);
    cpu.step(&mut bus);
    assert_ne!(cpu.sr & 0x04, 0);
    assert_eq!(cpu.a[0], 0x301);
    assert_eq!(cpu.a[1], 0x311);
}

#[test]
fn exg_and_move_usp() {
    let code = words(0x400, &[0xc141, 0x4e60]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 1;
    cpu.d[1] = 2;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0], 2);
    assert_eq!(cpu.d[1], 1);
    cpu.a[0] = 0x55;
    cpu.step(&mut bus);
    assert_eq!(cpu.usp, 0x55);
}

#[test]
fn andi_to_ccr() {
    let code = words(0x400, &[0x023c, 0x0000]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.sr |= 0x1f;
    cpu.step(&mut bus);
    assert_eq!(sr_xnzvc(&cpu), 0);
    assert_ne!(cpu.sr & 0x2000, 0);
}

#[test]
fn trace_stacks_the_next_instruction() {
    let code = words(0x400, &[0x4e71]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.sr |= 0x8000;
    assert_eq!(cpu.step(&mut bus), 38);
    assert_eq!(cpu.pc(), 0x800);
    assert_eq!(bus.read32(cpu.a[7] + 2), 0x402);
    assert_eq!(cpu.sr & 0x8000, 0);
}

#[test]
fn user_reset_is_privileged() {
    let code = words(0x400, &[0x4e70]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.ssp = cpu.a[7];
    cpu.usp = 0x700;
    cpu.a[7] = cpu.usp;
    cpu.sr = 0;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x800);
    assert_eq!(cpu.reset_pulses, 0);
}

#[test]
fn movea_sign_extends_without_touching_flags() {
    let code = words(0x400, &[0x307c, 0x8000]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.sr |= 0x1f;
    cpu.step(&mut bus);
    assert_eq!(cpu.a[0], 0xffff_8000);
    assert_eq!(sr_xnzvc(&cpu), 0x1f);
}

#[test]
fn movem_predecrement_stores_the_original_pointer() {
    let code = words(0x400, &[0x48e7, 0x0001]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[7] = 0x800;
    cpu.step(&mut bus);
    assert_eq!(cpu.a[7], 0x7fc);
    assert_eq!(bus.read32(0x7fc), 0x800);
}

#[test]
fn sub_adda_and_cmp() {
    let code = words(0x400, &[0x9200, 0xd0c0, 0xb0c0, 0xb200]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 1;
    cpu.d[1] = 0;
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.d[1] & 0xff, 0xff);
    assert_ne!(cpu.sr & 0x19, 0);
    cpu.d[0] = 0x8000;
    cpu.a[0] = 1;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.a[0], 0xffff_8001);
    cpu.a[0] = 0;
    cpu.d[0] = 0x8000;
    cpu.step(&mut bus);
    assert_eq!(cpu.a[0], 0);
    assert_eq!(cpu.sr & 0x05, 0x01);
    cpu.d[0] = 5;
    cpu.d[1] = 5;
    assert_eq!(cpu.step(&mut bus), 4);
    assert_ne!(cpu.sr & 0x04, 0);
}

#[test]
fn immediate_logic_and_subi() {
    let code = words(0x400, &[0x0000, 0x000f, 0x0a00, 0x00ff, 0x0440, 0x0001]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0xf0;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xff, 0xff);
    cpu.d[0] = 0x0f;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xff, 0xf0);
    cpu.d[0] = 0;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xffff, 0xffff);
    assert_ne!(cpu.sr & 0x19, 0);
}

#[test]
fn divs_quotient_and_overflow() {
    let code = words(0x400, &[0x81c1, 0x81c1]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = (-15i32) as u32;
    cpu.d[1] = 2;
    let divs = cpu.step(&mut bus);
    assert!((120..=158).contains(&divs), "{divs}");
    assert_eq!(cpu.d[0], 0xffff_fff9);
    cpu.d[0] = 0x0002_0000;
    cpu.d[1] = 1;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0], 0x0002_0000);
    assert_ne!(cpu.sr & 0x02, 0);
    assert_eq!(cpu.sr & 0x01, 0);
}

#[test]
fn rtr_trapv_and_negx() {
    let code = words(0x400, &[0x4e77]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[7] = 0x900;
    bus.poke16(0x900, 0x001f);
    bus.poke32(0x902, 0x600);
    assert_eq!(cpu.step(&mut bus), 20);
    assert_eq!(cpu.pc(), 0x600);
    assert_eq!(sr_xnzvc(&cpu), 0x1f);
    assert_ne!(cpu.sr & 0x2000, 0);
    let code = words(0x400, &[0x4e76, 0x4e76]);
    let (mut cpu, mut bus) = boot(&code);
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.pc(), 0x402);
    cpu.sr |= 0x02;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x800);
    assert_eq!(bus.read32(cpu.a[7] + 2), 0x404);
    let code = words(0x400, &[0x4000]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.sr |= 0x14;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xff, 0xff);
    assert_eq!(cpu.sr & 0x04, 0);
    assert_ne!(cpu.sr & 0x11, 0);
}

#[test]
fn addx_predecrement_and_abcd_memory() {
    let code = words(0x400, &[0xd308, 0xc308]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x310;
    cpu.a[1] = 0x320;
    bus.poke8(0x30f, 0x01);
    bus.poke8(0x31f, 0x09);
    assert_eq!(cpu.step(&mut bus), 18);
    assert_eq!(bus.read8(0x31f), 0x0a);
    assert_eq!(cpu.a[0], 0x30f);
    assert_eq!(cpu.a[1], 0x31f);
    cpu.a[0] = 0x310;
    cpu.a[1] = 0x320;
    bus.poke8(0x30f, 0x09);
    bus.poke8(0x31f, 0x01);
    cpu.step(&mut bus);
    assert_eq!(bus.read8(0x31f), 0x10);
}

#[test]
fn indexed_move_jmp_and_addq_eight() {
    let code = words(0x400, &[0x3030, 0x1000, 0x5000, 0x4ed0]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x300;
    cpu.d[1] = 4;
    bus.poke16(0x304, 0xabcd);
    assert_eq!(cpu.step(&mut bus), 14);
    assert_eq!(cpu.d[0] & 0xffff, 0xabcd);
    cpu.d[0] = 1;
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.d[0] & 0xff, 9);
    cpu.a[0] = 0x500;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.pc(), 0x500);
}

#[test]
fn dbeq_taken_condition_does_not_decrement() {
    let code = words(0x400, &[0x7200, 0x57c8, 0xfffc]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 5;
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!(cpu.d[0], 5);
    assert_eq!(cpu.pc(), 0x406);
}

#[test]
fn memory_shifts_and_rotates_keep_x_on_rol() {
    let code = words(0x400, &[0xe1d0, 0xe318, 0xe200, 0xe328]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x300;
    bus.poke16(0x300, 0x4000);
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!(bus.read16(0x300), 0x8000);
    assert_ne!(cpu.sr & 0x0a, 0);
    cpu.d[0] = 0x80;
    cpu.sr |= 0x10;
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.d[0] & 0xff, 0x01);
    assert_ne!(cpu.sr & 0x11, 0);
    cpu.d[0] = 0x80;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xff, 0xc0);
    cpu.d[0] = 0x01;
    cpu.d[1] = 0;
    cpu.sr |= 0x10;
    assert_eq!(cpu.step(&mut bus), 6);
    assert_eq!(cpu.d[0] & 0xff, 0x01);
    assert_eq!(cpu.sr & 0x01, 0);
    assert_ne!(cpu.sr & 0x10, 0);
}

#[test]
fn static_bit_ops_on_memory_and_movem_sign_extend() {
    let code = words(0x400, &[0x08d0, 0x0000, 0x0810, 0x0001, 0x4c90, 0x0001]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x300;
    bus.poke8(0x300, 0x00);
    cpu.step(&mut bus);
    assert_eq!(bus.read8(0x300), 0x01);
    assert_ne!(cpu.sr & 0x04, 0);
    cpu.step(&mut bus);
    assert_ne!(cpu.sr & 0x04, 0);
    bus.poke16(0x300, 0x8000);
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0], 0xffff_8000);
}

#[test]
fn exg_address_registers_and_status_moves() {
    let code = words(0x400, &[0xc149, 0xc189, 0x40c0, 0x44c0]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 3;
    cpu.a[1] = 4;
    cpu.step(&mut bus);
    assert_eq!(cpu.a[0], 4);
    assert_eq!(cpu.a[1], 3);
    cpu.d[0] = 9;
    cpu.a[1] = 8;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0], 8);
    assert_eq!(cpu.a[1], 9);
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xffff, 0x2700);
    cpu.d[0] = 0x1f;
    cpu.step(&mut bus);
    assert_eq!(sr_xnzvc(&cpu), 0x1f);
    assert_ne!(cpu.sr & 0x2000, 0);
}

#[test]
fn user_andi_to_sr_is_privileged() {
    let code = words(0x400, &[0x027c, 0x0000]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.ssp = cpu.a[7];
    cpu.usp = 0x700;
    cpu.a[7] = cpu.usp;
    cpu.sr = 0;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x800);
    assert_eq!(bus.read32(cpu.a[7] + 2), 0x400);
}

#[test]
fn link_and_unlk_a7() {
    let code = words(0x400, &[0x4e57, 0xfffc, 0x4e5f]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[7] = 0x800;
    cpu.step(&mut bus);
    assert_eq!(bus.read32(0x7fc), 0x7fc);
    assert_eq!(cpu.a[7], 0x7f8);
    cpu.a[7] = 0x500;
    bus.poke32(0x500, 0x600);
    cpu.step(&mut bus);
    assert_eq!(cpu.a[7], 0x600);
}

#[test]
fn addq_byte_to_an_is_illegal_and_not_long() {
    let code = words(0x400, &[0x5208, 0x4680]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x800);
    let (mut cpu, mut bus) = boot(&words(0x400, &[0x4680]));
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0], 0xffff_ffff);
    assert_ne!(cpu.sr & 0x08, 0);
    assert_eq!(cpu.sr & 0x03, 0);
}

#[test]
fn movep_long_and_memory_add() {
    let code = words(0x400, &[0x0148, 0x0000, 0xd150]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x600;
    bus.poke8(0x600, 0x01);
    bus.poke8(0x602, 0x02);
    bus.poke8(0x604, 0x03);
    bus.poke8(0x606, 0x04);
    assert_eq!(cpu.step(&mut bus), 24);
    assert_eq!(cpu.d[0], 0x0102_0304);
    cpu.a[0] = 0x300;
    cpu.d[0] = 1;
    bus.poke16(0x300, 2);
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!(bus.read16(0x300), 3);
    assert_eq!(cpu.d[0], 1);
}

#[test]
fn mulu_zero_divu_overflow_and_odd_branch() {
    let code = words(0x400, &[0xc0c1, 0x80c1]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0;
    cpu.d[1] = 5;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0], 0);
    assert_ne!(cpu.sr & 0x04, 0);
    cpu.d[0] = 0x0002_0000;
    cpu.d[1] = 1;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0], 0x0002_0000);
    assert_ne!(cpu.sr & 0x02, 0);
    let (mut cpu, mut bus) = boot(&words(0x400, &[0x6000, 0x0001]));
    assert_eq!(cpu.step(&mut bus), 52);
    assert_eq!(cpu.pc(), 0x800);
}

#[test]
fn move_long_indirect_and_clr_memory() {
    let code = words(0x400, &[0x2010, 0x4250]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x300;
    bus.poke32(0x300, 0x1234_5678);
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!(cpu.d[0], 0x1234_5678);
    bus.poke16(0x300, 0xffff);
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!(bus.read16(0x300), 0);
    assert_ne!(cpu.sr & 0x04, 0);
}

#[test]
fn level_seven_stacks_the_previous_status() {
    let code = words(0x400, &[0x4e71]);
    let (mut cpu, mut bus) = boot(&code);
    bus.poke32(31 * 4, 0x700);
    cpu.set_interrupt_level(7);
    cpu.step(&mut bus);
    assert_eq!(bus.read16(cpu.a[7]), 0x2700);
}

#[test]
fn movem_postincrement_keeps_the_final_pointer() {
    let code = words(0x400, &[0x4cd8, 0x0100]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.a[0] = 0x300;
    bus.poke32(0x300, 0x111);
    cpu.step(&mut bus);
    assert_eq!(cpu.a[0], 0x304);
}

#[test]
fn pc_relative_lea_and_word_branch_not_taken() {
    let code = words(0x400, &[0x41fa, 0x0004, 0x7000, 0x6600, 0x0010]);
    let (mut cpu, mut bus) = boot(&code);
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.a[0], 0x406);
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!(cpu.pc(), 0x40a);
}

#[test]
fn ext_long_and_move_from_usp() {
    let code = words(0x400, &[0x48c0, 0x4e68]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.d[0] = 0x8000;
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.d[0], 0xffff_8000);
    cpu.usp = 0x55;
    cpu.step(&mut bus);
    assert_eq!(cpu.a[0], 0x55);
}

#[test]
fn nbcd_zero_keeps_a_set_z_flag() {
    let code = words(0x400, &[0x7000, 0x4800]);
    let (mut cpu, mut bus) = boot(&code);
    cpu.step(&mut bus);
    cpu.sr &= !0x10;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0] & 0xff, 0);
    assert_ne!(cpu.sr & 0x04, 0);
    assert_eq!(cpu.sr & 0x01, 0);
}

/// Execution times from the M68000 User's Manual, section 8.
#[test]
fn cycle_counts_follow_the_manual() {
    let cases: &[(&[u16], u32)] = &[
        (&[0x4e71], 4),                          // nop
        (&[0x2200], 4),                          // move.l d0,d1
        (&[0x3210], 8),                          // move.w (a0),d1
        (&[0x2230, 0x0000], 18),                 // move.l (0,a0,d0),d1
        (&[0x23c0, 0x0000, 0x0600], 20),         // move.l d0,abs.l
        (&[0x3300], 8),                          // move.w d0,-(a1)
        (&[0xd280], 8),                          // add.l d0,d1
        (&[0xd290], 14),                         // add.l (a0),d1
        (&[0x0680, 0, 1], 16),                   // addi.l #1,d0
        (&[0x0c80, 0, 1], 14),                   // cmpi.l #1,d0
        (&[0x5288], 8),                          // addq.l #1,a0
        (&[0x5290], 20),                         // addq.l #1,(a0)
        (&[0x4290], 20),                         // clr.l (a0)
        (&[0x41f0, 0x0000], 12),                 // lea (0,a0,d0),a0
        (&[0x4870, 0x0000], 20),                 // pea (0,a0,d0)
        (&[0x4ef0, 0x0000], 14),                 // jmp (0,a0,d0)
        (&[0x4eb9, 0x0000, 0x0600], 20),         // jsr abs.l
        (&[0x48d0, 0x000f], 40),                 // movem.l d0-d3,(a0)
        (&[0x4cd0, 0x000f], 44),                 // movem.l (a0),d0-d3
        (&[0xe988], 16),                         // lsl.l #4,d0
        (&[0x6000, 0x0010], 10),                 // bra.w
        (&[0x6110], 18),                         // bsr.b
        (&[0x4e40], 34),                         // trap #0
    ];
    for (code, cycles) in cases {
        let (mut cpu, mut bus) = boot(&words(0x400, code));
        cpu.a[0] = 0x600;
        cpu.a[1] = 0x700;
        assert_eq!(cpu.step(&mut bus), *cycles, "{code:04x?}");
    }
}

#[test]
fn divs_of_the_most_negative_long_by_minus_one_overflows() {
    let (mut cpu, mut bus) = boot(&words(0x400, &[0x81c1]));
    cpu.d[0] = 0x8000_0000;
    cpu.d[1] = 0xffff;
    cpu.step(&mut bus);
    assert_eq!(cpu.d[0], 0x8000_0000);
    assert_ne!(cpu.sr & 0x02, 0);
}
