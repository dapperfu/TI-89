//! `pack OUT.titanium FILE...` puts calculator programs into one file to open or link to.
//! SPDX-License-Identifier: GPL-2.0-or-later

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, files @ ..] = &args[..] else { panic!("usage: pack OUT.titanium FILE...") };
    let files: Vec<_> = files
        .iter()
        .map(|path| {
            let name = std::path::Path::new(path).file_name().unwrap_or_default().to_string_lossy();
            (name.into_owned(), std::fs::read(path).expect("a program file"))
        })
        .collect();
    let bytes = titanium::pack::write(&files).expect("calculator programs");
    std::fs::write(out, &bytes).expect("writing the pack");
    println!("{out}: {} programs, {} bytes", files.len(), bytes.len());
}
