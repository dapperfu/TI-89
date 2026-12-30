//! Purpose: Decode TI-68k addresses into RAM, ROM, and the IO windows.
//! Rationale: Ghosting and the unmapped 0x14 read are properties of the address, not of the ASIC.
//! Assumptions: RAM and ROM sizes are powers of two. Flash writes go through the command state machine.
//! Constraints: A word or long uses the region of its first byte, then wraps inside that region's mask.
//! Reference: plans/20261216_185306_tiemu-rs.md

use m68k::Bus;

use crate::state::StateError;
use crate::{Asic, Guard, Hardware, Key, Layout, Model};

const UNMAPPED: u8 = 0x14;
const IO1_BASE: u32 = 0x60_0000;
const IO1_SIZE: u32 = 32;
const IO2_BASE: u32 = 0x70_0000;
const IO3_BASE: u32 = 0x71_0000;

#[derive(Clone, Copy)]
enum Target {
    Ram(u32),
    Rom(u32),
    Io1(u32),
    Io2(u32),
    Io3(u32),
    Unmapped,
}

/// RAM, ROM, and IO storage for one calculator.
pub struct Machine {
    layout: Layout,
    ram_size: u32,
    flash: bool,
    hardware: Hardware,
    ram: Vec<u8>,
    rom: Vec<u8>,
    asic: Asic,
    code_breaks: Vec<u32>,
    access_breaks: Vec<u32>,
    range_break: Option<(u32, u32)>,
    pc_ring: [u32; 32],
    pc_at: usize,
    access_hit: bool,
}

impl Machine {
    pub fn new(layout: Layout) -> Self {
        let ram_size = layout.ram_size;
        let hardware = layout.model.default_hardware();
        let flash = layout.model != Model::Ti92;
        let asic = Asic::new(
            layout.model,
            hardware,
            flash,
            layout.rom_base,
            layout.rom_size,
            layout.hardware_protection,
        );
        Self {
            ram: vec![0; ram_size as usize],
            rom: vec![0xff; layout.rom_size as usize],
            ram_size,
            flash,
            hardware,
            asic,
            layout,
            code_breaks: Vec::new(),
            access_breaks: Vec::new(),
            range_break: None,
            pc_ring: [0; 32],
            pc_at: 0,
            access_hit: false,
        }
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    pub fn rom(&self) -> &[u8] {
        &self.rom
    }

    /// Copy an OS upgrade over the flash image at `0x12000`, leaving the boot block.
    pub fn install_upgrade(&mut self, image: &[u8]) -> bool {
        const BASE: usize = 0x1_2000;
        if BASE >= self.rom.len() || image.len() > self.rom.len() - BASE {
            return false;
        }
        self.rom[BASE..BASE + image.len()].copy_from_slice(image);
        true
    }

    /// Read one byte for the debugger. IO reads do not pop the link or change a timer.
    pub fn peek(&self, addr: u32) -> u8 {
        match self.target(addr) {
            Target::Ram(index) => self.ram.get(index as usize).copied().unwrap_or(0),
            Target::Rom(index) => self.rom.get(index as usize).copied().unwrap_or(0xff),
            Target::Io1(index) => self.asic.stored_io1(index),
            Target::Io2(index) => self.asic.stored_io2(index),
            Target::Io3(index) => self.asic.stored_io3(index),
            Target::Unmapped => UNMAPPED,
        }
    }

    pub fn set_code_breaks(&mut self, addrs: Vec<u32>) {
        self.code_breaks = addrs;
    }

    pub fn set_access_breaks(&mut self, addrs: Vec<u32>) {
        self.access_breaks = addrs;
    }

    pub fn set_range_break(&mut self, range: Option<(u32, u32)>) {
        self.range_break = range;
    }

    pub fn code_breaks(&self) -> &[u32] {
        &self.code_breaks
    }

    pub fn access_breaks(&self) -> &[u32] {
        &self.access_breaks
    }

    pub fn range_break(&self) -> Option<(u32, u32)> {
        self.range_break
    }

    /// True when `pc` is a code breakpoint or inside the execution range.
    pub fn should_break(&self, pc: u32) -> bool {
        let pc = pc & 0x00ff_ffff;
        if self.code_breaks.iter().any(|addr| addr & 0x00ff_ffff == pc) {
            return true;
        }
        self.range_break.is_some_and(|(start, end)| {
            let start = start & 0x00ff_ffff;
            let end = end & 0x00ff_ffff;
            pc >= start && pc < end
        })
    }

    pub fn note_pc(&mut self, pc: u32) {
        self.pc_ring[self.pc_at] = pc & 0x00ff_ffff;
        self.pc_at = (self.pc_at + 1) % 32;
    }

    pub fn pc_ring(&self) -> Vec<u32> {
        (0..32)
            .map(|i| self.pc_ring[(self.pc_at + i) % 32])
            .filter(|pc| *pc != 0)
            .collect()
    }

    pub fn take_access_break(&mut self) -> bool {
        let hit = self.access_hit;
        self.access_hit = false;
        hit
    }

    pub fn link_wires(&self) -> (bool, bool) {
        self.asic.link_wires()
    }

    pub fn io_bytes(&self) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let (io1, io2, io3) = self.asic.stored_io();
        (io1.to_vec(), io2.to_vec(), io3.to_vec())
    }

