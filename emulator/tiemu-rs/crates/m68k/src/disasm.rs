//! Purpose: Decode one 68000 instruction into text and a length.
//! Rationale: The debugger window has to name the instruction at the program counter.
//! Assumptions: A 68020 indexed extension is shown as one brief extension word.
//! Constraints: The text is a label. It does not execute the instruction or change flags.
//! Reference: plans/20261216_185306_tiemu-rs.md

/// One decoded instruction.
pub struct Insn {
    pub words: u32,
    pub text: String,
}

/// Decode the instruction at `pc`. `read` returns the big-endian word at an even address.
pub fn disassemble(pc: u32, read: &mut dyn FnMut(u32) -> u16) -> Insn {
    let mut stream = Stream {
        pc,
        at: pc & 0x00ff_fffe,
        read,
    };
    let opcode = stream.next();
    let text = decode(&mut stream, pc, opcode);
    Insn {
        words: stream.words().max(1),
        text,
    }
}

struct Stream<'a> {
    pc: u32,
    at: u32,
    read: &'a mut dyn FnMut(u32) -> u16,
}

impl Stream<'_> {
    fn next(&mut self) -> u16 {
        let word = (self.read)(self.at);
        self.at = self.at.wrapping_add(2) & 0x00ff_ffff;
        word
    }

    fn words(&self) -> u32 {
        self.at.wrapping_sub(self.pc) / 2
    }
}

fn decode(stream: &mut Stream<'_>, pc: u32, opcode: u16) -> String {
    if opcode & 0xf000 == 0xa000 {
        return format!("linea ${opcode:04x}");
    }
    if opcode & 0xf000 == 0xf000 {
        return format!("linef ${opcode:04x}");
    }
    match opcode >> 12 {
        0 => group0(stream, opcode),
        1..=3 => move_op(stream, opcode),
        4 => group4(stream, opcode),
        5 => group5(stream, opcode),
        6 => branch(stream, pc, opcode),
        7 => moveq(opcode),
        8 => logic_mul(stream, opcode, false),
        9 => add_sub(stream, opcode, false),
        0xb => cmp_eor(stream, opcode),
        0xc => logic_mul(stream, opcode, true),
        0xd => add_sub(stream, opcode, true),
        0xe => shift(stream, opcode),
        _ => word(opcode),
    }
}

fn group0(stream: &mut Stream<'_>, opcode: u16) -> String {
    let mode = ((opcode >> 3) & 7) as u8;
    if opcode & 0x0100 != 0 {
        if mode == 1 {
            return movep(stream, opcode);
        }
        return bit_op(stream, opcode, true);
    }
    match (opcode >> 8) & 0xf {
        0x0 => imm_alu(stream, opcode, "ori"),
        0x2 => imm_alu(stream, opcode, "andi"),
        0x4 => imm_alu(stream, opcode, "subi"),
        0x6 => imm_alu(stream, opcode, "addi"),
        0x8 => bit_op(stream, opcode, false),
        0xa => imm_alu(stream, opcode, "eori"),
        0xc => imm_alu(stream, opcode, "cmpi"),
        _ => word(opcode),
    }
}

fn imm_alu(stream: &mut Stream<'_>, opcode: u16, name: &str) -> String {
    let Some(size) = size_of((opcode >> 6) & 3) else {
        return word(opcode);
    };
    let mode = ((opcode >> 3) & 7) as u8;
    let reg = (opcode & 7) as u8;
    let imm = immediate(stream, size);
    if mode == 7 && reg == 4 {
        let which = if size == Size::Byte { "ccr" } else { "sr" };
        return format!("{name}.{s} {imm},{which}", s = size.ch());
    }
    let mark = size.ch();
    let dst = ea(stream, mode, reg, size);
    format!("{name}.{mark} {imm},{dst}")
}

fn bit_op(stream: &mut Stream<'_>, opcode: u16, dynamic: bool) -> String {
    let which = match (opcode >> 6) & 3 {
        0 => "btst",
        1 => "bchg",
        2 => "bclr",
        _ => "bset",
    };
    let mode = ((opcode >> 3) & 7) as u8;
    let reg = (opcode & 7) as u8;
    let bit = if dynamic {
        format!("d{}", (opcode >> 9) & 7)
    } else {
        format!("#${:04x}", stream.next())
    };
    let size = if mode == 0 { Size::Long } else { Size::Byte };
    format!("{which} {bit},{}", ea(stream, mode, reg, size))
}

