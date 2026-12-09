//! The e2e stage's pure judgements: the
//! KNOWN-GAP contract and each fixture expectation of `fixture.config.json`
//! (`expect`), checked after every run step passed — so a fixture with a
//! known detection gap is still run, split and booted end to end first.
//!
//! - `bundler` — `humanify-ag detect`'s bundler verdict on the v1 input;
//! - `unpackAdapter` — the toolchain's unpack adapter for it;
//! - `vendor` — the fresh split tree's `vendor/` holds an extracted file;
//! - `splitMethod` — the fresh run's stats file `splitMethod.method`;
//! - `apart` — marker pairs that must sit in DIFFERENT files of `src/`;
//! - `togetherAfter` / `apartAfter` — marker pairs expected in one file,
//!   or in different files, of the NEXT release's tree;
//! - `assets` — app text asset files expected in the fresh tree;
//! - `stays` — markers whose file (under `src/` or `vendor/`) keeps its
//!   path across the release, and the name other files require it under;
//! - `sameLines` — markers whose lines in `src/` read the same in the fresh
//!   tree and in the next release's tree;
//! - `sameOrder` — marker lists that one file of `src/` holds in the
//!   listed order, in the fresh tree and in the next release's tree;
//! - `placement` — markers that must sit in `src/` or `vendor/` and NOT on
//!   the other side.

use std::collections::BTreeMap;

use crate::committed::e2e::Expect;

/// A tree's files, `(relative path, text)`, in tree order.
pub type Files = Vec<(String, String)>;

/// A gap the pipeline HAS today, recorded by a fixture that exposes it.
/// The fixture runs like every other; it must then fail with a message
/// containing `error`. The entry is the contract, both ways
/// ([`judge_known_gap`]): a different failure fails the stage (the gap
/// moved), and a PASS fails it too (the gap is fixed: delete the entry so
/// the fixture gates as a passing case). Keyed by fixture.
#[derive(Clone, Copy, Debug)]
pub struct KnownGap {
    pub fixture: &'static str,
    /// The spec / review / finding item the gap is filed under.
    pub spec: &'static str,
    pub reason: &'static str,
    /// A substring of the failure, exact as the pipeline or harness says it.
    pub error: &'static str,
}

/// Today's known gaps: none.
pub const KNOWN_GAPS: &[KnownGap] = &[];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    KnownGap,
    Fail,
}

#[derive(Debug)]
pub struct Judged {
    pub verdict: Verdict,
    pub message: String,
}

/// `humanify-ag detect --toolchain`'s verdict on one input.
#[derive(Clone, Debug, Default)]
pub struct Detection {
    pub bundler: String,
    pub bundler_tier: Option<String>,
    pub minifier: Option<String>,
    pub unpack_adapter: String,
    pub bundle_layout: Option<String>,
}

/// What the fresh run did, as the expectations read it.
#[derive(Clone, Debug)]
pub struct ObservedRun {
    pub vendor_files: usize,
    pub split_method: Option<String>,
}

/// A value as a JS template literal prints it (`undefined` when absent).
pub fn or_undefined(v: &Option<String>) -> &str {
    v.as_deref().unwrap_or("undefined")
}

/// How a fixture's outcome (`failure`: None when it passed) reads against
/// its known-gap entry, if any.
pub fn judge_known_gap(gap: Option<&KnownGap>, failure: Option<&str>) -> Judged {
    let judged = |verdict, message: String| Judged { verdict, message };
    let Some(gap) = gap else {
        return match failure {
            None => judged(Verdict::Pass, String::new()),
            Some(f) => judged(Verdict::Fail, f.to_string()),
        };
    };
    let Some(failure) = failure else {
        return judged(
            Verdict::Fail,
            format!(
                "known gap \"{}\" ({}) now PASSES — the gap is fixed: delete its KNOWN_GAPS entry in \
                 crates/humanify-ag-dev/src/e2e/expect.rs so the fixture gates as a passing case",
                gap.fixture, gap.spec
            ),
        );
    };
    if !failure.contains(gap.error) {
        return judged(
            Verdict::Fail,
            format!(
                "known gap \"{}\" ({}) changed: expected a failure containing {:?}, got:\n{failure}",
                gap.fixture, gap.spec, gap.error
            ),
        );
    }
    let quoted = failure
        .split('\n')
        .find(|l| l.contains(gap.error))
        .unwrap_or(gap.error);
    judged(
        Verdict::KnownGap,
        format!(
            "KNOWN GAP {} ({}): {}\n    fails as declared: {}",
            gap.fixture,
            gap.spec,
            gap.reason,
            quoted.trim()
        ),
    )
}

/// KNOWN_GAPS entries that name no fixture, or a fixture twice.
pub fn stale_known_gaps(gaps: &[KnownGap], fixtures: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for g in gaps {
        if seen.contains(&g.fixture) {
            out.push(format!("KNOWN_GAPS declares \"{}\" twice", g.fixture));
        } else if !fixtures.iter().any(|f| f == g.fixture) {
            out.push(format!(
                "KNOWN_GAPS entry \"{}\" names no fixture",
                g.fixture
            ));
        }
        seen.push(g.fixture);
    }
    out
}

