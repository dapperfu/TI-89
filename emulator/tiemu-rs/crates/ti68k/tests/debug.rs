use m68k::{Bus, Core};
use ti68k::{load, reset_cpu, run_slice, Machine};

fn program() -> (Machine, Core) {
    let mut rom = vec![0xff; 512];
    rom[0x05] = 0x20;
    rom[0x65] = 0x01;
    rom[0..4].copy_from_slice(&0x0000_4000u32.to_be_bytes());
    rom[4..8].copy_from_slice(&0x0020_0008u32.to_be_bytes());
    rom[8..12].copy_from_slice(&[0x70, 0x01, 0x60, 0xfe]);
    let loaded = load(&rom).unwrap();
    let mut machine = loaded.machine;
    let mut cpu = Core::new();
    reset_cpu(&mut machine, &mut cpu).unwrap();
    (machine, cpu)
}

#[test]
fn a_code_breakpoint_stops_the_slice_early() {
    let (mut machine, mut cpu) = program();
    machine.set_code_breaks(vec![0x0020_000a]);
    let elapsed = run_slice(&mut machine, &mut cpu);
    assert!(elapsed < 100);
    assert_eq!(cpu.d[0], 1);
    assert_eq!(cpu.pc(), 0x0020_000a);
    assert_eq!(machine.pc_ring(), vec![0x0020_0008]);
}

#[test]
fn a_data_breakpoint_records_the_access_and_peek_sees_the_byte() {
    let (mut machine, _cpu) = program();
    machine.set_access_breaks(vec![0x4000]);
    Bus::write8(&mut machine, 0x4000, 0x5a);
    assert_eq!(machine.peek(0x4000), 0x5a);
    assert!(machine.take_access_break());
}
