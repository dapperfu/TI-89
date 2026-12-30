//! Purpose: Load a TiEmu v2 or VTi skin and map its rectangles onto calculator keys.
//! Rationale: The window draws this image and uses the rectangles for mouse clicks.
//! Assumptions: TiEmu v2 headers store 0xfeedbabe when the words are little-endian.
//! Constraints: At most 80 key rectangles. The JPEG follows the header.
//! Reference: plans/20261216_185306_tiemu-rs.md

use std::path::Path;

use ti68k::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl Rect {
    pub fn contains(self, x: u32, y: u32) -> bool {
        x >= self.left && y >= self.top && x < self.right && y < self.bottom
    }

    fn area(self) -> u32 {
        self.right.saturating_sub(self.left) * self.bottom.saturating_sub(self.top)
    }
}

pub struct Skin {
    pub name: String,
    pub author: String,
    pub calc: String,
    pub lcd_white: [u8; 3],
    pub lcd_black: [u8; 3],
    pub lcd: Rect,
    pub keys: Vec<(Rect, Key)>,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Skin {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
        Self::parse(&bytes)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() >= 16 && bytes.starts_with(b"TiEmu v2.00") {
            parse_tiemu(bytes)
        } else if bytes.len() >= 8 && bytes.starts_with(b"VTIv2.") {
            parse_vti(bytes)
        } else {
            Err("unrecognized skin".to_string())
        }
    }

    pub fn key_at(&self, x: u32, y: u32) -> Option<Key> {
        self.keys
            .iter()
            .find(|(rect, _)| rect.contains(x, y))
            .map(|(_, key)| *key)
    }
}

/// Paint a gray plane into the skin's LCD rectangle.
///
/// Contrast 16 uses the skin colors unchanged. The LCD rectangle is sampled in skin pixels.
pub fn paint_frame(skin: &Skin, plane: &[u8], width: u32, height: u32, contrast: u8) -> Vec<u8> {
    let mut rgba = skin.rgba.clone();
    let lcd_w = skin.lcd.right.saturating_sub(skin.lcd.left);
    let lcd_h = skin.lcd.bottom.saturating_sub(skin.lcd.top);
    if width == 0 || height == 0 || lcd_w == 0 || lcd_h == 0 {
        return rgba;
    }
    let Some(pixels) = (width as usize).checked_mul(height as usize) else {
        return rgba;
    };
    if plane.len() < pixels {
        return rgba;
    }
    for sy in skin.lcd.top..skin.lcd.bottom.min(skin.height) {
        for sx in skin.lcd.left..skin.lcd.right.min(skin.width) {
            let x = ((u64::from(sx - skin.lcd.left) * u64::from(width)) / u64::from(lcd_w)) as u32;
            let y = ((u64::from(sy - skin.lcd.top) * u64::from(height)) / u64::from(lcd_h)) as u32;
            let x = x.min(width - 1);
            let y = y.min(height - 1);
            let gray = plane[(y * width + x) as usize];
            let color = shade(gray, contrast, skin.lcd_white, skin.lcd_black);
            let index = ((sy * skin.width + sx) * 4) as usize;
            rgba[index] = color[0];
            rgba[index + 1] = color[1];
            rgba[index + 2] = color[2];
            rgba[index + 3] = 255;
        }
    }
    rgba
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
    swap: bool,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            swap: false,
        }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(len).ok_or("skin truncated")?;
        if end > self.bytes.len() {
            return Err("skin truncated".to_string());
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, String> {
        let raw = u32::from_le_bytes(self.take(4)?.try_into().unwrap());
        Ok(if self.swap { raw.swap_bytes() } else { raw })
    }

    fn rect(&mut self) -> Result<Rect, String> {
        Ok(Rect {
            left: self.u32()?,
            top: self.u32()?,
            right: self.u32()?,
            bottom: self.u32()?,
        })
    }

    fn text(&mut self, len: usize) -> Result<String, String> {
        let bytes = self.take(len)?;
        let end = bytes
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(bytes.len());
        Ok(String::from_utf8_lossy(&bytes[..end]).into_owned())
    }
}

