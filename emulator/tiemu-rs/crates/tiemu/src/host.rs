//! Purpose: Host link cables, the script port, link audio, AMS names, and a GDB stub.
//! Rationale: These services sit beside the calculator and talk to it through bytes and commands.
//! Assumptions: The script port is 127.0.0.1:10073, the virtual link is 10074, and the GDB stub is 10075.
//! Constraints: SilverLink and link audio stay off unless this binary is built with those features. Link audio starts only when the menu enables it.
//! Reference: plans/20261216_185306_tiemu-rs.md

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use ti68k::Key;

pub const CONTROL_PORT: u16 = 10073;
pub const LINK_PORT: u16 = 10074;
pub const GDB_PORT: u16 = 10075;
pub const SILVERLINK_VENDOR: u16 = 0x0451;
pub const SILVERLINK_PRODUCT: u16 = 0xE001;

/// One line from the script port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    Ping,
    Key { name: String, down: bool, tap: bool },
    Type(String),
    Screenshot(String),
}

/// Why a script line was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlError {
    Empty,
    Usage(&'static str),
    Unknown,
}

/// A GDB remote command after the checksum has been checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gdb {
    Status,
    Registers,
    Memory { addr: u32, len: usize },
    Step,
    Continue,
    Supported,
    Other(String),
}

/// Parse one script-port line. The caller sends `OK` or `ERR ...`.
pub fn parse_control(line: &str) -> Result<Control, ControlError> {
    let line = line.trim();
    if line.is_empty() {
        return Err(ControlError::Empty);
    }
    let mut parts = line.split_whitespace();
    let cmd = parts.next().unwrap_or("");
    if cmd.eq_ignore_ascii_case("PING") {
        return Ok(Control::Ping);
    }
    if cmd.eq_ignore_ascii_case("KEY") {
        let name = parts
            .next()
            .ok_or(ControlError::Usage("KEY <name> DOWN|UP|TAP"))?;
        let action = parts
            .next()
            .ok_or(ControlError::Usage("KEY <name> DOWN|UP|TAP"))?;
        let (down, tap) = if action.eq_ignore_ascii_case("DOWN") {
            (true, false)
        } else if action.eq_ignore_ascii_case("UP") {
            (false, false)
        } else if action.eq_ignore_ascii_case("TAP") {
            (true, true)
        } else {
            return Err(ControlError::Usage("KEY <name> DOWN|UP|TAP"));
        };
        return Ok(Control::Key {
            name: name.to_string(),
            down,
            tap,
        });
    }
    if cmd.eq_ignore_ascii_case("TYPE") {
        let text = line
            .split_once(char::is_whitespace)
            .map(|(_, rest)| rest.trim())
            .unwrap_or("");
        return Ok(Control::Type(text.to_string()));
    }
    if cmd.eq_ignore_ascii_case("SCREENSHOT") {
        let path = parts
            .next()
            .ok_or(ControlError::Usage("SCREENSHOT <path>"))?;
        return Ok(Control::Screenshot(path.to_string()));
    }
    Err(ControlError::Unknown)
}

pub fn control_error(err: ControlError) -> String {
    match err {
        ControlError::Empty => String::new(),
        ControlError::Usage(text) => format!("ERR usage {text}\n"),
        ControlError::Unknown => "ERR unknown command\n".to_string(),
    }
}

/// Map a `TIKEY` name or a single typed character onto a calculator key.
pub fn lookup_key(name: &str) -> Option<Key> {
    let name = name.trim();
    let name = name
        .strip_prefix("TIKEY_")
        .or_else(|| name.strip_prefix("tikey_"))
        .unwrap_or(name);
    if name.chars().count() == 1 {
        return typed_char(name.chars().next().unwrap_or('\0'));
    }
    named_key(name)
}

fn named_key(name: &str) -> Option<Key> {
    KEYS.iter()
        .find(|(label, _)| label.eq_ignore_ascii_case(name))
        .map(|(_, key)| *key)
}

fn typed_char(ch: char) -> Option<Key> {
    match ch {
        'a'..='z' | 'A'..='Z' => named_key(&ch.to_ascii_uppercase().to_string()),
        '0'..='9' => named_key(&format!("D{ch}")),
        ' ' => Some(Key::Space),
        '\n' | '\r' => Some(Key::Enter1),
        '+' => Some(Key::Plus),
        '-' => Some(Key::Minus),
        '*' => Some(Key::Multiply),
        '/' => Some(Key::Divide),
        '.' => Some(Key::Period),
        '(' => Some(Key::LParen),
        ')' => Some(Key::RParen),
        ',' => Some(Key::Comma),
        '=' => Some(Key::Equals),
        '^' => Some(Key::Power),
        _ => None,
    }
}

