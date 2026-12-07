//! The run's own count of statements filed away from their prior file.
//!
//! A statement with exactly one prior statement (its PAIR, decided by
//! `place::assign::fossil`'s carried evidence) is unchanged code; when its
//! file differs from the pair's, every line that uses it changes with it.
//! Observation only: the count feeds no decision.

use humanify_ag_model::ordered::bump;
use serde::Serialize;

use crate::modules::vendor_names::package_of_vendor_path;

/// Whether upstream kept a paired statement in the same module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleChange {
    /// The fresh module and the prior one share at least half their
    /// statement hashes.
    Same,
    /// They share less: upstream regrouped the code.
    Regrouped,
    /// The prior module is not known (a pair by name, the eager zone).
    Unknown,
}

/// The one prior statement a fresh statement is paired with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PriorPair {
    pub file: String,
    pub module: ModuleChange,
}

/// Moved statements of one class, by what upstream did to their module.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveSplit {
    pub same_module: u64,
    pub regrouped: u64,
    pub unknown_module: u64,
}

impl MoveSplit {
    fn add(&mut self, module: ModuleChange) {
        match module {
            ModuleChange::Same => self.same_module += 1,
            ModuleChange::Regrouped => self.regrouped += 1,
            ModuleChange::Unknown => self.unknown_module += 1,
        }
    }

    pub fn total(&self) -> u64 {
        self.same_module + self.regrouped + self.unknown_module
    }
}

/// Statements that went from one file to another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MovedFiles {
    pub from: String,
    pub to: String,
    pub statements: u64,
}

/// Paired statements kept in their prior file although the library index
/// claims them for somewhere else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldBack {
    /// Claimed for a package, kept in the app file they were in.
    pub in_app: u64,
    /// Claimed for one package, kept in another package's file.
    pub in_other_package: u64,
    /// Claimed for the package they are in, kept in their prior file
    /// there instead of the claimed region's.
    pub in_prior_vendor_file: u64,
    /// Under `vendor/` with no claim this release: the prior's claim is
    /// gone and the code stayed.
    pub vendor_unclaimed: u64,
}

/// Where the statements with no prior statement went, in modules filed
/// with a prior (`place::assign::fossil`'s neighbour rule).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCode {
    /// New statements the rule looked at.
    pub statements: u64,
    /// Filed in a neighbour's file that is not their module's.
    pub joined: u64,
    /// Filed in a new file made of their run.
    pub in_new_files: u64,
    /// Those new files.
    pub new_files: u64,
    /// Left in their module's file.
    pub stayed: u64,
}

/// The largest file-to-file moves listed.
const TOP_MOVES: usize = 30;

/// The count (`.humanify/placement-stats.json`, `priorPlacement`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriorMoves {
    /// Statements with exactly one prior statement.
    pub paired: u64,
    /// Those whose file is not the prior statement's.
    pub moved: u64,
    /// Moved between two files of one vendor package.
    pub vendor_file: MoveSplit,
    /// Moved between the app and a package, or between two packages.
    pub library_claim: MoveSplit,
    /// Moved between two app files.
    pub app_file: MoveSplit,
    pub held_back: HeldBack,
    pub new_code: NewCode,
    /// The largest moves, most statements first, then by path.
    pub top: Vec<MovedFiles>,
}

/// Count the paired statements whose file in `assignment` is not their
/// pair's. `pairs` is parallel to `assignment`.
pub fn count_prior_moves(pairs: &[Option<PriorPair>], assignment: &[String]) -> PriorMoves {
    let mut out = PriorMoves::default();
    let mut by_files: Vec<((&str, &str), usize)> = Vec::new();
    for (pair, file) in pairs.iter().zip(assignment) {
        let Some(pair) = pair else { continue };
        out.paired += 1;
        if pair.file == *file {
            continue;
        }
        out.moved += 1;
        let class = match (
            package_of_vendor_path(&pair.file),
            package_of_vendor_path(file),
        ) {
            (None, None) => &mut out.app_file,
            (Some(from), Some(to)) if from == to => &mut out.vendor_file,
            _ => &mut out.library_claim,
        };
        class.add(pair.module);
        bump(&mut by_files, &(pair.file.as_str(), file.as_str()));
    }
    by_files.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out.top = by_files
        .into_iter()
        .take(TOP_MOVES)
        .map(|((from, to), n)| MovedFiles {
            from: from.to_string(),
            to: to.to_string(),
            statements: n as u64,
        })
        .collect();
    out
}

#[cfg(test)]
#[path = "prior_moves_test.rs"]
mod prior_moves_test;
