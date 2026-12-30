//! Run every opcode through TiEmu's core and the Rust core from the same random state.
//!
//! `ORACLE_SHARD=i/n` runs every n-th opcode from i, so shards can run as parallel processes (the C
//! core keeps its state in globals). `ORACLE_TRIALS` sets the states per opcode, `ORACLE_VERBOSE` prints one failure per group.

use m68k::{disassemble, Bus, Core};
use m68k_oracle::{Oracle, Regs};
use std::collections::BTreeMap;

struct Mem(Box<[u8; 0x10000]>);
impl Bus for Mem {
    fn read8(&mut self, a: u32) -> u8 { self.0[(a & 0xffff) as usize] }
    fn read16(&mut self, a: u32) -> u16 { u16::from_be_bytes([self.read8(a), self.read8(a + 1)]) }
    fn read32(&mut self, a: u32) -> u32 { (u32::from(self.read16(a)) << 16) | u32::from(self.read16(a + 2)) }
    fn write8(&mut self, a: u32, v: u8) { self.0[(a & 0xffff) as usize] = v }
    fn write16(&mut self, a: u32, v: u16) { self.write8(a, (v >> 8) as u8); self.write8(a + 1, v as u8) }
    fn write32(&mut self, a: u32, v: u32) { self.write16(a, (v >> 16) as u16); self.write16(a + 2, v as u16) }
}

fn oracle_patch(want: &mut [u8], addr: u32, value: u8) {
    want[(addr & 0xffff) as usize] = value;
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
    fn value(&mut self) -> u32 {
        match self.next() % 8 {
            0 => 0, 1 => 0xffff_ffff, 2 => self.next() & 0xf, 3 => 0x8000_0001, // 0x80000000 / -1 traps in the C core
            4 => self.next() & 0xffff, _ => self.next(),
        }
    }
}

/// Opcodes TiEmu's table accepts but a 68000 rejects: these arrived with the 68010 and 68020.
fn not_68000(op: u32) -> bool {
    let (mode, reg) = (op >> 3 & 7, op & 7);
    let pc_relative = mode == 7 && (reg == 2 || reg == 3);
    let beyond_alterable = mode == 1 || mode == 7 && reg >= 2;
    match op {
        0x0800..=0x083f => mode == 7 && reg == 4,                              // btst #n,#imm
        0x0840..=0x08ff => pc_relative,                                        // bchg/bclr/bset #n,(pc)
        0x4e74 => true,                                                        // rtd
        0x0100..=0x0fff if op & 0x100 != 0 && op & 0xc0 != 0 => pc_relative,    // bchg/bclr/bset (pc)
        0x0c00..=0x0cbf => pc_relative,                                        // cmpi (pc)
        0x4a00..=0x4abf => beyond_alterable,                                   // tst an/(pc)/#imm
        0x4000..=0x4fff if op & 0x1c0 == 0x100 => true,                        // chk.l
        0x4000..=0x4fff if op & 0x1f8 == 0x1c0 => true,                        // extb.l
        0x6000..=0x6fff => op & 0xff == 0xff,                                  // bcc.l
        _ => false,
    }
}

