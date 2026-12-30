//! Purpose: Emulate the TI ASIC ports, timers, keyboard, flash commands, and protection.
//! Rationale: AMS programs the flash and the keyboard through these registers.
//! Assumptions: Instruction fetches are checked by the caller. Link bytes sit in a queue until the cable exists.
//! Constraints: Flash programming can only clear bits. Hardware protection is off on a TI-92.
//! Reference: plans/20261216_185306_tiemu-rs.md

use std::collections::VecDeque;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

use crate::state::{self, StateError};
use crate::{Hardware, Model};

const IO1_LEN: usize = 32;
const IO2_LEN: usize = 64;
const IO3_LEN: usize = 256;
const KEY_SLOTS: usize = 85;
/// The HW3 clock counts from 1997-01-01 00:00:00 local time.
const RTC3_EPOCH_MS: u64 = 852_076_800_000;
const PRESCALE: [u32; 4] = [0, 15, 127, 8191];

/// What a protected access does to the underlying memory operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    Allow,
    Ignore,
    Blank,
}

/// A key position shared by the TI-89 and TI-92 matrices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Key {
    Down = 0,
    Right,
    Up,
    Left,
    Hand,
    Shift,
    Diamond,
    Second,
    D3,
    D2,
    D1,
    F8,
    W,
    S,
    Z,
    D6,
    D5,
    D4,
    F3,
    E,
    D,
    X,
    D9,
    D8,
    D7,
    F7,
    R,
    F,
    C,
    Store,
    Comma,
    RParen,
    LParen,
    F2,
    T,
    G,
    V,
    Space,
    Tan,
    Cos,
    Sin,
    F6,
    Y,
    H,
    B,
    Divide,
    P,
    Enter2,
    Ln,
    F1,
    U,
    J,
    N,
    Power,
    Multiply,
    Apps,
    Clear,
    F5,
    I,
    K,
    M,
    Equals,
    Nu,
    Escape,
    Mode,
    Plus,
    O,
    L,
    Theta,
    Backspace,
    Negate,
    Period,
    D0,
    F4,
    Q,
    A,
    Enter1,
    Minus,
    On = 78,
    Alpha,
    Ee,
    Catalog,
    Home,
    Pipe,
    Void = 84,
}

/// ASIC registers and the devices that hang off them.
pub struct Asic {
    model: Model,
    hardware: Hardware,
    flash: bool,
    rom_base: u32,
    rom_size: u32,
    protection_on: bool,
    io1: [u8; IO1_LEN],
    io2: [u8; IO2_LEN],
    io3: [u8; IO3_LEN],
    timer: u32,
    timer_value: u8,
    timer_mask: u32,
    cycle_count: u32,
    elapsed: u64,
    planes: Vec<(u64, u32)>,
    period: u32,
    pending: u8,
    port_stop: bool,
    stop_request: bool,
    lcd_addr: u32,
    lcd_width: u16,
    lcd_height: u16,
    screen_on: bool,
    contrast: u8,
    contrast_avg: u16,
    keys: [u8; KEY_SLOTS],
    on_key: bool,
    key_change: bool,
    on_change: bool,
    rows: &'static [[u8; 8]; 10],
    tx: VecDeque<u8>,
    rx: VecDeque<u8>,
    wire_d0: u8,
    wire_d1: u8,
    write_phase: u8,
    write_ready: u8,
    flash_writes: u64,
    ret_or: u8,
    protect: bool,
    access1: u8,
    access2: u8,
    crash: u8,
    arch_crash: u8,
    archive_limit: u8,
    ram_exec: [u8; 64],
    pending_ram: Option<u32>,
    rtc_value: u16,
    rtc_ref_secs: u64,
    clock_ms: Option<u64>,
    rtc3_beg_ms: u64,
    rtc3_ref_ms: u64,
    rtc3_load_s: u32,
    rtc3_load_ms: u32,
}

impl Asic {
    pub fn new(
        model: Model,
        hardware: Hardware,
        flash: bool,
        rom_base: u32,
        rom_size: u32,
        protection_on: bool,
    ) -> Self {
        let now = host_unix_ms();
        let (lcd_width, lcd_height) = match model {
            Model::Ti89 | Model::Ti89t => (160, 100),
            Model::Ti92 | Model::Ti92p | Model::V200 => (240, 128),
        };
        let rows = match model {
            Model::Ti89 | Model::Ti89t => &ROW89,
            Model::V200 => &ROW_V200,
            Model::Ti92 | Model::Ti92p => &ROW92,
        };
        let mut asic = Self {
            model,
            hardware,
            flash,
            rom_base,
            rom_size,
            protection_on,
            io1: [0; IO1_LEN],
            io2: [0; IO2_LEN],
            io3: [0; IO3_LEN],
            timer: 0,
            timer_value: 0,
            timer_mask: 15,
            cycle_count: 0,
            elapsed: 0,
            planes: Vec::new(),
            period: hardware.clocks().asic_period,
            pending: 0,
            port_stop: false,
            stop_request: false,
            lcd_addr: 0,
            lcd_width,
            lcd_height,
            screen_on: false,
            contrast: 0,
            contrast_avg: 0,
            keys: [0; KEY_SLOTS],
            on_key: false,
            key_change: false,
            on_change: false,
            rows,
            tx: VecDeque::new(),
            rx: VecDeque::new(),
            wire_d0: 0,
            wire_d1: 0,
            write_phase: 0x50,
            write_ready: 0,
            flash_writes: 0,
            ret_or: 0,
            protect: false,
            access1: 0,
            access2: 0,
            crash: 0,
            arch_crash: 0,
            archive_limit: 0,
            ram_exec: [0; 64],
            pending_ram: None,
            rtc_value: 0,
            rtc_ref_secs: now / 1000,
            clock_ms: None,
            rtc3_beg_ms: RTC3_EPOCH_MS,
            rtc3_ref_ms: RTC3_EPOCH_MS,
            rtc3_load_s: 0,
            rtc3_load_ms: 0,
        };
        asic.apply_hw_defaults();
        asic.ensure_plane();
        asic
    }

    pub fn set_hardware(&mut self, hardware: Hardware) {
        self.hardware = hardware;
        self.period = hardware.clocks().asic_period;
        self.apply_hw_defaults();
        self.ensure_plane();
    }

    pub fn set_model(&mut self, model: Model) {
        self.model = model;
        self.rows = match model {
            Model::Ti89 | Model::Ti89t => &ROW89,
            Model::V200 => &ROW_V200,
            Model::Ti92 | Model::Ti92p => &ROW92,
        };
        let (width, height) = match model {
            Model::Ti89 | Model::Ti89t => (160, 100),
            Model::Ti92 | Model::Ti92p | Model::V200 => (240, 128),
        };
        self.lcd_width = width;
        self.lcd_height = height;
    }

