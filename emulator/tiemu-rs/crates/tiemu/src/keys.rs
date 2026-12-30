//! Purpose: Bind PC key names from a TiEmu .map file to one or two calculator keys.
//! Rationale: A letter on the TI-89 is an alpha chord, so one PC key can press two keys.
//! Assumptions: Names match the PCKEY_ and TIKEY_ spellings in the shipped map files.
//! Constraints: A chord is the two names on one line. Unknown names are ignored.
//! Reference: plans/20261216_185306_tiemu-rs.md

use std::collections::HashMap;

use eframe::egui;
use ti68k::Key;

#[derive(Clone, Debug, Default)]
pub struct KeyMap {
    bindings: HashMap<String, Vec<Key>>,
}

impl KeyMap {
    pub fn parse(text: &str) -> Self {
        let mut bindings = HashMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((pc, ti)) = line.split_once(':') else {
                continue;
            };
            let pc = pc.trim().strip_prefix("PCKEY_").unwrap_or(pc.trim());
            let keys: Vec<Key> = ti
                .split(',')
                .filter_map(|name| calculator_key(name.trim()))
                .collect();
            if !keys.is_empty() {
                bindings.insert(pc.to_string(), keys);
            }
        }
        Self { bindings }
    }

    pub fn keys(&self, pc: &str) -> &[Key] {
        self.bindings.get(pc).map(Vec::as_slice).unwrap_or(&[])
    }
}

pub fn pc_name(key: egui::Key) -> Option<&'static str> {
    Some(match key {
        egui::Key::A => "A",
        egui::Key::B => "B",
        egui::Key::C => "C",
        egui::Key::D => "D",
        egui::Key::E => "E",
        egui::Key::F => "F",
        egui::Key::G => "G",
        egui::Key::H => "H",
        egui::Key::I => "I",
        egui::Key::J => "J",
        egui::Key::K => "K",
        egui::Key::L => "L",
        egui::Key::M => "M",
        egui::Key::N => "N",
        egui::Key::O => "O",
        egui::Key::P => "P",
        egui::Key::Q => "Q",
        egui::Key::R => "R",
        egui::Key::S => "S",
        egui::Key::T => "T",
        egui::Key::U => "U",
        egui::Key::V => "V",
        egui::Key::W => "W",
        egui::Key::X => "X",
        egui::Key::Y => "Y",
        egui::Key::Z => "Z",
        egui::Key::Num0 => "0",
        egui::Key::Num1 => "1",
        egui::Key::Num2 => "2",
        egui::Key::Num3 => "3",
        egui::Key::Num4 => "4",
        egui::Key::Num5 => "5",
        egui::Key::Num6 => "6",
        egui::Key::Num7 => "7",
        egui::Key::Num8 => "8",
        egui::Key::Num9 => "9",
        egui::Key::ArrowUp => "UP",
        egui::Key::ArrowDown => "DOWN",
        egui::Key::ArrowLeft => "LEFT",
        egui::Key::ArrowRight => "RIGHT",
        egui::Key::F1 => "F1",
        egui::Key::F2 => "F2",
        egui::Key::F3 => "F3",
        egui::Key::F4 => "F4",
        egui::Key::F5 => "F5",
        egui::Key::F6 => "F6",
        egui::Key::F7 => "F7",
        egui::Key::F8 => "F8",
        egui::Key::F9 => "F9",
        egui::Key::Enter => "RETURN",
        egui::Key::Escape => "ESCAPE",
        egui::Key::Backspace => "BACK",
        egui::Key::Space => "SPACE",
        egui::Key::Tab => "TAB",
        egui::Key::Delete => "DELETE",
        egui::Key::Insert => "INSERT",
        egui::Key::Home => "HOME",
        egui::Key::End => "END",
        egui::Key::PageUp => "PRIOR",
        egui::Key::PageDown => "NEXT",
        egui::Key::Minus => "OEM_MINUS",
        egui::Key::Plus => "ADD",
        egui::Key::Equals => "OEM_PLUS",
        egui::Key::Comma => "OEM_COMMA",
        egui::Key::Period => "OEM_PERIOD",
        egui::Key::Slash => "OEM_2",
        egui::Key::OpenBracket => "OEM_4",
        egui::Key::CloseBracket => "OEM_6",
        egui::Key::Backtick => "OEM_3",
        egui::Key::Backslash => "OEM_5",
        egui::Key::ShiftLeft => "SHIFT_L",
        egui::Key::ShiftRight => "SHIFT_R",
        egui::Key::ControlLeft => "CONTROL_L",
        egui::Key::ControlRight => "CONTROL_R",
        egui::Key::Menu => "MENU",
        egui::Key::CapsLock => "CAPITAL",
        _ => return None,
    })
}