fn movep(stream: &mut Stream<'_>, opcode: u16) -> String {
    let opmode = (opcode >> 6) & 7;
    let long = opmode & 1 == 1;
    let to_reg = opmode == 4 || opmode == 5;
    if !to_reg && opmode != 6 && opmode != 7 {
        return word(opcode);
    }
    let disp = stream.next() as i16;
    let dn = format!("d{}", (opcode >> 9) & 7);
    let mem = format!("({disp},a{})", opcode & 7);
    let size = if long { "l" } else { "w" };
    if to_reg {
        format!("movep.{size} {mem},{dn}")
    } else {
        format!("movep.{size} {dn},{mem}")
    }
}

fn move_op(stream: &mut Stream<'_>, opcode: u16) -> String {
    let size = match opcode >> 12 {
        1 => Size::Byte,
        2 => Size::Long,
        _ => Size::Word,
    };
    let src_mode = ((opcode >> 3) & 7) as u8;
    let src_reg = (opcode & 7) as u8;
    let dst_reg = ((opcode >> 9) & 7) as u8;
    let dst_mode = ((opcode >> 6) & 7) as u8;
    let src = ea(stream, src_mode, src_reg, size);
    if dst_mode == 1 {
        return format!("movea.{s} {src},a{dst_reg}", s = size.ch());
    }
    let dst = ea(stream, dst_mode, dst_reg, size);
    format!("move.{s} {src},{dst}", s = size.ch())
}

fn group4(stream: &mut Stream<'_>, opcode: u16) -> String {
    match opcode {
        0x4e70 => return "reset".to_string(),
        0x4e71 => return "nop".to_string(),
        0x4e72 => return format!("stop #${:04x}", stream.next()),
        0x4e73 => return "rte".to_string(),
        0x4e75 => return "rts".to_string(),
        0x4e76 => return "trapv".to_string(),
        0x4e77 => return "rtr".to_string(),
        0x4afc => return "illegal".to_string(),
        _ => {}
    }
    if opcode & 0xfff0 == 0x4e40 {
        return format!("trap #{}", opcode & 0xf);
    }
    if opcode & 0xfff8 == 0x4e50 {
        return format!("link a{},#${:04x}", opcode & 7, stream.next() as i16);
    }
    if opcode & 0xfff8 == 0x4e58 {
        return format!("unlk a{}", opcode & 7);
    }
    if opcode & 0xfff0 == 0x4e60 {
        let reg = opcode & 7;
        return if opcode & 8 == 0 {
            format!("move usp,a{reg}")
        } else {
            format!("move a{reg},usp")
        };
    }
    if opcode & 0xffc0 == 0x4e80 {
        return format!(
            "jsr {}",
            ea(
                stream,
                ((opcode >> 3) & 7) as u8,
                (opcode & 7) as u8,
                Size::Long
            )
        );
    }
    if opcode & 0xffc0 == 0x4ec0 {
        return format!(
            "jmp {}",
            ea(
                stream,
                ((opcode >> 3) & 7) as u8,
                (opcode & 7) as u8,
                Size::Long
            )
        );
    }
    if opcode & 0xf1c0 == 0x41c0 {
        let an = (opcode >> 9) & 7;
        return format!(
            "lea {},a{an}",
            ea(
                stream,
                ((opcode >> 3) & 7) as u8,
                (opcode & 7) as u8,
                Size::Long
            )
        );
    }
    if opcode & 0xf1c0 == 0x4180 {
        let dn = (opcode >> 9) & 7;
        return format!(
            "chk {},d{dn}",
            ea(
                stream,
                ((opcode >> 3) & 7) as u8,
                (opcode & 7) as u8,
                Size::Word
            )
        );
    }
    let mode = ((opcode >> 3) & 7) as u8;
    let reg = (opcode & 7) as u8;
    match opcode & 0xffc0 {
        0x4000 => unary(stream, "negx", mode, reg, Size::Byte),
        0x4040 => unary(stream, "negx", mode, reg, Size::Word),
        0x4080 => unary(stream, "negx", mode, reg, Size::Long),
        0x40c0 => format!("move sr,{}", ea(stream, mode, reg, Size::Word)),
        0x4200 => unary(stream, "clr", mode, reg, Size::Byte),
        0x4240 => unary(stream, "clr", mode, reg, Size::Word),
        0x4280 => unary(stream, "clr", mode, reg, Size::Long),
        0x4400 => unary(stream, "neg", mode, reg, Size::Byte),
        0x4440 => unary(stream, "neg", mode, reg, Size::Word),
        0x4480 => unary(stream, "neg", mode, reg, Size::Long),
        0x44c0 => format!("move {},ccr", ea(stream, mode, reg, Size::Word)),
        0x4600 => unary(stream, "not", mode, reg, Size::Byte),
        0x4640 => unary(stream, "not", mode, reg, Size::Word),
        0x4680 => unary(stream, "not", mode, reg, Size::Long),
        0x46c0 => format!("move {},sr", ea(stream, mode, reg, Size::Word)),
        0x4800 => unary(stream, "nbcd", mode, reg, Size::Byte),
        0x4840 if mode == 0 => format!("swap d{reg}"),
        0x4840 => format!("pea {}", ea(stream, mode, reg, Size::Long)),
        0x4880 if mode == 0 => format!("ext.w d{reg}"),
        0x48c0 if mode == 0 => format!("ext.l d{reg}"),
        0x4880 => movem(stream, mode, reg, Size::Word, false),
        0x48c0 => movem(stream, mode, reg, Size::Long, false),
        0x4a00 => unary(stream, "tst", mode, reg, Size::Byte),
        0x4a40 => unary(stream, "tst", mode, reg, Size::Word),
        0x4a80 => unary(stream, "tst", mode, reg, Size::Long),
        0x4ac0 => unary(stream, "tas", mode, reg, Size::Byte),
        0x4c80 => movem(stream, mode, reg, Size::Word, true),
        0x4cc0 => movem(stream, mode, reg, Size::Long, true),
        _ => word(opcode),
    }
}

