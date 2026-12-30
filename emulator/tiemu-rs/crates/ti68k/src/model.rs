//! Purpose: Record the memory size, ROM window, and clock of each TI-68k model.
//! Rationale: The five address decoders differ only by these sizes and windows.
//! Assumptions: A TI-92 v1 image is 1 MiB at $200000 and a v2 image is 2 MiB at $400000.
//! Constraints: Sizes are powers of two so ghosting is an address mask.
//! Reference: plans/20261216_185306_tiemu-rs.md

/// Calculator model selected by the loaded ROM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Ti89,
    Ti89t,
    Ti92,
    Ti92p,
    V200,
}

/// TI-92 ROM generation. v2 matches a TI-92+ in size and uses the external ROM window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ti92Revision {
    V1,
    V2,
}

/// ASIC generation. It selects the CPU clock and the timer interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hardware {
    Hw1,
    Hw2,
    Hw3,
    Hw4,
}

/// Clock figures for one 30 ms engine slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clocks {
    pub cpu_hz: u32,
    pub cycles_per_slice: u32,
    pub asic_period: u32,
}

/// Screen and memory sizes for one model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub model: Model,
    pub ram_size: u32,
    pub rom_size: u32,
    pub rom_base: u32,
    pub lcd_width: u16,
    pub lcd_height: u16,
    pub io2_size: u32,
    pub io3_size: u32,
    pub hardware_protection: bool,
}

impl Model {
    /// Usual ASIC for a model. A Titanium ROM may instead be hardware 4.
    pub fn default_hardware(self) -> Hardware {
        match self {
            Model::Ti92 => Hardware::Hw1,
            Model::Ti89t => Hardware::Hw3,
            Model::Ti89 | Model::Ti92p | Model::V200 => Hardware::Hw2,
        }
    }

    /// Memory map for every model except the TI-92, which has two ROM sizes.
    pub fn layout(self) -> Layout {
        match self {
            Model::Ti92 => Layout::ti92(Ti92Revision::V1),
            Model::Ti89 => Layout {
                model: Model::Ti89,
                ram_size: 256 * 1024,
                rom_size: 2 * 1024 * 1024,
                rom_base: 0x20_0000,
                lcd_width: 160,
                lcd_height: 100,
                io2_size: 32,
                io3_size: 0,
                hardware_protection: true,
            },
            Model::Ti92p => Layout {
                model: Model::Ti92p,
                ram_size: 256 * 1024,
                rom_size: 2 * 1024 * 1024,
                rom_base: 0x40_0000,
                lcd_width: 240,
                lcd_height: 128,
                io2_size: 32,
                io3_size: 0,
                hardware_protection: true,
            },
            Model::V200 => Layout {
                model: Model::V200,
                ram_size: 256 * 1024,
                rom_size: 4 * 1024 * 1024,
                rom_base: 0x20_0000,
                lcd_width: 240,
                lcd_height: 128,
                io2_size: 32,
                io3_size: 0,
                hardware_protection: true,
            },
            Model::Ti89t => Layout {
                model: Model::Ti89t,
                ram_size: 256 * 1024,
                rom_size: 4 * 1024 * 1024,
                rom_base: 0x80_0000,
                lcd_width: 160,
                lcd_height: 100,
                io2_size: 256,
                io3_size: 256,
                hardware_protection: true,
            },
        }
    }
}

impl Layout {
    /// TI-92 v1 is 128 KiB RAM and 1 MiB ROM. v2 is 256 KiB and 2 MiB.
    pub fn ti92(revision: Ti92Revision) -> Self {
        match revision {
            Ti92Revision::V1 => Self {
                model: Model::Ti92,
                ram_size: 128 * 1024,
                rom_size: 1024 * 1024,
                rom_base: 0x20_0000,
                lcd_width: 240,
                lcd_height: 128,
                io2_size: 0,
                io3_size: 0,
                hardware_protection: false,
            },
            Ti92Revision::V2 => Self {
                model: Model::Ti92,
                ram_size: 256 * 1024,
                rom_size: 2 * 1024 * 1024,
                rom_base: 0x40_0000,
                lcd_width: 240,
                lcd_height: 128,
                io2_size: 0,
                io3_size: 0,
                hardware_protection: false,
            },
        }
    }
}

impl Hardware {
    pub fn clocks(self) -> Clocks {
        match self {
            Hardware::Hw1 => Clocks {
                cpu_hz: 10_000_000,
                cycles_per_slice: 300_000,
                asic_period: 427,
            },
            Hardware::Hw2 | Hardware::Hw3 => Clocks {
                cpu_hz: 12_000_000,
                cycles_per_slice: 360_000,
                asic_period: 732,
            },
            Hardware::Hw4 => Clocks {
                cpu_hz: 16_000_000,
                cycles_per_slice: 480_000,
                asic_period: 977,
            },
        }
    }
}
