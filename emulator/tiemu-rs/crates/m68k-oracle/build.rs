//! Generate and compile TiEmu's 68000 core exactly as its own makefile does.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn run(cmd: &mut Command) {
    let status = cmd.status().unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    assert!(status.success(), "{cmd:?} failed");
}

fn main() {
    let here = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let uae = here.join("../../../src/core/uae").canonicalize().expect("TiEmu sources");
    println!("cargo:rerun-if-changed=csrc");
    println!("cargo:rerun-if-changed={}", uae.display());
    let gcc = || {
        let mut c = Command::new("cc");
        c.args(["-w", "-std=gnu89", "-fcommon", "-fno-strict-aliasing", "-fwrapv"])
            .arg("-I").arg(here.join("csrc/stub"))
            .arg("-I").arg(&uae)
            .arg("-I").arg(uae.join("../ti_hw"));
        c
    };
    run(gcc().arg("-o").arg(out.join("build68k")).arg(uae.join("build68k.c")));
    let table = std::fs::File::open(uae.join("table68k")).unwrap();
    let defs = std::fs::File::create(out.join("cpudefs.c")).unwrap();
    run(Command::new(out.join("build68k")).stdin(table).stdout(defs));
    let shared = ["readcpu.c", "missing.c", "xmalloc.c"].map(|f| uae.join(f));
    run(gcc().arg("-o").arg(out.join("gencpu")).arg(uae.join("gencpu.c")).args(&shared).arg(out.join("cpudefs.c")));
    run(Command::new(out.join("gencpu")).current_dir(&out).stdout(Stdio::null()));
    let mut objects = Vec::new();
    let mut build = |src: &Path, name: &str, define: Option<String>| {
        let obj = out.join(format!("{name}.o"));
        let mut c = gcc();
        c.arg("-O1").arg("-I").arg(&out).arg("-c").arg(src).arg("-o").arg(&obj);
        if let Some(d) = define {
            c.arg(d);
        }
        run(&mut c);
        objects.push(obj);
    };
    for part in 1..=8 {
        build(&out.join("cpuemu.c"), &format!("cpuemu{part}"), Some(format!("-DPART_{part}")));
    }
    for name in ["cpustbl", "cpudefs"] {
        build(&out.join(format!("{name}.c")), name, None);
    }
    for name in ["readcpu", "missing", "xmalloc", "fpp", "newcpu"] {
        build(&uae.join(format!("{name}.c")), name, None);
    }
    build(&here.join("csrc/oracle.c"), "oracle", None);
    let lib = out.join("liboracle.a");
    let _ = std::fs::remove_file(&lib);
    run(Command::new("ar").arg("rcs").arg(&lib).args(&objects));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=oracle");
}