    pub fn set_flash(&mut self, flash: bool) {
        self.flash = flash;
    }

    pub fn set_rom(&mut self, rom_base: u32, rom_size: u32) {
        self.rom_base = rom_base & 0x00ff_ffff;
        self.rom_size = rom_size;
    }

    pub fn set_protection_enabled(&mut self, enabled: bool) {
        self.protection_on = enabled;
    }

    pub fn set_clock_ms(&mut self, ms: u64) {
        self.clock_ms = Some(ms);
        self.rtc_ref_secs = ms / 1000;
        self.rtc3_ref_ms = ms;
        self.rtc3_beg_ms = ms;
    }

    pub fn lcd_base(&self) -> u32 {
        self.lcd_addr
    }

    /// Planes shown since the previous frame, as `(start cycle, base address)`.
    ///
    /// The returned end cycle is the current elapsed time. The log restarts at that cycle.
    pub fn take_planes(&mut self) -> (u64, Vec<(u64, u32)>) {
        self.ensure_plane();
        let now = self.elapsed;
        let planes = std::mem::take(&mut self.planes);
        self.planes.push((now, self.lcd_addr));
        (now, planes)
    }

    fn ensure_plane(&mut self) {
        if self.planes.is_empty() {
            self.planes.push((self.elapsed, self.lcd_addr));
        }
    }

    fn set_lcd_base(&mut self, addr: u32) {
        if addr == self.lcd_addr && !self.planes.is_empty() {
            return;
        }
        self.lcd_addr = addr;
        if let Some(last) = self.planes.last_mut() {
            if last.0 == self.elapsed {
                last.1 = addr;
                return;
            }
        }
        if self.planes.len() >= 4096 {
            self.planes.drain(..2048);
        }
        self.planes.push((self.elapsed, addr));
    }

    pub(crate) fn write_state(&self, out: &mut Vec<u8>) {
        state::push_u8(out, state::model_tag(self.model));
        state::push_u8(out, state::hardware_tag(self.hardware));
        state::push_bool(out, self.flash);
        state::push_u32(out, self.rom_base);
        state::push_u32(out, self.rom_size);
        state::push_bool(out, self.protection_on);
        out.extend_from_slice(&self.io1);
        out.extend_from_slice(&self.io2);
        out.extend_from_slice(&self.io3);
        state::push_u32(out, self.timer);
        state::push_u8(out, self.timer_value);
        state::push_u32(out, self.timer_mask);
        state::push_u32(out, self.cycle_count);
        state::push_u64(out, self.elapsed);
        state::push_u32(out, self.period);
        state::push_u8(out, self.pending);
        state::push_bool(out, self.port_stop);
        state::push_bool(out, self.stop_request);
        state::push_u32(out, self.lcd_addr);
        state::push_u16(out, self.lcd_width);
        state::push_u16(out, self.lcd_height);
        state::push_bool(out, self.screen_on);
        state::push_u8(out, self.contrast);
        state::push_u16(out, self.contrast_avg);
        out.extend_from_slice(&self.keys);
        state::push_bool(out, self.on_key);
        state::push_bool(out, self.key_change);
        state::push_bool(out, self.on_change);
        state::push_u8(out, self.wire_d0);
        state::push_u8(out, self.wire_d1);
        state::push_u8(out, self.write_phase);
        state::push_u8(out, self.write_ready);
        state::push_u8(out, self.ret_or);
        state::push_bool(out, self.protect);
        state::push_u8(out, self.access1);
        state::push_u8(out, self.access2);
        state::push_u8(out, self.crash);
        state::push_u8(out, self.arch_crash);
        state::push_u8(out, self.archive_limit);
        out.extend_from_slice(&self.ram_exec);
        match self.pending_ram {
            Some(size) => {
                state::push_bool(out, true);
                state::push_u32(out, size);
            }
            None => {
                state::push_bool(out, false);
                state::push_u32(out, 0);
            }
        }
        state::push_u16(out, self.rtc_value);
        state::push_u64(out, self.rtc_ref_secs);
        match self.clock_ms {
            Some(ms) => {
                state::push_bool(out, true);
                state::push_u64(out, ms);
            }
            None => {
                state::push_bool(out, false);
                state::push_u64(out, 0);
            }
        }
        state::push_u64(out, self.rtc3_beg_ms);
        state::push_u64(out, self.rtc3_ref_ms);
        state::push_u32(out, self.rtc3_load_s);
        state::push_u32(out, self.rtc3_load_ms);
        state::push_queue(out, &self.tx);
        state::push_queue(out, &self.rx);
        state::push_u32(out, self.planes.len() as u32);
        for (cycle, addr) in &self.planes {
            state::push_u64(out, *cycle);
            state::push_u32(out, *addr);
        }
    }

    pub(crate) fn read_state(&mut self, input: &mut &[u8]) -> Result<(), StateError> {
        self.model = state::model_from(state::take_u8(input)?)?;
        self.rows = match self.model {
            Model::Ti89 | Model::Ti89t => &ROW89,
            Model::V200 => &ROW_V200,
            Model::Ti92 | Model::Ti92p => &ROW92,
        };
        self.hardware = state::hardware_from(state::take_u8(input)?)?;
        self.flash = state::take_bool(input)?;
        self.rom_base = state::take_u32(input)?;
        self.rom_size = state::take_u32(input)?;
        self.protection_on = state::take_bool(input)?;
        self.io1 = state::take_array(input)?;
        self.io2 = state::take_array(input)?;
        self.io3 = state::take_array(input)?;
        self.timer = state::take_u32(input)?;
        self.timer_value = state::take_u8(input)?;
        self.timer_mask = state::take_u32(input)?;
        self.cycle_count = state::take_u32(input)?;
        self.elapsed = state::take_u64(input)?;
        self.period = state::take_u32(input)?;
        self.pending = state::take_u8(input)?;
        self.port_stop = state::take_bool(input)?;
        self.stop_request = state::take_bool(input)?;
        self.lcd_addr = state::take_u32(input)?;
        self.lcd_width = state::take_u16(input)?;
        self.lcd_height = state::take_u16(input)?;
        self.screen_on = state::take_bool(input)?;
        self.contrast = state::take_u8(input)?;
        self.contrast_avg = state::take_u16(input)?;
        self.keys = state::take_array(input)?;
        self.on_key = state::take_bool(input)?;
        self.key_change = state::take_bool(input)?;
        self.on_change = state::take_bool(input)?;
        self.wire_d0 = state::take_u8(input)?;
        self.wire_d1 = state::take_u8(input)?;
        self.write_phase = state::take_u8(input)?;
        self.write_ready = state::take_u8(input)?;
        self.ret_or = state::take_u8(input)?;
        self.protect = state::take_bool(input)?;
        self.access1 = state::take_u8(input)?;
        self.access2 = state::take_u8(input)?;
        self.crash = state::take_u8(input)?;
        self.arch_crash = state::take_u8(input)?;
        self.archive_limit = state::take_u8(input)?;
        self.ram_exec = state::take_array(input)?;
        let ram_pending = state::take_bool(input)?;
        let ram_size = state::take_u32(input)?;
        self.pending_ram = ram_pending.then_some(ram_size);
        self.rtc_value = state::take_u16(input)?;
        self.rtc_ref_secs = state::take_u64(input)?;
        let clocked = state::take_bool(input)?;
        let clock = state::take_u64(input)?;
        self.clock_ms = clocked.then_some(clock);
        self.rtc3_beg_ms = state::take_u64(input)?;
        self.rtc3_ref_ms = state::take_u64(input)?;
        self.rtc3_load_s = state::take_u32(input)?;
        self.rtc3_load_ms = state::take_u32(input)?;
        self.tx = state::take_queue(input)?.into();
        self.rx = state::take_queue(input)?.into();
        let count = state::take_u32(input)? as usize;
        if count > 4096 {
            return Err(StateError::TooLarge);
        }
        self.planes.clear();
        for _ in 0..count {
            self.planes
                .push((state::take_u64(input)?, state::take_u32(input)?));
        }
        Ok(())
    }

