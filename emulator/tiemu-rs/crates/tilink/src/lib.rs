//! Purpose: Speak the TI-68k link protocol to the emulated port.
//! Rationale: Send and receive are packet exchanges on the internal link, not file copies into RAM.
//! Assumptions: One variable fits in one data packet. A flash image is split into 64 KiB blocks.
//! Constraints: The port returns no byte until the calculator has written it. This crate does not wait.
//! Reference: plans/20261216_185306_tiemu-rs.md

#![forbid(unsafe_code)]

use std::collections::VecDeque;

use tifiles::{self, Document, FlashPart, Model, Variable, AMS, LICENSE};

const ACK: u8 = 0x56;
const CTS: u8 = 0x09;
const EOT: u8 = 0x92;
const XDP: u8 = 0x15;
const RTS: u8 = 0xC9;
const VAR: u8 = 0x06;
const CNT: u8 = 0x78;
const SKP: u8 = 0x36;
const BLOCK: usize = 65536;

/// Bytes the emulation thread can push and pull one at a time.
pub trait Port {
    fn write(&mut self, byte: u8);
    fn read(&mut self) -> Option<u8>;
}

/// A decoded link packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub machine: u8,
    pub command: u8,
    pub data: Vec<u8>,
}

/// Why a transfer stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkError {
    Timeout,
    Rejected(u8),
    Unexpected(u8),
    Checksum,
    TooLarge,
    Empty,
}

/// Progress of one poll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Running,
    Done(Vec<u8>),
    Failed(LinkError),
}

/// Machine id the PC uses for a calculator.
pub fn machine_id(model: Model) -> u8 {
    if model == Model::Ti92 {
        0x09
    } else {
        0x08
    }
}

/// Encode a packet. An empty payload is a four-byte packet with no checksum.
pub fn encode(packet: &Packet) -> Vec<u8> {
    let mut out = vec![packet.machine, packet.command];
    if packet.data.is_empty() {
        out.extend_from_slice(&[0, 0]);
        return out;
    }
    let len = if packet.data.len() == BLOCK {
        0
    } else {
        packet.data.len() as u16
    };
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&packet.data);
    out.extend_from_slice(&tifiles::checksum(&packet.data).to_le_bytes());
    out
}

/// Read one packet from the front of a buffer. `Ok(None)` means more bytes are required.
pub fn decode(bytes: &[u8]) -> Result<Option<(Packet, usize)>, LinkError> {
    if bytes.len() < 4 {
        return Ok(None);
    }
    let command = bytes[1];
    let field = u16::from_le_bytes([bytes[2], bytes[3]]);
    let long = field == 0 && matches!(command, XDP | VAR | RTS);
    let len = if long { BLOCK } else { usize::from(field) };
    if len == 0 {
        return Ok(Some((
            Packet {
                machine: bytes[0],
                command,
                data: Vec::new(),
            },
            4,
        )));
    }
    let total = 4 + len + 2;
    if bytes.len() < total {
        return Ok(None);
    }
    let data = bytes[4..4 + len].to_vec();
    let sum = u16::from_le_bytes([bytes[4 + len], bytes[5 + len]]);
    if tifiles::checksum(&data) != sum {
        return Err(LinkError::Checksum);
    }
    Ok(Some((
        Packet {
            machine: bytes[0],
            command,
            data,
        },
        total,
    )))
}

enum Step {
    Send(Vec<u8>),
    Recv(Recv),
}

#[derive(Clone, Copy)]
enum Recv {
    Command(u8),
    Header,
    Data,
    End,
}

struct Header {
    size: u32,
    kind: u8,
    name: String,
}

/// One send or receive in progress.
pub struct Transfer {
    model: Model,
    steps: Vec<Step>,
    cursor: usize,
    outbox: VecDeque<u8>,
    inbox: Vec<u8>,
    header: Option<Header>,
    payload: Vec<u8>,
    result: Option<Result<Vec<u8>, LinkError>>,
}

impl Transfer {
    /// Queue a send of every variable, backup, or flash part in the file.
    pub fn send(model: Model, doc: &Document) -> Result<Self, LinkError> {
        let mut steps = Vec::new();
        enqueue(model, doc, &mut steps)?;
        if steps.is_empty() {
            return Err(LinkError::Empty);
        }
        Ok(Self::new(model, steps))
    }

