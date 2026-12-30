//! Purpose: Read and write TI-68k variable, group, backup, flash, and stored group files.
//! Rationale: Send and receive need the same bytes libtifiles puts on disk.
//! Assumptions: Names are the calculator's raw bytes, at most eight, padded with NUL.
//! Constraints: A deflated `.tig` is rejected. Stored zip members are the files this crate writes.
//! Reference: plans/20261216_185306_tiemu-rs.md

#![forbid(unsafe_code)]

/// Backup variable type.
pub const BACKUP: u8 = 0x1D;
/// Folder entry in a group file.
pub const FOLDER: u8 = 0x1F;
/// Operating-system flash part.
pub const AMS: u8 = 0x23;
/// Flash application.
pub const APP: u8 = 0x24;
/// Certificate part.
pub const CERT: u8 = 0x25;
/// License part, which is not sent.
pub const LICENSE: u8 = 0x3E;

const MAX_FILE: usize = 8 * 1024 * 1024;
const MAX_FLASH: usize = 4 * 1024 * 1024 - 65536;

/// Calculator named by a file signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Ti89,
    Ti89t,
    Ti92,
    Ti92p,
    V200,
}

/// One variable or group member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    pub folder: String,
    pub name: String,
    pub kind: u8,
    pub attr: u8,
    pub data: Vec<u8>,
}

/// One `**TIFL**` part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlashPart {
    pub name: String,
    pub data_type: u8,
    pub device: u8,
    pub hw_id: u8,
    pub data: Vec<u8>,
}

/// A file this crate can send or save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Document {
    Variables {
        model: Model,
        comment: String,
        entries: Vec<Variable>,
    },
    Backup {
        model: Model,
        comment: String,
        rom_version: String,
        kind: u8,
        data: Vec<u8>,
    },
    Flash {
        model: Model,
        parts: Vec<FlashPart>,
    },
    Bundle(Vec<Document>),
}

/// Why a file was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileError {
    Truncated,
    BadSignature,
    Checksum,
    TooLarge,
    Empty,
    Compressed,
}

/// Calculator bytes as text, one character per byte, so names such as `p\x91` (pφ) survive.
pub fn from_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|b| char::from(*b)).collect()
}

/// The calculator bytes behind [`from_bytes`]. A character it cannot produce becomes `?`.
pub fn to_bytes(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(c).unwrap_or(b'?')).collect()
}

/// Sum of the bytes, wrapped to 16 bits.
pub fn checksum(data: &[u8]) -> u16 {
    data.iter()
        .fold(0u16, |sum, byte| sum.wrapping_add(u16::from(*byte)))
}

/// `folder\name`, cut to the 17 bytes the request packet stores.
pub fn link_name(var: &Variable) -> String {
    let full = if var.folder.is_empty() {
        var.name.clone()
    } else {
        format!("{}\\{}", var.folder, var.name)
    };
    full.chars().take(17).collect()
}

/// The first OS part, which is installed at ROM offset `0x12000`.
pub fn os_image(doc: &Document) -> Option<&[u8]> {
    match doc {
        Document::Flash { parts, .. } => parts
            .iter()
            .find(|part| part.data_type == AMS)
            .map(|part| part.data.as_slice()),
        Document::Bundle(docs) => docs.iter().find_map(os_image),
        Document::Variables { .. } | Document::Backup { .. } => None,
    }
}

/// Read a regular, backup, flash, or stored group file.
pub fn parse(bytes: &[u8]) -> Result<Document, FileError> {
    if bytes.len() > MAX_FILE {
        return Err(FileError::TooLarge);
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return parse_bundle(bytes);
    }
    if bytes.starts_with(b"**TIFL**") {
        return parse_flash(bytes);
    }
    if bytes.len() >= 8 && model_of(&bytes[..8]).is_some() {
        return parse_68k(bytes);
    }
    Err(FileError::BadSignature)
}

/// Read a raw `.tib` image as an OS part. The model comes from byte 8.
pub fn parse_tib(bytes: &[u8]) -> Result<Document, FileError> {
    if bytes.len() < 9 {
        return Err(FileError::Truncated);
    }
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(FileError::TooLarge);
    }
    let (model, device) = match bytes[8] {
        1 => (Model::Ti92p, 0x88),
        8 => (Model::V200, 0x88),
        9 => (Model::Ti89t, 0x98),
        _ => (Model::Ti89, 0x98),
    };
    Ok(Document::Flash {
        model,
        parts: vec![FlashPart {
            name: "basecode".to_string(),
            data_type: AMS,
            device,
            hw_id: bytes[8],
            data: bytes.to_vec(),
        }],
    })
}