    pub fn lcd_size(&self) -> (u16, u16) {
        (self.lcd_width, self.lcd_height)
    }

    pub fn screen_on(&self) -> bool {
        self.screen_on
    }

    pub fn contrast(&self) -> u8 {
        self.contrast
    }

    pub fn protected(&self) -> bool {
        self.protect
    }

    pub fn pending_interrupts(&self) -> u8 {
        self.pending
    }

    pub fn take_ram_size(&mut self) -> Option<u32> {
        self.pending_ram.take()
    }

    pub fn take_stop(&mut self) -> bool {
        let stop = self.stop_request;
        self.stop_request = false;
        stop
    }

    pub fn port_stopped(&self) -> bool {
        self.port_stop
    }

    /// Highest pending interrupt the CPU should see. A port stop hides levels the wake mask rejects.
    pub fn interrupt_level(&self) -> u8 {
        let level = highest(self.pending);
        if !self.port_stop {
            return level;
        }
        let wake = self.io1[0x05] << 1;
        let on_key = self.pending & (1 << 6) != 0;
        let enabled = self.pending & wake != 0;
        if on_key || enabled {
            level
        } else {
            0
        }
    }

    /// Leave the port `$600005` stop without taking the interrupt.
    pub fn wake(&mut self) {
        self.port_stop = false;
    }

    /// Set the wall clock without moving the reference points, so elapsed time stays correct.
    pub fn set_local_time(&mut self, ms: u64) {
        self.clock_ms = Some(ms);
    }

    pub fn acknowledge(&mut self, level: u8) {
        if (1..=7).contains(&level) {
            self.pending &= !(1 << level);
        }
        if self.port_stop {
            self.port_stop = false;
        }
    }

    /// Cycles until the next timer update.
    pub fn cycles_to_tick(&self) -> u32 {
        self.period.saturating_sub(self.cycle_count)
    }

    /// Count of flash programs and erases since this machine was built.
    pub fn flash_writes(&self) -> u64 {
        self.flash_writes
    }

    pub fn resume_flash_writes(&mut self, count: u64) {
        self.flash_writes = count;
    }

    pub fn advance(&mut self, cycles: u32) {
        self.elapsed = self.elapsed.saturating_add(u64::from(cycles));
        self.cycle_count = self.cycle_count.wrapping_add(cycles);
        while self.period != 0 && self.cycle_count >= self.period {
            self.update();
            self.cycle_count -= self.period;
        }
    }

    pub fn set_key(&mut self, key: Key, down: bool) {
        let slot = key as usize;
        match key {
            Key::Alpha => {
                if down {
                    self.keys[slot] = self.keys[slot].saturating_add(1);
                    self.key_change = true;
                } else {
                    self.keys[slot] = self.keys[slot].saturating_sub(1);
                }
            }
            Key::On => {
                self.on_key = down;
                if down {
                    self.on_change = true;
                }
            }
            _ => {
                self.keys[slot] = u8::from(down);
                if down {
                    self.key_change = true;
                }
            }
        }
    }

    pub fn key_down(&self, key: Key) -> bool {
        if key == Key::On {
            self.on_key
        } else {
            self.keys[key as usize] & 1 != 0
        }
    }

    pub fn push_rx(&mut self, byte: u8) {
        self.rx.push_back(byte);
        self.io1[0x0d] |= 0x20;
        self.raise(4);
    }

    pub fn pop_tx(&mut self) -> Option<u8> {
        self.tx.pop_front()
    }

    /// Stored D0 and D1 link-wire bits.
    pub fn link_wires(&self) -> (bool, bool) {
        (self.wire_d0 != 0, self.wire_d1 != 0)
    }

    /// Register bytes as stored, without the read side effects.
    pub fn stored_io(&self) -> ([u8; IO1_LEN], [u8; IO2_LEN], [u8; IO3_LEN]) {
        (self.io1, self.io2, self.io3)
    }

    pub fn stored_io1(&self, offset: u32) -> u8 {
        self.io1[(offset as usize) & (IO1_LEN - 1)]
    }

    pub fn stored_io2(&self, offset: u32) -> u8 {
        self.io2[(offset as usize) & (IO2_LEN - 1)]
    }

    pub fn stored_io3(&self, offset: u32) -> u8 {
        self.io3.get(offset as usize).copied().unwrap_or(0)
    }

    pub fn identifying(&self) -> bool {
        self.write_phase == 0x90
    }

    pub fn data_byte(&self, stored: u8) -> u8 {
        stored | self.ret_or
    }

    pub fn id_byte(&self, cpu_addr: u32) -> u8 {
        match cpu_addr & 0xffff {
            0 => self.manufacturer(),
            1 | 3 => 0,
            2 => 0xb5,
            _ => 0xff,
        }
    }

    pub fn id_word(&self, cpu_addr: u32) -> u16 {
        match cpu_addr & 0xffff {
            0 => u16::from(self.manufacturer()),
            2 => 0x00b5,
            _ => 0xffff,
        }
    }

