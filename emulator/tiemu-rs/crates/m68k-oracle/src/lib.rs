//! TiEmu's UAE 68000 core behind a safe single-step call. Test use only.

extern "C" {
    fn oracle_init();
    fn oracle_load(mem: *const u8);
    fn oracle_memory() -> *const u8;
    fn oracle_step(regs: *mut u32) -> u32;
}

/// D0-D7, A0-A7, the inactive stack pointer, SR, PC, and the STOP flag.
pub type Regs = [u32; 20];

/// The C core keeps its state in globals, so only one of these should exist at a time.
pub struct Oracle(());

impl Oracle {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        // SAFETY: fills static tables.
        unsafe { oracle_init() };
        Self(())
    }

    pub fn load(&mut self, mem: &[u8; 0x10000]) {
        // SAFETY: the C side copies exactly 64 KiB.
        unsafe { oracle_load(mem.as_ptr()) }
    }

    pub fn memory(&self) -> &[u8] {
        // SAFETY: points at a static 64 KiB buffer.
        unsafe { std::slice::from_raw_parts(oracle_memory(), 0x10000) }
    }

    pub fn step(&mut self, regs: &mut Regs) -> u32 {
        // SAFETY: the C side reads and writes 20 words.
        unsafe { oracle_step(regs.as_mut_ptr()) }
    }
}
