//! Drive a whole session without a window. AMS tests run when `TITANIUM_OS` names an OS file.

use titanium::emu::{Emu, LinkEvent, LCD_H, LCD_W};

fn dump(emu: &mut Emu, name: &str) {
    emu.compose();
    if let Ok(dir) = std::env::var("TITANIUM_SHOTS") {
        let mut out = format!("P5 {LCD_W} {LCD_H} 255\n").into_bytes();
        out.extend(emu.frame.iter().map(|v| 255 - v));
        std::fs::write(format!("{dir}/{name}.pgm"), out).unwrap();
        let skin = titanium::skin::Skin::parse(titanium::SKIN).unwrap();
        let (light, dark) = titanium::shot::Palette::Lcd.colors(&skin);
        let whole = titanium::shot::calculator(&skin, &emu.frame, 1, titanium::shot::Look::Smooth, light, dark);
        std::fs::write(format!("{dir}/{name}.png"), titanium::shot::png(&whole)).unwrap();
        for (look, _) in titanium::shot::Look::ALL {
            let screen = titanium::shot::lcd(&emu.frame, 6, look, light, dark, false);
            std::fs::write(format!("{dir}/{name}-{look:?}.png"), titanium::shot::png(&screen)).unwrap();
        }
    }
}

fn ams() -> Option<Emu> {
    let path = std::env::var("TITANIUM_OS").ok()?;
    let mut emu = Emu::from_file(&std::fs::read(path).unwrap()).unwrap();
    emu.run_ms(9000.0);
    emu.tap(&[ti68k::Key::Enter1]);
    emu.run_ms(2500.0);
    Some(emu)
}

#[test]
fn pedrom_boots_adds_and_survives_a_save() {
    let mut emu = Emu::pedrom();
    assert!(emu.is_pedrom);
    emu.run_ms(8000.0);
    assert_eq!(emu.type_text("\n1+2\n"), "");
    emu.run_ms(1500.0);
    dump(&mut emu, "ped");
    let shown = emu.frame.clone();
    assert!(shown.iter().any(|v| *v == 255));

    let mut again = Emu::restore(&emu.save_ram(), emu.machine.rom().to_vec()).unwrap();
    again.compose();
    assert_eq!(again.frame, shown);
    let mut third = Emu::import(&emu.export()).unwrap();
    third.compose();
    assert_eq!(third.frame, shown);
    // Both copies must keep running identically.
    for e in [&mut again, &mut third] {
        e.type_text("7*6\n");
        e.run_ms(1500.0);
        e.compose();
    }
    assert_eq!(again.frame, third.frame);
    assert_ne!(again.frame, shown);
}

#[test]
fn rewind_undoes_typing() {
    let mut emu = Emu::pedrom();
    emu.run_ms(9000.0);
    emu.compose();
    let before = emu.frame.clone();
    emu.type_text("123");
    emu.run_ms(1500.0);
    emu.compose();
    assert_ne!(before, emu.frame);
    assert!(emu.rewind(4));
    emu.compose();
    assert_eq!(before, emu.frame);
}

#[test]
fn rejects_files_for_other_models() {
    assert!(Emu::from_file(b"hello").is_err());
    assert!(Emu::from_file(&[0xff; 0x20_0000]).is_err());
    assert!(Emu::import(b"TITANIUM1garbage").is_err());
}

#[test]
fn ams_types_every_character() {
    let Some(mut emu) = ams() else { return };
    assert!(emu.os_version.starts_with("AMS"), "{}", emu.os_version);
    for (n, text) in ["abcdefghijklm nopq", "rstuvwxyz ABCXYZ", "[]{}:;\"\\'<>=|.,", "√π°∫∞_!&@≠≤≥θ→¯"]
        .into_iter()
        .enumerate()
    {
        emu.tap(&[ti68k::Key::Clear]);
        assert_eq!(emu.type_text(text), "");
        emu.run_ms(5000.0);
        assert!(!emu.typing());
        dump(&mut emu, &format!("type{n}"));
    }
}