    pub fn write_flash(&mut self, index: u32, rom: &mut [u8], value: u8) {
        if !self.flash || self.protect {
            return;
        }
        let Some(slot) = self.flash_slot(index) else {
            return;
        };
        if self.write_ready > 0 {
            rom[slot] &= value;
            self.flash_writes += 1;
            self.write_ready -= 1;
            self.ret_or = 0xff;
            return;
        }
        match value {
            0x50 => self.write_phase = 0x50,
            0x10 => {
                if self.write_phase == 0x50 {
                    self.write_phase = 0x51;
                } else if self.write_phase == 0x51 {
                    self.write_ready = 2;
                    self.write_phase = 0x50;
                }
            }
            0x20 => {
                if self.write_phase == 0x50 {
                    self.write_phase = 0x20;
                }
            }
            0xd0 => {
                if self.write_phase == 0x20 {
                    self.write_phase = 0xd0;
                    self.ret_or = 0xff;
                    let start = (slot) & !0xffff;
                    let end = (start + 0x1_0000).min(rom.len());
                    rom[start..end].fill(0xff);
                    self.flash_writes += 1;
                }
            }
            0xff => {
                if self.write_phase == 0x50 {
                    self.write_ready = 0;
                    self.ret_or = 0;
                }
            }
            0x90 => self.write_phase = 0x90,
            _ => {}
        }
    }

    pub fn guard_read(&mut self, addr: u32) -> Guard {
        self.stealth(addr & 0x00ff_ffff, false)
    }

    pub fn guard_write(&mut self, addr: u32) -> Guard {
        let addr = addr & 0x00ff_ffff;
        if addr < 0x120 && self.io1[0x01] & 0x04 != 0 {
            self.raise(7);
            return Guard::Ignore;
        }
        self.stealth(addr, true)
    }

    /// Freeze the calculator when an instruction fetch lands in a protected page.
    pub fn check_fetch(&mut self, addr: u32) -> bool {
        if !self.protection_on {
            return false;
        }
        let addr = addr & 0x00ff_ffff;
        if self.hardware == Hardware::Hw1 {
            let start = 0x39_0000u32
                .wrapping_add(u32::from(self.archive_limit) << 16)
                .wrapping_add(self.ba());
            let end = 0x3f_ffffu32.wrapping_add(self.ba());
            if (start..=end).contains(&addr) && addr & 1 == 0 {
                self.arch_crash = self.arch_crash.saturating_add(1);
                if self.arch_crash >= 4 {
                    self.freeze();
                    return true;
                }
            }
            return false;
        }
        if addr <= 0x03_ffff {
            if self.ram_exec[(addr >> 12) as usize] != 0 {
                self.freeze();
                return true;
            }
        } else if (0x04_0000..=0x1f_ffff).contains(&addr) {
            if self.io2[6] & 0x80 != 0 {
                self.freeze();
                return true;
            }
        } else if self.flash_exec_window(addr) {
            let limit = 0x21_0000u32
                .wrapping_add(self.ba())
                .wrapping_add(u32::from(self.io2[0x13]) << 16);
            if addr >= limit {
                self.freeze();
                return true;
            }
        }
        false
    }

    pub fn read_io1(&mut self, offset: u32) -> u8 {
        let offset = (offset & 31) as usize;
        match offset {
            0x00 => self.read_port00(),
            0x06..=0x0b | 0x10..=0x13 | 0x1e | 0x1f => 0x14,
            0x0d => {
                let value = self.io1[0x0d];
                self.io1[0x0d] = (value & 0x80) | 0x40;
                value
            }
            0x0e => self.read_wires(),
            0x0f => self.read_rx(),
            0x17 => self.timer_value,
            0x1a => self.read_on_key(),
            0x1b => self.columns(),
            _ => self.io1[offset],
        }
    }

    pub fn write_io1(&mut self, offset: u32, arg: u8) {
        let offset = (offset & 31) as usize;
        match offset {
            0x00 => {
                if self.model == Model::Ti92 {
                    if arg & 0x20 == 0 {
                        self.contrast &= !1;
                    } else {
                        self.contrast |= 1;
                    }
                }
            }
            0x01 => {
                if self.hardware == Hardware::Hw1 {
                    let size = if arg & 1 != 0 { 128 * 1024 } else { 256 * 1024 };
                    self.pending_ram = Some(size);
                }
            }
            0x05 => {
                self.stop_request = true;
                self.port_stop = true;
            }
            0x0c => {
                if arg & 0x40 != 0 && arg & 0x20 != 0 {
                    self.tx.clear();
                    self.rx.clear();
                    self.io1[0x0d] = 0x40;
                }
            }
            0x0e => {
                if self.io1[0x0c] & 0x40 != 0 {
                    self.wire_d0 = u8::from(arg & 1 == 0);
                    self.wire_d1 = u8::from(arg & 2 == 0);
                }
            }
            0x0f => {
                self.io1[0x0d] &= !0x01;
                self.tx.push_back(arg);
                self.io1[0x0d] |= 0x44;
            }
            0x10 => {
                if self.hardware == Hardware::Hw1 {
                    let addr = ((u32::from(arg) << 8) | u32::from(self.io1[0x11])) << 3;
                    self.set_lcd_base(addr);
                }
            }
            0x11 => {
                if self.hardware == Hardware::Hw1 {
                    let addr = ((u32::from(self.io1[0x10]) << 8) | u32::from(arg)) << 3;
                    self.set_lcd_base(addr);
                }
            }
            0x12 => self.lcd_width = u16::from(64u8.wrapping_sub(arg)) * 16,
            0x13 => self.lcd_height = 0x100 - u16::from(arg),
            0x15 => self.timer_mask = PRESCALE[((arg >> 4) & 3) as usize],
            0x17 => self.timer_value = arg,
            0x1c => self.screen_on = arg & 0x3c != 0x3c,
            0x1d => self.apply_contrast(arg),
            _ => {}
        }
        self.io1[offset] = arg;
    }

    pub fn read_io2(&mut self, offset: u32) -> u8 {
        let offset = (offset as usize) & 63;
        match offset {
            0x14 => (self.rtc_value >> 8) as u8,
            0x15 => self.rtc_value as u8,
            _ => self.io2[offset],
        }
    }