fn unary(stream: &mut Stream<'_>, name: &str, mode: u8, reg: u8, size: Size) -> String {
    let mark = size.ch();
    let dst = ea(stream, mode, reg, size);
    format!("{name}.{mark} {dst}")
}

fn movem(stream: &mut Stream<'_>, mode: u8, reg: u8, size: Size, to_regs: bool) -> String {
    let mut mask = stream.next();
    if mode == 4 {
        mask = mask.reverse_bits();
    }
    let list = reglist(mask);
    let mem = ea(stream, mode, reg, size);
    let size = size.ch();
    if to_regs {
        format!("movem.{size} {mem},{list}")
    } else {
        format!("movem.{size} {list},{mem}")
    }
}

fn group5(stream: &mut Stream<'_>, opcode: u16) -> String {
    let mode = ((opcode >> 3) & 7) as u8;
    let reg = (opcode & 7) as u8;
    let size_bits = (opcode >> 6) & 3;
    let data = (opcode >> 9) & 7;
    if size_bits == 3 {
        let cc = cc((opcode >> 8) & 0xf);
        if mode == 1 {
            let disp = stream.next() as i16;
            let target = stream.pc.wrapping_add(2).wrapping_add(disp as u32) & 0x00ff_ffff;
            return format!("db{cc} d{reg},${target:06x}");
        }
        return format!("s{cc} {}", ea(stream, mode, reg, Size::Byte));
    }
    let Some(size) = size_of(size_bits) else {
        return word(opcode);
    };
    let amount = if data == 0 { 8 } else { data };
    let name = if opcode & 0x0100 != 0 { "subq" } else { "addq" };
    let mark = size.ch();
    let dst = ea(stream, mode, reg, size);
    format!("{name}.{mark} #{amount},{dst}")
}

fn branch(stream: &mut Stream<'_>, pc: u32, opcode: u16) -> String {
    let cc = (opcode >> 8) & 0xf;
    let disp8 = opcode as i8;
    let (disp, wide) = if disp8 == 0 {
        (i32::from(stream.next() as i16), true)
    } else {
        (i32::from(disp8), false)
    };
    let target = pc.wrapping_add(2).wrapping_add(disp as u32) & 0x00ff_ffff;
    let size = if wide { "w" } else { "b" };
    let name = if cc == 0 {
        "bra"
    } else if cc == 1 {
        "bsr"
    } else {
        return format!("b{}.{size} ${target:06x}", cc_name(cc));
    };
    format!("{name}.{size} ${target:06x}")
}

fn moveq(opcode: u16) -> String {
    if opcode & 0x0100 != 0 {
        return word(opcode);
    }
    let reg = (opcode >> 9) & 7;
    let data = opcode as i8;
    format!("moveq #{data},d{reg}")
}

