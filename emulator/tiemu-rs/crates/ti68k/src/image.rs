//! Purpose: Load a raw ROM dump or a TiEmu img v2 file and reset from its vectors.
//! Rationale: AMS starts at the SSP and PC stored after the flash marker, or at the TI-92 vectors.
//! Assumptions: Img v2 headers are the 32-bit little-endian layout from the TiEmu image document.
//! Constraints: An 8 MiB dump is truncated to 4 MiB. Upgrade files are applied later.
//! Reference: plans/20261216_185306_tiemu-rs.md

use m68k::Core;

use crate::{Hardware, Layout, Machine, Model, Ti92Revision};

const SIGNATURE: &[u8] = b"TiEmu img v2.00\0";
const MARKER: [u8; 4] = [0xcc, 0xcc, 0xcc, 0xcc];
const FOUR_MIB: usize = 4 * 1024 * 1024;
const EIGHT_MIB: usize = 8 * 1024 * 1024;

/// Why a ROM image was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageError {
    TooSmall,
    TooLarge,
    BadImage,
    NoResetVector,
}

/// A calculator whose ROM has been installed.
pub struct LoadedImage {
    pub machine: Machine,
    pub version: String,
}

/// Load a raw dump or a TiEmu img v2 file.
pub fn load(bytes: &[u8]) -> Result<LoadedImage, ImageError> {
    let parsed = if bytes.len() >= SIGNATURE.len() && &bytes[..SIGNATURE.len()] == SIGNATURE {
        parse_img(bytes)?
    } else {
        parse_raw(bytes)?
    };
    let mut layout = match parsed.model {
        Model::Ti92 => Layout::ti92(parsed.revision),
        model => model.layout(),
    };
    layout.rom_base = parsed.rom_base;
    let mut machine = Machine::new(layout);
    machine.set_flash(parsed.flash);
    machine.set_hardware(parsed.hardware);
    machine.copy_rom(&parsed.bytes);
    Ok(LoadedImage {
        machine,
        version: parsed.version,
    })
}