const KEYS: &[(&str, Key)] = &[
    ("DOWN", Key::Down),
    ("RIGHT", Key::Right),
    ("UP", Key::Up),
    ("LEFT", Key::Left),
    ("HAND", Key::Hand),
    ("SHIFT", Key::Shift),
    ("DIAMOND", Key::Diamond),
    ("SECOND", Key::Second),
    ("D3", Key::D3),
    ("D2", Key::D2),
    ("D1", Key::D1),
    ("F8", Key::F8),
    ("W", Key::W),
    ("S", Key::S),
    ("Z", Key::Z),
    ("D6", Key::D6),
    ("D5", Key::D5),
    ("D4", Key::D4),
    ("F3", Key::F3),
    ("E", Key::E),
    ("D", Key::D),
    ("X", Key::X),
    ("D9", Key::D9),
    ("D8", Key::D8),
    ("D7", Key::D7),
    ("F7", Key::F7),
    ("R", Key::R),
    ("F", Key::F),
    ("C", Key::C),
    ("STORE", Key::Store),
    ("COMMA", Key::Comma),
    ("RPAREN", Key::RParen),
    ("LPAREN", Key::LParen),
    ("F2", Key::F2),
    ("T", Key::T),
    ("G", Key::G),
    ("V", Key::V),
    ("SPACE", Key::Space),
    ("TAN", Key::Tan),
    ("COS", Key::Cos),
    ("SIN", Key::Sin),
    ("F6", Key::F6),
    ("Y", Key::Y),
    ("H", Key::H),
    ("B", Key::B),
    ("DIVIDE", Key::Divide),
    ("P", Key::P),
    ("ENTER2", Key::Enter2),
    ("LN", Key::Ln),
    ("F1", Key::F1),
    ("U", Key::U),
    ("J", Key::J),
    ("N", Key::N),
    ("POWER", Key::Power),
    ("MULTIPLY", Key::Multiply),
    ("APPS", Key::Apps),
    ("CLEAR", Key::Clear),
    ("F5", Key::F5),
    ("I", Key::I),
    ("K", Key::K),
    ("M", Key::M),
    ("EQUALS", Key::Equals),
    ("NU", Key::Nu),
    ("ESCAPE", Key::Escape),
    ("MODE", Key::Mode),
    ("PLUS", Key::Plus),
    ("O", Key::O),
    ("L", Key::L),
    ("THETA", Key::Theta),
    ("BACKSPACE", Key::Backspace),
    ("NEGATE", Key::Negate),
    ("PERIOD", Key::Period),
    ("D0", Key::D0),
    ("F4", Key::F4),
    ("Q", Key::Q),
    ("A", Key::A),
    ("ENTER1", Key::Enter1),
    ("ENTER", Key::Enter1),
    ("MINUS", Key::Minus),
    ("ON", Key::On),
    ("ALPHA", Key::Alpha),
    ("EE", Key::Ee),
    ("CATALOG", Key::Catalog),
    ("HOME", Key::Home),
    ("PIPE", Key::Pipe),
];

/// Frame link bytes for a SilverLink bulk transfer, or leave them raw for TCP.
pub fn encode_link(bytes: &[u8], silver: bool) -> Vec<u8> {
    if silver {
        silver_packet(bytes)
    } else {
        bytes.to_vec()
    }
}

/// Wrap a SilverLink bulk payload with its little-endian length.
pub fn silver_packet(data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(data);
    out
}

/// Look for a SilverLink. This build reports the feature when libusb is not linked.
pub fn probe_silverlink() -> Result<String, String> {
    #[cfg(feature = "silverlink")]
    {
        for device in rusb::devices().map_err(|err| err.to_string())?.iter() {
            let desc = device.device_descriptor().map_err(|err| err.to_string())?;
            if desc.vendor_id() == SILVERLINK_VENDOR && desc.product_id() == SILVERLINK_PRODUCT {
                return Ok("SilverLink is attached".to_string());
            }
        }
        Err("No SilverLink is attached".to_string())
    }
    #[cfg(not(feature = "silverlink"))]
    {
        Err(format!(
            "SilverLink needs --features silverlink (vendor {SILVERLINK_VENDOR:04x} product {SILVERLINK_PRODUCT:04x})"
        ))
    }
}

