//! Characters to TI-89 key chords, for typing and pasting text.

use ti68k::Key;

/// Keys to hold together for one character, modifiers first. `None` if the keypad cannot type it.
pub fn chord(c: char) -> Option<Vec<Key>> {
    use Key::*;
    let one = |k| Some(vec![k]);
    let second = |k| Some(vec![Second, k]);
    let diamond = |k| Some(vec![Diamond, k]);
    match c {
        '0' => one(D0),
        '1' => one(D1),
        '2' => one(D2),
        '3' => one(D3),
        '4' => one(D4),
        '5' => one(D5),
        '6' => one(D6),
        '7' => one(D7),
        '8' => one(D8),
        '9' => one(D9),
        '+' => one(Plus),
        '-' | '−' => one(Minus),
        '*' | '×' | '·' => one(Multiply),
        '/' | '÷' => one(Divide),
        '^' => one(Power),
        '(' => one(LParen),
        ')' => one(RParen),
        ',' => one(Comma),
        '.' => one(Period),
        '=' => one(Equals),
        '|' => one(Pipe),
        '¯' => one(Negate),
        '→' => one(Store),
        '\n' | '\r' => one(Enter1),
        ' ' => Some(vec![Alpha, Negate]),
        '[' => second(Comma),
        ']' => second(Divide),
        '{' => second(LParen),
        '}' => second(RParen),
        ':' => second(D4),
        ';' => second(D9),
        '"' => second(D1),
        '\\' => second(D2),
        '\'' => second(Equals),
        '<' => second(D0),
        '>' => second(Period),
        '√' => second(Multiply),
        'π' => second(Power),
        '°' => second(Pipe),
        '∫' => second(D7),
        '∞' => diamond(Catalog),
        '_' => diamond(Mode),
        '!' => diamond(Divide),
        '&' => diamond(Multiply),
        '@' => diamond(Store),
        '≠' => diamond(Equals),
        '≤' => diamond(D0),
        '≥' => diamond(Period),
        'θ' => diamond(Power),
        'a'..='z' => letter(c),
        'A'..='Z' => letter(c.to_ascii_lowercase()).map(|mut keys| {
            // Upper case is shift with the letter's own key; Alpha is implied.
            keys.retain(|k| *k != Alpha);
            keys.insert(0, Shift);
            keys
        }),
        _ => None,
    }
}

fn letter(c: char) -> Option<Vec<Key>> {
    use Key::*;
    let direct = match c {
        'x' => X,
        'y' => Y,
        'z' => Z,
        't' => T,
        _ => {
            const KEYS: [Key; 26] = [
                Equals, LParen, RParen, Comma, Divide, Pipe, D7, D8, D9, Multiply, Ee, D4, D5, D6,
                Minus, Store, D1, D2, D3, T, Plus, D0, Period, X, Y, Z,
            ];
            return Some(vec![Alpha, KEYS[(c as u8 - b'a') as usize]]);
        }
    };
    Some(vec![direct])
}