    /// Wait for the calculator to offer one variable.
    pub fn receive(model: Model) -> Self {
        let id = machine_id(model);
        let steps = vec![
            Step::Recv(Recv::Header),
            Step::Send(short(id, ACK)),
            Step::Send(short(id, CTS)),
            Step::Recv(Recv::Command(ACK)),
            Step::Recv(Recv::Data),
            Step::Send(short(id, ACK)),
            Step::Recv(Recv::End),
            Step::Send(short(id, ACK)),
        ];
        Self::new(model, steps)
    }

    /// Move at most 256 bytes each way. `Done` carries a saved file on receive and is empty on send.
    pub fn poll<P: Port>(&mut self, port: &mut P) -> Status {
        if let Some(result) = &self.result {
            return status(result.clone());
        }
        for _ in 0..8 {
            if !self.outbox.is_empty() {
                self.pump_out(port);
                if !self.outbox.is_empty() {
                    return Status::Running;
                }
            }
            match self.steps.get(self.cursor) {
                None => {
                    let bytes = self.saved_file();
                    self.result = Some(Ok(bytes.clone()));
                    return Status::Done(bytes);
                }
                Some(Step::Send(_)) => {
                    let Step::Send(bytes) = &self.steps[self.cursor] else {
                        return Status::Idle;
                    };
                    let bytes = bytes.clone();
                    self.cursor += 1;
                    self.outbox.extend(bytes);
                    self.pump_out(port);
                    if !self.outbox.is_empty() {
                        return Status::Running;
                    }
                }
                Some(Step::Recv(_)) => break,
            }
        }
        let mut read = false;
        for _ in 0..256 {
            match port.read() {
                Some(byte) => {
                    self.inbox.push(byte);
                    read = true;
                }
                None => break,
            }
        }
        match decode(&self.inbox) {
            Err(err) => self.fail(err),
            Ok(None) => {
                if read {
                    Status::Running
                } else {
                    Status::Idle
                }
            }
            Ok(Some((packet, used))) => {
                self.inbox.drain(..used);
                if packet.command == SKP {
                    // The calculator waits for this before it listens again.
                    for byte in short(machine_id(self.model), ACK) {
                        port.write(byte);
                    }
                }
                self.accept(packet)
            }
        }
    }

    fn new(model: Model, steps: Vec<Step>) -> Self {
        Self {
            model,
            steps,
            cursor: 0,
            outbox: VecDeque::new(),
            inbox: Vec::new(),
            header: None,
            payload: Vec::new(),
            result: None,
        }
    }

    fn pump_out<P: Port>(&mut self, port: &mut P) {
        for _ in 0..256 {
            let Some(byte) = self.outbox.pop_front() else {
                return;
            };
            port.write(byte);
        }
    }

    fn accept(&mut self, packet: Packet) -> Status {
        if packet.command == SKP {
            let code = packet.data.first().copied().unwrap_or(0);
            return self.fail(LinkError::Rejected(code));
        }
        let expect = match self.steps.get(self.cursor) {
            Some(Step::Recv(expect)) => *expect,
            _ => return self.fail(LinkError::Unexpected(packet.command)),
        };
        let ok = match expect {
            Recv::Command(command) => packet.command == command,
            Recv::Header => packet.command == RTS || packet.command == VAR,
            Recv::Data => packet.command == XDP,
            Recv::End => packet.command == EOT,
        };
        if !ok {
            return self.fail(LinkError::Unexpected(packet.command));
        }
        if matches!(expect, Recv::Header) {
            match read_header(&packet.data) {
                Some(header) => self.header = Some(header),
                None => return self.fail(LinkError::Empty),
            }
        }
        if matches!(expect, Recv::Data) {
            let size = self.header.as_ref().map(|header| header.size).unwrap_or(0) as usize;
            let data = if packet.data.len() == size + 4 {
                &packet.data[4..]
            } else {
                &packet.data
            };
            self.payload.extend_from_slice(data);
        }
        self.cursor += 1;
        Status::Running
    }

    fn fail(&mut self, err: LinkError) -> Status {
        self.result = Some(Err(err));
        Status::Failed(err)
    }

    fn saved_file(&self) -> Vec<u8> {
        let Some(header) = &self.header else {
            return Vec::new();
        };
        let (folder, name) = split_name(&header.name);
        let doc = Document::Variables {
            model: self.model,
            comment: "tiemu-rs".to_string(),
            entries: vec![Variable {
                folder,
                name,
                kind: header.kind,
                attr: 0,
                data: self.payload.clone(),
            }],
        };
        tifiles::write(&doc)
    }
}