/// Write the document in the format `parse` reads back.
pub fn write(doc: &Document) -> Vec<u8> {
    match doc {
        Document::Variables {
            model,
            comment,
            entries,
        } => write_variables(*model, comment, entries),
        Document::Backup {
            model,
            comment,
            rom_version,
            kind,
            data,
        } => write_backup(*model, comment, rom_version, *kind, data),
        Document::Flash { parts, .. } => write_flash(parts),
        Document::Bundle(docs) => {
            let files = docs
                .iter()
                .enumerate()
                .map(|(index, doc)| (format!("{index}.bin"), write(doc)))
                .collect::<Vec<_>>();
            write_zip(&files)
        }
    }
}

fn parse_68k(bytes: &[u8]) -> Result<Document, FileError> {
    if bytes.len() < 0x52 {
        return Err(FileError::Truncated);
    }
    let model = model_of(&bytes[..8]).ok_or(FileError::BadSignature)?;
    let comment = text(&bytes[0x12..0x3A]);
    let count = u16::from_le_bytes([bytes[0x3A], bytes[0x3B]]) as usize;
    if count == 0 {
        return Err(FileError::Empty);
    }
    let table_end = 0x3C + count * 16;
    if bytes.len() < table_end + 4 {
        return Err(FileError::Truncated);
    }
    let mut rows = Vec::with_capacity(count);
    for index in 0..count {
        let at = 0x3C + index * 16;
        rows.push(Row {
            offset: u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()),
            name: text(&bytes[at + 4..at + 12]),
            kind: bytes[at + 12],
            attr: bytes[at + 13],
        });
    }
    let trailer = u32::from_le_bytes(bytes[table_end..table_end + 4].try_into().unwrap());
    if count == 1 && rows[0].kind == BACKUP {
        if let Some(data) = backup_data(bytes, trailer) {
            return Ok(Document::Backup {
                model,
                comment,
                rom_version: rows[0].name.clone(),
                kind: rows[0].kind,
                data,
            });
        }
    }
    let mut folder = text(&bytes[0x0A..0x12]);
    let mut entries = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if row.kind == FOLDER {
            folder.clone_from(&row.name);
            continue;
        }
        let next = rows.get(index + 1).map(|row| row.offset).unwrap_or(trailer);
        let data = variable_data(bytes, row.offset, next)?;
        let attr = if row.attr == 2 || row.attr == 3 {
            3
        } else {
            row.attr
        };
        entries.push(Variable {
            folder: folder.clone(),
            name: row.name.clone(),
            kind: row.kind,
            attr,
            data,
        });
    }
    if entries.is_empty() {
        return Err(FileError::Empty);
    }
    Ok(Document::Variables {
        model,
        comment,
        entries,
    })
}

struct Row {
    offset: u32,
    name: String,
    kind: u8,
    attr: u8,
}

fn backup_data(bytes: &[u8], trailer: u32) -> Option<Vec<u8>> {
    let end = trailer as usize;
    if end < 0x54 || end > bytes.len() {
        return None;
    }
    let data_end = end - 2;
    let data = &bytes[0x52..data_end];
    let sum = u16::from_le_bytes([bytes[data_end], bytes[data_end + 1]]);
    if checksum(data) != sum {
        return None;
    }
    Some(data.to_vec())
}

fn variable_data(bytes: &[u8], offset: u32, next: u32) -> Result<Vec<u8>, FileError> {
    if next < offset.saturating_add(6) {
        return Err(FileError::Truncated);
    }
    let size = (next - offset - 6) as usize;
    let start = offset as usize;
    let data_at = start.checked_add(4).ok_or(FileError::Truncated)?;
    let sum_at = data_at.checked_add(size).ok_or(FileError::Truncated)?;
    if sum_at + 2 > bytes.len() {
        return Err(FileError::Truncated);
    }
    let data = &bytes[data_at..sum_at];
    let sum = u16::from_le_bytes([bytes[sum_at], bytes[sum_at + 1]]);
    if checksum(data) != sum {
        return Err(FileError::Checksum);
    }
    Ok(data.to_vec())
}