/// One audio sample for the two link wires. Silence unless the menu enables playback.
pub fn link_sample(d0: bool, d1: bool) -> i16 {
    match (d0, d1) {
        (true, false) => 12_000,
        (false, true) => -12_000,
        _ => 0,
    }
}

pub fn link_audio_compiled() -> bool {
    cfg!(feature = "link-audio")
}

/// Open the default output device when this binary was built with link audio.
pub fn start_link_audio() -> Result<(), String> {
    #[cfg(feature = "link-audio")]
    {
        use cpal::traits::HostTrait;
        let host = cpal::default_host();
        let _device = host
            .default_output_device()
            .ok_or_else(|| "No audio output device".to_string())?;
        Ok(())
    }
    #[cfg(not(feature = "link-audio"))]
    {
        Err("Link audio needs --features link-audio and stays off until then".to_string())
    }
}

pub fn gdb_checksum(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte))
}

pub fn gdb_packet(payload: &str) -> Vec<u8> {
    let sum = gdb_checksum(payload.as_bytes());
    format!("${payload}#{sum:02x}").into_bytes()
}

/// Take one `$payload#cc` packet from the front of a buffer.
pub fn gdb_decode(buf: &[u8]) -> Result<Option<(String, usize)>, ()> {
    let Some(start) = buf.iter().position(|byte| *byte == b'$') else {
        return Ok(None);
    };
    let Some(end) = buf[start..].iter().position(|byte| *byte == b'#') else {
        return Ok(None);
    };
    let hash = start + end;
    if buf.len() < hash + 3 {
        return Ok(None);
    }
    let payload = &buf[start + 1..hash];
    let hex = std::str::from_utf8(&buf[hash + 1..hash + 3]).map_err(|_| ())?;
    let sum = u8::from_str_radix(hex, 16).map_err(|_| ())?;
    if sum != gdb_checksum(payload) {
        return Err(());
    }
    let text = String::from_utf8(payload.to_vec()).map_err(|_| ())?;
    Ok(Some((text, hash + 3)))
}

pub fn parse_gdb(payload: &str) -> Gdb {
    if payload == "?" {
        Gdb::Status
    } else if payload == "g" {
        Gdb::Registers
    } else if payload == "s" {
        Gdb::Step
    } else if payload == "c" {
        Gdb::Continue
    } else if payload.starts_with("qSupported") {
        Gdb::Supported
    } else if let Some(rest) = payload.strip_prefix('m') {
        let mut parts = rest.split(',');
        let addr = u32::from_str_radix(parts.next().unwrap_or("0"), 16).unwrap_or(0);
        let len = usize::from_str_radix(parts.next().unwrap_or("0"), 16).unwrap_or(0);
        Gdb::Memory { addr, len }
    } else {
        Gdb::Other(payload.to_string())
    }
}

pub fn gdb_registers(d: &[u32; 8], a: &[u32; 8], sr: u16, pc: u32) -> String {
    let mut out = String::new();
    for value in d.iter().chain(a.iter()) {
        out.push_str(&format!("{value:08x}"));
    }
    out.push_str(&format!("{sr:08x}{pc:08x}"));
    out
}

pub fn gdb_memory(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Read whatever is already buffered on a nonblocking stream.
pub fn read_ready(stream: &mut TcpStream, limit: usize) -> Vec<u8> {
    let _ = stream.set_nonblocking(true);
    let mut buf = vec![0; limit];
    match stream.read(&mut buf) {
        Ok(0) | Err(_) => Vec::new(),
        Ok(n) => {
            buf.truncate(n);
            buf
        }
    }
}

pub fn write_all_nonblocking(stream: &mut TcpStream, bytes: &[u8]) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_write_timeout(Some(Duration::from_millis(20)));
    let _ = stream.write_all(bytes);
}

pub struct ControlLine {
    pub line: String,
    pub reply: Sender<String>,
}

pub struct GdbLine {
    pub command: Gdb,
    pub reply: Sender<String>,
}

/// Accept script clients on 127.0.0.1:10073. A bind failure leaves the port unused.
pub fn spawn_control(tx: Sender<ControlLine>) -> Receiver<String> {
    spawn_lines(CONTROL_PORT, tx)
}