/// Run a transfer against a port whose replies are already queued.
pub fn finish<P: Port>(transfer: &mut Transfer, port: &mut P) -> Result<Vec<u8>, LinkError> {
    for _ in 0..2_000_000 {
        match transfer.poll(port) {
            Status::Done(bytes) => return Ok(bytes),
            Status::Failed(err) => return Err(err),
            Status::Idle | Status::Running => {}
        }
    }
    Err(LinkError::Timeout)
}

fn enqueue(model: Model, doc: &Document, steps: &mut Vec<Step>) -> Result<(), LinkError> {
    match doc {
        Document::Variables { entries, .. } => {
            for entry in entries {
                enqueue_var(model, entry, steps)?;
            }
        }
        Document::Backup {
            rom_version,
            kind,
            data,
            ..
        } => {
            let var = Variable {
                folder: String::new(),
                name: rom_version.clone(),
                kind: *kind,
                attr: 0,
                data: data.clone(),
            };
            enqueue_var(model, &var, steps)?;
        }
        Document::Flash { parts, .. } => {
            for part in parts {
                if part.data_type == LICENSE {
                    continue;
                }
                enqueue_flash(model, part, steps)?;
            }
        }
        Document::Bundle(docs) => {
            for doc in docs {
                enqueue(model, doc, steps)?;
            }
        }
    }
    Ok(())
}

fn enqueue_var(model: Model, var: &Variable, steps: &mut Vec<Step>) -> Result<(), LinkError> {
    if var.data.len() + 4 > BLOCK {
        return Err(LinkError::TooLarge);
    }
    let id = machine_id(model);
    let kind = match var.attr {
        1 => 0x26,
        3 => 0x27,
        _ => var.kind,
    };
    let header = rts_header(
        var.data.len() as u32,
        kind,
        &tifiles::link_name(var),
        model == Model::Ti92,
    );
    let mut body = vec![0, 0, 0, 0];
    body.extend_from_slice(&var.data);
    steps.push(Step::Send(packet(id, RTS, &header)));
    steps.push(Step::Recv(Recv::Command(ACK)));
    steps.push(Step::Recv(Recv::Command(CTS)));
    steps.push(Step::Send(short(id, ACK)));
    steps.push(Step::Send(packet(id, XDP, &body)));
    steps.push(Step::Recv(Recv::Command(ACK)));
    steps.push(Step::Send(short(id, EOT)));
    steps.push(Step::Recv(Recv::Command(ACK)));
    Ok(())
}

fn enqueue_flash(model: Model, part: &FlashPart, steps: &mut Vec<Step>) -> Result<(), LinkError> {
    let id = machine_id(model);
    let header = if part.data_type == AMS && matches!(model, Model::Ti89t | Model::V200) {
        rts_hw(part.data.len() as u32, part.data_type, part.hw_id)
    } else {
        rts_header(
            part.data.len() as u32,
            part.data_type,
            &part.name,
            model == Model::Ti92,
        )
    };
    steps.push(Step::Send(packet(id, RTS, &header)));
    let mut offset = 0;
    loop {
        let end = (offset + BLOCK).min(part.data.len());
        let last = end == part.data.len();
        steps.push(Step::Recv(Recv::Command(ACK)));
        steps.push(Step::Recv(Recv::Command(CTS)));
        steps.push(Step::Send(short(id, ACK)));
        steps.push(Step::Send(packet(id, XDP, &part.data[offset..end])));
        steps.push(Step::Recv(Recv::Command(ACK)));
        steps.push(Step::Send(short(id, if last { EOT } else { CNT })));
        offset = end;
        if last {
            break;
        }
    }
    steps.push(Step::Recv(Recv::Command(ACK)));
    Ok(())
}

fn rts_header(size: u32, kind: u8, name: &str, ti92: bool) -> Vec<u8> {
    let name = tifiles::to_bytes(name);
    let n = name.len().min(17);
    let mut data = size.to_le_bytes().to_vec();
    data.push(kind);
    data.push(n as u8);
    data.extend_from_slice(&name[..n]);
    if !ti92 {
        data.push(0);
    }
    data
}