fn calculator_key(name: &str) -> Option<Key> {
    let name = name.strip_prefix("TIKEY_").unwrap_or(name);
    Some(match name {
        "DOWN" => Key::Down,
        "RIGHT" => Key::Right,
        "UP" => Key::Up,
        "LEFT" => Key::Left,
        "HAND" => Key::Hand,
        "SHIFT" => Key::Shift,
        "DIAMOND" => Key::Diamond,
        "2ND" => Key::Second,
        "3" => Key::D3,
        "2" => Key::D2,
        "1" => Key::D1,
        "F8" => Key::F8,
        "W" => Key::W,
        "S" => Key::S,
        "Z" => Key::Z,
        "6" => Key::D6,
        "5" => Key::D5,
        "4" => Key::D4,
        "F3" => Key::F3,
        "E" => Key::E,
        "D" => Key::D,
        "X" => Key::X,
        "9" => Key::D9,
        "8" => Key::D8,
        "7" => Key::D7,
        "F7" => Key::F7,
        "R" => Key::R,
        "F" => Key::F,
        "C" => Key::C,
        "STORE" => Key::Store,
        "COMMA" => Key::Comma,
        "PARIGHT" => Key::RParen,
        "PALEFT" => Key::LParen,
        "F2" => Key::F2,
        "T" => Key::T,
        "G" => Key::G,
        "V" => Key::V,
        "SPACE" => Key::Space,
        "TAN" => Key::Tan,
        "COS" => Key::Cos,
        "SIN" => Key::Sin,
        "F6" => Key::F6,
        "Y" => Key::Y,
        "H" => Key::H,
        "B" => Key::B,
        "DIVIDE" => Key::Divide,
        "P" => Key::P,
        "ENTER2" => Key::Enter2,
        "LN" => Key::Ln,
        "F1" => Key::F1,
        "U" => Key::U,
        "J" => Key::J,
        "N" => Key::N,
        "POWER" => Key::Power,
        "MULTIPLY" => Key::Multiply,
        "APPS" => Key::Apps,
        "CLEAR" => Key::Clear,
        "F5" => Key::F5,
        "I" => Key::I,
        "K" => Key::K,
        "M" => Key::M,
        "EQUALS" => Key::Equals,
        "NU" => Key::Nu,
        "ESCAPE" => Key::Escape,
        "MODE" => Key::Mode,
        "PLUS" => Key::Plus,
        "O" => Key::O,
        "L" => Key::L,
        "THETA" => Key::Theta,
        "BACKSPACE" => Key::Backspace,
        "NEGATE" => Key::Negate,
        "PERIOD" => Key::Period,
        "0" => Key::D0,
        "F4" => Key::F4,
        "Q" => Key::Q,
        "A" => Key::A,
        "ENTER1" => Key::Enter1,
        "MINUS" => Key::Minus,
        "ON" => Key::On,
        "ALPHA" => Key::Alpha,
        "EE" => Key::Ee,
        "CATALOG" => Key::Catalog,
        "HOME" => Key::Home,
        "PIPE" => Key::Pipe,
        "VOID" => Key::Void,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::KeyMap;
    use ti68k::Key;

    #[test]
    fn a_letter_chord_presses_both_keys() {
        let map = KeyMap::parse("PCKEY_A:TIKEY_EQUALS,TIKEY_ALPHA\n");
        assert_eq!(map.keys("A"), &[Key::Equals, Key::Alpha]);
    }

    #[test]
    fn shipped_ti89_map_binds_escape() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skins/ti89.map");
        let text = std::fs::read_to_string(path).unwrap();
        let map = KeyMap::parse(&text);
        assert_eq!(map.keys("ESCAPE"), &[Key::Escape]);
    }
}