    pub fn write_io2(&mut self, offset: u32, mut arg: u8) {
        let offset = (offset as usize) & 63;
        match offset {
            0x00 | 0x08 => {
                if self.blocked() {
                    return;
                }
                self.set_bank(8, arg);
            }
            0x01 | 0x09 => {
                if self.blocked() {
                    return;
                }
                self.set_bank(0, arg);
            }
            0x02 | 0x0a => {
                if self.blocked() {
                    return;
                }
                self.set_bank(24, arg);
            }
            0x03 | 0x0b => {
                if self.blocked() {
                    return;
                }
                self.set_bank(16, arg);
            }
            0x04 | 0x0c => {
                if self.blocked() {
                    return;
                }
                self.set_bank(40, arg);
            }
            0x05 | 0x0d => {
                if self.blocked() {
                    return;
                }
                self.set_bank(32, arg);
            }
            0x06 | 0x0e => {
                if self.blocked() {
                    return;
                }
                self.set_bank(56, arg);
                self.set_bank(48, arg);
            }
            0x07 | 0x0f => {
                if self.blocked() {
                    return;
                }
                self.set_bank(48, arg);
            }
            0x12 => {
                if self.blocked() {
                    return;
                }
                arg &= 0x3f;
            }
            0x14 | 0x15 => {
                self.rtc_value = (u16::from(self.io2[0x14]) << 8) | u16::from(self.io2[0x15]);
            }
            0x17 => self.set_lcd_base(0x4c00 + 0x1000 * u32::from(arg & 3)),
            0x1d => self.screen_on = arg & 0x02 != 0,
            0x1f if self.blocked() => return,
            _ => {}
        }
        self.io2[offset] = arg;
    }

    pub fn read_io3(&mut self, offset: u32) -> u8 {
        let offset = (offset as usize) & 255;
        if (0x45..=0x49).contains(&offset) {
            self.refresh_rtc3();
        }
        let mut value = self.io3[offset];
        if offset == 0x44 || offset == 0x45 {
            value &= 0x0f;
        }
        value
    }

    pub fn write_io3(&mut self, offset: u32, mut arg: u8) {
        let offset = (offset as usize) & 255;
        match offset {
            0x44 => arg &= 0x0f,
            0x45..=0x49 => return,
            0x5f => {
                self.write_rtc_control(arg);
                return;
            }
            _ => {}
        }
        self.io3[offset] = arg;
    }

    fn apply_hw_defaults(&mut self) {
        if self.hardware != Hardware::Hw1 {
            self.set_lcd_base(0x4c00);
            self.io2[0x1d] = 2;
            self.screen_on = true;
            self.io2[0x13] = 0x18;
        }
        if matches!(self.hardware, Hardware::Hw3 | Hardware::Hw4) {
            self.io3[0x5f] = 0x80;
        }
    }

    fn blocked(&self) -> bool {
        self.protect
    }

    fn set_bank(&mut self, base: usize, arg: u8) {
        for bit in 0..8 {
            self.ram_exec[base + bit] = arg & (1 << bit);
        }
    }

    fn manufacturer(&self) -> u8 {
        if self.model == Model::V200 || self.model == Model::Ti89t {
            0xb0
        } else {
            0x89
        }
    }

    fn flash_slot(&self, index: u32) -> Option<usize> {
        let slot = index as usize;
        (slot < self.rom_size as usize).then_some(slot)
    }

    fn apply_contrast(&mut self, arg: u8) {
        if self.model == Model::Ti92 {
            self.contrast_avg = (self.contrast_avg + u16::from(arg)) / 2;
            self.contrast = (self.contrast & 1) | (((self.contrast_avg as u8) & 15) << 1);
            return;
        }
        let width = if self.io2[0x1f] & 1 != 0 { 0x1f } else { 0x0f };
        let mut contrast = arg & width;
        if self.model == Model::Ti89 || self.model == Model::Ti89t {
            contrast = if self.hardware == Hardware::Hw1 {
                31u8.wrapping_sub(contrast.wrapping_mul(2))
            } else {
                31u8.wrapping_sub(contrast)
            };
        }
        self.contrast = contrast;
    }

    fn read_port00(&self) -> u8 {
        let mut value = self.io1[0];
        if self.model == Model::Ti92 {
            value = (self.contrast & 1) << 5;
        }
        value | 0x04
    }

    fn read_wires(&self) -> u8 {
        let mut value = self.io1[0x0e];
        if self.io1[0x0c] & 0x40 != 0 {
            value |= self.wire_d1;
            value |= self.wire_d0;
        }
        value
    }

    fn read_rx(&mut self) -> u8 {
        let value = match self.rx.pop_front() {
            Some(byte) => byte,
            None => {
                self.io1[0x0d] |= 0x80;
                0
            }
        };
        self.io1[0x0d] &= !0x20;
        value
    }

    fn read_on_key(&self) -> u8 {
        let mut value = self.io1[0x1a];
        if self.on_key {
            value &= !0x02;
        } else {
            value |= 0x02;
        }
        value
    }

    fn columns(&self) -> u8 {
        let mask = (u16::from(self.io1[0x18]) << 8) | u16::from(self.io1[0x19]);
        let mut pressed = 0u8;
        for row in 0..10 {
            if mask & (1 << row) == 0 {
                pressed |= self.row_bits(row);
            }
        }
        !pressed
    }

    fn row_bits(&self, row: usize) -> u8 {
        let mut bits = 0u8;
        for col in 0..8 {
            let key = self.rows[row][col] as usize;
            if self.keys[key] & 1 != 0 {
                bits |= 1 << (7 - col);
            }
        }
        bits
    }

    fn write_rtc_control(&mut self, arg: u8) {
        let arg = (arg & 0x03) | 0x80;
        if arg & 1 == 0 {
            self.io3[0x40] = 0;
            self.io3[0x41] = 0;
            self.io3[0x42] = 0;
            self.io3[0x43] = 0;
            self.rtc3_beg_ms = self.rtc3_ref_ms;
        } else if arg & 2 == 0 {
            self.io3[0x46] = self.io3[0x40];
            self.io3[0x47] = self.io3[0x41];
            self.io3[0x48] = self.io3[0x42];
            self.io3[0x49] = self.io3[0x43];
            self.io3[0x45] = self.io3[0x44];
            self.rtc3_load_s = u32::from_be_bytes([
                self.io3[0x46],
                self.io3[0x47],
                self.io3[0x48],
                self.io3[0x49],
            ]);
            self.rtc3_load_ms = (125 * u32::from(self.io3[0x45])) >> 1;
            self.rtc3_beg_ms = self.now_ms();
        }
        self.io3[0x5f] = arg;
    }

    fn refresh_rtc3(&mut self) {
        if !matches!(self.hardware, Hardware::Hw3 | Hardware::Hw4) {
            return;
        }
        let elapsed = self.now_ms().saturating_sub(self.rtc3_beg_ms);
        let mut millis = (elapsed % 1000) as u32 + self.rtc3_load_ms;
        let mut secs = (elapsed / 1000) as u32 + self.rtc3_load_s;
        secs += millis / 1000;
        millis %= 1000;
        self.io3[0x45] = ((millis + millis) / 125) as u8;
        let bytes = secs.to_be_bytes();
        self.io3[0x46] = bytes[0];
        self.io3[0x47] = bytes[1];
        self.io3[0x48] = bytes[2];
        self.io3[0x49] = bytes[3];
    }