#[test]
fn ams_receives_and_returns_a_variable() {
    let Some(mut emu) = ams() else { return };
    let var = tifiles::write(&tifiles::Document::Variables {
        model: tifiles::Model::Ti89t,
        comment: String::new(),
        entries: vec![tifiles::Variable {
            folder: "main".into(),
            name: "hello".into(),
            kind: 0x0c,
            attr: 0,
            data: [vec![0, 11], vec![0], b"it works".to_vec(), vec![0, 0x2d]].concat(),
        }],
    });
    emu.send_file(&var, "hello.89s").unwrap();
    for _ in 0..200 {
        emu.run_ms(50.0);
        if !emu.events.is_empty() {
            break;
        }
    }
    dump(&mut emu, "link0");
    match emu.events.pop() {
        Some(LinkEvent::Sent(name)) => assert_eq!(name, "hello.89s"),
        Some(LinkEvent::Failed(why)) => panic!("{why}"),
        _ => panic!("no result: {:?}", emu.link_status()),
    }
    emu.run_ms(1000.0);
    emu.type_text("hello\n");
    emu.run_ms(2000.0);
    dump(&mut emu, "link1");
}

/// Dots that stay dark for a second and a half, which leaves out the blinking cursor.
fn steady(emu: &mut Emu) -> Vec<u8> {
    let mut all = vec![255; LCD_W * LCD_H];
    for _ in 0..15 {
        emu.run_ms(100.0);
        emu.compose();
        all.iter_mut().zip(&emu.frame).for_each(|(a, f)| *a = (*a).min(*f));
    }
    all
}