    fn note_access(&mut self, addr: u32) {
        let addr = addr & 0x00ff_ffff;
        if self
            .access_breaks
            .iter()
            .any(|item| item & 0x00ff_ffff == addr)
        {
            self.access_hit = true;
        }
    }

    pub fn is_flash(&self) -> bool {
        self.flash
    }

    pub fn set_flash(&mut self, flash: bool) {
        self.flash = flash;
        self.asic.set_flash(flash);
    }

    pub fn hardware(&self) -> Hardware {
        self.hardware
    }

    pub fn set_hardware(&mut self, hardware: Hardware) {
        self.hardware = hardware;
        self.asic.set_hardware(hardware);
    }

    pub fn set_rom_base(&mut self, rom_base: u32) {
        self.layout.rom_base = rom_base & 0x00ff_ffff;
        self.asic
            .set_rom(self.layout.rom_base, self.layout.rom_size);
    }

    pub(crate) fn install(
        &mut self,
        ram: Vec<u8>,
        rom: Vec<u8>,
        rom_base: u32,
        flash: bool,
        hardware: Hardware,
        protection: bool,
    ) {
        self.ram = ram;
        self.ram_size = self.ram.len() as u32;
        self.layout.ram_size = self.ram_size;
        self.rom = rom;
        self.layout.rom_size = self.rom.len() as u32;
        self.layout.rom_base = rom_base & 0x00ff_ffff;
        self.flash = flash;
        self.hardware = hardware;
        self.layout.hardware_protection = protection;
    }

    pub fn ram(&self) -> &[u8] {
        &self.ram
    }

    pub(crate) fn write_asic(&self, out: &mut Vec<u8>) {
        self.asic.write_state(out);
    }

    pub(crate) fn read_asic(&mut self, input: &mut &[u8]) -> Result<(), StateError> {
        self.asic.read_state(input)
    }

    /// Copy a ROM image into the flash or EPROM buffer. A short image leaves 0xFF in the tail.
    pub fn copy_rom(&mut self, bytes: &[u8]) {
        let mut capacity = self.layout.rom_size.max(bytes.len() as u32);
        if !capacity.is_power_of_two() {
            capacity = capacity.next_power_of_two();
        }
        capacity = capacity.min(4 * 1024 * 1024);
        if self.rom.len() != capacity as usize {
            self.rom = vec![0xff; capacity as usize];
            self.layout.rom_size = capacity;
        }
        let n = bytes.len().min(self.rom.len());
        self.rom[..n].copy_from_slice(&bytes[..n]);
        self.asic
            .set_rom(self.layout.rom_base, self.layout.rom_size);
    }

    pub fn key_down(&self, key: Key) -> bool {
        self.asic.key_down(key)
    }

    /// Carry the flash write count over when RAM alone is replaced.
    pub fn resume_flash_writes(&mut self, count: u64) {
        self.asic.resume_flash_writes(count);
    }