fn parse_flash(bytes: &[u8]) -> Result<Document, FileError> {
    let mut pos = 0;
    let mut parts = Vec::new();
    let mut model = Model::Ti89;
    while pos + 8 <= bytes.len() && bytes[pos..].starts_with(b"**TIFL**") {
        if pos + 78 > bytes.len() {
            return Err(FileError::Truncated);
        }
        let name = text(&bytes[pos + 17..pos + 25]);
        let device = bytes[pos + 48];
        let data_type = bytes[pos + 49];
        let hw_id = bytes[pos + 73];
        let len = u32::from_le_bytes(bytes[pos + 74..pos + 78].try_into().unwrap()) as usize;
        if len > MAX_FLASH {
            return Err(FileError::TooLarge);
        }
        let start = pos + 78;
        let end = start.checked_add(len).ok_or(FileError::Truncated)?;
        if end > bytes.len() {
            return Err(FileError::Truncated);
        }
        if !matches!(data_type, AMS | APP | CERT | LICENSE) {
            return Err(FileError::BadSignature);
        }
        model = model_from_device(device, hw_id);
        parts.push(FlashPart {
            name,
            data_type,
            device,
            hw_id,
            data: bytes[start..end].to_vec(),
        });
        pos = end;
    }
    if parts.is_empty() {
        return Err(FileError::BadSignature);
    }
    Ok(Document::Flash { model, parts })
}

fn parse_bundle(bytes: &[u8]) -> Result<Document, FileError> {
    let mut docs = Vec::new();
    for (_name, data) in read_zip(bytes)? {
        docs.push(parse(&data)?);
    }
    if docs.is_empty() {
        return Err(FileError::Empty);
    }
    Ok(Document::Bundle(docs))
}

fn write_variables(model: Model, comment: &str, entries: &[Variable]) -> Vec<u8> {
    let groups = grouped(entries);
    let multi = entries.len() > 1;
    let rows = if multi {
        entries.len() + groups.len()
    } else {
        1
    };
    let mut offset = (0x3C + 16 * rows + 6) as u32;
    let mut out = Vec::new();
    out.extend_from_slice(signature(model));
    out.extend_from_slice(&[1, 0]);
    let folder = entries
        .first()
        .map(|entry| entry.folder.as_str())
        .unwrap_or("");
    pad(&mut out, &to_bytes(folder), 8);
    pad(&mut out, &to_bytes(comment), 40);
    push_u16(&mut out, rows as u16);
    if multi {
        for (folder, indexes) in &groups {
            push_u32(&mut out, offset);
            pad(&mut out, &to_bytes(folder), 8);
            out.push(FOLDER);
            out.push(0);
            push_u16(&mut out, indexes.len() as u16);
            for index in indexes {
                let entry = &entries[*index];
                push_u32(&mut out, offset);
                pad(&mut out, &to_bytes(&entry.name), 8);
                out.push(entry.kind);
                out.push(if entry.attr == 3 { 3 } else { entry.attr });
                push_u16(&mut out, 0);
                offset += entry.data.len() as u32 + 6;
            }
        }
    } else if let Some(entry) = entries.first() {
        push_u32(&mut out, offset);
        pad(&mut out, &to_bytes(&entry.name), 8);
        out.push(entry.kind);
        out.push(if entry.attr == 3 { 3 } else { entry.attr });
        push_u16(&mut out, 0);
        offset += entry.data.len() as u32 + 6;
    }
    push_u32(&mut out, offset);
    push_u16(&mut out, 0x5AA5);
    let order: Vec<&Variable> = if multi {
        groups
            .iter()
            .flat_map(|(_, indexes)| indexes.iter().map(|index| &entries[*index]))
            .collect()
    } else {
        entries.iter().collect()
    };
    for entry in order {
        push_u32(&mut out, 0);
        out.extend_from_slice(&entry.data);
        push_u16(&mut out, checksum(&entry.data));
    }
    out
}

fn write_backup(model: Model, comment: &str, rom_version: &str, kind: u8, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(signature(model));
    out.extend_from_slice(&[1, 0]);
    pad(&mut out, b"", 8);
    pad(&mut out, &to_bytes(comment), 40);
    push_u16(&mut out, 1);
    push_u32(&mut out, 0x52);
    pad(&mut out, &to_bytes(rom_version), 8);
    push_u16(&mut out, u16::from(kind));
    push_u16(&mut out, 0);
    push_u32(&mut out, data.len() as u32 + 0x52 + 2);
    push_u16(&mut out, 0x5AA5);
    out.extend_from_slice(data);
    push_u16(&mut out, checksum(data));
    out
}

