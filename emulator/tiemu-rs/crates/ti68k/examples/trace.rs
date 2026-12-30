//! Print the instructions leading up to the first jump outside ROM and initialised RAM.
use m68k::{disassemble, Core};
use std::collections::VecDeque;
use ti68k::{from_upgrade, reset_cpu, run_one, Hardware, Model};
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let os = match tifiles::parse(&bytes) {
        Ok(doc) => tifiles::os_image(&doc).unwrap().to_vec(),
        Err(_) => bytes,
    };
    let loaded = from_upgrade(&os, Model::Ti89t, Hardware::Hw3).unwrap();
    let (mut m, mut cpu) = (loaded.machine, Core::new());
    reset_cpu(&mut m, &mut cpu).unwrap();
    let mut ring: VecDeque<String> = VecDeque::new();
    for n in 0u64..200_000_000 {
        let pc = cpu.pc();
        if std::env::args().nth(2).is_some_and(|a| u32::from_str_radix(&a, 16) == Ok(pc)) || pc < 0x400 || (0x4_0000..0x80_0000).contains(&pc) {
            for l in &ring { println!("{l}"); }
            println!("left at {pc:06x} after {n}");
            return;
        }
        let i = disassemble(pc, &mut |a| u16::from_be_bytes([m.peek(a), m.peek(a + 1)]));
        ring.push_back(format!("{pc:06x} {:<34} d0={:08x} d1={:08x} a0={:08x} a1={:08x} a7={:08x} sr={:04x}", i.text, cpu.d[0], cpu.d[1], cpu.a[0], cpu.a[1], cpu.a[7], cpu.snapshot().sr));
        if ring.len() > 40 { ring.pop_front(); }
        run_one(&mut m, &mut cpu);
    }
    println!("ran without leaving");
}