    pub fn set_key(&mut self, key: Key, down: bool) {
        self.asic.set_key(key, down);
    }

    pub fn advance(&mut self, cycles: u32) {
        self.asic.advance(cycles);
    }

    pub fn lcd_base(&self) -> u32 {
        self.asic.lcd_base()
    }

    /// Dots on the glass. AMS programs a larger logical size on the TI-89.
    pub fn lcd_size(&self) -> (u16, u16) {
        (self.layout.lcd_width, self.layout.lcd_height)
    }

    /// Logical size programmed through ports `$600012` and `$600013`.
    pub fn lcd_logical_size(&self) -> (u16, u16) {
        self.asic.lcd_size()
    }

    pub fn screen_on(&self) -> bool {
        self.asic.screen_on()
    }

    pub fn contrast(&self) -> u8 {
        self.asic.contrast()
    }

    pub fn interrupt_level(&self) -> u8 {
        self.asic.interrupt_level()
    }

    pub fn acknowledge(&mut self, level: u8) {
        self.asic.acknowledge(level);
    }

    pub fn take_stop(&mut self) -> bool {
        self.asic.take_stop()
    }

    pub fn port_stopped(&self) -> bool {
        self.asic.port_stopped()
    }

    pub fn cycles_to_tick(&self) -> u32 {
        self.asic.cycles_to_tick()
    }

    pub fn flash_writes(&self) -> u64 {
        self.asic.flash_writes()
    }

    pub fn wake(&mut self) {
        self.asic.wake();
    }

    /// Set the wall clock, in milliseconds of local time since 1970. Call it before each slice.
    pub fn set_local_time(&mut self, ms: u64) {
        self.asic.set_local_time(ms);
    }

    pub fn check_fetch(&mut self, addr: u32) -> bool {
        self.asic.check_fetch(addr)
    }

    pub fn set_protection_enabled(&mut self, enabled: bool) {
        self.layout.hardware_protection = enabled;
        self.asic.set_protection_enabled(enabled);
    }

    pub fn push_rx(&mut self, byte: u8) {
        self.asic.push_rx(byte);
    }

    pub fn pop_tx(&mut self) -> Option<u8> {
        self.asic.pop_tx()
    }

    /// One byte per pixel, 255 where the LCD bit is set. The buffer is always 240 dots wide in RAM.
    pub fn lcd_plane(&self) -> Vec<u8> {
        let (width, height) = self.lcd_size();
        let width = u32::from(width);
        let height = u32::from(height);
        if !self.screen_on() || width == 0 || height == 0 {
            return vec![0; (width as usize).saturating_mul(height as usize)];
        }
        self.binary_plane(self.lcd_base(), width, height)
    }

    /// Gray levels for the planes shown since the previous frame. 255 is dark for the whole frame.
    pub fn lcd_frame(&mut self) -> Vec<u8> {
        let (width, height) = self.lcd_size();
        let width = u32::from(width);
        let height = u32::from(height);
        let pixels = (width as usize).saturating_mul(height as usize);
        let (now, planes) = self.asic.take_planes();
        if !self.screen_on() || pixels == 0 {
            return vec![0; pixels];
        }
        let start = planes.first().map(|(cycle, _)| *cycle).unwrap_or(now);
        let total = now.saturating_sub(start);
        if total == 0 {
            let base = planes
                .last()
                .map(|(_, base)| *base)
                .unwrap_or_else(|| self.lcd_base());
            return self.binary_plane(base, width, height);
        }
        let mut acc = vec![0u64; pixels];
        for (index, (cycle, base)) in planes.iter().enumerate() {
            let end = planes
                .get(index + 1)
                .map(|(cycle, _)| *cycle)
                .unwrap_or(now);
            let duration = end.saturating_sub(*cycle);
            if duration == 0 {
                continue;
            }
            self.accumulate(&mut acc, *base, width, height, duration);
        }
        acc.into_iter()
            .map(|sum| {
                let gray = sum.saturating_mul(255) / total;
                u8::try_from(gray.min(u64::from(u8::MAX))).unwrap_or(u8::MAX)
            })
            .collect()
    }

