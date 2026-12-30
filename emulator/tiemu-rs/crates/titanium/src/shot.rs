//! Pictures of the calculator: LCD textures, PNG screenshots, and GIF recordings.

use crate::emu::{LCD_H, LCD_W};
use crate::skin::Skin;
use serde::{Deserialize, Serialize};

/// Where the 160×100 glass sits in the Titanium skin, at exactly two skin pixels per dot.
///
/// The skin file marks a 316×200 rectangle, which would make some columns narrower than others. The
/// artwork leaves room to widen it by two pixels on each side.
pub const GLASS: [u32; 4] = [61, 94, 320, 200];

/// The whole pane in the skin. Its border takes the colour of a clear dot, whatever the palette.
pub const PANE: [u32; 4] = [56, 87, 331, 214];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Palette {
    Lcd,
    Paper,
    Night,
    Amber,
}

impl Palette {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Lcd, "LCD green"),
        (Self::Paper, "Black on white"),
        (Self::Night, "White on black"),
        (Self::Amber, "Amber"),
    ];

    /// Colours of a clear dot and a dark dot.
    pub fn colors(self, skin: &Skin) -> ([u8; 3], [u8; 3]) {
        match self {
            Self::Lcd => (skin.lcd_white, skin.lcd_black),
            Self::Paper => ([255; 3], [0; 3]),
            Self::Night => ([12, 14, 16], [236, 240, 236]),
            Self::Amber => ([38, 22, 4], [255, 178, 56]),
        }
    }
}

pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

fn mix(from: [u8; 3], to: [u8; 3], level: u32) -> [u8; 3] {
    std::array::from_fn(|i| {
        ((u32::from(from[i]) * (255 - level) + u32::from(to[i]) * level + 127) / 255) as u8
    })
}

/// How dots become pixels, on the display and in screenshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look {
    /// Corners and diagonals are rounded; strokes stay solid and their edges crisp.
    Smooth,
    /// Separate dots with thin gaps and the faint shadow they cast on the reflector.
    Glass,
    /// Every dot is a plain square.
    Square,
}

impl Look {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Smooth, "Smooth edges"),
        (Self::Glass, "LCD dots"),
        (Self::Square, "Square dots"),
    ];
}

/// For each output pixel along one axis: the dots either side of its centre, and how far between.
fn axis(pixels: usize, dots: usize, shift: f32) -> Vec<(usize, usize, f32)> {
    let step = dots as f32 / pixels as f32;
    (0..pixels)
        .map(|i| {
            let at = (i as f32 + 0.5) * step - 0.5 - shift;
            let low = at.floor();
            let clamp = |v: f32| v.clamp(0.0, dots as f32 - 1.0) as usize;
            (clamp(low), clamp(low + 1.0), at - low)
        })
        .collect()
}

/// Darkness of every pixel in a `width`×`height` picture of the LCD.
///
/// Each look is evaluated at the output size, so nothing is resampled and any size stays crisp.
pub fn levels(frame: &[u8], width: usize, height: usize, look: Look) -> Vec<u8> {
    let scale = (width as f32 / LCD_W as f32).min(height as f32 / LCD_H as f32);
    match look {
        Look::Smooth => smooth(frame, width, height, scale),
        Look::Glass => glass(frame, width, height, scale),
        Look::Square => square(frame, width, height),
    }
}

fn square(frame: &[u8], width: usize, height: usize) -> Vec<u8> {
    // Between two dots, only the pixel that straddles their border is a blend.
    let sharpen = |mut line: Vec<(usize, usize, f32)>, dots: usize| {
        let scale = line.len() as f32 / dots as f32;
        line.iter_mut().for_each(|(_, _, t)| *t = ((*t - 0.5) * scale + 0.5).clamp(0.0, 1.0));
        line
    };
    let xs = sharpen(axis(width, LCD_W, 0.0), LCD_W);
    let ys = sharpen(axis(height, LCD_H, 0.0), LCD_H);
    sample(frame, &xs, &ys, |c, x, y, _| bilinear(c.map(f32::from), x, y) + 0.5)
}

/// Visit every pixel with its four surrounding dots. Where those agree there is nothing to compute.
fn sample(
    frame: &[u8],
    xs: &[(usize, usize, f32)],
    ys: &[(usize, usize, f32)],
    shade: impl Fn([u8; 4], f32, f32, [usize; 2]) -> f32,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(xs.len() * ys.len());
    for &(y0, y1, ty) in ys {
        let (top, bottom) = (&frame[y0 * LCD_W..][..LCD_W], &frame[y1 * LCD_W..][..LCD_W]);
        for &(x0, x1, tx) in xs {
            let c = [top[x0], top[x1], bottom[x0], bottom[x1]];
            let same = c[0] == c[1] && c[1] == c[2] && c[2] == c[3];
            out.push(if same { c[0] } else { shade(c, tx, ty, [x0, y0]) as u8 });
        }
    }
    out
}

