//! Bakes in one hash of the source that runs before the split: a state
//! saved after the naming (`src/replay.rs`) is read back only by a binary
//! with the same hash.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

include!("src/replayed_sources.rs");

/// The crates the pipeline binary is built from.
const CRATES: [&str; 6] = [
    "humanify-ag-cli",
    "humanify-ag-core",
    "humanify-ag-index",
    "humanify-ag-io",
    "humanify-ag-llm",
    "humanify-ag-model",
];

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).expect("a source folder reads");
    for entry in entries {
        let path = entry.expect("a folder entry reads").path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn main() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates = here.parent().expect("crates/");
    let mut files = vec![
        crates.join("../Cargo.lock"),
        crates.join("../Cargo.toml"),
        crates.join("../rust-toolchain.toml"),
    ];
    files.retain(|f| f.exists());
    for name in CRATES {
        let root = crates.join(name);
        files.push(root.join("Cargo.toml"));
        files_under(&root.join("src"), &mut files);
        println!("cargo:rerun-if-changed={}", root.display());
    }
    println!(
        "cargo:rerun-if-changed={}",
        crates.join("../Cargo.lock").display()
    );
    let mut names: Vec<(String, PathBuf)> = files
        .into_iter()
        .map(|f| {
            let name = f.strip_prefix(crates).expect("under crates/");
            (name.to_string_lossy().into_owned(), f)
        })
        .filter(|(name, _)| !name.ends_with("_test.rs") && !is_replayed(name))
        .collect();
    names.sort();
    let mut hash = Sha256::new();
    for (name, file) in names {
        let bytes = std::fs::read(&file).expect("a source file reads");
        hash.update(format!("{name}\0{}\0", bytes.len()));
        hash.update(bytes);
    }
    println!(
        "cargo:rustc-env=HUMANIFY_SOURCES_BEFORE_SPLIT={:x}",
        hash.finalize()
    );
}