    fn binary_plane(&self, base: u32, width: u32, height: u32) -> Vec<u8> {
        let mut pixels = vec![0u8; (width as usize).saturating_mul(height as usize)];
        for y in 0..height {
            for x in 0..width {
                if self.pixel_on(base, x, y) {
                    pixels[(y * width + x) as usize] = 255;
                }
            }
        }
        pixels
    }

    fn accumulate(&self, acc: &mut [u64], base: u32, width: u32, height: u32, duration: u64) {
        for y in 0..height {
            for x in 0..width {
                if self.pixel_on(base, x, y) {
                    let index = (y * width + x) as usize;
                    acc[index] = acc[index].saturating_add(duration);
                }
            }
        }
    }

    fn pixel_on(&self, base: u32, x: u32, y: u32) -> bool {
        let byte_addr = base.wrapping_add(y * 30 + x / 8);
        let bit = 7 - (x % 8);
        self.ram_byte(byte_addr) & (1 << bit) != 0
    }

    fn ram_byte(&self, addr: u32) -> u8 {
        match self.target(addr) {
            Target::Ram(index) => self.ram.get(index as usize).copied().unwrap_or(0),
            _ => 0,
        }
    }

    /// Hardware 1 port $600001 selects 128 KiB or 256 KiB of RAM on a TI-92.
    pub fn set_ram_size(&mut self, size: u32) {
        if size > self.ram.len() as u32 {
            self.ram.resize(size as usize, 0);
        }
        self.ram_size = size;
        self.layout.ram_size = size;
    }

    fn target(&self, addr: u32) -> Target {
        let addr = addr & 0x00ff_ffff;
        if self.ram_hit(addr) {
            return Target::Ram(addr & (self.ram_size - 1));
        }
        if let Some(index) = self.rom_index(addr) {
            return Target::Rom(index);
        }
        if (IO1_BASE..IO1_BASE + 0x10_0000).contains(&addr) {
            return Target::Io1(addr & (IO1_SIZE - 1));
        }
        if self.layout.io2_size > 0 && (IO2_BASE..IO2_BASE + self.layout.io2_size).contains(&addr) {
            return Target::Io2(addr - IO2_BASE);
        }
        if self.layout.io3_size > 0 && (IO3_BASE..IO3_BASE + self.layout.io3_size).contains(&addr) {
            return Target::Io3(addr - IO3_BASE);
        }
        Target::Unmapped
    }

    fn ram_hit(&self, addr: u32) -> bool {
        if self.layout.model == Model::Ti89t {
            addr <= 0x03_ffff
                || (0x20_0000..=0x23_ffff).contains(&addr)
                || (0x40_0000..=0x43_ffff).contains(&addr)
        } else {
            addr <= 0x1f_ffff
        }
    }

    fn rom_index(&self, addr: u32) -> Option<u32> {
        let mask = self.layout.rom_size - 1;
        match self.layout.model {
            Model::Ti92 => {
                let end = self.layout.rom_base + 0x20_0000;
                (self.layout.rom_base..end)
                    .contains(&addr)
                    .then_some(addr & mask)
            }
            Model::V200 => (0x20_0000..=0x5f_ffff)
                .contains(&addr)
                .then_some(addr.wrapping_sub(0x20_0000) & mask),
            Model::Ti89t => (0x80_0000..=0xbf_ffff)
                .contains(&addr)
                .then_some(addr & mask),
            Model::Ti89 | Model::Ti92p => (0x20_0000..=0x5f_ffff)
                .contains(&addr)
                .then_some(addr & mask),
        }
    }

    fn read_at(&mut self, target: Target, step: u32) -> u8 {
        match target {
            Target::Ram(index) => {
                let mask = self.ram_size - 1;
                self.ram[(index.wrapping_add(step) & mask) as usize]
            }
            Target::Rom(index) => {
                let mask = self.layout.rom_size - 1;
                let stored = self.rom[(index.wrapping_add(step) & mask) as usize];
                if self.flash {
                    self.asic.data_byte(stored)
                } else {
                    stored
                }
            }
            Target::Io1(index) => self.asic.read_io1(index.wrapping_add(step)),
            Target::Io2(index) => self.asic.read_io2(index.wrapping_add(step)),
            Target::Io3(index) => self.asic.read_io3(index.wrapping_add(step)),
            Target::Unmapped => UNMAPPED,
        }
    }