fn bilinear(c: [f32; 4], x: f32, y: f32) -> f32 {
    let top = c[0] + (c[1] - c[0]) * x;
    let bottom = c[2] + (c[3] - c[2]) * x;
    top + (bottom - top) * y
}

/// Interpolate, then cut halfway: straight edges stay where they are and staircases become slopes.
///
/// Where two dots touch only at a corner, halfway says nothing about which pair belongs together.
/// Text is thinner than its background, so the colour that is rarer nearby gets the connection.
/// That treats dark on light and inverted text alike.
fn smooth(frame: &[u8], width: usize, height: usize, scale: f32) -> Vec<u8> {
    // Turning only near the borders keeps corners tight, so one-dot holes and gaps stay open.
    const TIGHT: f32 = 1.2;
    let steep = scale / (1.2 * TIGHT); // The edge fades over about one output pixel.
    let tight = |pixels, dots| {
        let mut line = axis(pixels, dots, 0.0);
        line.iter_mut().for_each(|(_, _, t)| *t = ((*t - 0.5) * TIGHT + 0.5).clamp(0.0, 1.0));
        line
    };
    let (xs, ys) = (tight(width, LCD_W), tight(height, LCD_H));
    let rarer = |level: u8, [x, y]: [usize; 2]| {
        let (xs, ys) = (x.saturating_sub(5)..(x + 7).min(LCD_W), y.saturating_sub(4)..(y + 6).min(LCD_H));
        let all = xs.len() * ys.len();
        let dark: usize =
            ys.map(|y| frame[y * LCD_W..][xs.clone()].iter().filter(|v| **v >= level).count()).sum();
        dark * 2 <= all
    };
    sample(frame, &xs, &ys, |c, x, y, at| {
        // Cut once per gray level, so grays keep their value and their own smooth outline.
        let mut order = c;
        order.sort_unstable();
        let mut level = f32::from(order[0]);
        for pair in order.windows(2) {
            if pair[0] != pair[1] {
                let on = c.map(|v| v >= pair[1]);
                let mut height = bilinear(on.map(|v| if v { 1.0 } else { 0.0 }), x, y);
                if on[0] == on[3] && on[1] == on[2] && on[0] != on[1] {
                    // Zero along the sides, so neighbouring squares still meet.
                    let bump = 5.6 * x * (1.0 - x) * y * (1.0 - y);
                    height += if rarer(pair[1], at) { bump } else { -bump };
                }
                let cover = ((height - 0.5) * steep + 0.5).clamp(0.0, 1.0);
                level += f32::from(pair[1] - pair[0]) * cover;
            }
        }
        level + 0.5
    })
}

fn glass(frame: &[u8], width: usize, height: usize, scale: f32) -> Vec<u8> {
    // Gaps thinner than a pixel would only turn into uneven stripes, so they fade in with size.
    let detail = ((scale - 2.0) / 2.0).clamp(0.0, 1.0);
    let half = 0.5 - 0.07 * detail;
    let cover = |pixels: usize, dots: usize| -> Vec<(usize, f32)> {
        let step = dots as f32 / pixels as f32;
        (0..pixels)
            .map(|i| {
                let at = (i as f32 + 0.5) * step;
                let edge = half - (at.fract() - 0.5).abs();
                let cover = if detail > 0.0 { (edge * scale + 0.5).clamp(0.0, 1.0) } else { 1.0 };
                ((at as usize).min(dots - 1), cover)
            })
            .collect()
    };
    let (xs, ys) = (cover(width, LCD_W), cover(height, LCD_H));
    let shadow = sample(
        frame,
        &axis(width, LCD_W, 0.25),
        &axis(height, LCD_H, 0.35),
        |c, x, y, _| bilinear(c.map(f32::from), x, y),
    );
    let mut out = shadow;
    for (line, (row, cy)) in out.chunks_exact_mut(width).zip(ys) {
        for (px, (col, cx)) in line.iter_mut().zip(&xs) {
            let dot = f32::from(frame[row * LCD_W + col]) * cx * cy;
            let shade = f32::from(*px) * 0.22 * detail;
            *px = (dot + shade * (1.0 - dot / 255.0) + 0.5) as u8;
        }
    }
    out
}