/// Accept GDB clients on 127.0.0.1:10075.
pub fn spawn_gdb(tx: Sender<GdbLine>) -> Receiver<String> {
    let (status_tx, status_rx) = mpsc::channel();
    thread::spawn(move || {
        let listener = match TcpListener::bind(("127.0.0.1", GDB_PORT)) {
            Ok(listener) => listener,
            Err(err) => {
                let _ = status_tx.send(format!("GDB stub did not bind: {err}"));
                return;
            }
        };
        let _ = status_tx.send(format!("GDB stub on 127.0.0.1:{GDB_PORT}"));
        for conn in listener.incoming() {
            let Ok(mut stream) = conn else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
            let mut buf = Vec::new();
            let mut tmp = [0; 256];
            loop {
                match stream.read(&mut tmp) {
                    Ok(0) => break,
                    Err(err) if waiting(err.kind()) => continue,
                    Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&tmp[..n]),
                }
                let decoded = gdb_decode(&buf);
                let Ok(Some((payload, used))) = decoded else {
                    if decoded.is_err() {
                        let _ = stream.write_all(b"-");
                        buf.clear();
                    }
                    continue;
                };
                buf.drain(..used);
                let _ = stream.write_all(b"+");
                let (reply_tx, reply_rx) = mpsc::channel();
                if tx
                    .send(GdbLine {
                        command: parse_gdb(&payload),
                        reply: reply_tx,
                    })
                    .is_err()
                {
                    break;
                }
                if let Ok(text) = reply_rx.recv_timeout(Duration::from_secs(2)) {
                    let _ = stream.write_all(&gdb_packet(&text));
                }
            }
        }
    });
    status_rx
}

fn spawn_lines(port: u16, tx: Sender<ControlLine>) -> Receiver<String> {
    let (status_tx, status_rx) = mpsc::channel();
    thread::spawn(move || {
        let listener = match TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => listener,
            Err(err) => {
                let _ = status_tx.send(format!("Script port did not bind: {err}"));
                return;
            }
        };
        let _ = status_tx.send(format!("Script port on 127.0.0.1:{port}"));
        for conn in listener.incoming() {
            let Ok(mut stream) = conn else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut incoming = String::new();
            let mut tmp = [0; 256];
            loop {
                match stream.read(&mut tmp) {
                    Ok(0) => break,
                    Err(err) if waiting(err.kind()) => continue,
                    Err(_) => break,
                    Ok(n) => incoming.push_str(&String::from_utf8_lossy(&tmp[..n])),
                }
                while let Some(pos) = incoming.find('\n') {
                    let line = incoming[..pos].trim().to_string();
                    incoming.drain(..=pos);
                    if line.is_empty() {
                        continue;
                    }
                    let (reply_tx, reply_rx) = mpsc::channel();
                    if tx
                        .send(ControlLine {
                            line,
                            reply: reply_tx,
                        })
                        .is_err()
                    {
                        return;
                    }
                    let reply = reply_rx
                        .recv_timeout(Duration::from_secs(2))
                        .unwrap_or_else(|_| "ERR busy\n".to_string());
                    if stream.write_all(reply.as_bytes()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    status_rx
}

/// Listen for one virtual-link peer. The stream is sent when a client connects.
pub fn spawn_link_listener(tx: Sender<TcpStream>) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", LINK_PORT)).map_err(|err| err.to_string())?;
    thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            let _ = tx.send(stream);
        }
    });
    Ok(())
}

pub fn connect_link(addr: &str) -> Result<TcpStream, String> {
    let addr: std::net::SocketAddr = addr
        .parse()
        .map_err(|err: std::net::AddrParseError| err.to_string())?;
    TcpStream::connect_timeout(&addr, Duration::from_millis(400)).map_err(|err| err.to_string())
}

fn waiting(kind: std::io::ErrorKind) -> bool {
    kind == std::io::ErrorKind::TimedOut || kind == std::io::ErrorKind::WouldBlock
}

/// ROM-call names from the bundled TIGCC `.set` list.
pub fn romcall_name(id: u16) -> Option<&'static str> {
    romcalls()
        .iter()
        .find(|(call, _)| *call == id)
        .map(|(_, name)| name.as_str())
}

pub fn romcalls() -> &'static [(u16, String)] {
    use std::sync::OnceLock;
    static TABLE: OnceLock<Vec<(u16, String)>> = OnceLock::new();
    TABLE.get_or_init(parse_romcalls).as_slice()
}

fn parse_romcalls() -> Vec<(u16, String)> {
    let mut table = Vec::new();
    for line in include_str!("../../../../misc/romcalls.lst").lines() {
        let Some(rest) = line.trim().strip_prefix(".set ") else {
            continue;
        };
        let Some((name, value)) = rest.split_once(',') else {
            continue;
        };
        let value = value
            .trim()
            .trim_start_matches("0x")
            .trim_start_matches("0X");
        if let Ok(id) = u16::from_str_radix(value, 16) {
            table.push((id, name.trim().to_string()));
        }
    }
    table
}