/// Each detection / toolchain / split expectation the run missed.
pub fn expectation_failures(
    expect: Option<&Expect>,
    observed: &Detection,
    run: &ObservedRun,
) -> Vec<String> {
    let mut out = Vec::new();
    let Some(e) = expect else {
        return out;
    };
    if let Some(b) = &e.bundler
        && observed.bundler != *b
    {
        out.push(format!(
            "detection: bundler is {}, expected {b}",
            observed.bundler
        ));
    }
    if let Some(a) = &e.unpack_adapter
        && observed.unpack_adapter != *a
    {
        out.push(format!(
            "toolchain: unpack adapter is {}, expected {a}",
            observed.unpack_adapter
        ));
    }
    if e.vendor == Some(true) && run.vendor_files == 0 {
        out.push(
            "unpack: the split tree's vendor/ is empty, expected the extracted dependencies".into(),
        );
    }
    if let Some(m) = &e.split_method
        && run.split_method.as_ref() != Some(m)
    {
        out.push(format!(
            "split: the fresh run's split method is {}, expected {m}",
            or_undefined(&run.split_method)
        ));
    }
    out
}

/// The files holding `marker`, in tree order.
fn holders<'a>(files: &'a Files, marker: &str) -> Vec<&'a str> {
    files
        .iter()
        .filter(|(_, text)| text.contains(marker))
        .map(|(f, _)| f.as_str())
        .collect()
}

/// The first file holding `marker`.
fn holder<'a>(files: &'a Files, marker: &str) -> Option<&'a str> {
    holders(files, marker).first().copied()
}

/// A marker pair with the files that hold each marker. A marker no file
/// holds is reported into `out`, and the pair is then `None`.
fn pair_holders<'a>(
    pair: &'a [String],
    files: &'a Files,
    out: &mut Vec<String>,
) -> Option<[(&'a str, Vec<&'a str>); 2]> {
    let marker = |at: usize| pair.get(at).map_or("", String::as_str);
    let held = [0, 1].map(|at| (marker(at), holders(files, marker(at))));
    for (m, hits) in &held {
        if hits.is_empty() {
            out.push(format!("split: no file holds \"{m}\""));
        }
    }
    held.iter()
        .all(|(_, hits)| !hits.is_empty())
        .then_some(held)
}

/// Each `apart` pair that is NOT in separate files.
pub fn apart_failures(pairs: &[Vec<String>], files: &Files) -> Vec<String> {
    let mut out = Vec::new();
    for pair in pairs {
        let Some([(a, in_a), (b, in_b)]) = pair_holders(pair, files, &mut out) else {
            continue;
        };
        if let Some(shared) = in_a.iter().find(|f| in_b.contains(f)) {
            out.push(format!(
                "split: \"{a}\" and \"{b}\" share {shared}, expected separate files"
            ));
        }
    }
    out
}

/// Each `togetherAfter` pair whose markers are first held by two files.
pub fn together_failures(pairs: &[Vec<String>], files: &Files) -> Vec<String> {
    let mut out = Vec::new();
    for pair in pairs {
        let Some([(a, in_a), (b, in_b)]) = pair_holders(pair, files, &mut out) else {
            continue;
        };
        if in_a[0] != in_b[0] {
            out.push(format!(
                "split: \"{a}\" is in {} and \"{b}\" in {}, expected one file",
                in_a[0], in_b[0]
            ));
        }
    }
    out
}

/// Each expected app text asset the tree's file list lacks.
pub fn asset_failures(assets: &[String], files: &[String]) -> Vec<String> {
    assets
        .iter()
        .filter(|a| !files.contains(a))
        .map(|a| format!("unpack: no app text asset {a}"))
        .collect()
}

/// Each `placement` marker not found on its side (`src`, `vendor`).
pub fn placement_failures(
    placement: &BTreeMap<String, Vec<String>>,
    src: &Files,
    vendor: &Files,
) -> Vec<String> {
    let mut out = Vec::new();
    for (side, want, home, away) in [
        ("src", "src/", src, vendor),
        ("vendor", "vendor/", vendor, src),
    ] {
        for m in placement.get(side).into_iter().flatten() {
            if let Some(wrong) = holder(away, m) {
                out.push(format!("placement: \"{m}\" is in {wrong}, expected {want}"));
            } else if holder(home, m).is_none() {
                out.push(format!("placement: no file holds \"{m}\""));
            }
        }
    }
    out
}

/// The file a `require("<spec>")` written in `importer` names.
fn required_file(importer: &str, spec: &str) -> String {
    let mut parts: Vec<&str> = importer.split('/').collect();
    parts.pop();
    for part in spec.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            name => parts.push(name),
        }
    }
    parts.join("/")
}