/// The OS scans keys on its own beat, so a tap must register wherever it falls between scans.
#[test]
fn ams_never_misses_a_typed_key() {
    let Some(start) = ams() else { return };
    let base = start.export();
    let text = "{1,2}A[3]b\nx+4\n{5}\n";
    let missed: Vec<u32> = std::thread::scope(|scope| {
        let base = &base;
        let workers: Vec<_> = (0..6)
            .map(|worker| {
                scope.spawn(move || {
                    let run = |phase: u32| {
                        let mut emu = Emu::import(base).unwrap();
                        emu.run_ms(300.0);
                        // Keys reach the calculator on frame boundaries, at an arbitrary phase.
                        emu.run_ms(f64::from(phase));
                        emu.type_text(text);
                        emu.run_ms(9000.0);
                        steady(&mut emu)
                    };
                    let good = run(0);
                    (0..20).map(|i| 1 + worker + i * 6).filter(|p| run(*p) != good).collect::<Vec<_>>()
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    assert!(missed.is_empty(), "keys lost at phases {missed:?} ms");
}

#[test]
fn ams_sends_a_variable_back() {
    let Some(mut emu) = ams() else { return };
    emu.type_text("\"it works\"→hello\n");
    emu.run_ms(5000.0);
    emu.start_receive();
    emu.type_text("sendcalc hello\n");
    for _ in 0..400 {
        emu.run_ms(50.0);
        if !emu.events.is_empty() {
            break;
        }
    }
    dump(&mut emu, "recv");
    let Some(LinkEvent::Received(file)) = emu.events.pop() else {
        panic!("nothing received: {:?}", emu.link_status())
    };
    let Ok(tifiles::Document::Variables { entries, .. }) = tifiles::parse(&file) else {
        panic!("unreadable file")
    };
    assert_eq!((entries[0].name.as_str(), entries[0].kind), ("hello", 0x0c));
    assert!(entries[0].data.windows(8).any(|w| w == b"it works"));
}

/// A page sends its programs as soon as a new OS idles, without anyone pressing a key.
#[test]
fn ams_takes_a_batch_right_after_boot() {
    let Ok(path) = std::env::var("TITANIUM_OS") else { return };
    let mut emu = Emu::from_file(&std::fs::read(path).unwrap()).unwrap();
    // The second name is p and phi in the calculator's own character set.
    let names = ["first", "p\u{91}", "last"];
    let wait = |emu: &mut Emu| {
        let mut waited = 0;
        while !emu.idle() {
            emu.run_ms(10.0);
            waited += 10;
            assert!(waited < 30_000, "never idle");
        }
    };
    wait(&mut emu);
    emu.tap(&[ti68k::Key::Home]);
    wait(&mut emu);
    for name in names {
        let file = tifiles::write(&tifiles::Document::Variables {
            model: tifiles::Model::Ti89t,
            comment: String::new(),
            entries: vec![tifiles::Variable {
                folder: "pack".into(),
                name: name.into(),
                kind: 0x0c,
                attr: 0,
                data: [vec![0, 4], vec![0], b"ok".to_vec(), vec![0, 0x2d]].concat(),
            }],
        });
        emu.send_file(&file, name).unwrap();
    }
    for _ in 0..400 {
        emu.run_ms(50.0);
    }
    dump(&mut emu, "batch");
    let sent = emu.events.iter().filter(|e| matches!(e, LinkEvent::Sent(_))).count();
    assert_eq!(sent, names.len());
}

/// AMS keeps an archived variable and must still take the next file.
#[test]
fn ams_keeps_an_archived_variable_and_goes_on() {
    let Some(mut emu) = ams() else { return };
    let file = |name: &str| {
        tifiles::write(&tifiles::Document::Variables {
            model: tifiles::Model::Ti89t,
            comment: String::new(),
            entries: vec![tifiles::Variable {
                folder: "main".into(),
                name: name.into(),
                kind: 0x0c,
                attr: 3,
                data: [vec![0, 4], vec![0], b"ok".to_vec(), vec![0, 0x2d]].concat(),
            }],
        })
    };
    for name in ["one", "one", "two"] {
        emu.send_file(&file(name), name).unwrap();
    }
    emu.run_ms(20_000.0);
    let seen: Vec<_> = emu
        .events
        .iter()
        .map(|e| match e {
            LinkEvent::Sent(n) => format!("sent {n}"),
            LinkEvent::Kept(n) => format!("kept {n}"),
            _ => "failed".into(),
        })
        .collect();
    assert_eq!(seen, ["sent one", "kept one", "sent two"]);
}

/// A page closed during a transfer saves a calculator that waits for the rest of it.
#[test]
fn ams_recovers_from_a_transfer_cut_short() {
    let Some(mut emu) = ams() else { return };
    let file = |name: &str| {
        tifiles::write(&tifiles::Document::Variables {
            model: tifiles::Model::Ti89t,
            comment: String::new(),
            entries: vec![tifiles::Variable {
                folder: "main".into(),
                name: name.into(),
                kind: 0x0c,
                attr: 0,
                data: [vec![0x0f, 0xa4], vec![0], vec![b'a'; 4001], vec![0, 0x2d]].concat(),
            }],
        })
    };
    emu.send_file(&file("cut"), "cut").unwrap();
    emu.run_ms(150.0);
    assert!(emu.events.is_empty(), "the transfer must still be running");
    let mut emu = Emu::import(&emu.export()).unwrap();
    emu.run_ms(10_000.0);
    assert!(!emu.idle(), "the calculator still waits for the sender");
    let mut waited = 0;
    while !emu.idle() {
        emu.interrupt_if_stuck();
        emu.run_ms(10.0);
        waited += 10;
        assert!(waited < 60_000, "still stuck");
    }
    emu.send_file(&file("next"), "next").unwrap();
    emu.run_ms(5000.0);
    dump(&mut emu, "recovered");
    assert!(matches!(&emu.events[..], [LinkEvent::Sent(name)] if name == "next"));
}
