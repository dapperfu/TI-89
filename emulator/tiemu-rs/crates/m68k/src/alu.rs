//! Purpose: Compute 68000 results, condition codes, and shift counts.
//! Rationale: Arithmetic is shared by every opcode group and is easier to test away from the decoder.
//! Assumptions: Operands are already masked to the operation width. X is the extend flag.
//! Constraints: Byte, word, and long only. Decimal ops are byte BCD.
//! Reference: plans/20261216_185306_tiemu-rs.md

/// Operand width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Byte,
    Word,
    Long,
}

impl Size {
    pub fn from_bits(bits: u16) -> Option<Self> {
        match bits & 3 {
            0 => Some(Size::Byte),
            1 => Some(Size::Word),
            2 => Some(Size::Long),
            _ => None,
        }
    }

    pub fn mask(self) -> u32 {
        match self {
            Size::Byte => 0xff,
            Size::Word => 0xffff,
            Size::Long => 0xffff_ffff,
        }
    }

    pub fn msb(self) -> u32 {
        match self {
            Size::Byte => 0x80,
            Size::Word => 0x8000,
            Size::Long => 0x8000_0000,
        }
    }

    pub fn bytes(self) -> u32 {
        match self {
            Size::Byte => 1,
            Size::Word => 2,
            Size::Long => 4,
        }
    }
}

pub const SR_C: u16 = 1 << 0;
pub const SR_V: u16 = 1 << 1;
pub const SR_Z: u16 = 1 << 2;
pub const SR_N: u16 = 1 << 3;
pub const SR_X: u16 = 1 << 4;
pub const SR_S: u16 = 1 << 13;
pub const SR_T: u16 = 1 << 15;
/// Bits of SR that the 68000 actually stores.
pub const SR_MASK: u16 = 0xa71f;

fn apply_nz(sr: &mut u16, result: u32, size: Size, sticky_z: bool) {
    if result & size.msb() != 0 {
        *sr |= SR_N;
    } else {
        *sr &= !SR_N;
    }
    if sticky_z {
        if result & size.mask() != 0 {
            *sr &= !SR_Z;
        }
    } else if result & size.mask() == 0 {
        *sr |= SR_Z;
    } else {
        *sr &= !SR_Z;
    }
}

pub fn write_cvx(sr: &mut u16, c: bool, v: bool, set_x: bool) {
    if c {
        *sr |= SR_C;
    } else {
        *sr &= !SR_C;
    }
    if v {
        *sr |= SR_V;
    } else {
        *sr &= !SR_V;
    }
    if set_x {
        if c {
            *sr |= SR_X;
        } else {
            *sr &= !SR_X;
        }
    }
}

pub fn logic(sr: &mut u16, value: u32, size: Size) -> u32 {
    let result = value & size.mask();
    apply_nz(sr, result, size, false);
    *sr &= !(SR_V | SR_C);
    result
}

pub fn add(sr: &mut u16, dst: u32, src: u32, size: Size, use_x: bool) -> u32 {
    let mask = size.mask();
    let x = if use_x && (*sr & SR_X) != 0 { 1 } else { 0 };
    let sum = (dst & mask) as u64 + (src & mask) as u64 + x as u64;
    let result = sum as u32 & mask;
    let c = sum > mask as u64;
    let v = (!(dst ^ src) & (dst ^ result) & size.msb()) != 0;
    apply_nz(sr, result, size, use_x);
    write_cvx(sr, c, v, true);
    result
}

pub fn sub(sr: &mut u16, dst: u32, src: u32, size: Size, use_x: bool) -> u32 {
    let mask = size.mask();
    let x = if use_x && (*sr & SR_X) != 0 { 1 } else { 0 };
    let left = (dst & mask) as u64;
    let right = (src & mask) as u64 + x as u64;
    let c = right > left;
    let result = left.wrapping_sub(right) as u32 & mask;
    let v = ((dst ^ src) & (dst ^ result) & size.msb()) != 0;
    apply_nz(sr, result, size, use_x);
    write_cvx(sr, c, v, true);
    result
}

