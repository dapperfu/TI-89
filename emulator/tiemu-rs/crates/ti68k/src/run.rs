//! Purpose: Run the calculator for one 30 ms slice without opening a window.
//! Rationale: Boot checks and the debugger share this loop with the GUI.
//! Assumptions: The CPU has been reset onto the image vectors. The ASIC clocks match the hardware generation.
//! Constraints: A halted CPU still consumes four cycles so the slice finishes.
//! Reference: plans/20261216_185306_tiemu-rs.md

use m68k::Core;

use crate::Machine;

/// Execute one instruction. A data breakpoint is recorded on the machine.
pub fn run_one(machine: &mut Machine, cpu: &mut Core) -> u32 {
    machine.note_pc(cpu.pc());
    if machine.check_fetch(cpu.pc()) {
        cpu.stopped = true;
    }
    if machine.take_stop() {
        cpu.stopped = true;
    }
    let level = machine.interrupt_level();
    // OSC1 restarts on any enabled wake source, even one that SR then keeps pending.
    if machine.port_stopped() && level != 0 {
        machine.wake();
        cpu.stopped = false;
    }
    cpu.set_interrupt_level(level);
    let cycles = cpu.step(machine);
    if let Some(level) = cpu.consumed_interrupt() {
        machine.acknowledge(level);
    }
    machine.advance(cycles);
    cycles
}

/// Execute instructions until the hardware slice budget is spent or a breakpoint hits.
/// Returns the cycles actually run. A stopped CPU still consumes the rest of the slice.
pub fn run_slice(machine: &mut Machine, cpu: &mut Core) -> u32 {
    let budget = machine.hardware().clocks().cycles_per_slice;
    run_cycles(machine, cpu, budget)
}

/// Execute instructions until `budget` cycles have passed or a breakpoint hits.
pub fn run_cycles(machine: &mut Machine, cpu: &mut Core, budget: u32) -> u32 {
    let mut elapsed = 0u32;
    while elapsed < budget {
        // Nothing can change while the CPU sleeps until the ASIC ticks again, so go straight there.
        if cpu.stopped && machine.interrupt_level() == 0 {
            let cycles = machine.cycles_to_tick().max(4);
            machine.advance(cycles);
            elapsed += cycles;
            continue;
        }
        if elapsed != 0 && machine.should_break(cpu.pc()) {
            break;
        }
        elapsed += run_one(machine, cpu);
        if machine.take_access_break() {
            break;
        }
    }
    elapsed
}