/// The names the tree's files bind `file` to in a `<name> = require(...)`
/// line, sorted.
fn require_aliases(files: &Files, file: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (importer, text) in files {
        for line in text.lines() {
            let Some((head, rest)) = line.split_once(" = require(\"") else {
                continue;
            };
            let Some((spec, _)) = rest.split_once('"') else {
                continue;
            };
            if required_file(importer, spec) != file {
                continue;
            }
            if let Some(alias) = head.split_whitespace().last() {
                out.push(alias.to_string());
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Each `stays` marker whose file moved between the two releases, or whose
/// file the other files require under another name after it.
pub fn stays_failures(markers: &[String], fresh: &Files, prior: &Files) -> Vec<String> {
    let mut out = Vec::new();
    for m in markers {
        match (holder(fresh, m), holder(prior, m)) {
            (Some(a), Some(b)) if a != b => out.push(format!(
                "unpack: \"{m}\" moved from {a} to {b} across the release"
            )),
            (Some(file), Some(_)) => {
                let (before, after) = (require_aliases(fresh, file), require_aliases(prior, file));
                if before != after {
                    out.push(format!(
                        "unpack: {file} (\"{m}\") is required as {} before the release and as {} after it",
                        before.join(", "),
                        after.join(", ")
                    ));
                }
            }
            _ => out.push(format!("unpack: no file holds \"{m}\" in both releases")),
        }
    }
    out
}

/// The leftover gate over one run's stats file text (None: not written
/// or not read): no identifier may still wear the minifier's name, a
/// scope a direct `eval` or a `with` freezes apart (the stats file's
/// `minifiedLeftovers`: `total` less `reasons.evalFrozen`). `run` names
/// the run in the message.
pub fn leftover_failures(run: &str, stats: Option<&str>) -> Vec<String> {
    let block = stats
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .map(|v| v["minifiedLeftovers"].clone())
        .unwrap_or_default();
    let Some(total) = block["total"].as_u64() else {
        return vec![format!(
            "leftovers: the {run} run's stats file has no minifiedLeftovers block"
        )];
    };
    let left = total.saturating_sub(block["reasons"]["evalFrozen"].as_u64().unwrap_or(0));
    if left == 0 {
        return Vec::new();
    }
    vec![format!(
        "leftovers: {left} identifier(s) of the {run} run still wear the minifier's name outside \
         a frozen scope ({}; first: {})",
        block["reasons"], block["examples"]
    )]
}

/// The trimmed lines holding `marker`, sorted.
fn lines_holding(files: &Files, marker: &str) -> Vec<String> {
    let mut out: Vec<String> = files
        .iter()
        .flat_map(|(_, text)| text.lines())
        .filter(|l| l.contains(marker))
        .map(|l| l.trim().to_string())
        .collect();
    out.sort();
    out
}

/// Each `sameLines` marker whose lines differ between the two releases.
pub fn same_lines_failures(markers: &[String], fresh: &Files, prior: &Files) -> Vec<String> {
    let mut out = Vec::new();
    for m in markers {
        let (a, b) = (lines_holding(fresh, m), lines_holding(prior, m));
        if a.is_empty() {
            out.push(format!("hop: no line holds \"{m}\" in the fresh tree"));
        } else if a != b {
            out.push(format!(
                "hop: the line(s) holding \"{m}\" differ across the release: {a:?} became {b:?}"
            ));
        }
    }
    out
}

/// Where the first line holding `marker` stands: its file and line.
fn first_line<'a>(files: &'a Files, marker: &str) -> Option<(&'a str, usize)> {
    files.iter().find_map(|(file, text)| {
        let line = text.lines().position(|l| l.contains(marker))?;
        Some((file.as_str(), line))
    })
}

/// One tree against one `sameOrder` list.
fn order_failures_in(list: &[String], files: &Files, when: &str, out: &mut Vec<String>) {
    let mut placed = Vec::with_capacity(list.len());
    for marker in list {
        match first_line(files, marker) {
            Some(at) => placed.push((marker, at)),
            None => out.push(format!("hop: no file holds \"{marker}\" ({when})")),
        }
    }
    if placed.len() < list.len() {
        return;
    }
    for pair in placed.windows(2) {
        let ((before, (file, line)), (after, (other, next))) = (pair[0], pair[1]);
        if file != other {
            out.push(format!(
                "hop: \"{before}\" is in {file} and \"{after}\" in {other} ({when}), expected one file"
            ));
        } else if next <= line {
            out.push(format!(
                "hop: \"{after}\" stands before \"{before}\" in {file} ({when}), expected after it"
            ));
        }
    }
}

/// Each `sameOrder` list that a tree does not hold in one file in the
/// listed order.
pub fn order_failures(lists: &[Vec<String>], fresh: &Files, next: &Files) -> Vec<String> {
    let mut out = Vec::new();
    for list in lists {
        order_failures_in(list, fresh, "before the release", &mut out);
        order_failures_in(list, next, "after the release", &mut out);
    }
    out
}

#[cfg(test)]
#[path = "expect_test.rs"]
mod expect_test;
