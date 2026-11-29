//! Lists the files of the Ultrasound software built in (`assets/ultrasnd`)
//! for `src/builtin.rs`, which embeds them.
//!
//! The list has no path of this checkout. Checkouts that share a target
//! directory can share the list too, and the one that wrote it may be
//! gone. Each entry finds its file through `CARGO_MANIFEST_DIR` when the
//! crate is compiled, so it reads the files of the checkout being built.

use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.join("assets/ultrasnd");
    println!("cargo::rerun-if-changed=assets/ultrasnd");

    let mut files = Vec::new();
    collect(&root, &root, &mut files);
    files.sort();
    let mut out = String::from("&[\n");
    for (dos, asset) in &files {
        let asset = format!("/assets/ultrasnd/{asset}");
        out.push_str(&format!(
            "    ({dos:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {asset:?}))),\n"
        ));
    }
    out.push_str("]\n");
    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("ultrasnd.rs");
    std::fs::write(dest, out).unwrap();
}

/// Every file under `dir`, as its DOS path from `root` ("MIDI\ACPIANO.PAT")
/// and its path from `root` with forward slashes ("MIDI/ACPIANO.PAT").
fn collect(root: &Path, dir: &Path, files: &mut Vec<(String, String)>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {}", dir.display(), e));
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(root, &path, files);
            continue;
        }
        let asset = path
            .strip_prefix(root)
            .unwrap()
            .components()
            .map(|c| c.as_os_str().to_str().expect("asset names are ASCII"))
            .collect::<Vec<_>>()
            .join("/");
        files.push((asset.to_ascii_uppercase().replace('/', "\\"), asset));
    }
}
