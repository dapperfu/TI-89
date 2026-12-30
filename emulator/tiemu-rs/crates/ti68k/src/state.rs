//! Purpose: Store a calculator in a little-endian file that another build can load.
//! Rationale: TiEmu save files keep host pointers, so this program uses its own versioned layout.
//! Assumptions: RAM is at most 256 KiB and ROM is at most 4 MiB.
//! Constraints: Version 3 is the only layout this loader accepts.
//! Reference: plans/20261216_185306_tiemu-rs.md

use std::collections::VecDeque;

use m68k::{Core, CoreState};

use crate::{Hardware, Layout, Machine, Model, Ti92Revision};

const MAGIC: &[u8] = b"trstate\0";
const VERSION: u32 = 3;
const MAX_RAM: usize = 256 * 1024;
const MAX_ROM: usize = 4 * 1024 * 1024;
const MAX_QUEUE: usize = 4096;

/// Why a state file was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateError {
    Truncated,
    BadMagic,
    BadVersion,
    BadModel,
    TooLarge,
    MissingFlash,
}

/// Encode the machine and the CPU, flash included.
pub fn save(machine: &Machine, cpu: &Core) -> Vec<u8> {
    encode(machine, cpu, true)
}

/// Encode everything except the flash contents, which change rarely and are 4 MiB.
pub fn save_volatile(machine: &Machine, cpu: &Core) -> Vec<u8> {
    encode(machine, cpu, false)
}

fn encode(machine: &Machine, cpu: &Core, with_rom: bool) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    push_u32(&mut out, VERSION);
    let layout = machine.layout();
    push_u8(&mut out, model_tag(layout.model));
    push_u8(&mut out, hardware_tag(machine.hardware()));
    push_bool(&mut out, machine.is_flash());
    push_bool(&mut out, layout.hardware_protection);
    push_u32(&mut out, layout.rom_base);
    push_u32(&mut out, machine.rom().len() as u32);
    push_u32(&mut out, machine.ram().len() as u32);
    write_cpu(&mut out, &cpu.snapshot());
    out.extend_from_slice(machine.ram());
    push_bool(&mut out, with_rom);
    if with_rom {
        out.extend_from_slice(machine.rom());
    }
    machine.write_asic(&mut out);
    out
}

/// Rebuild a machine and CPU from a state file that includes the flash.
pub fn load(bytes: &[u8]) -> Result<(Machine, Core), StateError> {
    decode(bytes, None)
}

/// Rebuild a machine and CPU from `save_volatile` and the flash contents it was running on.
pub fn load_volatile(bytes: &[u8], rom: Vec<u8>) -> Result<(Machine, Core), StateError> {
    decode(bytes, Some(rom))
}

fn decode(bytes: &[u8], outside: Option<Vec<u8>>) -> Result<(Machine, Core), StateError> {
    let mut input = bytes;
    let magic = take_bytes(&mut input, MAGIC.len())?;
    if magic != MAGIC {
        return Err(StateError::BadMagic);
    }
    if take_u32(&mut input)? != VERSION {
        return Err(StateError::BadVersion);
    }
    let model = model_from(take_u8(&mut input)?)?;
    let hardware = hardware_from(take_u8(&mut input)?)?;
    let flash = take_bool(&mut input)?;
    let protection = take_bool(&mut input)?;
    let rom_base = take_u32(&mut input)?;
    let rom_size = take_u32(&mut input)? as usize;
    let ram_size = take_u32(&mut input)? as usize;
    if ram_size == 0 || ram_size > MAX_RAM || rom_size == 0 || rom_size > MAX_ROM {
        return Err(StateError::TooLarge);
    }
    let cpu_state = read_cpu(&mut input)?;
    let ram = take_bytes(&mut input, ram_size)?.to_vec();
    let rom = if take_bool(&mut input)? {
        take_bytes(&mut input, rom_size)?.to_vec()
    } else {
        outside.ok_or(StateError::MissingFlash)?
    };
    if rom.len() != rom_size || !rom_size.is_power_of_two() || !ram_size.is_power_of_two() {
        return Err(StateError::Truncated);
    }
    let mut machine = Machine::new(layout_for(model, rom_size as u32));
    machine.install(ram, rom, rom_base, flash, hardware, protection);
    machine.read_asic(&mut input)?;
    let mut cpu = Core::new();
    cpu.restore(&cpu_state);
    Ok((machine, cpu))
}

fn layout_for(model: Model, rom_size: u32) -> Layout {
    if model == Model::Ti92 {
        let revision = if rom_size <= 1024 * 1024 {
            Ti92Revision::V1
        } else {
            Ti92Revision::V2
        };
        Layout::ti92(revision)
    } else {
        model.layout()
    }
}