    fn now_ms(&self) -> u64 {
        self.clock_ms.unwrap_or_else(host_unix_ms)
    }

    fn update(&mut self) {
        let osc2 = self.io1[0x15] & 0x02 != 0;
        self.timer = self.timer.wrapping_add(1);
        if osc2 && self.timer & self.timer_mask == 0 && self.io1[0x15] & 0x08 != 0 {
            if self.timer_value == 0 {
                self.timer_value = self.io1[0x17];
            } else {
                self.timer_value = self.timer_value.wrapping_add(1);
            }
        }
        self.tick_hw2_rtc();
        if self.timer.is_multiple_of(192) && self.hardware != Hardware::Hw1 {
            self.io2[0x1d] ^= 0x80;
        }
        if osc2 && self.timer & 63 == 0 && self.io1[0x15] & 0x80 == 0 && self.timer_ints_enabled() {
            self.raise(1);
        }
        if (osc2 || self.hardware == Hardware::Hw2)
            && self.timer & 16383 == 0
            && self.io1[0x15] & 0x80 == 0
            && self.io1[0x15] & 0x04 != 0
            && self.timer_ints_enabled()
        {
            self.raise(3);
        }
        if self.io1[0x0c] & 0x40 == 0 {
            if !self.rx.is_empty() {
                self.io1[0x0d] |= 0x20;
            }
            if link_irq(self.io1[0x0c], self.io1[0x0d]) {
                self.raise(4);
            }
        }
        if osc2
            && self.timer & self.timer_mask == 0
            && self.io1[0x15] & 0x08 != 0
            && self.timer_value == 0
            && self.io1[0x15] & 0x80 == 0
            && self.timer_ints_enabled()
        {
            self.raise(5);
        }
        if self.timer & 127 == 0 {
            self.scan_keys();
        }
    }

    fn tick_hw2_rtc(&mut self) {
        if self.hardware == Hardware::Hw1 || self.io2[0x1f] & 0x06 != 0x06 {
            return;
        }
        let now = self.now_ms() / 1000;
        if now.saturating_sub(self.rtc_ref_secs) >= 8192 {
            self.rtc_ref_secs = now;
            self.rtc_value = self.rtc_value.wrapping_add(1);
        }
    }

    fn timer_ints_enabled(&self) -> bool {
        self.hardware == Hardware::Hw1 || self.io2[0x1f] & 0x04 == 0 || self.io2[0x1f] & 0x02 != 0
    }

    fn scan_keys(&mut self) {
        if self.key_change {
            if self.timer_ints_enabled() {
                self.raise(2);
            }
            self.key_change = false;
        }
        if self.on_change && self.on_key {
            self.raise(6);
            self.on_change = false;
        }
    }

    fn raise(&mut self, level: u8) {
        if (1..=7).contains(&level) {
            self.pending |= 1 << level;
        }
    }

    /// Any access outside the protection windows restarts their consecutive-access counters.
    pub fn touch_ram(&mut self) {
        if self.protection_on {
            self.access1 = 0;
            self.access2 = 0;
            self.crash = 0;
            self.arch_crash = 0;
        }
    }

    fn stealth(&mut self, addr: u32, write: bool) -> Guard {
        if !self.protection_on {
            return Guard::Allow;
        }
        if self.archive_bit(addr, write) {
            return Guard::Allow;
        }
        if (0x1c_0000..=0x1f_ffff).contains(&addr) {
            self.toggle_protect(addr, write);
            return Guard::Allow;
        }
        let ba = self.ba();
        if in_window(0x20_0000, addr, 0x20_ffff, ba) {
            self.bump_auth(addr);
            if write {
                return Guard::Ignore;
            }
            return Guard::Allow;
        }
        if in_window(0x21_0000, addr, 0x21_1fff, ba) {
            if self.protect {
                return Guard::Blank;
            }
            return Guard::Allow;
        }
        if in_window(0x21_2000, addr, 0x21_7fff, ba) || in_window(0x21_a000, addr, 0x21_ffff, ba) {
            self.bump_auth(addr);
            return Guard::Allow;
        }
        if in_window(0x21_8000, addr, 0x21_9fff, ba) {
            if self.protect {
                return Guard::Blank;
            }
            return Guard::Allow;
        }
        self.access1 = 0;
        self.access2 = 0;
        self.crash = 0;
        self.arch_crash = 0;
        Guard::Allow
    }

    fn archive_bit(&mut self, addr: u32, write: bool) -> bool {
        if self.protect || self.hardware != Hardware::Hw1 {
            return false;
        }
        let bit = if (0x04_0000..=0x07_ffff).contains(&addr) {
            Some(0)
        } else if (0x08_0000..=0x0b_ffff).contains(&addr) {
            Some(1)
        } else if (0x0c_0000..=0x0f_ffff).contains(&addr) {
            Some(2)
        } else {
            None
        };
        let Some(bit) = bit else {
            return false;
        };
        if write {
            self.archive_limit |= 1 << bit;
        } else {
            self.archive_limit &= !(1 << bit);
        }
        true
    }

    fn toggle_protect(&mut self, addr: u32, write: bool) {
        self.access2 = self.access2.saturating_add(1);
        if self.access1 >= 3 || self.access2 >= 7 {
            self.protect = !write;
            self.access1 = 0;
            self.access2 = 0;
            return;
        }
        if self.hardware == Hardware::Hw1 && addr & 1 == 0 {
            self.crash = self.crash.saturating_add(1);
            if self.crash >= 4 {
                self.freeze();
            }
        }
    }

    fn bump_auth(&mut self, addr: u32) {
        if addr & 1 != 0 {
            return;
        }
        if self.hardware == Hardware::Hw1 {
            self.access1 = self.access1.saturating_add(1);
        } else {
            self.access2 = self.access2.saturating_add(1);
        }
    }

    fn freeze(&mut self) {
        self.access1 = 0;
        self.access2 = 0;
        self.crash = 0;
        self.stop_request = true;
        self.port_stop = true;
    }

    fn ba(&self) -> u32 {
        self.rom_base.wrapping_sub(0x20_0000)
    }

    fn flash_exec_window(&self, addr: u32) -> bool {
        let start = 0x21_0000u32.wrapping_add(self.ba());
        let end = 0x1f_ffffu32
            .wrapping_add(self.rom_size)
            .wrapping_add(self.ba());
        (start..=end).contains(&addr)
    }
}

fn highest(pending: u8) -> u8 {
    for level in (1..=7).rev() {
        if pending & (1 << level) != 0 {
            return level;
        }
    }
    0
}

