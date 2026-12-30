use tifiles::{self, Document, FileError, FlashPart, Model, Variable, AMS, APP};

fn expr(folder: &str, name: &str, data: &[u8]) -> Variable {
    Variable {
        folder: folder.to_string(),
        name: name.to_string(),
        kind: 0x00,
        attr: 0,
        data: data.to_vec(),
    }
}

#[test]
fn a_variable_round_trips_with_its_checksum() {
    let doc = Document::Variables {
        model: Model::Ti89,
        comment: "unit".to_string(),
        entries: vec![expr("main", "a", &[1, 2, 3, 4])],
    };
    let parsed = tifiles::parse(&tifiles::write(&doc)).unwrap();
    assert_eq!(parsed, doc);
}

#[test]
fn a_group_keeps_two_folders() {
    let doc = Document::Variables {
        model: Model::Ti92p,
        comment: String::new(),
        entries: vec![expr("main", "a", &[9]), expr("games", "b", &[8, 7])],
    };
    let parsed = tifiles::parse(&tifiles::write(&doc)).unwrap();
    assert_eq!(parsed, doc);
}

#[test]
fn a_backup_is_not_read_as_a_variable() {
    let doc = Document::Backup {
        model: Model::Ti89,
        comment: "bak".to_string(),
        rom_version: "2.09".to_string(),
        kind: tifiles::BACKUP,
        data: vec![0x10, 0x20, 0x30],
    };
    let parsed = tifiles::parse(&tifiles::write(&doc)).unwrap();
    assert_eq!(parsed, doc);
}

#[test]
fn a_changed_checksum_is_rejected() {
    let doc = Document::Variables {
        model: Model::Ti92,
        comment: String::new(),
        entries: vec![expr("", "x", &[1])],
    };
    let mut bytes = tifiles::write(&doc);
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    assert_eq!(tifiles::parse(&bytes), Err(FileError::Checksum));
}

#[test]
fn flash_parts_and_the_os_image_round_trip() {
    let doc = Document::Flash {
        model: Model::Ti89t,
        parts: vec![
            FlashPart {
                name: "basecode".to_string(),
                data_type: AMS,
                device: 0x98,
                hw_id: 9,
                data: vec![0xAA, 0xBB],
            },
            FlashPart {
                name: "app".to_string(),
                data_type: APP,
                device: 0x98,
                hw_id: 9,
                data: vec![0x01],
            },
        ],
    };
    let parsed = tifiles::parse(&tifiles::write(&doc)).unwrap();
    assert_eq!(tifiles::os_image(&parsed), Some(&[0xAA, 0xBB][..]));
    assert_eq!(parsed, doc);
}

#[test]
fn a_stored_group_round_trips_and_a_deflated_one_is_rejected() {
    let doc = Document::Bundle(vec![Document::Variables {
        model: Model::V200,
        comment: String::new(),
        entries: vec![expr("main", "z", &[5])],
    }]);
    let parsed = tifiles::parse(&tifiles::write(&doc)).unwrap();
    assert_eq!(parsed, doc);
    let mut deflated = tifiles::write(&doc);
    deflated[8] = 8;
    assert_eq!(tifiles::parse(&deflated), Err(FileError::Compressed));
}

#[test]
fn a_tib_is_an_os_image_named_from_byte_eight() {
    let mut raw = vec![0; 16];
    raw[8] = 8;
    let doc = tifiles::parse_tib(&raw).unwrap();
    assert_eq!(tifiles::os_image(&doc), Some(raw.as_slice()));
    match doc {
        Document::Flash { model, .. } => assert_eq!(model, Model::V200),
        _ => panic!("tib"),
    }
}

#[test]
fn the_link_name_joins_the_folder_and_stops_at_seventeen_bytes() {
    let var = expr("main", "abcdefghij", &[0]);
    assert_eq!(tifiles::link_name(&var), "main\\abcdefghij");
    let long = expr("foldername", "variablename", &[0]);
    assert_eq!(tifiles::link_name(&long).len(), 17);
}

#[test]
fn a_greek_name_keeps_its_calculator_byte() {
    let doc = Document::Variables {
        model: Model::Ti89,
        comment: String::new(),
        entries: vec![expr("me572", "p\u{91}", &[1])],
    };
    let file = tifiles::write(&doc);
    assert_eq!(&file[0x40..0x43], b"p\x91\0");
    assert_eq!(tifiles::parse(&file).unwrap(), doc);
}
