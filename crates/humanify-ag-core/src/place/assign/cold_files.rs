//! File sizes of a tree laid out without a previous one.
//!
//! The build's marks give one file per marked module, and where a stretch
//! of code carries no mark its file can hold many source files' code. A
//! file longer than [`LONG_FILE_BYTES`] is cut into runs of neighbouring
//! statements of about [`FILE_BYTES`] each, where the fewest references
//! cross: neighbours in the bundle were neighbours in the sources, and
//! code that refers to each other was written together. The cuts are not
//! the sources' own borders, only sensible ones; a tree with a previous
//! one keeps that tree's files instead.

use std::collections::HashMap;

/// The size a cut aims at, in bytes of formatted text: about 650 lines.
pub(super) const FILE_BYTES: u32 = 28_000;

/// A file up to this size stays whole: about 1,000 lines.
pub(super) const LONG_FILE_BYTES: u32 = 42_000;

/// The most a run may hold, unless it is one statement.
const RUN_MAX_BYTES: u32 = 2 * FILE_BYTES;

/// What a run of no size, or of twice [`FILE_BYTES`], costs in crossing
/// references; the cost grows with the square of the distance.
const SIZE_WEIGHT: f64 = 100.0;

/// A file's statements in bundle order, by position in that list.
pub(super) struct LongFile {
    /// Each statement's size in bytes.
    pub sizes: Vec<u32>,
    /// Two statements of which one refers to the other, once per mention.
    pub references: Vec<(usize, usize)>,
    /// Two statements that stay in one file.
    pub joined: Vec<(usize, usize)>,
}

impl LongFile {
    /// Where the runs after the first one start; empty for a file that
    /// stays whole.
    pub(super) fn cuts(&self) -> Vec<usize> {
        let n = self.sizes.len();
        let mut ends = vec![0u32; n + 1];
        for (i, size) in self.sizes.iter().enumerate() {
            ends[i + 1] = ends[i] + size;
        }
        if ends[n] <= LONG_FILE_BYTES {
            return Vec::new();
        }
        let crossing = spans_over(n, &self.references);
        let held = spans_over(n, &self.joined);
        // The cheapest way to cut the first `j` statements, and where its
        // last run starts.
        let mut best = vec![f64::INFINITY; n + 1];
        let mut start = vec![0usize; n + 1];
        best[0] = 0.0;
        for j in (1..=n).filter(|&j| j == n || held[j] == 0) {
            let cut = if j < n { f64::from(crossing[j]) } else { 0.0 };
            for i in (0..j).rev() {
                if best[i].is_infinite() {
                    continue;
                }
                let bytes = ends[j] - ends[i];
                // A run past the most it may hold is only for statements
                // that cannot be parted.
                if bytes > RUN_MAX_BYTES && i + 1 < j && best[j].is_finite() {
                    break;
                }
                let off = f64::from(bytes) / f64::from(FILE_BYTES) - 1.0;
                let cost = best[i] + cut + SIZE_WEIGHT * off * off;
                if cost < best[j] {
                    best[j] = cost;
                    start[j] = i;
                }
            }
        }
        let mut cuts = Vec::new();
        let mut at = start[n];
        while at > 0 {
            cuts.push(at);
            at = start[at];
        }
        cuts.reverse();
        cuts
    }
}

/// Per gap (the one before statement `j`), how many of `pairs` span it.
fn spans_over(n: usize, pairs: &[(usize, usize)]) -> Vec<u32> {
    let mut change = vec![0i64; n + 1];
    for &(a, b) in pairs.iter().filter(|(a, b)| a != b) {
        change[a.min(b) + 1] += 1;
        change[a.max(b) + 1] -= 1;
    }
    let mut open = 0i64;
    (change.iter())
        .map(|c| {
            open += c;
            open as u32
        })
        .collect()
}

/// The pairs of `members` (positions in it) of which one mentions a name
/// the other declares.
pub(super) fn references_among<'a>(
    members: &[usize],
    mentioned: impl Fn(usize) -> Vec<&'a str>,
    declared_in: &HashMap<&str, usize>,
) -> Vec<(usize, usize)> {
    let at: HashMap<usize, usize> = members.iter().enumerate().map(|(k, &s)| (s, k)).collect();
    let mut out = Vec::new();
    for (k, &s) in members.iter().enumerate() {
        for name in mentioned(s) {
            if let Some(&d) = declared_in.get(name).and_then(|d| at.get(d))
                && d != k
            {
                out.push((k, d));
            }
        }
    }
    out
}

#[cfg(test)]
mod cold_files_test;
