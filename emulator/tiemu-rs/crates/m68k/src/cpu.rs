//! Purpose: Interpret the 68000 instruction set with its two-word prefetch.
//! Rationale: TI-68k software depends on exact flags, exception frames, and loop timing.
//! Assumptions: The bus never fails. Cycles are 4 per word access plus documented idle time.
//! Constraints: Results are checked opcode by opcode against TiEmu's UAE core in `m68k-oracle`.
//! Reference: plans/20261216_185306_tiemu-rs.md

use crate::alu::{
    abcd, add, compare, condition, logic, sbcd, shift, sub, ShiftKind, Size, SR_C, SR_MASK, SR_N,
    SR_S, SR_T, SR_V, SR_X, SR_Z,
};
use crate::{Bus, ADDR_MASK};

const VEC_ADDRESS: u32 = 3;
const VEC_ILLEGAL: u32 = 4;
const VEC_DIVIDE: u32 = 5;
const VEC_CHK: u32 = 6;
const VEC_TRAPV: u32 = 7;
const VEC_PRIVILEGE: u32 = 8;
const VEC_TRACE: u32 = 9;
const VEC_LINE_A: u32 = 10;
const VEC_LINE_F: u32 = 11;
const VEC_AUTO: u32 = 24;
const VEC_TRAP: u32 = 32;
const CCR: u16 = 0x1f;

/// The instruction ended early because it entered an exception.
struct Trap;
type Run<T = ()> = Result<T, Trap>;

/// A decoded operand.
#[derive(Clone, Copy)]
enum Loc {
    D(usize),
    A(usize),
    Mem(u32),
    Imm(u32),
}

/// Two-operand arithmetic and logic.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    And,
    Or,
    Eor,
    Cmp,
}

/// Everything a save file needs to resume the interpreter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoreState {
    pub d: [u32; 8],
    pub a: [u32; 8],
    /// User stack pointer while in supervisor mode.
    pub usp: u32,
    /// Supervisor stack pointer while in user mode.
    pub ssp: u32,
    pub sr: u16,
    pub pc: u32,
    pub ir: u16,
    pub irc: u16,
    pub stopped: bool,
    pub halted: bool,
    pub taken_level: u8,
    pub reset_pulses: u32,
    pub ipl: u8,
}

/// The processor.
///
/// Between instructions `pc` is the address of the next opcode, `ir` holds that opcode, and `irc`
/// the word after it. Inside an instruction `pc` is the address of the last word consumed.
#[derive(Default)]
pub struct Core {
    pub d: [u32; 8],
    pub a: [u32; 8],
    pub usp: u32,
    pub ssp: u32,
    pub sr: u16,
    pc: u32,
    ir: u16,
    irc: u16,
    pub stopped: bool,
    pub halted: bool,
    taken_level: u8,
    pub reset_pulses: u32,
    ipl: u8,
    cycles: u32,
    op: u16,
    op_pc: u32,
}

/// Addressing-mode classes, as bits over modes 0-6 then 7.0-7.4.
const DATA: u16 = 0xffd;
const MEM_ALTER: u16 = 0x1fc;
const DATA_ALTER: u16 = 0x1fd;
const CONTROL: u16 = 0x7e4;
const ANY: u16 = 0xfff;

fn allows(class: u16, mode: usize, reg: usize) -> bool {
    let bit = if mode == 7 { 7 + reg } else { mode };
    class >> bit & 1 != 0
}

fn sext16(value: u16) -> u32 {
    value as i16 as i32 as u32
}

fn sext8(value: u8) -> u32 {
    value as i8 as i32 as u32
}

impl Core {
    pub fn new() -> Self {
        Self {
            sr: 0x2700,
            ..Self::default()
        }
    }

    /// Address of the next instruction.
    pub fn pc(&self) -> u32 {
        self.pc & ADDR_MASK
    }

    pub fn sr(&self) -> u16 {
        self.sr
    }

    /// Interrupt level currently masked by SR.
    pub fn interrupt_mask(&self) -> u8 {
        (self.sr >> 8 & 7) as u8
    }

    pub fn set_interrupt_level(&mut self, level: u8) {
        self.ipl = level & 7;
    }

    pub fn interrupt_level(&self) -> u8 {
        self.ipl
    }

    /// Level taken by the last `step`, when that step entered an interrupt.
    pub fn consumed_interrupt(&self) -> Option<u8> {
        (self.taken_level != 0).then_some(self.taken_level)
    }

    pub fn snapshot(&self) -> CoreState {
        CoreState {
            d: self.d,
            a: self.a,
            usp: self.usp,
            ssp: self.ssp,
            sr: self.sr,
            pc: self.pc,
            ir: self.ir,
            irc: self.irc,
            stopped: self.stopped,
            halted: self.halted,
            taken_level: self.taken_level,
            reset_pulses: self.reset_pulses,
            ipl: self.ipl,
        }
    }

    pub fn restore(&mut self, s: &CoreState) {
        *self = Self {
            d: s.d,
            a: s.a,
            usp: s.usp,
            ssp: s.ssp,
            sr: s.sr,
            pc: s.pc,
            ir: s.ir,
            irc: s.irc,
            stopped: s.stopped,
            halted: s.halted,
            taken_level: s.taken_level,
            reset_pulses: s.reset_pulses,
            ipl: s.ipl,
            ..Self::default()
        };
    }

    /// Load SSP and PC from the vectors at address 0.
    pub fn reset<B: Bus + ?Sized>(&mut self, bus: &mut B) {
        let ssp = bus.read32(0);
        let pc = bus.read32(4);
        self.reset_to(bus, ssp, pc);
    }

    /// Enter supervisor mode at `pc` with `ssp`, the same state as a reset.
    pub fn reset_to<B: Bus + ?Sized>(&mut self, bus: &mut B, ssp: u32, pc: u32) {
        self.halted = false;
        self.stopped = false;
        self.sr = 0x2700;
        self.a[7] = ssp;
        self.ssp = ssp;
        self.usp = 0;
        self.set_pc(bus, pc);
    }

    /// Continue at `pc` with a fresh prefetch.
    pub fn set_pc<B: Bus + ?Sized>(&mut self, bus: &mut B, pc: u32) {
        self.op_pc = pc;
        let _ = self.jump(bus, pc);
    }