fn write_cpu(out: &mut Vec<u8>, cpu: &CoreState) {
    for value in cpu.d {
        push_u32(out, value);
    }
    for value in cpu.a {
        push_u32(out, value);
    }
    push_u32(out, cpu.usp);
    push_u32(out, cpu.ssp);
    push_u16(out, cpu.sr);
    push_u32(out, cpu.pc);
    push_u16(out, cpu.ir);
    push_u16(out, cpu.irc);
    push_bool(out, cpu.stopped);
    push_bool(out, cpu.halted);
    push_u8(out, cpu.taken_level);
    push_u32(out, cpu.reset_pulses);
    push_u8(out, cpu.ipl);
}

fn read_cpu(input: &mut &[u8]) -> Result<CoreState, StateError> {
    let mut d = [0u32; 8];
    let mut a = [0u32; 8];
    for value in &mut d {
        *value = take_u32(input)?;
    }
    for value in &mut a {
        *value = take_u32(input)?;
    }
    Ok(CoreState {
        d,
        a,
        usp: take_u32(input)?,
        ssp: take_u32(input)?,
        sr: take_u16(input)?,
        pc: take_u32(input)?,
        ir: take_u16(input)?,
        irc: take_u16(input)?,
        stopped: take_bool(input)?,
        halted: take_bool(input)?,
        taken_level: take_u8(input)?,
        reset_pulses: take_u32(input)?,
        ipl: take_u8(input)?,
    })
}

pub(crate) fn model_tag(model: Model) -> u8 {
    match model {
        Model::Ti89 => 1,
        Model::Ti89t => 2,
        Model::Ti92 => 3,
        Model::Ti92p => 4,
        Model::V200 => 5,
    }
}

pub(crate) fn model_from(tag: u8) -> Result<Model, StateError> {
    match tag {
        1 => Ok(Model::Ti89),
        2 => Ok(Model::Ti89t),
        3 => Ok(Model::Ti92),
        4 => Ok(Model::Ti92p),
        5 => Ok(Model::V200),
        _ => Err(StateError::BadModel),
    }
}

pub(crate) fn hardware_tag(hardware: Hardware) -> u8 {
    match hardware {
        Hardware::Hw1 => 1,
        Hardware::Hw2 => 2,
        Hardware::Hw3 => 3,
        Hardware::Hw4 => 4,
    }
}

pub(crate) fn hardware_from(tag: u8) -> Result<Hardware, StateError> {
    match tag {
        1 => Ok(Hardware::Hw1),
        2 => Ok(Hardware::Hw2),
        3 => Ok(Hardware::Hw3),
        4 => Ok(Hardware::Hw4),
        _ => Err(StateError::BadModel),
    }
}

pub(crate) fn push_u8(out: &mut Vec<u8>, value: u8) {
    out.push(value);
}

pub(crate) fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

pub(crate) fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

pub(crate) fn push_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

pub(crate) fn push_bool(out: &mut Vec<u8>, value: bool) {
    push_u8(out, u8::from(value));
}

pub(crate) fn push_queue(out: &mut Vec<u8>, queue: &VecDeque<u8>) {
    let len = queue.len().min(MAX_QUEUE);
    push_u32(out, len as u32);
    for byte in queue.iter().take(len) {
        out.push(*byte);
    }
}

pub(crate) fn take_u8(input: &mut &[u8]) -> Result<u8, StateError> {
    let bytes = take_bytes(input, 1)?;
    Ok(bytes[0])
}

pub(crate) fn take_u16(input: &mut &[u8]) -> Result<u16, StateError> {
    let bytes = take_bytes(input, 2)?;
    Ok(u16::from_le_bytes(bytes.try_into().unwrap()))
}

pub(crate) fn take_u32(input: &mut &[u8]) -> Result<u32, StateError> {
    let bytes = take_bytes(input, 4)?;
    Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
}

pub(crate) fn take_u64(input: &mut &[u8]) -> Result<u64, StateError> {
    let bytes = take_bytes(input, 8)?;
    Ok(u64::from_le_bytes(bytes.try_into().unwrap()))
}

pub(crate) fn take_bool(input: &mut &[u8]) -> Result<bool, StateError> {
    Ok(take_u8(input)? != 0)
}

pub(crate) fn take_array<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], StateError> {
    let bytes = take_bytes(input, N)?;
    let mut array = [0u8; N];
    array.copy_from_slice(bytes);
    Ok(array)
}

pub(crate) fn take_queue(input: &mut &[u8]) -> Result<Vec<u8>, StateError> {
    let len = take_u32(input)? as usize;
    if len > MAX_QUEUE {
        return Err(StateError::TooLarge);
    }
    Ok(take_bytes(input, len)?.to_vec())
}

fn take_bytes<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8], StateError> {
    if input.len() < len {
        return Err(StateError::Truncated);
    }
    let (head, tail) = input.split_at(len);
    *input = tail;
    Ok(head)
}