/// The LCD at any size.
pub fn lcd_sized(
    frame: &[u8],
    [width, height]: [usize; 2],
    look: Look,
    light: [u8; 3],
    dark: [u8; 3],
    clear: bool,
) -> Picture {
    let colors: Vec<[u8; 4]> = (0..=255u8)
        .map(|level| {
            let [r, g, b] = if clear { dark } else { mix(light, dark, level.into()) };
            [r, g, b, if clear { level } else { 255 }]
        })
        .collect();
    let rgba = levels(frame, width, height, look).into_iter().flat_map(|v| colors[v as usize]).collect();
    Picture { width, height, rgba }
}

/// The LCD at `scale` pixels per dot.
pub fn lcd(frame: &[u8], scale: usize, look: Look, light: [u8; 3], dark: [u8; 3], clear: bool) -> Picture {
    lcd_sized(frame, [LCD_W * scale, LCD_H * scale], look, light, dark, clear)
}

/// The whole calculator. The LCD is drawn at full size, not resampled.
pub fn calculator(
    skin: &Skin,
    frame: &[u8],
    scale: usize,
    look: Look,
    light: [u8; 3],
    dark: [u8; 3],
) -> Picture {
    let k = scale as u32;
    let body = image::RgbaImage::from_raw(skin.width, skin.height, skin.rgba.clone())
        .expect("skin dimensions match its pixels");
    let mut body = if k == 1 {
        body
    } else {
        let filter = image::imageops::FilterType::CatmullRom;
        image::imageops::resize(&body, skin.width * k, skin.height * k, filter)
    };
    let [x, y, w, h] = PANE.map(|v| v * k);
    let fill = image::Rgba([light[0], light[1], light[2], 255]);
    for py in y..y + h {
        for px in x..x + w {
            body.put_pixel(px, py, fill);
        }
    }
    let glass = lcd(frame, 2 * scale, look, light, dark, false);
    let glass = image::RgbaImage::from_raw(glass.width as u32, glass.height as u32, glass.rgba)
        .expect("LCD dimensions match its pixels");
    image::imageops::replace(&mut body, &glass, (GLASS[0] * k).into(), (GLASS[1] * k).into());
    Picture {
        width: body.width() as usize,
        height: body.height() as usize,
        rgba: body.into_raw(),
    }
}

pub fn png(picture: &Picture) -> Vec<u8> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(
            &picture.rgba,
            picture.width as u32,
            picture.height as u32,
            image::ExtendedColorType::Rgba8,
        )
        .expect("writing to memory cannot fail");
    out
}

/// LCD frames with their durations, merged while the picture stands still.
#[derive(Default)]
pub struct Recorder {
    frames: Vec<(Vec<u8>, f64)>,
    pub seconds: f64,
}

impl Recorder {
    pub const LIMIT: f64 = 60.0;
    const TICK: f64 = 0.05;

    pub fn add(&mut self, frame: &[u8], dt: f64) {
        self.seconds += dt;
        match self.frames.last_mut() {
            // Browsers clamp frames shorter than 20 ms, so hold each for at least 50.
            Some((last, held)) if last == frame || *held < Self::TICK => *held += dt,
            _ => self.frames.push((frame.to_vec(), dt)),
        }
    }

    pub fn full(&self) -> bool {
        self.seconds >= Self::LIMIT
    }