fn add_sub(stream: &mut Stream<'_>, opcode: u16, is_add: bool) -> String {
    let dn = (opcode >> 9) & 7;
    let mode = ((opcode >> 3) & 7) as u8;
    let reg = (opcode & 7) as u8;
    let size_bits = (opcode >> 6) & 3;
    if size_bits == 3 {
        let size = if opcode & 0x0100 != 0 {
            Size::Long
        } else {
            Size::Word
        };
        let name = if is_add { "adda" } else { "suba" };
        let mark = size.ch();
        let src = ea(stream, mode, reg, size);
        return format!("{name}.{mark} {src},a{dn}");
    }
    let Some(size) = size_of(size_bits) else {
        return word(opcode);
    };
    let to_dn = opcode & 0x0100 != 0;
    if to_dn && (mode == 0 || mode == 1) {
        let name = if is_add { "addx" } else { "subx" };
        let src = if mode == 0 {
            format!("d{reg}")
        } else {
            format!("-(a{reg})")
        };
        let dst = if mode == 0 {
            format!("d{dn}")
        } else {
            format!("-(a{dn})")
        };
        return format!("{name}.{s} {src},{dst}", s = size.ch());
    }
    let name = if is_add { "add" } else { "sub" };
    let mem = ea(stream, mode, reg, size);
    if to_dn {
        format!("{name}.{s} {mem},d{dn}", s = size.ch())
    } else {
        format!("{name}.{s} d{dn},{mem}", s = size.ch())
    }
}

fn cmp_eor(stream: &mut Stream<'_>, opcode: u16) -> String {
    let dn = (opcode >> 9) & 7;
    let mode = ((opcode >> 3) & 7) as u8;
    let reg = (opcode & 7) as u8;
    let size_bits = (opcode >> 6) & 3;
    if size_bits == 3 {
        let size = if opcode & 0x0100 != 0 {
            Size::Long
        } else {
            Size::Word
        };
        let mark = size.ch();
        let src = ea(stream, mode, reg, size);
        return format!("cmpa.{mark} {src},a{dn}");
    }
    let Some(size) = size_of(size_bits) else {
        return word(opcode);
    };
    let dir = opcode & 0x0100 != 0;
    if dir && mode == 1 {
        return format!("cmpm.{s} (a{reg})+,(a{dn})+", s = size.ch());
    }
    if dir {
        let mark = size.ch();
        let dst = ea(stream, mode, reg, size);
        return format!("eor.{mark} d{dn},{dst}");
    }
    let mark = size.ch();
    let src = ea(stream, mode, reg, size);
    format!("cmp.{mark} {src},d{dn}")
}

fn logic_mul(stream: &mut Stream<'_>, opcode: u16, is_and: bool) -> String {
    let dn = (opcode >> 9) & 7;
    let mode = ((opcode >> 3) & 7) as u8;
    let reg = (opcode & 7) as u8;
    if opcode & 0x01f0 == 0x0100 {
        let name = if is_and { "abcd" } else { "sbcd" };
        let src = if mode == 0 {
            format!("d{reg}")
        } else {
            format!("-(a{reg})")
        };
        let dst = if mode == 0 {
            format!("d{dn}")
        } else {
            format!("-(a{dn})")
        };
        return format!("{name} {src},{dst}");
    }
    if is_and && opcode & 0x01f8 == 0x0140 {
        return format!("exg d{dn},d{reg}");
    }
    if is_and && opcode & 0x01f8 == 0x0148 {
        return format!("exg a{dn},a{reg}");
    }
    if is_and && opcode & 0x01f8 == 0x0188 {
        return format!("exg d{dn},a{reg}");
    }
    let pattern = opcode & 0x01c0;
    if pattern == 0x00c0 || pattern == 0x01c0 {
        let signed = pattern == 0x01c0;
        let name = match (is_and, signed) {
            (true, false) => "mulu",
            (true, true) => "muls",
            (false, false) => "divu",
            (false, true) => "divs",
        };
        return format!("{name}.w {},d{dn}", ea(stream, mode, reg, Size::Word));
    }
    let Some(size) = size_of((opcode >> 6) & 3) else {
        return word(opcode);
    };
    let name = if is_and { "and" } else { "or" };
    let mem = ea(stream, mode, reg, size);
    let mark = size.ch();
    if opcode & 0x0100 != 0 {
        format!("{name}.{mark} {mem},d{dn}")
    } else {
        format!("{name}.{mark} d{dn},{mem}")
    }
}

fn shift(stream: &mut Stream<'_>, opcode: u16) -> String {
    let size_bits = (opcode >> 6) & 3;
    if size_bits == 3 {
        if opcode & 0x0800 != 0 {
            return word(opcode);
        }
        let name = shift_name(((opcode >> 9) & 3) as u8, opcode & 0x0100 != 0);
        let mode = ((opcode >> 3) & 7) as u8;
        let reg = (opcode & 7) as u8;
        return format!("{name}.w {}", ea(stream, mode, reg, Size::Word));
    }
    let Some(size) = size_of(size_bits) else {
        return word(opcode);
    };
    let name = shift_name(((opcode >> 3) & 3) as u8, opcode & 0x0100 != 0);
    let count = if opcode & 0x0020 != 0 {
        format!("d{}", (opcode >> 9) & 7)
    } else {
        let imm = (opcode >> 9) & 7;
        format!("#{}", if imm == 0 { 8 } else { imm })
    };
    let mark = size.ch();
    let reg = opcode & 7;
    format!("{name}.{mark} {count},d{reg}")
}

