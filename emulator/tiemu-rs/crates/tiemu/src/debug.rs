//! Purpose: Draw the debugger windows and format a machine snapshot.
//! Rationale: Step, breakpoints, and the views share one published snapshot from the emulation thread.
//! Assumptions: Addresses typed in the windows are hexadecimal.
//! Constraints: The windows only read the snapshot. They do not touch the CPU.
//! Reference: plans/20261216_185306_tiemu-rs.md

use eframe::egui;
use m68k::Core;
use ti68k::Machine;

/// Registers, disassembly, memory, and ports for one frame.
#[derive(Clone)]
pub struct Snap {
    pub pc: u32,
    pub sr: u16,
    pub usp: u32,
    pub ssp: u32,
    pub d: [u32; 8],
    pub a: [u32; 8],
    pub ring: Vec<u32>,
    pub lines: Vec<(u32, String)>,
    pub mem: Vec<u8>,
    pub mem_base: u32,
    pub io1: Vec<u8>,
    pub io2: Vec<u8>,
    pub io3: Vec<u8>,
}

/// What the windows asked the emulation thread to do.
pub struct Request {
    pub step: bool,
    pub step_over: bool,
    pub run: bool,
    pub code: Option<Vec<u32>>,
    pub access: Option<Vec<u32>>,
    pub range: Option<Option<(u32, u32)>>,
    pub disasm_base: Option<u32>,
    pub mem_base: Option<u32>,
    pub follow: Option<bool>,
}

impl Request {
    fn none() -> Self {
        Self {
            step: false,
            step_over: false,
            run: false,
            code: None,
            access: None,
            range: None,
            disasm_base: None,
            mem_base: None,
            follow: None,
        }
    }
}

/// Address fields kept while the windows are open.
pub struct Panels {
    pub open: bool,
    pub follow: bool,
    disasm: String,
    memory: String,
    code: String,
    access: String,
    range: String,
}

impl Panels {
    pub fn new() -> Self {
        Self {
            open: false,
            follow: true,
            disasm: "0".to_string(),
            memory: "0".to_string(),
            code: String::new(),
            access: String::new(),
            range: String::new(),
        }
    }
}

impl Default for Panels {
    fn default() -> Self {
        Self::new()
    }
}

/// Build the snapshot the windows draw.
pub fn snapshot(machine: &Machine, cpu: &Core, disasm_base: u32, mem_base: u32) -> Snap {
    let (io1, io2, io3) = machine.io_bytes();
    let mut mem = Vec::with_capacity(128);
    for offset in 0..128 {
        mem.push(machine.peek(mem_base.wrapping_add(offset)));
    }
    Snap {
        pc: cpu.pc(),
        sr: cpu.sr,
        usp: cpu.usp,
        ssp: cpu.ssp,
        d: cpu.d,
        a: cpu.a,
        ring: machine.pc_ring(),
        lines: disassembly(machine, disasm_base),
        mem,
        mem_base,
        io1,
        io2,
        io3,
    }
}