/// Build a bootable flash image from the OS part of an upgrade file.
///
/// Port of `ti68k_convert_tib_to_image` in `src/core/images.c`: the first 256 bytes of the OS
/// (after its 0x88-byte header) become the boot vectors, a hardware parameter block follows at
/// `0x108`, and the OS itself is installed at `0x12000`.
pub fn from_upgrade(
    os: &[u8],
    model: Model,
    hardware: Hardware,
) -> Result<LoadedImage, ImageError> {
    const SYSTEM: usize = 0x1_2000;
    const OS_HEADER: usize = 0x88;
    if os.len() < OS_HEADER + 256 {
        return Err(ImageError::TooSmall);
    }
    let id: u32 = match model {
        Model::Ti92p => 1,
        Model::Ti89 => 3,
        Model::V200 => 8,
        Model::Ti89t => 9,
        Model::Ti92 => return Err(ImageError::BadImage),
    };
    let layout = model.layout();
    let size = layout.rom_size as usize;
    if SYSTEM + os.len() > size {
        return Err(ImageError::TooLarge);
    }
    let gate = match hardware {
        Hardware::Hw1 => 1u32,
        Hardware::Hw2 => 2,
        Hardware::Hw3 => 3,
        Hardware::Hw4 => 4,
    };
    let revision = match model {
        Model::V200 | Model::Ti89t => 2,
        _ => gate - 1,
    };
    let mut rom = vec![0xff; size];
    rom[..256].copy_from_slice(&os[OS_HEADER..OS_HEADER + 256]);
    rom[0x100..0x104].copy_from_slice(&[0xfe, 0xed, 0xba, 0xbe]);
    rom[0x104..0x108].copy_from_slice(&(layout.rom_base + 0x108).to_be_bytes());
    rom[0x108..0x10a].copy_from_slice(&24u16.to_be_bytes());
    for (slot, value) in [id, revision, 1, 1, 1, gate].into_iter().enumerate() {
        let at = 0x10a + slot * 4;
        rom[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }
    rom[SYSTEM..SYSTEM + os.len()].copy_from_slice(os);
    let version = rom_version(&rom);
    let mut machine = Machine::new(layout);
    machine.set_hardware(hardware);
    machine.copy_rom(&rom);
    Ok(LoadedImage { machine, version })
}

/// Point the CPU at the image reset vectors and raise the interrupt mask.
pub fn reset_cpu(machine: &mut Machine, cpu: &mut Core) -> Result<(), ImageError> {
    let (ssp, pc) =
        reset_vectors(machine.rom(), machine.is_flash()).ok_or(ImageError::NoResetVector)?;
    cpu.reset_to(machine, ssp, pc);
    Ok(())
}

struct Parsed {
    model: Model,
    hardware: Hardware,
    revision: Ti92Revision,
    version: String,
    flash: bool,
    rom_base: u32,
    bytes: Vec<u8>,
}

fn parse_img(bytes: &[u8]) -> Result<Parsed, ImageError> {
    if bytes.len() < 0x40 {
        return Err(ImageError::BadImage);
    }
    let revision = read_le_u32(bytes, 0x10);
    let header_size = read_le_u32(bytes, 0x14) as usize;
    let size = read_le_u32(bytes, 0x20) as usize;
    let calc = bytes[0x18];
    let flash = bytes[0x1e] != 0;
    let hw = bytes[0x24];
    let rom_base = u32::from(bytes[0x25]) << 16;
    if revision != 2 || header_size < 0x40 || rom_base == 0 || !(1..=4).contains(&hw) {
        return Err(ImageError::BadImage);
    }
    if size == 0 || size > FOUR_MIB || header_size.saturating_add(size) > bytes.len() {
        return Err(ImageError::TooLarge);
    }
    let model = model_from_flag(calc).ok_or(ImageError::BadImage)?;
    let version = c_string(&bytes[0x19..0x1e]);
    Ok(Parsed {
        model,
        hardware: hardware_from_byte(hw),
        revision: ti92_revision(&version),
        version,
        flash,
        rom_base,
        bytes: bytes[header_size..header_size + size].to_vec(),
    })
}

fn parse_raw(bytes: &[u8]) -> Result<Parsed, ImageError> {
    if bytes.len() < 256 {
        return Err(ImageError::TooSmall);
    }
    if bytes.len() > FOUR_MIB && bytes.len() != EIGHT_MIB {
        return Err(ImageError::TooLarge);
    }
    let end = bytes.len().min(FOUR_MIB);
    let data = &bytes[..end];
    if data.len() <= 0x65 {
        return Err(ImageError::TooSmall);
    }
    let rom_msb = data[0x05] & 0xf0;
    let flash = data[0x65] & 0x0f == 0;
    let version = rom_version(data);
    if !flash {
        return Ok(Parsed {
            model: Model::Ti92,
            hardware: Hardware::Hw1,
            revision: ti92_revision(&version),
            version,
            flash: false,
            rom_base: u32::from(rom_msb) << 16,
            bytes: data.to_vec(),
        });
    }
    let (model, hardware) = hardware_block(data, rom_msb)?;
    Ok(Parsed {
        model,
        hardware,
        revision: ti92_revision(&version),
        version,
        flash: true,
        rom_base: u32::from(rom_msb) << 16,
        bytes: data.to_vec(),
    })
}

fn hardware_block(data: &[u8], rom_msb: u8) -> Result<(Model, Hardware), ImageError> {
    if data.len() < 0x108 {
        return Err(ImageError::TooSmall);
    }
    let addr = (read_be_u32(data, 0x104) & 0x000f_ffff) as usize;
    if addr + 2 > data.len() {
        return Err(ImageError::BadImage);
    }
    let len = read_be_u16(data, addr);
    let id = if len > 2 && addr + 6 <= data.len() {
        read_be_u32(data, addr + 2)
    } else {
        0
    };
    let id = if id == 8 && rom_msb == 0x40 {
        1
    } else if id == 9 && rom_msb == 0x20 {
        3
    } else {
        id
    };
    let model = match id {
        1 => Model::Ti92p,
        3 => Model::Ti89,
        8 => Model::V200,
        9 => Model::Ti89t,
        _ => return Err(ImageError::BadImage),
    };
    let gate = if len > 22 && addr + 26 <= data.len() {
        read_be_u32(data, addr + 22)
    } else {
        0
    };
    let hardware = if len < 24 {
        Hardware::Hw1
    } else {
        match gate as u8 {
            1 => Hardware::Hw1,
            2 => Hardware::Hw2,
            3 => Hardware::Hw3,
            4 => Hardware::Hw4,
            _ => model.default_hardware(),
        }
    };
    Ok((model, hardware))
}

fn reset_vectors(rom: &[u8], flash: bool) -> Option<(u32, u32)> {
    if !flash {
        if rom.len() < 8 {
            return None;
        }
        return Some((read_be_u32(rom, 0), read_be_u32(rom, 4)));
    }
    let mut index = 0x1_2000;
    while index + 12 <= rom.len() {
        if rom[index..index + 4] == MARKER {
            let at = index + 4;
            return Some((read_be_u32(rom, at), read_be_u32(rom, at + 4)));
        }
        index += 1;
    }
    None
}

/// Version string of the OS in a flash image, or `?.??`.
pub fn os_version(rom: &[u8]) -> String {
    rom_version(rom)
}

fn rom_version(rom: &[u8]) -> String {
    if rom.len() < 0x1_2000 + 16 {
        return "?.??".to_string();
    }
    let mut index = 0x1_2000;
    while index + 16 < rom.len() {
        if version_at(&rom[index..]) {
            return c_string(&rom[index..index + 16]);
        }
        index += 2;
    }
    "?.??".to_string()
}

fn version_at(bytes: &[u8]) -> bool {
    if bytes.len() < 13 {
        return false;
    }
    let n = is_digit;
    let a = is_alnum;
    (n(bytes[0])
        && bytes[1] == b'.'
        && n(bytes[2])
        && bytes[3] == 0
        && a(bytes[4])
        && a(bytes[5])
        && bytes[6] == b'/'
        && a(bytes[7])
        && a(bytes[8])
        && bytes[9] == b'/'
        && a(bytes[10])
        && a(bytes[11]))
        || (n(bytes[0])
            && bytes[1] == b'.'
            && n(bytes[2])
            && n(bytes[3])
            && bytes[4] == 0
            && a(bytes[5])
            && a(bytes[6])
            && bytes[7] == b'/'
            && a(bytes[8])
            && a(bytes[9])
            && bytes[10] == b'/'
            && a(bytes[11])
            && a(bytes[12]))
        || (n(bytes[0])
            && bytes[1] == b'.'
            && n(bytes[2])
            && bytes[3] == 0
            && a(bytes[4])
            && a(bytes[5])
            && a(bytes[6])
            && a(bytes[7])
            && a(bytes[8])
            && a(bytes[9])
            && a(bytes[10])
            && a(bytes[11]))
        || (n(bytes[0])
            && bytes[1] == b'.'
            && n(bytes[2])
            && a(bytes[3])
            && bytes[4] == 0
            && a(bytes[5])
            && a(bytes[6])
            && a(bytes[7])
            && a(bytes[8])
            && a(bytes[9])
            && a(bytes[10])
            && a(bytes[11]))
}

fn ti92_revision(version: &str) -> Ti92Revision {
    if version.as_bytes().first().is_some_and(u8::is_ascii_digit) && version >= "2.0" {
        Ti92Revision::V2
    } else {
        Ti92Revision::V1
    }
}

fn model_from_flag(flag: u8) -> Option<Model> {
    match flag {
        1 => Some(Model::Ti92),
        2 => Some(Model::Ti89),
        4 => Some(Model::Ti92p),
        8 => Some(Model::V200),
        16 => Some(Model::Ti89t),
        _ => None,
    }
}

fn hardware_from_byte(value: u8) -> Hardware {
    match value {
        1 => Hardware::Hw1,
        3 => Hardware::Hw3,
        4 => Hardware::Hw4,
        _ => Hardware::Hw2,
    }
}

fn is_digit(value: u8) -> bool {
    value.is_ascii_digit()
}

fn is_alnum(value: u8) -> bool {
    value.is_ascii_alphanumeric()
}

fn c_string(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn read_le_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn read_be_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes([bytes[offset], bytes[offset + 1]])
}

fn read_be_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