    fn write_at(&mut self, target: Target, step: u32, value: u8) {
        match target {
            Target::Ram(index) => {
                let mask = self.ram_size - 1;
                let slot = (index.wrapping_add(step) & mask) as usize;
                self.ram[slot] = value;
            }
            Target::Rom(index) => {
                let mask = self.layout.rom_size - 1;
                let slot = index.wrapping_add(step) & mask;
                if self.flash {
                    self.asic.write_flash(slot, &mut self.rom, value);
                } else {
                    self.rom[slot as usize] = value;
                }
            }
            Target::Io1(index) => {
                self.asic.write_io1(index.wrapping_add(step), value);
                if let Some(size) = self.asic.take_ram_size() {
                    self.set_ram_size(size);
                }
            }
            Target::Io2(index) => self.asic.write_io2(index.wrapping_add(step), value),
            Target::Io3(index) => self.asic.write_io3(index.wrapping_add(step), value),
            Target::Unmapped => {}
        }
    }

    fn read_bytes(&mut self, addr: u32, count: u32) -> u32 {
        if count == 4 {
            let high = self.read_bytes(addr, 2);
            let low = self.read_bytes(addr.wrapping_add(2), 2);
            return (high << 16) | low;
        }
        let target = self.target(addr);
        if let Target::Rom(_) = target {
            if self.flash && self.asic.identifying() {
                if self.asic.guard_read(addr) == Guard::Blank {
                    return if count == 1 { 0x14 } else { 0x1414 };
                }
                return if count == 1 {
                    u32::from(self.asic.id_byte(addr))
                } else {
                    u32::from(self.asic.id_word(addr))
                };
            }
        }
        // Plain RAM below the protected windows needs no per-byte decoding.
        if let Target::Ram(index) = target {
            let index = index as usize;
            if addr & 0x00ff_ffff < 0x4_0000 && index + 1 < self.ram.len() {
                self.asic.touch_ram();
                return if count == 1 {
                    self.ram[index].into()
                } else {
                    u32::from(u16::from_be_bytes([self.ram[index], self.ram[index + 1]]))
                };
            }
        }
        let mut value = 0u32;
        for step in 0..count {
            let byte_addr = addr.wrapping_add(step);
            if self.asic.guard_read(byte_addr) == Guard::Blank {
                value = (value << 8) | u32::from(UNMAPPED);
                continue;
            }
            value = (value << 8) | u32::from(self.read_at(target, step));
        }
        value
    }

    fn write_bytes(&mut self, addr: u32, count: u32, value: u32) {
        if count == 4 {
            self.write_bytes(addr, 2, value >> 16);
            self.write_bytes(addr.wrapping_add(2), 2, value & 0xffff);
            return;
        }
        let target = self.target(addr);
        for step in 0..count {
            let byte_addr = addr.wrapping_add(step);
            if self.asic.guard_write(byte_addr) == Guard::Ignore {
                continue;
            }
            let shift = (count - 1 - step) * 8;
            self.write_at(target, step, (value >> shift) as u8);
        }
    }
}

impl Bus for Machine {
    fn read8(&mut self, addr: u32) -> u8 {
        self.note_access(addr);
        self.read_bytes(addr, 1) as u8
    }

    fn read16(&mut self, addr: u32) -> u16 {
        self.note_access(addr);
        self.read_bytes(addr, 2) as u16
    }

    fn read32(&mut self, addr: u32) -> u32 {
        self.note_access(addr);
        self.read_bytes(addr, 4)
    }

    fn write8(&mut self, addr: u32, value: u8) {
        self.note_access(addr);
        self.write_bytes(addr, 1, u32::from(value));
    }

    fn write16(&mut self, addr: u32, value: u16) {
        self.note_access(addr);
        self.write_bytes(addr, 2, u32::from(value));
    }

    fn write32(&mut self, addr: u32, value: u32) {
        self.note_access(addr);
        self.write_bytes(addr, 4, value);
    }
}