/// Draw the debugger windows. Returns the buttons pressed this frame.
pub fn show(ctx: &egui::Context, panels: &mut Panels, snap: &Snap) -> Request {
    let mut request = Request::none();
    if !panels.open {
        return request;
    }
    egui::Window::new("Disassembly").show(ctx, |ui| {
        if ui.button("Step").clicked() {
            request.step = true;
        }
        ui.horizontal(|ui| {
            if ui.button("Step over").clicked() {
                request.step_over = true;
            }
            if ui.button("Run").clicked() {
                request.run = true;
            }
        });
        if ui.checkbox(&mut panels.follow, "Follow PC").changed() {
            request.follow = Some(panels.follow);
        }
        ui.horizontal(|ui| {
            ui.label("Address");
            if ui.text_edit_singleline(&mut panels.disasm).lost_focus()
                && ui.input(|input| input.key_pressed(egui::Key::Enter))
            {
                request.disasm_base = parse_one(&panels.disasm);
            }
        });
        for (addr, text) in &snap.lines {
            let line = format!("{addr:06x}  {text}");
            if *addr == snap.pc {
                ui.colored_label(egui::Color32::from_rgb(140, 190, 255), line);
            } else {
                ui.label(line);
            }
        }
    });
    egui::Window::new("Registers").show(ctx, |ui| {
        ui.label(format!("PC {:06x}  SR {:04x}", snap.pc, snap.sr));
        ui.label(format!("USP {:06x}  SSP {:06x}", snap.usp, snap.ssp));
        for index in 0..8 {
            ui.label(format!(
                "D{index} {:08x}    A{index} {:08x}",
                snap.d[index], snap.a[index]
            ));
        }
        ui.separator();
        ui.label("PC ring");
        for addr in snap.ring.iter().rev().take(16) {
            ui.label(format!("{addr:06x}"));
        }
    });
    egui::Window::new("Breakpoints").show(ctx, |ui| {
        ui.label("Code addresses");
        ui.text_edit_singleline(&mut panels.code);
        ui.label("Data addresses");
        ui.text_edit_singleline(&mut panels.access);
        ui.label("PC range, start end");
        ui.text_edit_singleline(&mut panels.range);
        if ui.button("Set breakpoints").clicked() {
            request.code = Some(parse_addrs(&panels.code));
            request.access = Some(parse_addrs(&panels.access));
            request.range = Some(parse_range(&panels.range));
        }
    });
    egui::Window::new("Memory").show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label("Address");
            if ui.text_edit_singleline(&mut panels.memory).lost_focus()
                && ui.input(|input| input.key_pressed(egui::Key::Enter))
            {
                request.mem_base = parse_one(&panels.memory);
            }
        });
        for row in 0..8 {
            let start = row * 16;
            let mut hex = format!("{:06x}", snap.mem_base.wrapping_add(start as u32));
            for byte in snap.mem.iter().skip(start).take(16) {
                hex.push_str(&format!(" {byte:02x}"));
            }
            ui.label(hex);
        }
    });
    egui::Window::new("I/O").show(ctx, |ui| {
        ui.collapsing("IO1 $600000", |ui| dump(ui, 0x600000, &snap.io1));
        ui.collapsing("IO2 $700000", |ui| dump(ui, 0x700000, &snap.io2));
        ui.collapsing("IO3 $710000", |ui| dump(ui, 0x710000, &snap.io3));
    });
    request
}

fn disassembly(machine: &Machine, base: u32) -> Vec<(u32, String)> {
    let mut pc = base & 0x00ff_fffe;
    let mut lines = Vec::new();
    for _ in 0..16 {
        let insn = m68k::disassemble(pc, &mut |addr| {
            let hi = u16::from(machine.peek(addr));
            let lo = u16::from(machine.peek(addr.wrapping_add(1)));
            (hi << 8) | lo
        });
        lines.push((pc, insn.text));
        pc = pc.wrapping_add(insn.words.saturating_mul(2)) & 0x00ff_fffe;
    }
    lines
}

fn dump(ui: &mut egui::Ui, base: u32, bytes: &[u8]) {
    for (index, byte) in bytes.iter().enumerate() {
        ui.label(format!(
            "{:06x} {byte:02x}",
            base.wrapping_add(index as u32)
        ));
    }
}

fn parse_one(text: &str) -> Option<u32> {
    parse_addrs(text).into_iter().next()
}

fn parse_range(text: &str) -> Option<(u32, u32)> {
    let addrs = parse_addrs(text);
    if addrs.len() == 2 {
        Some((addrs[0], addrs[1]))
    } else {
        None
    }
}

fn parse_addrs(text: &str) -> Vec<u32> {
    text.split(|ch: char| ch == ',' || ch.is_whitespace())
        .filter(|part| !part.is_empty())
        .filter_map(|part| {
            let part = part
                .trim()
                .trim_start_matches("0x")
                .trim_start_matches("0X");
            u32::from_str_radix(part, 16).ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_hex_and_a_range_needs_two() {
        assert_eq!(parse_addrs("200000, 4c00"), vec![0x20_0000, 0x4c00]);
        assert_eq!(parse_range("1000 2000"), Some((0x1000, 0x2000)));
        assert_eq!(parse_range("1000"), None);
    }
}
