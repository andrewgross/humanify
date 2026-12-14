//! The driver's metadata records (eval stats, stage hashes, placement
//! stats, the split ledger) and the stage fingerprint. Bytes held by
//! test/parity/wpb4-vectors.json `writers`, `fingerprints`.
//!
//! Formats: stats, placement stats — indent 2, NO trailing newline; stage
//! hashes — indent 2 WITH a trailing newline; the split ledger — compact,
//! no trailing newline (`SplitLedger::to_json`). The `.humanify/` records
//! are part of the output tree (the split puts their text there): their
//! bytes are pinned by `writers_test`.

use std::path::Path;

use humanify_ag_model::ordered::OrderedMap;
use humanify_ag_model::stats::EvalStats;
use sha2::{Digest, Sha256};

/// `.humanify/` paths.
pub const SPLIT_LEDGER_PATH: &str = ".humanify/split-ledger.json";
pub const PLACEMENT_STATS_PATH: &str = ".humanify/placement-stats.json";
pub const STAGE_HASHES_PATH: &str = ".humanify/stage-hashes.json";
/// `--library-matching report`'s report: a
/// diagnostics-only sidecar, read by no decision.
pub const LIBRARY_REPORT_PATH: &str = ".humanify/library-report.json";

/// The stage fingerprint: the first 16 hex of sha256 over the UTF-8
/// bytes — a stage-boundary fingerprint short enough to compare by eye.
pub fn stage_fingerprint(content: &str) -> String {
    let digest = Sha256::digest(content.as_bytes());
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn write_creating_parent(dest: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(dest, text)
}

/// Serde's pretty JSON (indent 2), no trailing newline.
fn pretty(value: &impl serde::Serialize) -> String {
    serde_json::to_string_pretty(value).expect("a record serializes")
}

/// Write the eval stats file.
pub fn write_eval_stats(dest: &Path, stats: &EvalStats) -> std::io::Result<()> {
    write_creating_parent(dest, &stats.to_file_text())
}

/// The `{afterNaming, afterPlacement}` stage-boundary fingerprints.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageHashes {
    pub after_naming: String,
    pub after_placement: String,
}

/// The stage-hashes file's text.
pub fn stage_hashes_text(hashes: &StageHashes) -> String {
    format!("{}\n", pretty(hashes))
}

/// The placement stats file's fields;
/// `byTier` is keyed by the placement registry, in its order.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementStats {
    pub statements: u64,
    pub files: u64,
    pub folders: u64,
    pub inherited: u64,
    pub residue_locality: u64,
    pub by_tier: OrderedMap<u64>,
    /// Statements filed away from their prior file (the module split with
    /// a prior).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prior_placement: Option<humanify_ag_core::place::prior_moves::PriorMoves>,
    /// Startup functions written in pieces so that a statement the input
    /// moved to another startup function keeps its place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub startup_places: Option<humanify_ag_core::emit::startup_place::StartupCounts>,
}

/// A JSON document, pretty (indent 2) with a trailing newline.
pub fn write_json_file(path: &Path, doc: &serde_json::Value) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(doc).expect("a JSON value serializes");
    write_creating_parent(path, &format!("{text}\n"))
}

/// The placement stats file's text.
pub fn placement_stats_text(stats: &PlacementStats) -> String {
    pretty(stats)
}

/// The `--dump-artifacts` folder on disk: core names the dump's files and
/// writes their bytes through it (`humanify_ag_core::artifact_dump`).
pub struct DumpDir(std::path::PathBuf);

impl DumpDir {
    /// The folder `dir`, made when missing.
    pub fn create(dir: &Path) -> std::io::Result<DumpDir> {
        std::fs::create_dir_all(dir)?;
        Ok(DumpDir(dir.to_path_buf()))
    }
}

impl humanify_ag_core::artifact_dump::DumpFolder for DumpDir {
    fn path(&self) -> &Path {
        &self.0
    }

    fn create(&self, name: &str) -> std::io::Result<Box<dyn std::io::Write + Send>> {
        Ok(Box::new(std::fs::File::create(self.0.join(name))?))
    }

    fn open(&self, name: &str) -> std::io::Result<Box<dyn std::io::Read>> {
        Ok(Box::new(std::fs::File::open(self.0.join(name))?))
    }

    fn remove(&self, name: &str) -> std::io::Result<()> {
        std::fs::remove_file(self.0.join(name))
    }
}

/// `--dump-asks`: the ask log written to `dest` (its folder made when
/// missing). Returns the row count.
pub fn write_ask_log(
    dest: &Path,
    rows: &[humanify_ag_core::artifact_dump::AskRow],
) -> Result<usize, humanify_ag_core::artifact_dump::DumpError> {
    use humanify_ag_core::error::{FileError, FileOp};
    let text = humanify_ag_core::artifact_dump::ask_log(rows)?;
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(FileError::at(FileOp::Mkdir, parent))?;
    }
    std::fs::write(dest, text).map_err(FileError::at(FileOp::Write, dest))?;
    Ok(rows.len())
}
