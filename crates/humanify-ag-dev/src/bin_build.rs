//! The ONE owner of "build the pipeline binary for a commit and say what
//! was built" (docs/dev-harness.md §5, "build-bin across the rename").
//!
//! - The package and binary name come from the CHECKOUT being built, never
//!   from HEAD: a neutrality baseline or a walk hop builds an older commit.
//!   The pipeline crate is `crates/humanify-ag-cli`, and its binary is the
//!   `[[bin]]` whose path is `src/main.rs` in that crate's Cargo.toml. A
//!   checkout without it (from before the crate had that name, or from
//!   before the cutover) is refused.
//! - The record carries the binary's sha256, the commit it was built from
//!   and whether the tree was dirty — the binary block of the identity.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::proc::{Spawn, git, run_ok};

/// The pipeline crate's directory.
const PIPELINE_CRATE: &str = "humanify-ag-cli";

/// A release build of the whole pipeline (cold: ~2.5 min; the deadline
/// covers a loaded box).
pub const BUILD_DEADLINE: Duration = Duration::from_secs(60 * 60);

/// The pipeline crate of a checkout: its package and binary name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PipelineCrate {
    pub package: String,
    pub binary: String,
}

/// What was built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinRecord {
    pub path: PathBuf,
    pub sha256: String,
    /// The full sha of the checkout's HEAD.
    pub commit: String,
    /// The checkout had uncommitted changes to tracked files.
    pub dirty: bool,
    pub name: String,
}

/// Read a pipeline crate's Cargo.toml: `[package] name` and the `[[bin]]`
/// whose `path` is `src/main.rs`. Line-based (the harness does not parse
/// TOML; the one TOML reader is the pipeline's config owner).
pub fn pipeline_crate_from_manifest(cargo_toml: &str) -> Option<PipelineCrate> {
    let mut section = "";
    let mut package = None;
    let mut bin_name: Option<String> = None;
    let mut bins: Vec<(Option<String>, Option<String>)> = Vec::new();
    let value = |line: &str, key: &str| -> Option<String> {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
    };
    for raw in cargo_toml.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            section = if line == "[[bin]]" {
                bins.push((None, None));
                "bin"
            } else if line == "[package]" {
                "package"
            } else {
                "other"
            };
            continue;
        }
        match section {
            "package" => package = package.or_else(|| value(line, "name")),
            "bin" => {
                let last = bins.last_mut().expect("a [[bin]] header came first");
                last.0 = last.0.take().or_else(|| value(line, "name"));
                last.1 = last.1.take().or_else(|| value(line, "path"));
            }
            _ => {}
        }
    }
    for (name, path) in bins {
        if path.as_deref() == Some("src/main.rs") {
            bin_name = name;
        }
    }
    Some(PipelineCrate {
        package: package?,
        binary: bin_name?,
    })
}

/// The pipeline crate of the checkout at `root`.
pub fn pipeline_crate_at(root: &Path) -> Result<PipelineCrate, String> {
    let manifest = root.join("crates").join(PIPELINE_CRATE).join("Cargo.toml");
    let Ok(text) = std::fs::read_to_string(&manifest) else {
        return Err(format!(
            "{} has no pipeline crate (crates/{PIPELINE_CRATE}): a checkout from before \
             the crate had that name, or from before the cutover, is not built",
            root.display()
        ));
    };
    pipeline_crate_from_manifest(&text).ok_or_else(|| {
        format!(
            "{}: no [package] name or no [[bin]] at src/main.rs",
            manifest.display()
        )
    })
}

/// The pipeline crate at `commit` in the repo at `repo`, without a
/// checkout (`git show <commit>:crates/<dir>/Cargo.toml`).
pub fn pipeline_crate_at_commit(repo: &Path, commit: &str) -> Result<PipelineCrate, String> {
    let spec = format!("{commit}:crates/{PIPELINE_CRATE}/Cargo.toml");
    let Ok(text) = git(repo, &["show", &spec]) else {
        return Err(format!(
            "{commit} has no pipeline crate (crates/{PIPELINE_CRATE}): a ref from before \
             the crate had that name, or from before the cutover, is not built"
        ));
    };
    pipeline_crate_from_manifest(&text)
        .ok_or_else(|| format!("{spec}: no [package] name or no [[bin]] at src/main.rs"))
}

/// Build the pipeline at the checkout `root` (`cargo build --release
/// --locked -p <its package>`) and describe the binary. Build output is
/// returned with a failure, never mixed into stdout.
/// `child_path` is the PATH cargo runs with (`env::HostEnv::child_path`:
/// the user-level cargo first).
pub fn build(root: &Path, child_path: &str) -> Result<BinRecord, String> {
    build_with_env(root, &[("PATH".to_string(), child_path.to_string())])
}

/// [`build`], cargo running with `env` set (PATH and anything a caller
/// plants for its children).
pub fn build_with_env(root: &Path, env: &[(String, String)]) -> Result<BinRecord, String> {
    let krate = pipeline_crate_at(root)?;
    let mut spawn = Spawn::new(
        "cargo",
        &["build", "--release", "--locked", "-p", &krate.package],
        BUILD_DEADLINE,
    )
    .cwd(root);
    spawn.env.extend(env.iter().cloned());
    run_ok(&spawn).map_err(|e| format!("cargo build failed in {}: {e}", root.display()))?;
    describe(root, &root.join("target/release").join(&krate.binary))
}

/// The record of an existing binary built from the checkout `root`.
pub fn describe(root: &Path, bin: &Path) -> Result<BinRecord, String> {
    let bytes = std::fs::read(bin).map_err(|e| format!("no binary at {}: {e}", bin.display()))?;
    let name = bin
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string();
    Ok(BinRecord {
        path: bin.to_path_buf(),
        sha256: crate::committed::sha256_hex(&bytes),
        commit: git(root, &["rev-parse", "HEAD"])?,
        dirty: !git(root, &["status", "--porcelain", "--untracked-files=no"])?.is_empty(),
        name,
    })
}

/// Two commit spellings name the same commit (one is a prefix of the
/// other; an empty one is unknown and matches nothing).
pub fn same_commit(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && (a.starts_with(b) || b.starts_with(a))
}

#[cfg(test)]
#[path = "bin_build_test.rs"]
mod bin_build_test;