/// Compare sets N, Z, V, and C and leaves X alone.
pub fn compare(sr: &mut u16, dst: u32, src: u32, size: Size) {
    let x = *sr & SR_X;
    let _ = sub(sr, dst, src, size, false);
    if x != 0 {
        *sr |= SR_X;
    } else {
        *sr &= !SR_X;
    }
}

/// Decimal add. Returns the digits, the carry, and V as the silicon leaves it.
pub fn abcd(dst: u8, src: u8, extend: bool) -> (u8, bool, bool) {
    let (d, s) = (u16::from(dst), u16::from(src));
    let low = (d & 15) + (s & 15) + u16::from(extend);
    let binary = (d & 0xf0) + (s & 0xf0) + low;
    let mut result = binary + if low > 9 { 6 } else { 0 };
    let carry = result & 0x3f0 > 0x90;
    if carry {
        result += 0x60;
    }
    (result as u8, carry, !binary & result & 0x80 != 0)
}

/// Decimal subtract, `dst - src - extend`. NBCD is this with `dst` 0.
pub fn sbcd(dst: u8, src: u8, extend: bool) -> (u8, bool, bool) {
    let (d, s, x) = (i16::from(dst), i16::from(src), i16::from(extend));
    let binary = d - s - x;
    let adjust = if (d & 15) - (s & 15) - x < 0 { 6 } else { 0 };
    let mut result = binary - adjust;
    if binary < 0 {
        result -= 0x60;
    }
    let carry = binary - adjust < 0;
    (result as u8, carry, binary & !result & 0x80 != 0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ShiftKind {
    Asl,
    Asr,
    Lsl,
    Lsr,
    Rol,
    Ror,
    Roxl,
    Roxr,
}

/// Shift `value` by `count` bits. Count 0 has the 68000 condition-code quirks.
pub fn shift(
    value: u32,
    count: u32,
    size: Size,
    kind: ShiftKind,
    x_in: bool,
) -> (u32, bool, bool, bool) {
    let mask = size.mask();
    let msb = size.msb();
    let mut val = value & mask;
    let mut x = x_in;
    if count == 0 {
        let c = matches!(kind, ShiftKind::Roxl | ShiftKind::Roxr) && x;
        return (val, c, false, x);
    }
    let mut c = false;
    let mut v = false;
    for _ in 0..count {
        match kind {
            ShiftKind::Lsl | ShiftKind::Asl => {
                let old = val & msb != 0;
                c = old;
                val = (val << 1) & mask;
                if kind == ShiftKind::Asl && (val & msb != 0) != old {
                    v = true;
                }
                x = c;
            }
            ShiftKind::Lsr => {
                c = val & 1 != 0;
                val = (val >> 1) & mask;
                x = c;
            }
            ShiftKind::Asr => {
                let sign = val & msb != 0;
                c = val & 1 != 0;
                val = (val >> 1) & mask;
                if sign {
                    val |= msb;
                }
                x = c;
            }
            ShiftKind::Rol => {
                c = val & msb != 0;
                val = ((val << 1) & mask) | u32::from(c);
            }
            ShiftKind::Ror => {
                c = val & 1 != 0;
                val = (val >> 1) & mask;
                if c {
                    val |= msb;
                }
            }
            ShiftKind::Roxl => {
                let new_x = val & msb != 0;
                val = ((val << 1) & mask) | u32::from(x);
                x = new_x;
                c = new_x;
            }
            ShiftKind::Roxr => {
                let new_x = val & 1 != 0;
                val = (val >> 1) & mask;
                if x {
                    val |= msb;
                }
                x = new_x;
                c = new_x;
            }
        }
    }
    if !matches!(kind, ShiftKind::Asl) {
        v = false;
    }
    (val, c, v, x)
}

pub fn condition(sr: u16, cc: u16) -> bool {
    let n = sr & SR_N != 0;
    let z = sr & SR_Z != 0;
    let v = sr & SR_V != 0;
    let c = sr & SR_C != 0;
    match cc & 0xf {
        0 => true,
        1 => false,
        2 => !c && !z,
        3 => c || z,
        4 => !c,
        5 => c,
        6 => !z,
        7 => z,
        8 => !v,
        9 => v,
        0xa => !n,
        0xb => n,
        0xc => n == v,
        0xd => n != v,
        0xe => !z && (n == v),
        _ => z || (n != v),
    }
}