    /// Run one instruction, enter an interrupt, or idle in STOP. Returns the cycles spent.
    pub fn step<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        self.taken_level = 0;
        if self.halted {
            return 4;
        }
        self.cycles = 0;
        if self.ipl == 7 || self.ipl > self.interrupt_mask() {
            let level = self.ipl;
            self.taken_level = level;
            self.stopped = false;
            self.op_pc = self.pc;
            self.idle(16);
            let pc = self.pc;
            let _ = self.enter(bus, VEC_AUTO + u32::from(level), pc);
            self.sr = self.sr & !0x0700 | u16::from(level) << 8;
            return self.cycles;
        }
        if self.stopped {
            return 4;
        }
        let trace = self.sr & SR_T != 0;
        self.op = self.ir;
        self.op_pc = self.pc;
        if self.execute(bus).is_ok() && trace {
            self.stopped = false;
            self.idle(6);
            let pc = self.pc;
            let _ = self.enter(bus, VEC_TRACE, pc);
        }
        self.cycles
    }

    // ---- Bus and prefetch ----

    fn idle(&mut self, cycles: u32) {
        self.cycles += cycles;
    }

    fn read<B: Bus + ?Sized>(&mut self, bus: &mut B, addr: u32, size: Size) -> u32 {
        let addr = addr & ADDR_MASK;
        self.cycles += if size == Size::Long { 8 } else { 4 };
        match size {
            Size::Byte => bus.read8(addr).into(),
            Size::Word => bus.read16(addr).into(),
            Size::Long => bus.read32(addr),
        }
    }

    fn write<B: Bus + ?Sized>(&mut self, bus: &mut B, addr: u32, value: u32, size: Size) {
        let addr = addr & ADDR_MASK;
        self.cycles += if size == Size::Long { 8 } else { 4 };
        match size {
            Size::Byte => bus.write8(addr, value as u8),
            Size::Word => bus.write16(addr, value as u16),
            Size::Long => bus.write32(addr, value),
        }
    }

    fn fetch<B: Bus + ?Sized>(&mut self, bus: &mut B, addr: u32) -> u16 {
        self.cycles += 4;
        bus.read16(addr & ADDR_MASK)
    }

    /// Consume the next extension word and refill the queue.
    fn ext<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u16 {
        let word = self.irc;
        self.pc = self.pc.wrapping_add(2);
        self.irc = self.fetch(bus, self.pc.wrapping_add(2));
        word
    }

    fn ext_long<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        let high = u32::from(self.ext(bus));
        high << 16 | u32::from(self.ext(bus))
    }

    /// Move the following word into the opcode register. Every straight-line instruction does this.
    fn next<B: Bus + ?Sized>(&mut self, bus: &mut B) {
        self.ir = self.irc;
        self.pc = self.pc.wrapping_add(2);
        self.irc = self.fetch(bus, self.pc.wrapping_add(2));
    }

    fn jump<B: Bus + ?Sized>(&mut self, bus: &mut B, addr: u32) -> Run {
        if addr & 1 != 0 {
            return Err(self.address_error(bus, addr, true, true));
        }
        self.pc = addr;
        self.ir = self.fetch(bus, addr);
        self.irc = self.fetch(bus, addr.wrapping_add(2));
        Ok(())
    }

    fn check<B: Bus + ?Sized>(&mut self, bus: &mut B, addr: u32, size: Size, read: bool) -> Run {
        if addr & 1 != 0 && size != Size::Byte {
            return Err(self.address_error(bus, addr, read, false));
        }
        Ok(())
    }

    fn push<B: Bus + ?Sized>(&mut self, bus: &mut B, value: u32, size: Size) -> Run {
        let sp = self.a[7].wrapping_sub(size.bytes());
        self.check(bus, sp, size, false)?;
        self.a[7] = sp;
        self.write(bus, sp, value, size);
        Ok(())
    }

    fn pop<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size) -> Run<u32> {
        let sp = self.a[7];
        self.check(bus, sp, size, true)?;
        self.a[7] = sp.wrapping_add(size.bytes());
        Ok(self.read(bus, sp, size))
    }

    // ---- Status and exceptions ----

    fn supervisor(&self) -> bool {
        self.sr & SR_S != 0
    }

    fn set_sr(&mut self, sr: u16) {
        let was = self.supervisor();
        self.sr = sr & SR_MASK;
        if was && !self.supervisor() {
            self.ssp = self.a[7];
            self.a[7] = self.usp;
        } else if !was && self.supervisor() {
            self.usp = self.a[7];
            self.a[7] = self.ssp;
        }
    }

    fn flag(&mut self, bit: u16, on: bool) {
        if on {
            self.sr |= bit;
        } else {
            self.sr &= !bit;
        }
    }

    /// Stack a three-word frame and continue at the vector.
    fn enter<B: Bus + ?Sized>(&mut self, bus: &mut B, vector: u32, pc: u32) -> Trap {
        let old = self.sr;
        self.set_sr((old | SR_S) & !SR_T);
        if self.push(bus, pc, Size::Long).is_ok() && self.push(bus, old.into(), Size::Word).is_ok()
        {
            let target = self.read(bus, vector * 4, Size::Long);
            let _ = self.jump(bus, target);
        }
        Trap
    }

    /// Raise a fault at the current opcode.
    fn fault<B: Bus + ?Sized>(&mut self, bus: &mut B, vector: u32) -> Trap {
        self.idle(6);
        let pc = self.op_pc;
        self.enter(bus, vector, pc)
    }

    fn illegal<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Trap {
        self.fault(bus, VEC_ILLEGAL)
    }

    fn privileged<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        if self.supervisor() {
            Ok(())
        } else {
            Err(self.fault(bus, VEC_PRIVILEGE))
        }
    }

    /// Stack the seven-word group 0 frame. A second fault on the way halts the processor.
    fn address_error<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        addr: u32,
        read: bool,
        fetching: bool,
    ) -> Trap {
        let old = self.sr;
        let mode = if old & SR_S != 0 { 4 } else { 0 };
        let status = mode | if fetching { 2 } else { 1 } | if read { 0x10 } else { 0 };
        self.set_sr((old | SR_S) & !SR_T);
        self.idle(6);
        let sp = self.a[7].wrapping_sub(14);
        let vector = self.read(bus, VEC_ADDRESS * 4, Size::Long);
        if sp & 1 != 0 || vector & 1 != 0 {
            self.halted = true;
            return Trap;
        }
        self.a[7] = sp;
        self.write(bus, sp, status, Size::Word);
        self.write(bus, sp.wrapping_add(2), addr, Size::Long);
        self.write(bus, sp.wrapping_add(6), self.op.into(), Size::Word);
        self.write(bus, sp.wrapping_add(8), old.into(), Size::Word);
        let stacked = self.pc.wrapping_add(if fetching { 2 } else { 4 });
        self.write(bus, sp.wrapping_add(10), stacked, Size::Long);
        let _ = self.jump(bus, vector);
        Trap
    }

    // ---- Operands ----

    fn set_d(&mut self, reg: usize, value: u32, size: Size) {
        let mask = size.mask();
        self.d[reg] = self.d[reg] & !mask | value & mask;
    }

    fn index(&self, base: u32, ext: u16) -> u32 {
        let reg = (ext >> 12 & 7) as usize;
        let value = if ext & 0x8000 != 0 { self.a[reg] } else { self.d[reg] };
        let value = if ext & 0x0800 != 0 { value } else { sext16(value as u16) };
        base.wrapping_add(value).wrapping_add(sext8(ext as u8))
    }

    /// Address of a control-mode operand. No alignment check, as for LEA.
    fn address<B: Bus + ?Sized>(&mut self, bus: &mut B, mode: usize, reg: usize) -> u32 {
        match (mode, reg) {
            (5, _) => self.a[reg].wrapping_add(sext16(self.ext(bus))),
            (6, _) => {
                self.idle(2);
                let ext = self.ext(bus);
                self.index(self.a[reg], ext)
            }
            (7, 0) => sext16(self.ext(bus)),
            (7, 1) => self.ext_long(bus),
            (7, 2) => {
                let base = self.pc.wrapping_add(2);
                base.wrapping_add(sext16(self.ext(bus)))
            }
            (7, _) => {
                self.idle(2);
                let base = self.pc.wrapping_add(2);
                let ext = self.ext(bus);
                self.index(base, ext)
            }
            _ => self.a[reg],
        }
    }

    /// Resolve an operand, applying pre-decrement and post-increment once it is known to be aligned.
    fn operand<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        mode: usize,
        reg: usize,
        size: Size,
        read: bool,
    ) -> Run<Loc> {
        let step = if reg == 7 { size.bytes().max(2) } else { size.bytes() };
        let addr = match (mode, reg) {
            (0, _) => return Ok(Loc::D(reg)),
            (1, _) => return Ok(Loc::A(reg)),
            (7, 4) => {
                return Ok(Loc::Imm(match size {
                    Size::Byte => u32::from(self.ext(bus)) & 0xff,
                    Size::Word => self.ext(bus).into(),
                    Size::Long => self.ext_long(bus),
                }))
            }
            (3, _) => {
                let addr = self.a[reg];
                self.check(bus, addr, size, read)?;
                self.a[reg] = addr.wrapping_add(step);
                addr
            }
            (4, _) => {
                if read {
                    self.idle(2);
                }
                let addr = self.a[reg].wrapping_sub(step);
                self.check(bus, addr, size, read)?;
                self.a[reg] = addr;
                addr
            }
            _ => {
                let addr = self.address(bus, mode, reg);
                self.check(bus, addr, size, read)?;
                addr
            }
        };
        Ok(Loc::Mem(addr))
    }

    fn load<B: Bus + ?Sized>(&mut self, bus: &mut B, loc: Loc, size: Size) -> u32 {
        match loc {
            Loc::D(reg) => self.d[reg] & size.mask(),
            Loc::A(reg) => self.a[reg] & size.mask(),
            Loc::Mem(addr) => self.read(bus, addr, size),
            Loc::Imm(value) => value,
        }
    }

    /// Prefetch the next opcode, then write the result back, which is the order the 68000 uses.
    fn finish<B: Bus + ?Sized>(&mut self, bus: &mut B, loc: Loc, value: u32, size: Size) {
        self.next(bus);
        match loc {
            Loc::D(reg) => self.set_d(reg, value, size),
            Loc::A(reg) => self.a[reg] = value,
            Loc::Mem(addr) => self.write(bus, addr, value, size),
            Loc::Imm(_) => {}
        }
    }

    /// Decode, check, and read the operand in the low six bits of the opcode.
    fn source<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        size: Size,
        class: u16,
    ) -> Run<(Loc, u32)> {
        let (mode, reg) = self.low_ea();
        if !allows(class, mode, reg) || mode == 1 && size == Size::Byte {
            return Err(self.illegal(bus));
        }
        let loc = self.operand(bus, mode, reg, size, true)?;
        Ok((loc, self.load(bus, loc, size)))
    }

    fn low_ea(&self) -> (usize, usize) {
        ((self.op >> 3 & 7) as usize, (self.op & 7) as usize)
    }

    fn high_reg(&self) -> usize {
        (self.op >> 9 & 7) as usize
    }

    fn alu(&mut self, op: Op, dst: u32, src: u32, size: Size) -> u32 {
        match op {
            Op::Add => add(&mut self.sr, dst, src, size, false),
            Op::Sub => sub(&mut self.sr, dst, src, size, false),
            Op::And => logic(&mut self.sr, dst & src, size),
            Op::Or => logic(&mut self.sr, dst | src, size),
            Op::Eor => logic(&mut self.sr, dst ^ src, size),
            Op::Cmp => {
                compare(&mut self.sr, dst, src, size);
                dst
            }
        }
    }

    // ---- Instructions ----

    fn execute<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        match self.op >> 12 {
            0x0 => self.group_0(bus),
            0x1 => self.op_move(bus, Size::Byte),
            0x2 => self.op_move(bus, Size::Long),
            0x3 => self.op_move(bus, Size::Word),
            0x4 => self.group_4(bus),
            0x5 => self.group_5(bus),
            0x6 => self.op_branch(bus),
            0x7 if self.op & 0x100 == 0 => {
                let value = sext8(self.op as u8);
                self.d[self.high_reg()] = logic(&mut self.sr, value, Size::Long);
                self.next(bus);
                Ok(())
            }
            0x8 => self.group_8c(bus, Op::Or),
            0x9 => self.group_9d(bus, Op::Sub),
            0xb => self.group_b(bus),
            0xc => self.group_8c(bus, Op::And),
            0xd => self.group_9d(bus, Op::Add),
            0xe => self.op_shift(bus),
            0xa => Err(self.fault(bus, VEC_LINE_A)),
            0xf => Err(self.fault(bus, VEC_LINE_F)),
            _ => Err(self.illegal(bus)),
        }
    }

    fn group_0<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let (mode, reg) = self.low_ea();
        if self.op & 0x100 != 0 {
            if mode == 1 {
                return self.op_movep(bus);
            }
            let bit = self.d[self.high_reg()];
            return self.op_bit(bus, bit, false);
        }
        let op = match self.op >> 9 & 7 {
            0 => Op::Or,
            1 => Op::And,
            2 => Op::Sub,
            3 => Op::Add,
            4 => {
                let class = if self.op & 0xc0 == 0 { 0x7fd } else { DATA_ALTER };
                if !allows(class, mode, reg) {
                    return Err(self.illegal(bus));
                }
                let bit = self.ext(bus).into();
                return self.op_bit(bus, bit, true);
            }
            5 => Op::Eor,
            6 => Op::Cmp,
            _ => return Err(self.illegal(bus)),
        };
        let Some(size) = Size::from_bits(self.op >> 6) else {
            return Err(self.illegal(bus));
        };
        if self.op & 0x3f == 0x3c && size != Size::Long && matches!(op, Op::Or | Op::And | Op::Eor)
        {
            return self.op_immediate_sr(bus, op, size);
        }
        if !allows(DATA_ALTER, mode, reg) {
            return Err(self.illegal(bus));
        }
        let imm = match size {
            Size::Long => self.ext_long(bus),
            _ => u32::from(self.ext(bus)) & size.mask(),
        };
        let (loc, value) = self.source(bus, size, DATA_ALTER)?;
        let result = self.alu(op, value, imm, size);
        if op == Op::Cmp {
            if mode == 0 && size == Size::Long {
                self.idle(2);
            }
            self.next(bus);
        } else {
            if mode == 0 && size == Size::Long {
                self.idle(4);
            }
            self.finish(bus, loc, result, size);
        }
        Ok(())
    }

    fn op_immediate_sr<B: Bus + ?Sized>(&mut self, bus: &mut B, op: Op, size: Size) -> Run {
        if size == Size::Word {
            self.privileged(bus)?;
        }
        let imm = self.ext(bus);
        let imm = if size == Size::Byte { imm & CCR } else { imm };
        let value = match op {
            Op::Or => self.sr | imm,
            Op::And if size == Size::Byte => self.sr & (imm | !CCR),
            Op::And => self.sr & imm,
            _ => self.sr ^ imm,
        };
        self.idle(12);
        self.set_sr(value);
        self.next(bus);
        Ok(())
    }

    fn op_bit<B: Bus + ?Sized>(&mut self, bus: &mut B, bit: u32, fixed: bool) -> Run {
        let kind = self.op >> 6 & 3;
        let (mode, _) = self.low_ea();
        let class = match (kind, fixed) {
            (0, false) => DATA,
            (0, true) => 0x7fd,
            _ => DATA_ALTER,
        };
        let size = if mode == 0 { Size::Long } else { Size::Byte };
        let (loc, value) = self.source(bus, size, class)?;
        let bit = bit & if mode == 0 { 31 } else { 7 };
        let mask = 1u32 << bit;
        self.flag(SR_Z, value & mask == 0);
        if kind == 0 {
            if mode == 0 || matches!(loc, Loc::Imm(_)) {
                self.idle(2);
            }
            self.next(bus);
            return Ok(());
        }
        if mode == 0 {
            self.idle(if bit < 16 { 2 } else { 4 } + if kind == 2 { 2 } else { 0 });
        }
        let result = match kind {
            1 => value ^ mask,
            2 => value & !mask,
            _ => value | mask,
        };
        self.finish(bus, loc, result, size);
        Ok(())
    }

    fn op_movep<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let data = self.high_reg();
        let base = self.a[self.low_ea().1].wrapping_add(sext16(self.ext(bus)));
        let long = self.op & 0x40 != 0;
        let count = if long { 4 } else { 2 };
        if self.op & 0x80 == 0 {
            let mut value = 0;
            for i in 0..count {
                value = value << 8 | self.read(bus, base.wrapping_add(i * 2), Size::Byte);
            }
            self.set_d(data, value, if long { Size::Long } else { Size::Word });
        } else {
            for i in 0..count {
                let byte = self.d[data] >> ((count - 1 - i) * 8);
                self.write(bus, base.wrapping_add(i * 2), byte, Size::Byte);
            }
        }
        self.next(bus);
        Ok(())
    }

    fn op_move<B: Bus + ?Sized>(&mut self, bus: &mut B, size: Size) -> Run {
        let (mode, reg) = ((self.op >> 6 & 7) as usize, self.high_reg());
        let class = if size == Size::Byte { DATA_ALTER } else { DATA_ALTER | 2 };
        if !allows(class, mode, reg) {
            return Err(self.illegal(bus));
        }
        let (_, value) = self.source(bus, size, ANY)?;
        if mode == 1 {
            self.a[reg] = if size == Size::Word { sext16(value as u16) } else { value };
            self.next(bus);
            return Ok(());
        }
        let loc = self.operand(bus, mode, reg, size, false)?;
        match loc {
            Loc::Mem(addr) => self.write(bus, addr, value, size),
            _ => self.set_d(reg, value, size),
        }
        logic(&mut self.sr, value, size);
        self.next(bus);
        Ok(())
    }

    fn group_4<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let (mode, reg) = self.low_ea();
        if self.op & 0x1c0 == 0x1c0 {
            return self.op_lea(bus);
        }
        if self.op & 0x1c0 == 0x180 {
            return self.op_chk(bus);
        }
        if self.op & 0x100 != 0 {
            return Err(self.illegal(bus));
        }
        match self.op >> 6 & 0x3f {
            0x03 => {
                // MOVE from SR reads its destination first.
                let (loc, _) = self.source(bus, Size::Word, DATA_ALTER)?;
                if mode == 0 {
                    self.idle(2);
                }
                let sr = self.sr.into();
                self.finish(bus, loc, sr, Size::Word);
                Ok(())
            }
            0x13 | 0x1b => {
                let to_sr = self.op & 0x200 != 0;
                if to_sr && allows(DATA, mode, reg) {
                    self.privileged(bus)?;
                }
                let (_, value) = self.source(bus, Size::Word, DATA)?;
                self.idle(8);
                let value = value as u16;
                self.set_sr(if to_sr { value } else { self.sr & !CCR | value & CCR });
                self.next(bus);
                Ok(())
            }
            n @ (0x00..=0x02 | 0x08..=0x0a | 0x10..=0x12 | 0x18..=0x1a) => {
                let size = Size::from_bits(n & 3).unwrap_or(Size::Byte);
                let (loc, value) = self.source(bus, size, DATA_ALTER)?;
                let result = match n >> 3 {
                    0 => sub(&mut self.sr, 0, value, size, true),
                    1 => logic(&mut self.sr, 0, size),
                    2 => sub(&mut self.sr, 0, value, size, false),
                    _ => logic(&mut self.sr, !value, size),
                };
                if mode == 0 && size == Size::Long {
                    self.idle(2);
                }
                self.finish(bus, loc, result, size);
                Ok(())
            }
            0x20 => {
                let (loc, value) = self.source(bus, Size::Byte, DATA_ALTER)?;
                let result = self.decimal(0, value as u8, false);
                if mode == 0 {
                    self.idle(2);
                }
                self.finish(bus, loc, result, Size::Byte);
                Ok(())
            }
            0x21 if mode == 0 => {
                let value = self.d[reg].rotate_left(16);
                self.d[reg] = logic(&mut self.sr, value, Size::Long);
                self.next(bus);
                Ok(())
            }
            0x21 => {
                if !allows(CONTROL, mode, reg) {
                    return Err(self.illegal(bus));
                }
                if mode == 6 || mode == 7 && reg == 3 {
                    self.idle(2);
                }
                let addr = self.address(bus, mode, reg);
                self.check(bus, self.a[7], Size::Long, false)?;
                self.next(bus);
                self.push(bus, addr, Size::Long)
            }
            0x22 | 0x23 if mode == 0 => {
                if self.op & 0x40 == 0 {
                    let value = sext8(self.d[reg] as u8);
                    logic(&mut self.sr, value, Size::Word);
                    self.set_d(reg, value, Size::Word);
                } else {
                    let value = sext16(self.d[reg] as u16);
                    self.d[reg] = logic(&mut self.sr, value, Size::Long);
                }
                self.next(bus);
                Ok(())
            }
            0x22 | 0x23 => self.op_movem_store(bus),
            0x32 | 0x33 => self.op_movem_load(bus),
            n @ 0x28..=0x2a => {
                let size = Size::from_bits(n & 3).unwrap_or(Size::Byte);
                let (_, value) = self.source(bus, size, DATA_ALTER)?;
                logic(&mut self.sr, value, size);
                self.next(bus);
                Ok(())
            }
            0x2b => {
                let (loc, value) = self.source(bus, Size::Byte, DATA_ALTER)?;
                logic(&mut self.sr, value, Size::Byte);
                if mode != 0 {
                    self.idle(2);
                }
                self.finish(bus, loc, value | 0x80, Size::Byte);
                Ok(())
            }
            0x39 => self.op_system(bus),
            0x3a | 0x3b => {
                let call = self.op & 0x40 == 0;
                if !allows(CONTROL, mode, reg) {
                    return Err(self.illegal(bus));
                }
                let (target, back) = self.jump_target(bus, mode, reg);
                if call {
                    if target & 1 != 0 {
                        return Err(self.address_error(bus, target, true, true));
                    }
                    self.push(bus, back, Size::Long)?;
                }
                self.jump(bus, target)
            }
            _ => Err(self.illegal(bus)),
        }
    }

    /// Target of JMP or JSR and the address after the instruction. The queue is not refilled.
    fn jump_target<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        mode: usize,
        reg: usize,
    ) -> (u32, u32) {
        let after = self.pc.wrapping_add(2);
        let ext = self.irc;
        match (mode, reg) {
            (2, _) => (self.a[reg], after),
            (5, _) | (7, 0 | 2) => {
                self.idle(2);
                let base = match mode {
                    5 => self.a[reg],
                    _ if reg == 2 => after,
                    _ => 0,
                };
                (base.wrapping_add(sext16(ext)), after.wrapping_add(2))
            }
            (7, 1) => {
                let low = self.fetch(bus, after.wrapping_add(2));
                (u32::from(ext) << 16 | u32::from(low), after.wrapping_add(4))
            }
            _ => {
                self.idle(6);
                let base = if mode == 6 { self.a[reg] } else { after };
                (self.index(base, ext), after.wrapping_add(2))
            }
        }
    }

    fn op_lea<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let (mode, reg) = self.low_ea();
        if !allows(CONTROL, mode, reg) {
            return Err(self.illegal(bus));
        }
        if mode == 6 || mode == 7 && reg == 3 {
            self.idle(2);
        }
        self.a[self.high_reg()] = self.address(bus, mode, reg);
        self.next(bus);
        Ok(())
    }

    fn op_chk<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let (_, bound) = self.source(bus, Size::Word, DATA)?;
        let value = self.d[self.high_reg()] as i16;
        self.next(bus);
        self.sr &= !(SR_Z | SR_V | SR_C);
        self.flag(SR_Z, value == 0);
        if value < 0 || value > bound as i16 {
            self.flag(SR_N, value < 0);
            self.idle(8);
            let pc = self.pc;
            return Err(self.enter(bus, VEC_CHK, pc));
        }
        self.idle(6);
        Ok(())
    }

    fn op_movem_store<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let (mode, reg) = self.low_ea();
        if !allows(0x1f4, mode, reg) {
            return Err(self.illegal(bus));
        }
        let size = if self.op & 0x40 != 0 { Size::Long } else { Size::Word };
        let mask = self.ext(bus);
        let mut addr = self.address(bus, mode, reg);
        // A pre-decrementing store faults on the first word it would write.
        let first = if mode == 4 { addr.wrapping_sub(size.bytes()) } else { addr };
        self.check(bus, first, size, false)?;
        for bit in 0..16 {
            if mask >> bit & 1 == 0 {
                continue;
            }
            let slot = if mode == 4 { 15 - bit } else { bit };
            let value = if slot < 8 { self.d[slot] } else { self.a[slot - 8] };
            if mode == 4 {
                addr = addr.wrapping_sub(size.bytes());
                self.write(bus, addr, value, size);
            } else {
                self.write(bus, addr, value, size);
                addr = addr.wrapping_add(size.bytes());
            }
        }
        if mode == 4 {
            self.a[reg] = addr;
        }
        self.next(bus);
        Ok(())
    }

    fn op_movem_load<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let (mode, reg) = self.low_ea();
        if !allows(CONTROL | 8, mode, reg) {
            return Err(self.illegal(bus));
        }
        let size = if self.op & 0x40 != 0 { Size::Long } else { Size::Word };
        let mask = self.ext(bus);
        let mut addr = self.address(bus, mode, reg);
        self.check(bus, addr, size, true)?;
        for slot in 0..16 {
            if mask >> slot & 1 == 0 {
                continue;
            }
            let value = self.read(bus, addr, size);
            let value = if size == Size::Word { sext16(value as u16) } else { value };
            if slot < 8 {
                self.d[slot] = value;
            } else {
                self.a[slot - 8] = value;
            }
            addr = addr.wrapping_add(size.bytes());
        }
        // The processor reads one word past the block. It is charged but not issued, so that a
        // block ending at an I/O port does not trigger the port.
        self.idle(4);
        if mode == 3 {
            self.a[reg] = addr;
        }
        self.next(bus);
        Ok(())
    }

    /// 0x4e40-0x4e7f.
    fn op_system<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let reg = (self.op & 7) as usize;
        match self.op & 0x3f {
            n @ 0x00..=0x0f => {
                self.idle(6);
                let pc = self.pc.wrapping_add(2);
                Err(self.enter(bus, VEC_TRAP + u32::from(n), pc))
            }
            0x10..=0x17 => {
                let offset = sext16(self.irc);
                let sp = self.a[7].wrapping_sub(4);
                self.check(bus, sp, Size::Long, false)?;
                self.ext(bus);
                self.a[7] = sp;
                let value = self.a[reg];
                self.write(bus, sp, value, Size::Long);
                self.a[reg] = sp;
                self.a[7] = self.a[7].wrapping_add(offset);
                self.next(bus);
                Ok(())
            }
            0x18..=0x1f => {
                let frame = self.a[reg];
                self.check(bus, frame, Size::Long, true)?;
                let value = self.read(bus, frame, Size::Long);
                self.a[7] = frame.wrapping_add(4);
                self.a[reg] = value;
                self.next(bus);
                Ok(())
            }
            0x20..=0x2f => {
                self.privileged(bus)?;
                if self.op & 8 == 0 {
                    self.usp = self.a[reg];
                } else {
                    self.a[reg] = self.usp;
                }
                self.next(bus);
                Ok(())
            }
            0x30 => {
                self.privileged(bus)?;
                self.reset_pulses = self.reset_pulses.wrapping_add(1);
                self.idle(128);
                self.next(bus);
                Ok(())
            }
            0x31 => {
                self.next(bus);
                Ok(())
            }
            0x32 => {
                self.privileged(bus)?;
                let sr = self.ext(bus);
                self.set_sr(sr);
                self.stopped = true;
                self.next(bus);
                // The refill happens on wake-up; STOP itself is documented at 4 cycles.
                self.cycles = 4;
                Ok(())
            }
            0x33 => {
                self.privileged(bus)?;
                let sr = self.pop(bus, Size::Word)?;
                let pc = self.pop(bus, Size::Long)?;
                self.set_sr(sr as u16);
                self.jump(bus, pc)
            }
            0x35 => {
                let pc = self.pop(bus, Size::Long)?;
                self.jump(bus, pc)
            }
            0x36 => {
                self.next(bus);
                if self.sr & SR_V != 0 {
                    self.idle(2);
                    let pc = self.pc;
                    return Err(self.enter(bus, VEC_TRAPV, pc));
                }
                Ok(())
            }
            0x37 => {
                let ccr = self.pop(bus, Size::Word)? as u16;
                self.sr = self.sr & !CCR | ccr & CCR;
                let pc = self.pop(bus, Size::Long)?;
                self.jump(bus, pc)
            }
            _ => Err(self.illegal(bus)),
        }
    }

    fn group_5<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let (mode, reg) = self.low_ea();
        let Some(size) = Size::from_bits(self.op >> 6) else {
            let truth = condition(self.sr, self.op >> 8);
            if mode == 1 {
                return self.op_dbcc(bus, reg, truth);
            }
            let (loc, _) = self.source(bus, Size::Byte, DATA_ALTER)?;
            if mode == 0 && truth {
                self.idle(2);
            }
            self.finish(bus, loc, if truth { 0xff } else { 0 }, Size::Byte);
            return Ok(());
        };
        let amount = match self.high_reg() as u32 {
            0 => 8,
            n => n,
        };
        let op = if self.op & 0x100 != 0 { Op::Sub } else { Op::Add };
        if mode == 1 {
            if size == Size::Byte {
                return Err(self.illegal(bus));
            }
            self.a[reg] = match op {
                Op::Sub => self.a[reg].wrapping_sub(amount),
                _ => self.a[reg].wrapping_add(amount),
            };
            self.idle(4);
            self.next(bus);
            return Ok(());
        }
        let (loc, value) = self.source(bus, size, DATA_ALTER)?;
        let result = self.alu(op, value, amount, size);
        if mode == 0 && size == Size::Long {
            self.idle(4);
        }
        self.finish(bus, loc, result, size);
        Ok(())
    }

    fn op_dbcc<B: Bus + ?Sized>(&mut self, bus: &mut B, reg: usize, truth: bool) -> Run {
        let next = self.pc.wrapping_add(4);
        if truth {
            self.idle(4);
            return self.jump(bus, next);
        }
        self.idle(2);
        let count = self.d[reg] as u16;
        self.set_d(reg, count.wrapping_sub(1).into(), Size::Word);
        if count == 0 {
            self.idle(4);
            return self.jump(bus, next);
        }
        let target = self.pc.wrapping_add(2).wrapping_add(sext16(self.irc));
        self.jump(bus, target)
    }

    fn op_branch<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let kind = self.op >> 8 & 15;
        let base = self.pc.wrapping_add(2);
        let short = self.op as u8;
        let (offset, after) = if short == 0 {
            (sext16(self.irc), base.wrapping_add(2))
        } else {
            (sext8(short), base)
        };
        if kind != 1 && !condition(self.sr, kind) {
            self.idle(4);
            if short == 0 {
                self.ext(bus);
            }
            self.next(bus);
            return Ok(());
        }
        let target = base.wrapping_add(offset);
        self.idle(2);
        if kind == 1 {
            if target & 1 != 0 {
                return Err(self.address_error(bus, target, true, true));
            }
            self.push(bus, after, Size::Long)?;
        }
        self.jump(bus, target)
    }

    /// OR and AND with their divide, multiply, decimal, and exchange neighbours.
    fn group_8c<B: Bus + ?Sized>(&mut self, bus: &mut B, op: Op) -> Run {
        let (mode, reg) = self.low_ea();
        let data = self.high_reg();
        let opmode = self.op >> 6 & 7;
        if opmode & 3 == 3 {
            let signed = opmode == 7;
            return if op == Op::Or {
                self.op_divide(bus, data, signed)
            } else {
                self.op_multiply(bus, data, signed)
            };
        }
        if opmode >= 4 && mode <= 1 {
            if opmode == 4 {
                return self.op_decimal(bus, data, reg, mode == 1, op == Op::And);
            }
            if op == Op::Or {
                return Err(self.illegal(bus));
            }
            match (opmode, mode) {
                (5, 0) => self.d.swap(data, reg),
                (5, _) => self.a.swap(data, reg),
                (6, 1) => std::mem::swap(&mut self.d[data], &mut self.a[reg]),
                _ => return Err(self.illegal(bus)),
            }
            self.idle(2);
            self.next(bus);
            return Ok(());
        }
        self.op_register_alu(bus, op, DATA)
    }

    /// `<ea>,Dn` or `Dn,<ea>`, selected by bit 8.
    fn op_register_alu<B: Bus + ?Sized>(&mut self, bus: &mut B, op: Op, class: u16) -> Run {
        let data = self.high_reg();
        let Some(size) = Size::from_bits(self.op >> 6) else {
            return Err(self.illegal(bus));
        };
        if self.op & 0x100 != 0 {
            let (loc, value) = self.source(bus, size, MEM_ALTER)?;
            let result = self.alu(op, value, self.d[data], size);
            self.finish(bus, loc, result, size);
            return Ok(());
        }
        let (loc, value) = self.source(bus, size, class)?;
        let result = self.alu(op, self.d[data] & size.mask(), value, size);
        if size == Size::Long {
            let fast = op == Op::Cmp || matches!(loc, Loc::Mem(_));
            self.idle(if fast { 2 } else { 4 });
        }
        if op != Op::Cmp {
            self.set_d(data, result, size);
        }
        self.next(bus);
        Ok(())
    }

    fn group_9d<B: Bus + ?Sized>(&mut self, bus: &mut B, op: Op) -> Run {
        let (mode, reg) = self.low_ea();
        let data = self.high_reg();
        let Some(size) = Size::from_bits(self.op >> 6) else {
            let (loc, value, long) = self.address_source(bus)?;
            self.a[data] = match op {
                Op::Sub => self.a[data].wrapping_sub(value),
                _ => self.a[data].wrapping_add(value),
            };
            let fast = long && matches!(loc, Loc::Mem(_));
            self.idle(if fast { 2 } else { 4 });
            self.next(bus);
            return Ok(());
        };
        if self.op & 0x100 == 0 || mode > 1 {
            return self.op_register_alu(bus, op, ANY);
        }
        let extend = |cpu: &mut Self, dst, src| match op {
            Op::Sub => sub(&mut cpu.sr, dst, src, size, true),
            _ => add(&mut cpu.sr, dst, src, size, true),
        };
        if mode == 0 {
            let result = extend(self, self.d[data], self.d[reg]);
            if size == Size::Long {
                self.idle(4);
            }
            self.finish(bus, Loc::D(data), result, size);
            return Ok(());
        }
        let source = self.operand(bus, 4, reg, size, true)?;
        let src = self.load(bus, source, size);
        let target = self.operand(bus, 4, data, size, false)?;
        let dst = self.load(bus, target, size);
        let result = extend(self, dst, src);
        self.finish(bus, target, result, size);
        Ok(())
    }

    /// Operand of ADDA, SUBA, or CMPA, sign-extended to a long.
    fn address_source<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run<(Loc, u32, bool)> {
        let long = self.op & 0x100 != 0;
        let size = if long { Size::Long } else { Size::Word };
        let (loc, value) = self.source(bus, size, ANY)?;
        let value = if long { value } else { sext16(value as u16) };
        Ok((loc, value, long))
    }

    fn group_b<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let (mode, reg) = self.low_ea();
        let data = self.high_reg();
        let Some(size) = Size::from_bits(self.op >> 6) else {
            let (_, value, _) = self.address_source(bus)?;
            compare(&mut self.sr, self.a[data], value, Size::Long);
            self.idle(2);
            self.next(bus);
            return Ok(());
        };
        if self.op & 0x100 == 0 {
            return self.op_register_alu(bus, Op::Cmp, ANY);
        }
        if mode == 1 {
            let source = self.operand(bus, 3, reg, size, true)?;
            let src = self.load(bus, source, size);
            let target = self.operand(bus, 3, data, size, true)?;
            let dst = self.load(bus, target, size);
            compare(&mut self.sr, dst, src, size);
            self.next(bus);
            return Ok(());
        }
        let (loc, value) = self.source(bus, size, DATA_ALTER)?;
        let result = self.alu(Op::Eor, value, self.d[data], size);
        if mode == 0 && size == Size::Long {
            self.idle(4);
        }
        self.finish(bus, loc, result, size);
        Ok(())
    }

    /// ABCD when `adding`, SBCD and NBCD otherwise. Z only ever clears.
    fn decimal(&mut self, dst: u8, src: u8, adding: bool) -> u32 {
        let x = self.sr & SR_X != 0;
        let (result, carry, overflow) = if adding { abcd(dst, src, x) } else { sbcd(dst, src, x) };
        self.flag(SR_C, carry);
        self.flag(SR_X, carry);
        self.flag(SR_V, overflow);
        self.flag(SR_N, result & 0x80 != 0);
        if result != 0 {
            self.sr &= !SR_Z;
        }
        result.into()
    }

    fn op_decimal<B: Bus + ?Sized>(
        &mut self,
        bus: &mut B,
        data: usize,
        reg: usize,
        memory: bool,
        adding: bool,
    ) -> Run {
        let (source, target) = if memory {
            let source = self.operand(bus, 4, reg, Size::Byte, true)?;
            let src = self.load(bus, source, Size::Byte);
            (Loc::Imm(src), self.operand(bus, 4, data, Size::Byte, false)?)
        } else {
            self.idle(2);
            (Loc::D(reg), Loc::D(data))
        };
        let src = self.load(bus, source, Size::Byte);
        let dst = self.load(bus, target, Size::Byte);
        let result = self.decimal(dst as u8, src as u8, adding);
        self.finish(bus, target, result, Size::Byte);
        Ok(())
    }

    fn op_multiply<B: Bus + ?Sized>(&mut self, bus: &mut B, data: usize, signed: bool) -> Run {
        let (_, src) = self.source(bus, Size::Word, DATA)?;
        let dst = self.d[data] as u16;
        // Two cycles per set bit, or per change of bit when signed.
        let (result, steps) = if signed {
            let product = i32::from(src as i16).wrapping_mul(i32::from(dst as i16));
            (product as u32, ((src ^ src << 1) & 0xffff).count_ones())
        } else {
            (src * u32::from(dst), src.count_ones())
        };
        self.idle(34 + 2 * steps);
        self.d[data] = logic(&mut self.sr, result, Size::Long);
        self.next(bus);
        Ok(())
    }

    fn op_divide<B: Bus + ?Sized>(&mut self, bus: &mut B, data: usize, signed: bool) -> Run {
        let (_, src) = self.source(bus, Size::Word, DATA)?;
        self.next(bus);
        self.sr &= !(SR_N | SR_Z | SR_V | SR_C);
        if src == 0 {
            self.idle(6);
            let pc = self.pc;
            return Err(self.enter(bus, VEC_DIVIDE, pc));
        }
        let dst = self.d[data];
        let (quotient, remainder, fits, cycles) = if signed {
            let (n, d) = (i64::from(dst as i32), i64::from(src as i16));
            let q = n / d;
            let fits = i16::try_from(q).is_ok();
            (q as u32, (n % d) as u32, fits, divs_cycles(dst as i32, src as i16))
        } else {
            let q = dst / src;
            (q, dst % src, q <= 0xffff, divu_cycles(dst, src))
        };
        self.idle(cycles - 4);
        if fits {
            logic(&mut self.sr, quotient, Size::Word);
            self.d[data] = remainder << 16 | quotient & 0xffff;
        } else {
            self.sr |= SR_V | SR_N;
        }
        Ok(())
    }

    fn op_shift<B: Bus + ?Sized>(&mut self, bus: &mut B) -> Run {
        let left = self.op & 0x100 != 0;
        let kind = |bits: u16| match (bits & 3, left) {
            (0, false) => ShiftKind::Asr,
            (0, true) => ShiftKind::Asl,
            (1, false) => ShiftKind::Lsr,
            (1, true) => ShiftKind::Lsl,
            (2, false) => ShiftKind::Roxr,
            (2, true) => ShiftKind::Roxl,
            (_, false) => ShiftKind::Ror,
            (_, true) => ShiftKind::Rol,
        };
        let (loc, value, count, size, kind) = match Size::from_bits(self.op >> 6) {
            None => {
                if self.op & 0x800 != 0 {
                    return Err(self.illegal(bus));
                }
                let (loc, value) = self.source(bus, Size::Word, MEM_ALTER)?;
                (loc, value, 1, Size::Word, kind(self.op >> 9))
            }
            Some(size) => {
                let reg = (self.op & 7) as usize;
                let count = match (self.op & 0x20 != 0, self.high_reg()) {
                    (true, r) => self.d[r] & 63,
                    (false, 0) => 8,
                    (false, n) => n as u32,
                };
                self.idle(if size == Size::Long { 4 } else { 2 } + 2 * count);
                (Loc::D(reg), self.d[reg], count, size, kind(self.op >> 3))
            }
        };
        let (result, c, v, x) = shift(value, count, size, kind, self.sr & SR_X != 0);
        logic(&mut self.sr, result, size);
        self.flag(SR_C, c);
        self.flag(SR_V, v);
        self.flag(SR_X, x);
        self.finish(bus, loc, result, size);
        Ok(())
    }
}

/// Total DIVU time. The microcode retires one quotient bit per pass, at 3 or 4 states each.
fn divu_cycles(dividend: u32, divisor: u32) -> u32 {
    if dividend >> 16 >= divisor {
        return 10;
    }
    let high = divisor << 16;
    let mut rest = dividend;
    let mut half = 38;
    for _ in 0..15 {
        let carry = rest & 0x8000_0000 != 0;
        rest <<= 1;
        if carry {
            rest = rest.wrapping_sub(high);
        } else {
            half += 2;
            if rest >= high {
                rest -= high;
                half -= 1;
            }
        }
    }
    half * 2
}

/// Total DIVS time, which depends on the signs and on the zero bits of the quotient.
fn divs_cycles(dividend: i32, divisor: i16) -> u32 {
    let mut half = 6 + u32::from(dividend < 0);
    let (n, d) = (dividend.unsigned_abs(), u32::from(divisor.unsigned_abs()));
    if n >> 16 >= d {
        return (half + 2) * 2;
    }
    half += 55;
    if divisor >= 0 {
        half = if dividend >= 0 { half - 1 } else { half + 1 };
    }
    let quotient = (n / d) as u16;
    half += (quotient >> 1).count_zeros() - 1;
    half * 2
}