fn link_irq(enable: u8, status: u8) -> bool {
    (enable & 0x08 != 0 && status & 0x80 != 0)
        || (enable & 0x04 != 0 && status & 0x08 != 0)
        || (enable & 0x02 != 0 && status & 0x40 != 0)
        || (enable & 0x01 != 0 && status & 0x20 != 0)
}

fn in_window(start: u32, addr: u32, end: u32, ba: u32) -> bool {
    let start = start.wrapping_add(ba);
    let end = end.wrapping_add(ba);
    addr >= start && addr <= end
}

/// Fallback clock. Browsers have no `SystemTime`; the front end calls `set_local_time` instead.
#[cfg(target_arch = "wasm32")]
fn host_unix_ms() -> u64 {
    RTC3_EPOCH_MS
}

#[cfg(not(target_arch = "wasm32"))]
fn host_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

const ROW89: [[u8; 8]; 10] = [
    row(
        Key::Alpha,
        Key::Diamond,
        Key::Shift,
        Key::Second,
        Key::Right,
        Key::Down,
        Key::Left,
        Key::Up,
    ),
    row(
        Key::F5,
        Key::Clear,
        Key::Power,
        Key::Divide,
        Key::Multiply,
        Key::Minus,
        Key::Plus,
        Key::Enter1,
    ),
    row(
        Key::F4,
        Key::Backspace,
        Key::T,
        Key::Comma,
        Key::D9,
        Key::D6,
        Key::D3,
        Key::Negate,
    ),
    row(
        Key::F3,
        Key::Catalog,
        Key::Z,
        Key::RParen,
        Key::D8,
        Key::D5,
        Key::D2,
        Key::Period,
    ),
    row(
        Key::F2,
        Key::Mode,
        Key::Y,
        Key::LParen,
        Key::D7,
        Key::D4,
        Key::D1,
        Key::D0,
    ),
    row(
        Key::F1,
        Key::Home,
        Key::X,
        Key::Equals,
        Key::Pipe,
        Key::Ee,
        Key::Store,
        Key::Apps,
    ),
    row(
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Escape,
    ),
    row(
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
    ),
    row(
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
    ),
    row(
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
        Key::Void,
    ),
];

const ROW92: [[u8; 8]; 10] = [
    row(
        Key::Down,
        Key::Right,
        Key::Up,
        Key::Left,
        Key::Hand,
        Key::Shift,
        Key::Diamond,
        Key::Second,
    ),
    row(
        Key::D3,
        Key::D2,
        Key::D1,
        Key::F8,
        Key::W,
        Key::S,
        Key::Z,
        Key::Void,
    ),
    row(
        Key::D6,
        Key::D5,
        Key::D4,
        Key::F3,
        Key::E,
        Key::D,
        Key::X,
        Key::Void,
    ),
    row(
        Key::D9,
        Key::D8,
        Key::D7,
        Key::F7,
        Key::R,
        Key::F,
        Key::C,
        Key::Store,
    ),
    row(
        Key::Comma,
        Key::RParen,
        Key::LParen,
        Key::F2,
        Key::T,
        Key::G,
        Key::V,
        Key::Space,
    ),
    row(
        Key::Tan,
        Key::Cos,
        Key::Sin,
        Key::F6,
        Key::Y,
        Key::H,
        Key::B,
        Key::Divide,
    ),
    row(
        Key::P,
        Key::Enter2,
        Key::Ln,
        Key::F1,
        Key::U,
        Key::J,
        Key::N,
        Key::Power,
    ),
    row(
        Key::Multiply,
        Key::Apps,
        Key::Clear,
        Key::F5,
        Key::I,
        Key::K,
        Key::M,
        Key::Equals,
    ),
    row(
        Key::Nu,
        Key::Escape,
        Key::Mode,
        Key::Plus,
        Key::O,
        Key::L,
        Key::Theta,
        Key::Backspace,
    ),
    row(
        Key::Negate,
        Key::Period,
        Key::D0,
        Key::F4,
        Key::Q,
        Key::A,
        Key::Enter1,
        Key::Minus,
    ),
];

const ROW_V200: [[u8; 8]; 10] = [
    row(
        Key::Down,
        Key::Right,
        Key::Up,
        Key::Left,
        Key::Hand,
        Key::Shift,
        Key::Diamond,
        Key::Second,
    ),
    row(
        Key::D3,
        Key::D2,
        Key::D1,
        Key::F8,
        Key::W,
        Key::S,
        Key::Z,
        Key::Nu,
    ),
    row(
        Key::D6,
        Key::D5,
        Key::D4,
        Key::F3,
        Key::E,
        Key::D,
        Key::X,
        Key::Nu,
    ),
    row(
        Key::D9,
        Key::D8,
        Key::D7,
        Key::F7,
        Key::R,
        Key::F,
        Key::C,
        Key::Store,
    ),
    row(
        Key::Comma,
        Key::RParen,
        Key::LParen,
        Key::F2,
        Key::T,
        Key::G,
        Key::V,
        Key::Space,
    ),
    row(
        Key::Tan,
        Key::Cos,
        Key::Sin,
        Key::F6,
        Key::Y,
        Key::H,
        Key::B,
        Key::Divide,
    ),
    row(
        Key::P,
        Key::Enter2,
        Key::Ln,
        Key::F1,
        Key::U,
        Key::J,
        Key::N,
        Key::Power,
    ),
    row(
        Key::Multiply,
        Key::Apps,
        Key::Clear,
        Key::F5,
        Key::I,
        Key::K,
        Key::M,
        Key::Equals,
    ),
    row(
        Key::Nu,
        Key::Escape,
        Key::Mode,
        Key::Plus,
        Key::O,
        Key::L,
        Key::Theta,
        Key::Backspace,
    ),
    row(
        Key::Negate,
        Key::Period,
        Key::D0,
        Key::F4,
        Key::Q,
        Key::A,
        Key::Enter1,
        Key::Minus,
    ),
];