#[test]
fn every_opcode_matches_tiemu() {
    let trials: u32 = std::env::var("ORACLE_TRIALS").ok().and_then(|v| v.parse().ok()).unwrap_or(12);
    let verbose = std::env::var("ORACLE_VERBOSE").is_ok();
    let shard = std::env::var("ORACLE_SHARD").unwrap_or_else(|_| "0/1".into());
    let (index, shards) = shard.split_once('/').expect("ORACLE_SHARD=i/n");
    let (index, shards): (u32, u32) = (index.parse().unwrap(), shards.parse().unwrap());
    let mut oracle = Oracle::new();
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15 ^ (u64::from(index) << 32));
    let mut base = Box::new([0u8; 0x10000]);
    for b in base.iter_mut() { *b = rng.next() as u8; }
    for v in 0..256usize {
        base[v * 4..v * 4 + 4].copy_from_slice(&(0x2000 + v as u32 * 16).to_be_bytes());
    }
    let mut failures: BTreeMap<String, (u32, String)> = BTreeMap::new();
    let mut total = 0u64;
    for opcode in 0..=0xffffu32 {
        if opcode % shards != index || not_68000(opcode) { continue; }
        for _ in 0..trials {
            let pc = 0x1000u32;
            base[0x1000..0x1002].copy_from_slice(&(opcode as u16).to_be_bytes());
            for i in 2..12 { base[0x1000 + i] = rng.next() as u8; }
            let mut r: Regs = [0; 20];
            for x in r.iter_mut().take(8) { *x = rng.value(); }
            // Mostly even addresses, as in real code; a few odd ones exercise address errors.
            for x in r.iter_mut().take(15).skip(8) {
                *x = rng.next() & 0xffff_fffe | u32::from(rng.next() % 12 == 0);
            }
            r[15] = 0x8000 + (rng.next() & 0xffe);
            r[16] = 0xa000 + (rng.next() & 0xffe);
            r[17] = rng.next() & 0x071f | if rng.next() % 4 == 0 { 0 } else { 0x2000 };
            r[18] = pc;
            let start = r;
            oracle.load(&base);
            oracle.step(&mut r);
            let mut want = oracle.memory().to_vec();

            let mut mem = Mem(base.clone());
            let mut cpu = Core::new();
            let mut s = cpu.snapshot();
            s.d.copy_from_slice(&start[..8]);
            s.a.copy_from_slice(&start[8..16]);
            s.sr = start[17] as u16;
            if s.sr & 0x2000 != 0 { s.ssp = start[15]; s.usp = start[16]; } else { s.usp = start[15]; s.ssp = start[16]; }
            cpu.restore(&s);
            cpu.set_pc(&mut mem, pc);
            cpu.step(&mut mem);
            let g = cpu.snapshot();
            total += 1;

            // UAE follows an odd return address; the 68000 raises an address error.
            if r[18] & 1 != 0 && matches!(opcode, 0x4e73 | 0x4e75 | 0x4e77) { continue; }
            // UNLK from an odd frame moves the supervisor stack to an odd address before faulting.
            if opcode & 0xfff8 == 0x4e58 && start[8 + (opcode & 7) as usize] & 1 != 0 { continue; }
            if r[18] & 0xffff == 0x2030 {
                // Address error frame. UAE always reports a read, and miscounts PC and DBcc targets
                // for faulting jumps, so only the opcode and stacked SR are compared.
                let sp = r[15];
                for i in (0..6).chain(10..14) { let v = mem.read8(sp + i); oracle_patch(&mut want, sp + i, v); }
            }

            let mut bad = Vec::new();
            for i in 0..8 { if g.d[i] != r[i] { bad.push(format!("d{i} {:08x} want {:08x}", g.d[i], r[i])); } }
            for i in 0..8 { if g.a[i] != r[8 + i] { bad.push(format!("a{i} {:08x} want {:08x}", g.a[i], r[8 + i])); } }
            if u32::from(g.sr) != r[17] { bad.push(format!("sr {:04x} want {:04x}", g.sr, r[17])); }
            if (cpu.pc() ^ r[18]) & 0xff_ffff != 0 { bad.push(format!("pc {:06x} want {:06x}", cpu.pc(), r[18] & 0xff_ffff)); }
            if g.stopped != (r[19] != 0) { bad.push("stop".into()); }
            if g.halted { bad.push("halted".into()); }
            if mem.0[..] != want[..] {
                let at = (0..0x10000).find(|&i| mem.0[i] != want[i]).unwrap();
                bad.push(format!("mem[{at:04x}] {:02x} want {:02x}", mem.0[at], want[at]));
            }
            if !bad.is_empty() {
                let text = disassemble(pc, &mut |a| u16::from_be_bytes([base[(a & 0xffff) as usize], base[(a as usize + 1) & 0xffff]])).text;
                let vector = if (0x2000..0x3000).contains(&(r[18] & 0xffff)) { format!(" ->vec{}", ((r[18] & 0xffff) - 0x2000) / 16) } else { String::new() };
                let key = format!("{:x} {}{vector}", opcode >> 12, text.split(' ').next().unwrap_or(""));
                let entry = failures.entry(key).or_insert_with(|| (0, format!("{opcode:04x} {text} sr={:04x}: {}", start[17], bad.join(", "))));
                entry.0 += 1;
            }
        }
    }
    let count: u32 = failures.values().map(|f| f.0).sum();
    println!("{total} states, {count} mismatches in {} groups", failures.len());
    if verbose { for (key, (n, first)) in &failures { println!("{n:6} {key:<24} {first}"); } }
    assert_eq!(count, 0, "Rust core differs from TiEmu (set ORACLE_VERBOSE=1)");
}
