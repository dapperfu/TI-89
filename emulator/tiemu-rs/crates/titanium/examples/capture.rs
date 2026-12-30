//! Screenshots for documentation: boot an OS, send programs, then run a script of key presses.
//!
//! `capture OS SCRIPT OUTDIR FILE...` sends every FILE over the link, then plays each scene of the
//! script on its own copy of that calculator. Script lines:
//!
//! ```text
//! scene me572           start again from the freshly loaded calculator
//! type rotz(θ)⏎         ⏎ is ENTER
//! key F2                tap a key; `key Second+Escape` holds keys together
//! wait 500              emulated milliseconds
//! shot rotz             OUTDIR/<scene>/rotz.png, the screen at 8 pixels per dot
//! photo rotz            OUTDIR/<scene>/photo-rotz.png, the whole calculator
//! ```
//!
//! SPDX-License-Identifier: GPL-2.0-or-later

use std::path::Path;
use std::time::Instant;

use ti68k::Key;
use titanium::emu::{Emu, LinkEvent};
use titanium::shot::{self, Look, Palette};
use titanium::skin::Skin;

/// Run until the calculator has idled for half a second, or `limit` ms have passed.
fn settle(emu: &mut Emu, limit: u32) {
    let (mut idle, mut spent) = (0, 0);
    while spent < limit && (idle < 50 || emu.typing()) {
        emu.run_ms(10.0);
        spent += 10;
        idle = if emu.cpu.stopped { idle + 1 } else { 0 };
    }
}

fn key(name: &str) -> Key {
    titanium::KEYS
        .into_iter()
        .find(|k| format!("{k:?}") == name)
        .unwrap_or_else(|| panic!("no key named {name}"))
}

fn play(base: &[u8], scene: &str, lines: &[String], out: &Path) {
    let mut emu = Emu::import(base).expect("the loaded calculator");
    let skin = Skin::parse(titanium::SKIN).expect("bundled skin");
    let (light, dark) = Palette::Lcd.colors(&skin);
    let dir = out.join(scene);
    std::fs::create_dir_all(&dir).expect("the output folder");
    for line in lines {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "type" => {
                let unknown = emu.type_text(&rest.replace('⏎', "\n"));
                assert!(unknown.is_empty(), "{scene}: cannot type {unknown}");
                settle(&mut emu, 120_000);
            }
            "key" => {
                emu.tap(&rest.split('+').map(key).collect::<Vec<_>>());
                settle(&mut emu, 60_000);
            }
            "wait" => emu.run_ms(rest.parse().expect("milliseconds")),
            "shot" | "photo" => {
                emu.compose();
                let (name, picture) = if word == "shot" {
                    (format!("{rest}.png"), shot::lcd(&emu.frame, 8, Look::Smooth, light, dark, false))
                } else {
                    let whole = shot::calculator(&skin, &emu.frame, 2, Look::Smooth, light, dark);
                    (format!("photo-{rest}.png"), whole)
                };
                std::fs::write(dir.join(name), shot::png(&picture)).expect("writing a picture");
            }
            _ => panic!("{scene}: unknown line: {line}"),
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [os, script, out, files @ ..] = &args[..] else {
        panic!("usage: capture OS SCRIPT OUTDIR FILE...")
    };
    let start = Instant::now();
    let mut emu = Emu::from_file(&std::fs::read(os).expect("the OS file")).expect("a bootable OS");
    emu.run_ms(9000.0);
    emu.tap(&[Key::Enter1]);
    emu.run_ms(2500.0);
    for path in files {
        let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy();
        emu.send_file(&std::fs::read(path).expect("a program file"), &name).expect("a calculator file");
    }
    let (mut left, mut waited) = (files.len(), 0);
    while left > 0 {
        emu.run_ms(10.0);
        waited += 10;
        for event in std::mem::take(&mut emu.events) {
            left -= 1;
            if let LinkEvent::Failed(why) = event {
                println!("FAILED {why}");
            }
        }
        assert!(waited < 1_200_000, "{left} files never arrived");
    }
    settle(&mut emu, 5000);
    println!("sent {} files in {waited} emulated ms, {:.1?}", files.len(), start.elapsed());
    let base = emu.export();

    let mut scenes: Vec<(String, Vec<String>)> = Vec::new();
    let text = std::fs::read_to_string(script).expect("the script");
    for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        match line.strip_prefix("scene ") {
            Some(name) => scenes.push((name.into(), Vec::new())),
            None => scenes.last_mut().expect("a scene first").1.push(line.into()),
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while let Some((name, lines)) =
                    scenes.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    play(&base, name, lines, Path::new(out));
                }
            });
        }
    });
    println!("{} scenes, {:.1?}", scenes.len(), start.elapsed());
}