fn ea(stream: &mut Stream<'_>, mode: u8, reg: u8, size: Size) -> String {
    match mode {
        0 => format!("d{reg}"),
        1 => format!("a{reg}"),
        2 => format!("(a{reg})"),
        3 => format!("(a{reg})+"),
        4 => format!("-(a{reg})"),
        5 => format!("({},a{reg})", stream.next() as i16),
        6 => brief(stream, &format!("a{reg}")),
        7 => match reg {
            0 => format!("${:04x}.w", stream.next()),
            1 => {
                let hi = stream.next();
                let lo = stream.next();
                format!("${hi:04x}{lo:04x}")
            }
            2 => format!("({},pc)", stream.next() as i16),
            3 => brief(stream, "pc"),
            4 => immediate(stream, size),
            _ => "??".to_string(),
        },
        _ => "??".to_string(),
    }
}

fn brief(stream: &mut Stream<'_>, base: &str) -> String {
    let ext = stream.next();
    let reg = (ext >> 12) & 7;
    let index = if ext & 0x8000 != 0 {
        format!("a{reg}")
    } else {
        format!("d{reg}")
    };
    let width = if ext & 0x0800 != 0 { "l" } else { "w" };
    format!("({},{},{index}.{width})", ext as i8, base)
}

fn immediate(stream: &mut Stream<'_>, size: Size) -> String {
    match size {
        Size::Byte => format!("#${:02x}", stream.next() & 0xff),
        Size::Word => format!("#${:04x}", stream.next()),
        Size::Long => {
            let hi = stream.next();
            let lo = stream.next();
            format!("#${hi:04x}{lo:04x}")
        }
    }
}

fn reglist(mask: u16) -> String {
    let mut names = Vec::new();
    for index in 0..16 {
        if mask & (1 << index) != 0 {
            if index < 8 {
                names.push(format!("d{index}"));
            } else {
                names.push(format!("a{}", index - 8));
            }
        }
    }
    if names.is_empty() {
        "<>".to_string()
    } else {
        names.join("/")
    }
}

fn shift_name(kind: u8, left: bool) -> &'static str {
    match (kind, left) {
        (0, true) => "asl",
        (0, false) => "asr",
        (1, true) => "lsl",
        (1, false) => "lsr",
        (2, true) => "roxl",
        (2, false) => "roxr",
        (_, true) => "rol",
        (_, false) => "ror",
    }
}

fn cc(code: u16) -> &'static str {
    cc_name(code)
}

fn cc_name(code: u16) -> &'static str {
    [
        "t", "f", "hi", "ls", "cc", "cs", "ne", "eq", "vc", "vs", "pl", "mi", "ge", "lt", "gt",
        "le",
    ][usize::from(code & 0xf)]
}

fn word(opcode: u16) -> String {
    format!(".word ${opcode:04x}")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Size {
    Byte,
    Word,
    Long,
}

impl Size {
    fn ch(self) -> char {
        match self {
            Self::Byte => 'b',
            Self::Word => 'w',
            Self::Long => 'l',
        }
    }
}

fn size_of(bits: u16) -> Option<Size> {
    match bits {
        0 => Some(Size::Byte),
        1 => Some(Size::Word),
        2 => Some(Size::Long),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(word: u16) -> Insn {
        disassemble(0, &mut |_| word)
    }

    #[test]
    fn common_instructions_use_the_interpreter_encodings() {
        assert_eq!(one(0x4e71).text, "nop");
        assert_eq!(one(0x4e75).text, "rts");
        assert_eq!(one(0x7001).text, "moveq #1,d0");
        assert_eq!(one(0x60fe).text, "bra.b $000000");
        assert_eq!(one(0xe300).text, "asl.b #1,d0");
        assert_eq!(one(0xe1d0).text, "asl.w (a0)");
    }

    #[test]
    fn a_long_immediate_consumes_two_extension_words() {
        let words = [0x203c, 0x1234, 0x5678];
        let insn = disassemble(0, &mut |addr| words[(addr as usize) / 2]);
        assert_eq!(insn.words, 3);
        assert_eq!(insn.text, "move.l #$12345678,d0");
    }
}
