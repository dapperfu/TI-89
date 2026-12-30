//! A `.titanium` file that holds calculator programs and no operating system.
//!
//! A saved calculator contains a copy of its OS, so one made with TI's AMS cannot be shared. A pack
//! can: whoever opens it supplies the OS, and the programs travel over the link as usual.
//! SPDX-License-Identifier: GPL-2.0-or-later

use crate::remote::File;

const MAGIC: &[u8] = b"TITANPACK1";
/// Far more than a calculator holds; a limit on what a damaged file can ask for.
const LIMIT: usize = 8 << 20;

pub fn is_pack(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// Pack calculator files. Refuses anything that is not a variable, an operating system above all.
pub fn write(files: &[File]) -> Result<Vec<u8>, String> {
    let mut raw = Vec::new();
    for (name, bytes) in files {
        if !matches!(tifiles::parse(bytes), Ok(tifiles::Document::Variables { .. })) {
            return Err(format!("{name} is not a calculator variable"));
        }
        for part in [name.as_bytes(), bytes] {
            raw.extend((part.len() as u32).to_be_bytes());
            raw.extend(part);
        }
    }
    let mut out = MAGIC.to_vec();
    out.extend(miniz_oxide::deflate::compress_to_vec_zlib(&raw, 9));
    Ok(out)
}

pub fn read(bytes: &[u8]) -> Result<Vec<File>, String> {
    let body = bytes.strip_prefix(MAGIC).ok_or("Not a program pack.")?;
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(body, LIMIT)
        .map_err(|_| "The program pack is damaged.")?;
    let mut rest = &raw[..];
    let mut files = Vec::new();
    while !rest.is_empty() {
        let mut part = || -> Option<Vec<u8>> {
            let (len, tail) = rest.split_first_chunk::<4>()?;
            let (part, tail) = tail.split_at_checked(u32::from_be_bytes(*len) as usize)?;
            rest = tail;
            Some(part.to_vec())
        };
        let (Some(name), Some(data)) = (part(), part()) else {
            return Err("The program pack is damaged.".into());
        };
        files.push((String::from_utf8_lossy(&name).into_owned(), data));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variable(name: &str) -> Vec<u8> {
        tifiles::write(&tifiles::Document::Variables {
            model: tifiles::Model::Ti89,
            comment: String::new(),
            entries: vec![tifiles::Variable {
                folder: "main".into(),
                name: name.into(),
                kind: 0x0c,
                attr: 0,
                data: vec![0, 4, 0, b'o', b'k', 0, 0x2d],
            }],
        })
    }

    #[test]
    fn a_pack_returns_the_same_files() {
        let files = vec![("a.89s".to_string(), variable("a")), ("pφ.89s".into(), variable("b"))];
        let bytes = write(&files).unwrap();
        assert!(is_pack(&bytes));
        assert_eq!(read(&bytes).unwrap(), files);
    }

    #[test]
    fn an_operating_system_is_refused() {
        assert!(write(&[("os.89u".into(), b"**TIFL**junk".to_vec())]).is_err());
        assert!(write(&[("x".into(), vec![0; 64])]).is_err());
    }

    #[test]
    fn damage_is_reported() {
        assert!(read(b"TITANPACK1nonsense").is_err());
        let mut raw = MAGIC.to_vec();
        raw.extend(miniz_oxide::deflate::compress_to_vec_zlib(&[0, 0, 0, 9, 1], 6));
        assert!(read(&raw).is_err());
    }
}
