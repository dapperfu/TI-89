//! Boot an OS file without a window, press keys, and write the LCD as PGM files.
//!
//! `headless <os.89u|os.tib|rom> <out-prefix> [KEY|KEY+KEY|wait:N|shot]...`

use m68k::Core;
use std::time::Instant;
use ti68k::{from_upgrade, load, reset_cpu, run_slice, Hardware, Key, Machine, Model};

fn key(name: &str) -> Key {
    use Key::*;
    let all = [
        Down, Right, Up, Left, Shift, Diamond, Second, D3, D2, D1, Z, D6, D5, D4, F3, X, D9, D8, D7,
        Store, Comma, RParen, LParen, F2, T, F1, Power, Multiply, Apps, Clear, F5, Equals, Escape,
        Mode, Plus, Backspace, Negate, Period, D0, F4, Enter1, Minus, On, Alpha, Ee, Catalog, Home,
        Pipe, Divide, Y,
    ];
    all.into_iter()
        .find(|k| format!("{k:?}").eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("unknown key {name}"))
}

fn shot(m: &mut Machine, path: &str) {
    let (w, h) = m.lcd_size();
    let mut out = format!("P5 {w} {h} 255\n").into_bytes();
    out.extend(m.lcd_plane().iter().map(|p| 255 - p));
    std::fs::write(path, out).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bytes = std::fs::read(&args[0]).unwrap();
    let loaded = if let Ok(doc) = tifiles::parse(&bytes) {
        from_upgrade(tifiles::os_image(&doc).expect("OS part"), Model::Ti89t, Hardware::Hw3)
    } else if args[0].ends_with(".tib") {
        from_upgrade(&bytes, Model::Ti89t, Hardware::Hw3)
    } else {
        load(&bytes)
    }
    .expect("image");
    println!("version {}", loaded.version);
    let mut m = loaded.machine;
    let mut cpu = Core::new();
    reset_cpu(&mut m, &mut cpu).unwrap();
    println!("reset pc {:06x} ssp {:06x}", cpu.pc(), cpu.a[7]);
    let run = |m: &mut Machine, cpu: &mut Core, n: u32| {
        for _ in 0..n {
            run_slice(m, cpu);
        }
    };
    let start = Instant::now();
    let mut slices = 0;
    let mut count = 0;
    for step in &args[2..] {
        if let Some(n) = step.strip_prefix("wait:") {
            let n = n.parse().unwrap();
            run(&mut m, &mut cpu, n);
            slices += n;
        } else if step == "shot" {
            shot(&mut m, &format!("{}{count}.pgm", args[1]));
            count += 1;
        } else {
            let keys: Vec<Key> = step.split('+').map(key).collect();
            for k in &keys {
                m.set_key(*k, true);
                run(&mut m, &mut cpu, 3);
            }
            for k in keys.iter().rev() {
                m.set_key(*k, false);
                run(&mut m, &mut cpu, 3);
            }
            slices += 6 * keys.len() as u32;
        }
        println!(
            "{step:>12}: pc {:06x} sr {:04x} halted {} port_stop {} lcd {} contrast {} base {:x}",
            cpu.pc(), cpu.snapshot().sr, cpu.halted, m.port_stopped(), m.screen_on(), m.contrast(), m.lcd_base()
        );
    }
    let wall = start.elapsed().as_secs_f64();
    println!("{:.1}x real time", f64::from(slices) * 0.03 / wall);
    println!("ring {:x?}", m.pc_ring());
}