    pub fn finish(&self, scale: usize, look: Look, light: [u8; 3], dark: [u8; 3]) -> Vec<u8> {
        let shades: Vec<u8> = (0..16).flat_map(|i| mix(light, dark, i * 17)).collect();
        let (w, h) = (LCD_W * scale, LCD_H * scale);
        let mut out = Vec::new();
        let mut encoder = gif::Encoder::new(&mut out, w as u16, h as u16, &shades)
            .expect("writing to memory cannot fail");
        let _ = encoder.set_repeat(gif::Repeat::Infinite);
        for (frame, seconds) in &self.frames {
            let mut pixels = levels(frame, w, h, look);
            pixels.iter_mut().for_each(|v| *v = ((u16::from(*v) + 8) / 17) as u8);
            let mut image = gif::Frame::from_indexed_pixels(w as u16, h as u16, pixels, None);
            image.delay = (seconds * 100.0).round().clamp(2.0, 6000.0) as u16;
            let _ = encoder.write_frame(&image);
        }
        drop(encoder);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> Vec<u8> {
        let mut f = vec![0; LCD_W * LCD_H];
        f[0] = 255;
        f[LCD_W * LCD_H - 1] = 255;
        f
    }

    #[test]
    fn every_dot_is_an_exact_square() {
        let p = lcd(&frame(), 8, Look::Square, [255; 3], [0; 3], false);
        assert_eq!((p.width, p.height), (1280, 800));
        let dark = p.rgba.chunks_exact(4).filter(|px| px[0] == 0).count();
        let light = p.rgba.chunks_exact(4).filter(|px| px[0] == 255).count();
        assert_eq!((dark, light), (2 * 64, 1280 * 800 - 2 * 64));
        let back = image::load_from_memory(&png(&p)).unwrap().to_rgba8();
        assert_eq!(back.into_raw(), p.rgba);
    }

    #[test]
    fn the_whole_calculator_keeps_the_lcd_exact() {
        let skin = Skin::parse(crate::SKIN).unwrap();
        let p = calculator(&skin, &frame(), 2, Look::Square, [255; 3], [0; 3]);
        assert_eq!((p.width, p.height), (880, 1968));
        let at = |x: usize, y: usize| p.rgba[(y * p.width + x) * 4];
        let (x, y) = (GLASS[0] as usize * 2, GLASS[1] as usize * 2);
        assert_eq!((at(x, y), at(x + 3, y + 3), at(x + 4, y)), (0, 0, 255));
        assert_eq!(at(x + 639, y + 399), 0);
        // The border of the pane matches a clear dot.
        assert_eq!((at(x - 1, y), at(x + 640, y)), (255, 255));
    }

    #[test]
    fn a_recording_merges_still_frames() {
        let mut r = Recorder::default();
        for _ in 0..30 {
            r.add(&vec![0; LCD_W * LCD_H], 1.0 / 60.0);
        }
        for _ in 0..30 {
            r.add(&frame(), 1.0 / 60.0);
        }
        let bytes = r.finish(2, Look::Smooth, [255; 3], [0; 3]);
        assert!(bytes.starts_with(b"GIF89a"));
        assert_eq!(r.frames.len(), 2);
    }

    fn at(levels: &[u8], scale: usize, x: f32, y: f32) -> u8 {
        levels[(y * scale as f32) as usize * LCD_W * scale + (x * scale as f32) as usize]
    }

    /// Whatever the look, the middle of each dot shows that dot's own level.
    #[test]
    fn no_look_changes_what_is_displayed() {
        let mut seed = 1u32;
        let noise: Vec<u8> = (0..LCD_W * LCD_H)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                [0, 85, 170, 255][(seed >> 24) as usize % 4]
            })
            .collect();
        for look in [Look::Smooth, Look::Square] {
            for scale in [3, 5, 8, 16] {
                let out = levels(&noise, LCD_W * scale, LCD_H * scale, look);
                for (i, v) in noise.iter().enumerate() {
                    let (x, y) = ((i % LCD_W) as f32 + 0.5, (i / LCD_W) as f32 + 0.5);
                    let got = at(&out, scale, x, y);
                    assert!(got.abs_diff(*v) <= 2, "{look:?} {scale}x dot {i}: {got} for {v}");
                }
            }
        }
        // The shadow may tint a clear dot, but never enough to read it as a dark one.
        let bits: Vec<u8> = noise.iter().map(|v| if *v > 127 { 255 } else { 0 }).collect();
        let out = levels(&bits, LCD_W * 8, LCD_H * 8, Look::Glass);
        for (i, v) in bits.iter().enumerate() {
            let got = at(&out, 8, (i % LCD_W) as f32 + 0.5, (i / LCD_W) as f32 + 0.5);
            assert!(got.abs_diff(*v) < 64, "dot {i}: {got} for {v}");
        }
    }

    #[test]
    fn smoothing_joins_diagonals_and_rounds_corners() {
        let mut f = vec![0; LCD_W * LCD_H];
        for i in 10..20 {
            f[i * LCD_W + i] = 255;
        }
        f[50 * LCD_W + 50] = 255;
        let out = levels(&f, LCD_W * 16, LCD_H * 16, Look::Smooth);
        assert!(at(&out, 16, 15.0, 15.0) > 200, "the diagonal is one stroke");
        assert!(at(&out, 16, 50.1, 50.1) < 60, "a lone dot has no corners");
        // Inverted text gets the same shapes.
        let inverse: Vec<u8> = f.iter().map(|v| 255 - v).collect();
        let inverse = levels(&inverse, LCD_W * 16, LCD_H * 16, Look::Smooth);
        assert!(out.iter().zip(&inverse).all(|(a, b)| a.abs_diff(255 - b) <= 1));
        let square = levels(&f, LCD_W * 16, LCD_H * 16, Look::Square);
        assert_eq!(at(&square, 16, 50.1, 50.1), 255);
    }
}
