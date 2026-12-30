//! Purpose: Give the 68000 a 24-bit data bus with no wait states.
//! Rationale: Instruction code stays separate from the TI memory map, which implements this trait.
//! Assumptions: The CPU masks addresses and rejects odd word accesses before these calls.
//! Constraints: Reads and writes are big-endian. The trait does not signal bus errors.
//! Reference: plans/20261216_185306_tiemu-rs.md

/// 24-bit data bus used by the interpreter.
pub trait Bus {
    fn read8(&mut self, addr: u32) -> u8;
    fn read16(&mut self, addr: u32) -> u16;
    fn read32(&mut self, addr: u32) -> u32;
    fn write8(&mut self, addr: u32, value: u8);
    fn write16(&mut self, addr: u32, value: u16);
    fn write32(&mut self, addr: u32, value: u32);
}

/// Flat big-endian memory used by instruction tests.
pub struct RamBus {
    pub data: Vec<u8>,
}

impl RamBus {
    pub fn new(size: usize) -> Self {
        Self {
            data: vec![0; size],
        }
    }

    pub fn poke8(&mut self, addr: u32, value: u8) {
        let i = addr as usize;
        if i < self.data.len() {
            self.data[i] = value;
        }
    }

    pub fn poke16(&mut self, addr: u32, value: u16) {
        self.poke8(addr, (value >> 8) as u8);
        self.poke8(addr.wrapping_add(1), value as u8);
    }

    pub fn poke32(&mut self, addr: u32, value: u32) {
        self.poke16(addr, (value >> 16) as u16);
        self.poke16(addr.wrapping_add(2), value as u16);
    }
}

impl Bus for RamBus {
    fn read8(&mut self, addr: u32) -> u8 {
        self.data.get(addr as usize).copied().unwrap_or(0)
    }

    fn read16(&mut self, addr: u32) -> u16 {
        let hi = self.read8(addr) as u16;
        let lo = self.read8(addr.wrapping_add(1)) as u16;
        (hi << 8) | lo
    }

    fn read32(&mut self, addr: u32) -> u32 {
        let hi = self.read16(addr) as u32;
        let lo = self.read16(addr.wrapping_add(2)) as u32;
        (hi << 16) | lo
    }

    fn write8(&mut self, addr: u32, value: u8) {
        self.poke8(addr, value);
    }

    fn write16(&mut self, addr: u32, value: u16) {
        self.poke16(addr, value);
    }

    fn write32(&mut self, addr: u32, value: u32) {
        self.poke32(addr, value);
    }
}