fn parse_tiemu(bytes: &[u8]) -> Result<Skin, String> {
    let mut cursor = Cursor::new(bytes);
    let signature = cursor.take(16)?;
    if !signature.starts_with(b"TiEmu v2.00") {
        return Err("bad TiEmu skin".to_string());
    }
    let endian = u32::from_le_bytes(cursor.take(4)?.try_into().unwrap());
    cursor.swap = endian != 0xfeed_babe;
    let _jpeg_offset = cursor.u32()?;
    let name_len = cursor.u32()? as usize;
    let name = cursor.text(name_len)?;
    let author_len = cursor.u32()? as usize;
    let author = cursor.text(author_len)?;
    let colortype = cursor.u32()?;
    let white = cursor.u32()?;
    let black = cursor.u32()?;
    let calc = cursor.text(8)?;
    let lcd = cursor.rect()?;
    let count = cursor.u32()? as usize;
    if count > 80 {
        return Err("too many skin keys".to_string());
    }
    let mut rects = Vec::with_capacity(count);
    for _ in 0..count {
        rects.push(cursor.rect()?);
    }
    finish(
        cursor, name, author, calc, colortype, white, black, lcd, rects,
    )
}

fn parse_vti(bytes: &[u8]) -> Result<Skin, String> {
    let mut cursor = Cursor::new(bytes);
    let signature = cursor.text(8)?;
    if !signature.starts_with("VTIv2.") {
        return Err("bad VTi skin".to_string());
    }
    let name = cursor.text(64)?;
    let author = if signature.starts_with("VTIv2.5") {
        cursor.text(64)?
    } else {
        String::new()
    };
    let calc = match cursor.u32()? {
        89 => "TI-89",
        92 => "TI-92",
        94 => "TI-92+",
        _ => return Err("unknown VTi calculator".to_string()),
    };
    let colortype = cursor.u32()?;
    let white = cursor.u32()?;
    let black = cursor.u32()?;
    let lcd = cursor.rect()?;
    let mut rects = Vec::with_capacity(80);
    for _ in 0..80 {
        rects.push(cursor.rect()?);
    }
    finish(
        cursor,
        name,
        author,
        calc.to_string(),
        colortype,
        white,
        black,
        lcd,
        rects,
    )
}

#[allow(clippy::too_many_arguments)]
fn finish(
    cursor: Cursor<'_>,
    name: String,
    author: String,
    calc: String,
    _colortype: u32,
    white: u32,
    black: u32,
    lcd: Rect,
    rects: Vec<Rect>,
) -> Result<Skin, String> {
    let order = key_order(&calc);
    let keys = rects
        .into_iter()
        .enumerate()
        .filter_map(|(index, rect)| {
            let key = *order.get(index)?;
            (rect.area() > 0).then_some((rect, key))
        })
        .collect();
    let lcd_white = rgb(white);
    let lcd_black = rgb(black);
    let jpeg = &cursor.bytes[cursor.pos..];
    let image = image::load_from_memory(jpeg)
        .map_err(|err| err.to_string())?
        .to_rgba8();
    let (width, height) = image.dimensions();
    Ok(Skin {
        name,
        author,
        calc,
        lcd_white,
        lcd_black,
        lcd,
        keys,
        width,
        height,
        rgba: image.into_raw(),
    })
}

/// Map one gray level through the contrast setting onto the skin's light and dark colors.
///
/// Contrast 16 keeps the full ramp. A lower contrast pulls the light color toward the dark
/// color, and a higher contrast pulls the dark color toward the light color.
pub fn shade(gray: u8, contrast: u8, white: [u8; 3], black: [u8; 3]) -> [u8; 3] {
    let mut light = white.map(i32::from);
    let mut dark = black.map(i32::from);
    let contrast = i32::from(contrast.min(31));
    if contrast < 16 {
        let span = 16 - contrast;
        for channel in 0..3 {
            light[channel] -= (light[channel] - dark[channel]) * span / 16;
        }
    } else if contrast > 16 {
        let span = contrast - 16;
        for channel in 0..3 {
            dark[channel] -= (dark[channel] - light[channel]) * span / 16;
        }
    }
    let level = i32::from(gray);
    let mut out = [0u8; 3];
    for channel in 0..3 {
        let mixed = light[channel] + (dark[channel] - light[channel]) * level / 255;
        out[channel] = u8::try_from(mixed.clamp(0, 255)).unwrap_or(0);
    }
    out
}

fn rgb(value: u32) -> [u8; 3] {
    [(value >> 16) as u8, (value >> 8) as u8, value as u8]
}

fn key_order(calc: &str) -> &'static [Key] {
    if calc.starts_with("TI-89") {
        &KEY_89
    } else {
        &KEY_92
    }
}