fn rts_hw(size: u32, kind: u8, hw_id: u8) -> Vec<u8> {
    let mut data = size.to_le_bytes().to_vec();
    data.extend_from_slice(&[kind, 0, 0x08, 0x00, hw_id]);
    data
}

fn packet(machine: u8, command: u8, data: &[u8]) -> Vec<u8> {
    encode(&Packet {
        machine,
        command,
        data: data.to_vec(),
    })
}

fn short(machine: u8, command: u8) -> Vec<u8> {
    packet(machine, command, &[])
}

fn read_header(data: &[u8]) -> Option<Header> {
    if data.len() < 6 {
        return None;
    }
    let size = u32::from_le_bytes(data[..4].try_into().ok()?);
    let n = usize::from(data[5]);
    if data.len() < 6 + n {
        return None;
    }
    Some(Header {
        size,
        kind: data[4],
        name: tifiles::from_bytes(&data[6..6 + n]),
    })
}

fn split_name(name: &str) -> (String, String) {
    match name.split_once('\\') {
        Some((folder, var)) => (folder.to_string(), var.to_string()),
        None => (String::new(), name.to_string()),
    }
}

fn status(result: Result<Vec<u8>, LinkError>) -> Status {
    match result {
        Ok(bytes) => Status::Done(bytes),
        Err(err) => Status::Failed(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Mem {
        incoming: VecDeque<u8>,
        outgoing: Vec<u8>,
    }

    impl Port for Mem {
        fn write(&mut self, byte: u8) {
            self.outgoing.push(byte);
        }
        fn read(&mut self) -> Option<u8> {
            self.incoming.pop_front()
        }
    }

    fn replies(commands: &[u8]) -> VecDeque<u8> {
        let mut incoming = VecDeque::new();
        for command in commands {
            incoming.extend(short(0x98, *command));
        }
        incoming
    }

    #[test]
    fn an_empty_ack_has_no_checksum_and_a_data_packet_round_trips() {
        let ack = encode(&Packet {
            machine: 0x08,
            command: ACK,
            data: vec![],
        });
        assert_eq!(ack, [0x08, ACK, 0, 0]);
        let data = encode(&Packet {
            machine: 0x08,
            command: XDP,
            data: vec![1, 2, 3],
        });
        let (packet, used) = decode(&data).unwrap().unwrap();
        assert_eq!(used, data.len());
        assert_eq!(packet.data, vec![1, 2, 3]);
    }

    #[test]
    fn sending_a_variable_writes_the_name_and_consumes_the_handshake() {
        let doc = Document::Variables {
            model: Model::Ti89,
            comment: String::new(),
            entries: vec![Variable {
                folder: "main".to_string(),
                name: "a".to_string(),
                kind: 0,
                attr: 0,
                data: vec![1, 2, 3, 4],
            }],
        };
        let mut transfer = Transfer::send(Model::Ti89, &doc).unwrap();
        let mut port = Mem {
            incoming: replies(&[ACK, CTS, ACK, ACK]),
            outgoing: Vec::new(),
        };
        assert!(finish(&mut transfer, &mut port).unwrap().is_empty());
        assert_eq!(&port.outgoing[..2], &[0x08, RTS]);
        assert!(port.outgoing.windows(6).any(|window| window == b"main\\a"));
    }

    #[test]
    fn receiving_a_variable_saves_a_file() {
        let header = rts_header(2, 0, "main\\a", false);
        let body = vec![0, 0, 0, 0, 9, 8];
        let mut incoming = VecDeque::new();
        incoming.extend(packet(0x98, RTS, &header));
        incoming.extend(short(0x98, ACK));
        incoming.extend(packet(0x98, XDP, &body));
        incoming.extend(short(0x98, EOT));
        let mut transfer = Transfer::receive(Model::Ti89);
        let mut port = Mem {
            incoming,
            outgoing: Vec::new(),
        };
        let saved = finish(&mut transfer, &mut port).unwrap();
        let doc = tifiles::parse(&saved).unwrap();
        match doc {
            Document::Variables { entries, .. } => {
                assert_eq!(entries[0].name, "a");
                assert_eq!(entries[0].folder, "main");
                assert_eq!(entries[0].data, vec![9, 8]);
            }
            _ => panic!("variable"),
        }
        assert!(port.outgoing.windows(2).any(|window| window == [0x08, CTS]));
    }
}