/// Address of ROM call `id`, using the pointer at ROM offset `0x12150`.
pub fn romcall_address(rom: &[u8], id: u32) -> Option<u32> {
    let base = be_long(rom, 0x1_2150)?;
    be_long(rom, (base & 0x000f_ffff) as usize + (id as usize) * 4)
}

/// Heap table address for AMS 2, from ROM call `0x441`.
pub fn heap_table(rom: &[u8]) -> Option<u32> {
    let base = be_long(rom, 0x1_2150)?;
    let size = be_long(rom, (base.wrapping_sub(4) & 0x000f_ffff) as usize)?;
    if size < 0x441 {
        return None;
    }
    romcall_address(rom, 0x441)
}

fn be_long(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Non-zero heap handles. `read_long` reads a big-endian long from the calculator address space.
pub fn heap_blocks(table: u32, read_long: impl Fn(u32) -> u32) -> Vec<(u16, u32)> {
    let mut blocks = Vec::new();
    for handle in 1..64 {
        let addr = read_long(table.wrapping_add(handle * 4));
        if addr != 0 && addr != 0xffff_ffff {
            blocks.push((handle as u16, addr & 0x00ff_ffff));
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_port_parses_the_four_commands() {
        assert_eq!(parse_control("ping").unwrap(), Control::Ping);
        assert_eq!(
            parse_control("KEY ON DOWN").unwrap(),
            Control::Key {
                name: "ON".to_string(),
                down: true,
                tap: false
            }
        );
        assert_eq!(
            parse_control("TYPE 12").unwrap(),
            Control::Type("12".to_string())
        );
        assert!(matches!(
            parse_control("SCREENSHOT out.png"),
            Ok(Control::Screenshot(_))
        ));
        assert_eq!(parse_control("NOPE"), Err(ControlError::Unknown));
        assert_eq!(lookup_key("TIKEY_ENTER"), Some(Key::Enter1));
        assert_eq!(lookup_key("a"), Some(Key::A));
    }

    #[test]
    fn a_gdb_packet_round_trips_and_a_bad_checksum_is_rejected() {
        let packet = gdb_packet("g");
        let (payload, used) = gdb_decode(&packet).unwrap().unwrap();
        assert_eq!(payload, "g");
        assert_eq!(used, packet.len());
        let mut bad = packet.clone();
        bad[1] = b'x';
        assert!(gdb_decode(&bad).is_err());
        assert!(matches!(
            parse_gdb("m200000,10"),
            Gdb::Memory {
                addr: 0x20_0000,
                len: 0x10
            }
        ));
        assert_eq!(link_sample(true, false), 12_000);
        assert_eq!(silver_packet(&[1, 2]), vec![2, 0, 0, 0, 1, 2]);
    }

    #[test]
    fn rom_call_names_and_the_table_pointer_resolve() {
        assert_eq!(romcall_name(0xf9), Some("cos"));
        let mut rom = vec![0xff; 0x2_2000];
        rom[0x1_2150..0x1_2154].copy_from_slice(&0x0002_0000u32.to_be_bytes());
        rom[0x1_fffc..0x2_0000].copy_from_slice(&0x0000_0500u32.to_be_bytes());
        rom[0x2_0000..0x2_0004].copy_from_slice(&0x0008_1234u32.to_be_bytes());
        rom[0x2_1104..0x2_1108].copy_from_slice(&0x0004_c000u32.to_be_bytes());
        assert_eq!(romcall_address(&rom, 0), Some(0x0008_1234));
        assert_eq!(heap_table(&rom), Some(0x0004_c000));
        let blocks = heap_blocks(0x4c00, |addr| if addr == 0x4c04 { 0x0001_2000 } else { 0 });
        assert_eq!(blocks, vec![(1, 0x1_2000)]);
    }

    #[test]
    fn a_loopback_stream_returns_the_byte_that_was_written() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let worker = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut bytes = Vec::new();
            for _ in 0..20 {
                bytes = read_ready(&mut stream, 8);
                if !bytes.is_empty() {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            write_all_nonblocking(&mut stream, &bytes);
        });
        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write_all_nonblocking(&mut client, &[0x3c]);
        let mut got = Vec::new();
        for _ in 0..20 {
            got = read_ready(&mut client, 8);
            if !got.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        worker.join().unwrap();
        assert_eq!(got, vec![0x3c]);
    }
}