#[allow(clippy::too_many_arguments)]
const fn row(a: Key, b: Key, c: Key, d: Key, e: Key, f: Key, g: Key, h: Key) -> [u8; 8] {
    [
        a as u8, b as u8, c as u8, d as u8, e as u8, f as u8, g as u8, h as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::{Asic, Guard, Key};
    use crate::{Hardware, Model};

    fn ti89() -> Asic {
        Asic::new(
            Model::Ti89,
            Hardware::Hw2,
            true,
            0x20_0000,
            2 * 1024 * 1024,
            true,
        )
    }

    fn program(asic: &mut Asic, rom: &mut [u8], index: u32, value: u8) {
        asic.write_flash(index, rom, 0x50);
        asic.write_flash(index, rom, 0x10);
        asic.write_flash(index, rom, 0x10);
        asic.write_flash(index, rom, value);
        asic.write_flash(index, rom, 0xff);
        asic.write_flash(index, rom, 0xff);
    }

    #[test]
    fn flash_programs_by_and_and_erases_a_block() {
        let mut asic = ti89();
        let mut rom = vec![0xff; 0x1_0000];
        program(&mut asic, &mut rom, 0, 0xf0);
        assert_eq!(rom[0], 0xf0);
        assert_eq!(asic.data_byte(rom[0]), 0xf0);
        program(&mut asic, &mut rom, 0, 0x0f);
        assert_eq!(rom[0], 0x00);
        asic.write_flash(0, &mut rom, 0x50);
        asic.write_flash(0, &mut rom, 0x20);
        asic.write_flash(0x10, &mut rom, 0xd0);
        asic.write_flash(0, &mut rom, 0x50);
        asic.write_flash(0, &mut rom, 0xff);
        assert_eq!(rom[0], 0xff);
        assert!(rom.iter().all(|byte| *byte == 0xff));
    }

    #[test]
    fn flash_id_depends_on_the_model() {
        let mut ti89 = ti89();
        ti89.write_flash(0, &mut [0xff; 16], 0x90);
        assert_eq!(ti89.id_byte(0x20_0000), 0x89);
        assert_eq!(ti89.id_word(0x20_0000), 0x0089);
        assert_eq!(ti89.id_byte(0x20_0002), 0xb5);
        assert_eq!(ti89.id_word(0x20_0002), 0x00b5);
        let mut v200 = Asic::new(
            Model::V200,
            Hardware::Hw2,
            true,
            0x20_0000,
            4 * 1024 * 1024,
            true,
        );
        v200.write_flash(0, &mut [0xff; 16], 0x90);
        assert_eq!(v200.id_byte(0), 0xb0);
        assert_eq!(v200.id_word(0), 0x00b0);
    }

    #[test]
    fn auto_int_1_tracks_the_oscillator() {
        let mut asic = ti89();
        let period = Hardware::Hw2.clocks().asic_period;
        asic.advance(period * 64);
        assert_eq!(asic.pending_interrupts() & 0x02, 0);
        asic.write_io1(0x15, 0x02);
        asic.advance(period * 64);
        assert_eq!(asic.pending_interrupts() & 0x02, 0x02);
        assert_eq!(asic.interrupt_level(), 1);
        asic.acknowledge(1);
        assert_eq!(asic.interrupt_level(), 0);
    }

    #[test]
    fn programmable_timer_raises_level_5_when_it_wraps() {
        let mut asic = ti89();
        let period = Hardware::Hw2.clocks().asic_period;
        asic.write_io1(0x17, 0xfe);
        asic.write_io1(0x15, 0x0a);
        asic.advance(period);
        assert_eq!(asic.pending_interrupts() & 0x20, 0);
        asic.advance(period);
        assert_ne!(asic.pending_interrupts() & 0x20, 0);
    }

    #[test]
    fn keyboard_is_active_low_and_on_raises_level_6() {
        let mut asic = ti89();
        asic.set_key(Key::Enter1, true);
        asic.write_io1(0x18, 0xff);
        asic.write_io1(0x19, 0xfd);
        assert_eq!(asic.read_io1(0x1b), 0xfe);
        let period = Hardware::Hw2.clocks().asic_period;
        asic.advance(period * 128);
        assert_eq!(asic.pending_interrupts() & 0x04, 0x04);
        asic.set_key(Key::On, true);
        asic.advance(period * 128);
        assert_eq!(asic.pending_interrupts() & 0x40, 0x40);
        assert_eq!(asic.read_io1(0x1a) & 0x02, 0);
    }

    #[test]
    fn lcd_base_follows_the_hardware_generation() {
        let mut hw2 = ti89();
        assert_eq!(hw2.lcd_base(), 0x4c00);
        hw2.write_io2(0x17, 0x02);
        assert_eq!(hw2.lcd_base(), 0x4c00 + 0x2000);
        assert!(hw2.screen_on());
        let mut hw1 = Asic::new(
            Model::Ti92,
            Hardware::Hw1,
            false,
            0x20_0000,
            1024 * 1024,
            false,
        );
        assert_eq!(hw1.lcd_base(), 0);
        hw1.write_io1(0x10, 0x01);
        hw1.write_io1(0x11, 0x02);
        assert_eq!(hw1.lcd_base(), ((0x01 << 8) | 0x02) << 3);
        hw1.write_io1(0x01, 0x01);
        assert_eq!(hw1.take_ram_size(), Some(128 * 1024));
    }

    #[test]
    fn protection_blocks_boot_writes_and_certificate_reads() {
        let mut asic = ti89();
        for _ in 0..7 {
            assert_eq!(asic.guard_read(0x1c_0000), Guard::Allow);
        }
        assert!(asic.protected());
        let mut rom = vec![0xff; 32];
        asic.write_flash(0x10, &mut rom, 0x50);
        assert_eq!(rom[0x10], 0xff);
        assert_eq!(asic.guard_write(0x20_0010), Guard::Ignore);
        assert_eq!(asic.guard_read(0x21_0000), Guard::Blank);
        for _ in 0..7 {
            asic.guard_write(0x1c_0000);
        }
        assert!(!asic.protected());
    }

    #[test]
    fn ram_page_fetch_and_low_vector_write_stop_the_cpu() {
        let mut asic = ti89();
        asic.write_io2(0x01, 0x01);
        assert!(asic.check_fetch(0x0000));
        assert!(asic.take_stop());
        assert!(asic.port_stopped());
        asic.write_io1(0x01, 0x04);
        assert_eq!(asic.guard_write(0x0010), Guard::Ignore);
        assert_eq!(asic.pending_interrupts() & 0x80, 0x80);
        asic.write_io1(0x05, 0x00);
        assert_eq!(asic.interrupt_level(), 0);
        asic.acknowledge(7);
        asic.write_io1(0x05, 0x00);
        asic.set_key(Key::On, true);
        asic.advance(Hardware::Hw2.clocks().asic_period * 128);
        assert_eq!(asic.interrupt_level(), 6);
    }

    #[test]
    fn link_queue_marks_the_shift_register() {
        let mut asic = ti89();
        asic.write_io1(0x0f, 0xa5);
        assert_eq!(asic.pop_tx(), Some(0xa5));
        assert_eq!(asic.read_io1(0x0d) & 0x40, 0x40);
        asic.push_rx(0x5a);
        assert_eq!(asic.read_io1(0x0f), 0x5a);
        assert_eq!(asic.read_io1(0x0d) & 0x20, 0);
    }
}