const KEY_89: [Key; 50] = [
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::Second,
    Key::Shift,
    Key::Escape,
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::Diamond,
    Key::Alpha,
    Key::Apps,
    Key::Home,
    Key::Mode,
    Key::Catalog,
    Key::Backspace,
    Key::Clear,
    Key::X,
    Key::Y,
    Key::Z,
    Key::T,
    Key::Power,
    Key::Equals,
    Key::LParen,
    Key::RParen,
    Key::Comma,
    Key::Divide,
    Key::Pipe,
    Key::D7,
    Key::D8,
    Key::D9,
    Key::Multiply,
    Key::Ee,
    Key::D4,
    Key::D5,
    Key::D6,
    Key::Minus,
    Key::Store,
    Key::D1,
    Key::D2,
    Key::D3,
    Key::Plus,
    Key::On,
    Key::D0,
    Key::Period,
    Key::Negate,
    Key::Enter1,
];

const KEY_92: [Key; 80] = [
    Key::Hand,
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::Q,
    Key::W,
    Key::E,
    Key::R,
    Key::T,
    Key::Y,
    Key::U,
    Key::I,
    Key::O,
    Key::P,
    Key::A,
    Key::S,
    Key::D,
    Key::F,
    Key::G,
    Key::H,
    Key::J,
    Key::K,
    Key::L,
    Key::Z,
    Key::X,
    Key::C,
    Key::V,
    Key::B,
    Key::N,
    Key::M,
    Key::Theta,
    Key::Shift,
    Key::On,
    Key::Diamond,
    Key::Second,
    Key::Store,
    Key::Space,
    Key::Equals,
    Key::Backspace,
    Key::Enter1,
    Key::Second,
    Key::Escape,
    Key::Mode,
    Key::Clear,
    Key::Ln,
    Key::Apps,
    Key::Enter2,
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::Sin,
    Key::Cos,
    Key::Tan,
    Key::Power,
    Key::LParen,
    Key::RParen,
    Key::Comma,
    Key::Divide,
    Key::D7,
    Key::D8,
    Key::D9,
    Key::Multiply,
    Key::D4,
    Key::D5,
    Key::D6,
    Key::Minus,
    Key::D1,
    Key::D2,
    Key::D3,
    Key::Plus,
    Key::D0,
    Key::Period,
    Key::Negate,
    Key::Enter1,
];

#[cfg(test)]
mod tests {
    use super::{paint_frame, shade, Rect, Skin};
    use ti68k::Key;

    #[test]
    fn a_set_pixel_uses_the_dark_color() {
        let skin = Skin {
            name: String::new(),
            author: String::new(),
            calc: "TI-89".to_string(),
            lcd_white: [1, 2, 3],
            lcd_black: [4, 5, 6],
            lcd: Rect {
                left: 1,
                top: 1,
                right: 5,
                bottom: 3,
            },
            keys: vec![(
                Rect {
                    left: 0,
                    top: 0,
                    right: 2,
                    bottom: 2,
                },
                Key::On,
            )],
            width: 8,
            height: 4,
            rgba: vec![0; 8 * 4 * 4],
        };
        let painted = paint_frame(&skin, &[0, 255, 0, 0], 2, 2, 16);
        assert_eq!(&painted[(8 + 1) * 4..][..3], &[1, 2, 3]);
        assert_eq!(&painted[(8 + 3) * 4..][..3], &[4, 5, 6]);
        assert_eq!(skin.key_at(0, 0), Some(Key::On));
        assert_eq!(skin.key_at(3, 3), None);
    }

    #[test]
    fn contrast_zero_crushes_the_light_color() {
        assert_eq!(shade(0, 16, [10, 20, 30], [40, 50, 60]), [10, 20, 30]);
        assert_eq!(shade(255, 16, [10, 20, 30], [40, 50, 60]), [40, 50, 60]);
        assert_eq!(shade(0, 0, [100, 0, 0], [0, 0, 0]), [0, 0, 0]);
        assert_eq!(shade(255, 0, [100, 0, 0], [0, 0, 0]), [0, 0, 0]);
    }

    #[test]
    fn ti89_skin_has_an_lcd_and_a_jpeg() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skins/ti89.skn");
        let skin = Skin::load(&path).unwrap();
        assert!(skin.calc.starts_with("TI-89"));
        assert!(skin.width > 0 && skin.height > 0);
        assert!(skin.rgba.len() >= (skin.width * skin.height * 4) as usize);
        assert!(skin.lcd.right > skin.lcd.left);
        assert!(!skin.keys.is_empty());
    }
}