fn write_flash(parts: &[FlashPart]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in parts {
        out.extend_from_slice(b"**TIFL**");
        out.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        push_u16(&mut out, 0);
        let name = to_bytes(&part.name);
        out.push(name.len().min(8) as u8);
        pad(&mut out, &name, 8);
        pad(&mut out, b"", 23);
        out.push(part.device);
        out.push(part.data_type);
        pad(&mut out, b"", 23);
        out.push(part.hw_id);
        push_u32(&mut out, part.data.len() as u32);
        out.extend_from_slice(&part.data);
    }
    out
}

fn grouped(entries: &[Variable]) -> Vec<(String, Vec<usize>)> {
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Some((_, indexes)) = groups
            .iter_mut()
            .find(|(folder, _)| folder == &entry.folder)
        {
            indexes.push(index);
        } else {
            groups.push((entry.folder.clone(), vec![index]));
        }
    }
    groups
}

fn model_of(sig: &[u8]) -> Option<Model> {
    match sig {
        b"**TI89**" => Some(Model::Ti89),
        b"**TI92**" => Some(Model::Ti92),
        b"**TI92P*" => Some(Model::Ti92p),
        b"**V200**" => Some(Model::V200),
        _ => None,
    }
}

fn signature(model: Model) -> &'static [u8] {
    match model {
        Model::Ti89 | Model::Ti89t => b"**TI89**",
        Model::Ti92 => b"**TI92**",
        Model::Ti92p => b"**TI92P*",
        Model::V200 => b"**V200**",
    }
}

fn model_from_device(device: u8, hw_id: u8) -> Model {
    match (device, hw_id) {
        (0x88, 8) => Model::V200,
        (0x88, _) => Model::Ti92p,
        (_, 9) => Model::Ti89t,
        _ => Model::Ti89,
    }
}

fn text(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    from_bytes(&bytes[..end])
}

fn pad(out: &mut Vec<u8>, bytes: &[u8], width: usize) {
    let n = bytes.len().min(width);
    out.extend_from_slice(&bytes[..n]);
    out.resize(out.len() + (width - n), 0);
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn read_zip(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, FileError> {
    let mut pos = 0;
    let mut files = Vec::new();
    while pos + 4 <= bytes.len() && &bytes[pos..pos + 4] == b"PK\x03\x04" {
        if pos + 30 > bytes.len() {
            return Err(FileError::Truncated);
        }
        let method = u16::from_le_bytes([bytes[pos + 8], bytes[pos + 9]]);
        let size = u32::from_le_bytes(bytes[pos + 18..pos + 22].try_into().unwrap()) as usize;
        let name_len = u16::from_le_bytes([bytes[pos + 26], bytes[pos + 27]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]) as usize;
        let name_at = pos + 30;
        let data_at = name_at + name_len + extra_len;
        let data_end = data_at + size;
        if data_end > bytes.len() {
            return Err(FileError::Truncated);
        }
        if method != 0 {
            return Err(FileError::Compressed);
        }
        let name = String::from_utf8_lossy(&bytes[name_at..name_at + name_len]).into_owned();
        files.push((name, bytes[data_at..data_end].to_vec()));
        pos = data_end;
    }
    if files.is_empty() {
        return Err(FileError::BadSignature);
    }
    Ok(files)
}

fn write_zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut local = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let offset = local.len() as u32;
        let crc = crc32(data);
        let name_bytes = name.as_bytes();
        local.extend_from_slice(b"PK\x03\x04");
        push_u16(&mut local, 20);
        push_u16(&mut local, 0);
        push_u16(&mut local, 0);
        push_u16(&mut local, 0);
        push_u16(&mut local, 0);
        push_u32(&mut local, crc);
        push_u32(&mut local, data.len() as u32);
        push_u32(&mut local, data.len() as u32);
        push_u16(&mut local, name_bytes.len() as u16);
        push_u16(&mut local, 0);
        local.extend_from_slice(name_bytes);
        local.extend_from_slice(data);

        central.extend_from_slice(b"PK\x01\x02");
        push_u16(&mut central, 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, crc);
        push_u32(&mut central, data.len() as u32);
        push_u32(&mut central, data.len() as u32);
        push_u16(&mut central, name_bytes.len() as u16);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, offset);
        central.extend_from_slice(name_bytes);
    }
    let directory_at = local.len() as u32;
    let directory_len = central.len() as u32;
    let count = files.len() as u16;
    local.extend_from_slice(&central);
    local.extend_from_slice(b"PK\x05\x06");
    push_u16(&mut local, 0);
    push_u16(&mut local, 0);
    push_u16(&mut local, count);
    push_u16(&mut local, count);
    push_u32(&mut local, directory_len);
    push_u32(&mut local, directory_at);
    push_u16(&mut local, 0);
    local
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}
