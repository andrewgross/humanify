//! The run: read both trees and both inputs, label every changed line,
//! and print totals that add up to what `diff -rN` counts.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

use serde_json::json;

use super::kept::{ChangedLine, refine};
use super::{InputFile, Label, Labeller, Tree, Truth};
use crate::runners::tree_diff::{DIAGNOSTIC_ONLY, LINE_DIFF_FLAGS, changed_lines_in_trees_apart};
use humanify_ag_core::place::layout::METADATA_DIR;

const SURFACES: [&str; 4] = ["src", "vendor", "metadata", "other"];
const EXAMPLES_PER_LABEL: usize = 20;
pub const GROUPS: [&str; 6] = ["real", "kept", "input-moved", "noise", "wiring", "unknown"];

pub fn surface(path: &str) -> &'static str {
    match path.split('/').next() {
        Some("src") => "src",
        Some("vendor") => "vendor",
        Some(".humanify") => "metadata",
        _ => "other",
    }
}

fn range(text: &str) -> Option<(u32, u32)> {
    let (first, last) = text.split_once(',').unwrap_or((text, text));
    Some((first.parse().ok()?, last.parse().ok()?))
}

type Hunk = (Vec<u32>, Vec<u32>);

/// Each hunk's changed line numbers of each side, from a normal-format
/// diff.
pub fn hunks(diff: &str) -> Result<Vec<Hunk>, String> {
    let mut out = Vec::new();
    for header in diff
        .lines()
        .filter(|l| l.starts_with(|c: char| c.is_ascii_digit()))
    {
        let parsed = header.find(['a', 'c', 'd']).and_then(|at| {
            Some((
                range(&header[..at])?,
                &header[at..=at],
                range(&header[at + 1..])?,
            ))
        });
        let Some((left, kind, right)) = parsed else {
            return Err(format!("not a diff header: {header}"));
        };
        let lines = |skip: bool, (first, last): (u32, u32)| -> Vec<u32> {
            if skip {
                Vec::new()
            } else {
                (first..=last).collect()
            }
        };
        out.push((lines(kind == "a", left), lines(kind == "d", right)));
    }
    Ok(out)
}

/// The input files a layout record names, read from `dir` and parsed,
/// in name order. A named file that is not there is an error.
pub fn read_input(dir: &Path, names: &[String]) -> Result<Vec<InputFile>, String> {
    let mut names: Vec<&String> = names.iter().collect();
    names.sort();
    names.dedup();
    let mut texts = Vec::new();
    for name in names {
        let path = dir.join(name);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        texts.push((name, String::from_utf8_lossy(&bytes).into_owned()));
    }
    Ok(humanify_ag_core::par::map_ordered(
        &texts,
        |(name, text)| InputFile::parse(name, text),
    ))
}

fn counted(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    !DIAGNOSTIC_ONLY
        .iter()
        .any(|d| d.rsplit('/').next() == Some(name))
}

/// One changed line: its diff hunk, side (true for the to tree), path
/// and line.
type Changed<'a> = (u32, bool, &'a str, u32);

/// The changed lines of two trees.
#[derive(Default)]
struct Diffed<'a> {
    /// Hunks numbered over the whole diff.
    lines: Vec<Changed<'a>>,
    /// Files that are not text, not compared.
    not_text: u64,
}

/// What a run labels.
#[derive(Clone, Copy, Debug)]
pub struct Scope {
    /// A file pair that may differ by more lines is counted by the plain
    /// diff.
    plain_above: u64,
    /// Leave the `.humanify` folder out of both counts. Its lines also bear
    /// on the labels of a few others, so such a card compares only with
    /// another one.
    code_only: bool,
}

impl Scope {
    pub const WHOLE: Scope = Scope {
        plain_above: super::linediff::PLAIN_ABOVE,
        code_only: false,
    };
    pub const CODE_ONLY: Scope = Scope {
        code_only: true,
        ..Scope::WHOLE
    };
}

/// The paths of both trees that the diff counts.
fn counted_paths<'a>(from: &'a Tree, to: &'a Tree, scope: Scope) -> Vec<&'a str> {
    let paths = from.paths().chain(to.paths());
    let in_scope = |p: &&str| counted(p) && !(scope.code_only && surface(p) == "metadata");
    let paths: BTreeSet<&str> = paths.filter(in_scope).collect();
    paths.into_iter().collect()
}

/// The files the plain diff counts: the two versions may differ by more
/// than `plain_above` lines.
fn plain_files<'a>(from: &Tree, to: &Tree, paths: &[&'a str], plain_above: u64) -> Vec<&'a str> {
    let too_far = |path: &&str| match (from.text(path), to.text(path)) {
        (Some(a), Some(b)) => a != b && super::linediff::flags(a, b, plain_above).is_none(),
        _ => false,
    };
    let plain = humanify_ag_core::par::map_ordered(paths, too_far);
    let paths = paths.iter().zip(plain);
    paths.filter(|(_, plain)| *plain).map(|(p, _)| *p).collect()
}

/// The hunks of one path; None when a side is not text.
fn hunks_of(from: &Tree, to: &Tree, path: &str, plain: bool) -> Result<Option<Vec<Hunk>>, String> {
    let (a, b) = (from.text(path), to.text(path));
    if (from.has(path) && a.is_none()) || (to.has(path) && b.is_none()) {
        return Ok(None);
    }
    let (Some(a), Some(b)) = (a, b) else {
        return Ok(Some(vec![(
            (1..=from.line_count(path).unwrap_or(0)).collect(),
            (1..=to.line_count(path).unwrap_or(0)).collect(),
        )]));
    };
    if a == b {
        return Ok(Some(Vec::new()));
    }
    let flags = if plain { &[] } else { LINE_DIFF_FLAGS };
    let diff = humanify_ag_io::diff::normal_diff(a, b, flags);
    hunks(&diff.map_err(|e| format!("{path}: {e}"))?).map(Some)
}

/// Every changed line, the files in `plain` by the plain diff.
fn changed<'a>(
    from: &Tree,
    to: &Tree,
    paths: &[&'a str],
    plain: &[&str],
) -> Result<Diffed<'a>, String> {
    let of_paths = humanify_ag_core::par::map_ordered(paths, |path| {
        hunks_of(from, to, path, plain.contains(path))
    });
    let mut out = Diffed::default();
    let mut hunk = 0;
    for (&path, of_file) in paths.iter().zip(of_paths) {
        let Some(of_file) = of_file? else {
            out.not_text += 1;
            continue;
        };
        for (lines_from, lines_to) in of_file {
            let lines = &mut out.lines;
            lines.extend(lines_from.into_iter().map(|l| (hunk, false, path, l)));
            lines.extend(lines_to.into_iter().map(|l| (hunk, true, path, l)));
            hunk += 1;
        }
    }
    Ok(out)
}

/// What `diff -rN` counts between the two trees on disk, each file by
/// the diff that gave its hunks.
fn diff_total(
    trees: (&Path, &Path),
    paths: &[&str],
    plain: &[&str],
    scope: Scope,
) -> Result<u64, String> {
    let name = |path: &str| -> String { path.rsplit('/').next().unwrap_or(path).to_string() };
    let names: BTreeSet<String> = plain.iter().map(|p| name(p)).collect();
    let apart: Vec<(&str, bool)> = paths
        .iter()
        .filter(|p| names.contains(&name(p)))
        .map(|p| (*p, plain.contains(p)))
        .collect();
    let left_out: &[&str] = if scope.code_only {
        &[METADATA_DIR]
    } else {
        &[]
    };
    changed_lines_in_trees_apart(trees.0, trees.1, &apart, left_out)
}

#[derive(Default)]
struct Tally {
    lines: BTreeMap<(Label, &'static str), u64>,
    examples: BTreeMap<Label, Vec<String>>,
}

impl Tally {
    fn add(&mut self, label: Label, to_side: bool, path: &str, line: u32, text: &str) {
        *self.lines.entry((label, surface(path))).or_default() += 1;
        let examples = self.examples.entry(label).or_default();
        if examples.len() < EXAMPLES_PER_LABEL {
            let sign = if to_side { '+' } else { '-' };
            let short: String = text.chars().take(160).collect();
            examples.push(format!("{sign} {path}:{line}: {short}"));
        }
    }

    fn of(&self, label: Label) -> u64 {
        SURFACES.iter().map(|s| self.cell(label, s)).sum()
    }

    fn cell(&self, label: Label, surface: &'static str) -> u64 {
        self.lines.get(&(label, surface)).copied().unwrap_or(0)
    }

    fn total(&self) -> u64 {
        self.lines.values().sum()
    }
}

fn percent(part: u64, whole: u64) -> String {
    format!("{:.1}%", 100.0 * part as f64 / whole.max(1) as f64)
}

fn table(tally: &Tally) -> String {
    let total = tally.total();
    let mut out = String::new();
    let code = |label: Label| tally.of(label) - tally.cell(label, "metadata");
    let code_total: u64 = Label::ALL.iter().map(|l| code(*l)).sum();
    let _ = writeln!(
        out,
        "{:<11} {:>10} {:>7}   {:>10} {:>7}",
        "group", "all lines", "share", "no .humanify", "share"
    );
    for group in GROUPS {
        let of_group = |count: &dyn Fn(Label) -> u64| -> u64 {
            let in_group = Label::ALL.iter().filter(|l| l.describe().1 == group);
            in_group.map(|l| count(*l)).sum()
        };
        let (all, without) = (of_group(&|l| tally.of(l)), of_group(&code));
        let _ = writeln!(
            out,
            "{group:<11} {all:>10} {:>7}   {without:>10} {:>7}",
            percent(all, total),
            percent(without, code_total)
        );
    }
    let _ = writeln!(
        out,
        "\n{:<22} {:<11} {:>10} {:>7} {:>10} {:>10} {:>10} {:>8}  meaning",
        "label", "group", "lines", "share", "src", "vendor", "metadata", "other"
    );
    let mut labels = Label::ALL;
    labels.sort_by_key(|l| std::cmp::Reverse(tally.of(*l)));
    for label in labels {
        let (name, group, meaning) = label.describe();
        let _ = writeln!(
            out,
            "{name:<22} {group:<11} {:>10} {:>7} {:>10} {:>10} {:>10} {:>8}  {meaning}",
            tally.of(label),
            percent(tally.of(label), total),
            tally.cell(label, "src"),
            tally.cell(label, "vendor"),
            tally.cell(label, "metadata"),
            tally.cell(label, "other"),
        );
    }
    out
}

/// What the card says about the line diff.
fn line_diff_json(plain_above: u64, plain: &[&str]) -> serde_json::Value {
    json!({"algorithm": "minimal", "plainAboveChangedLines": plain_above, "plainFiles": plain})
}

fn as_json(tally: &Tally, diff_total: u64, truth: &Truth) -> serde_json::Value {
    let labels: BTreeMap<&str, serde_json::Value> = Label::ALL
        .iter()
        .map(|l| {
            let by_surface: BTreeMap<&str, u64> =
                SURFACES.iter().map(|s| (*s, tally.cell(*l, s))).collect();
            let (name, group, _) = l.describe();
            let examples = tally.examples.get(l).cloned().unwrap_or_default();
            (name, json!({"group": group, "lines": tally.of(*l), "bySurface": by_surface, "examples": examples}))
        })
        .collect();
    let group_lines = |group: &str, without_metadata: bool| -> u64 {
        let in_group = Label::ALL.iter().filter(|l| l.describe().1 == group);
        let metadata = |l: Label| {
            if without_metadata {
                tally.cell(l, "metadata")
            } else {
                0
            }
        };
        in_group.map(|l| tally.of(*l) - metadata(*l)).sum()
    };
    let groups: BTreeMap<&str, serde_json::Value> = GROUPS
        .iter()
        .map(|g| {
            (
                *g,
                json!({"lines": group_lines(g, false), "outsideMetadata": group_lines(g, true)}),
            )
        })
        .collect();
    json!({"changedLines": tally.total(), "diffSays": diff_total, "unchangedInputPairs": truth.pairs,
        "groups": groups,
        "pairedInputFiles": truth.paired_files(),
        "unpairedInputFiles": {"from": truth.unpaired_files(false), "to": truth.unpaired_files(true)}, "labels": labels})
}

/// One labelled diff.
pub struct Labelled {
    pub report: String,
    pub card: serde_json::Value,
    /// One row per changed line: side, path, line number, label.
    pub lines: String,
    /// Whether the labelled lines add up to what `diff -rN` counts.
    pub adds_up: bool,
}

/// Label every changed line between two trees.
pub fn label_trees(trees: (&Path, &Path), inputs: (&Path, &Path)) -> Result<Labelled, String> {
    label_scope(trees, inputs, Scope::WHOLE)
}

/// A label for every changed line: the counts, one row per line, and how
/// many files are not text.
fn label_changed(
    truth: &Truth,
    (from, to): (&Tree, &Tree),
    paths: &[&str],
    plain: &[&str],
) -> Result<(Tally, String, u64), String> {
    let mut tally = Tally::default();
    let mut lines = String::new();
    let Diffed {
        lines: changed,
        not_text,
    } = changed(from, to, paths, plain)?;
    let held = changed
        .iter()
        .map(|(_, to_side, path, line)| (*to_side, *path, *line));
    let labeller = Labeller::new(truth, from, to).charging(held);
    let text = |to_side: bool, path: &str, line: u32| -> &str {
        let tree = if to_side { to } else { from };
        tree.line(path, line).unwrap_or("")
    };
    let mut labelled: Vec<ChangedLine<'_>> = changed
        .iter()
        .map(|(hunk, to_side, path, line)| ChangedLine {
            hunk: *hunk,
            to_side: *to_side,
            path,
            line: *line,
            text: text(*to_side, path, *line),
            label: labeller.label(*to_side, path, *line),
        })
        .collect();
    refine(&mut labelled);
    super::users::refine(from, to, &mut labelled);
    for ((_, to_side, path, line), row) in changed.iter().zip(&labelled) {
        let side = if *to_side { '+' } else { '-' };
        let name = row.label.describe().0;
        lines.push_str(&format!("{side}\t{path}\t{line}\t{name}\n"));
        tally.add(row.label, *to_side, path, *line, row.text);
    }
    Ok((tally, lines, not_text))
}

/// [`label_trees`] over a scope.
fn label_scope(
    trees: (&Path, &Path),
    inputs: (&Path, &Path),
    scope: Scope,
) -> Result<Labelled, String> {
    let plain_above = scope.plain_above;
    let started = Instant::now();
    let (from, to) = humanify_ag_core::par::join(|| Tree::read(trees.0), || Tree::read(trees.1));
    let (from, to) = (from?, to?);
    let truth = Truth::compare(
        read_input(inputs.0, from.inputs())?,
        read_input(inputs.1, to.inputs())?,
    );
    let read_seconds = started.elapsed().as_secs_f64();
    let paths = counted_paths(&from, &to, scope);
    let plain = plain_files(&from, &to, &paths, plain_above);
    // The two halves of the check that the labels add up: each runs its
    // own diffs.
    let (labels, diff_total) = humanify_ag_core::par::join(
        || label_changed(&truth, (&from, &to), &paths, &plain),
        || diff_total(trees, &paths, &plain, scope),
    );
    let (tally, lines, not_text) = labels?;
    let diff_total = diff_total?;
    let label_seconds = started.elapsed().as_secs_f64() - read_seconds;
    let (paired, files_from, files_to) = truth.file_counts();
    let mut report = format!(
        "diff label: {} -> {}\nchanged lines: {} (diff -rN counts {diff_total})\n\
         unchanged input pairs: {}; input files paired: {paired} of {files_from} -> {files_to}; \
         files that are not text, not compared: {not_text}\n\
         time: read and compare inputs {read_seconds:.1}s, diff and label {label_seconds:.1}s\n\n",
        trees.0.display(),
        trees.1.display(),
        tally.total(),
        truth.pairs,
    );
    if !plain.is_empty() {
        let _ = writeln!(
            report,
            "!! counted by the plain diff: {} (the two versions may differ by more than \
             {plain_above} lines, too many for the minimal diff; compare this card only with \
             cards that name the same files here)\n",
            plain.join(", ")
        );
    }
    if scope.code_only {
        report.push_str(
            "!! code only: .humanify is left out of every count; compare this card only with \
             another code-only card\n\n",
        );
    }
    report.push_str(&table(&tally));
    let mut card = as_json(&tally, diff_total, &truth);
    card["lineDiff"] = line_diff_json(plain_above, &plain);
    if scope.code_only {
        card["leftOut"] = json!([METADATA_DIR]);
    }
    Ok(Labelled {
        report,
        card,
        lines,
        adds_up: tally.total() == diff_total,
    })
}

/// The `diff label` verb: the report text; `Err` when the totals differ
/// from the diff's count. With `out`, the card goes there and the
/// per-line listing beside it as `<out>.lines.tsv`.
pub fn run(
    trees: (&Path, &Path),
    inputs: (&Path, &Path),
    out: Option<&Path>,
) -> Result<String, String> {
    run_scope(trees, inputs, out, Scope::WHOLE)
}

/// [`run`] over a scope.
pub fn run_scope(
    trees: (&Path, &Path),
    inputs: (&Path, &Path),
    out: Option<&Path>,
    scope: Scope,
) -> Result<String, String> {
    let labelled = label_scope(trees, inputs, scope)?;
    if let Some(out) = out {
        std::fs::write(out, format!("{:#}\n", labelled.card))
            .map_err(|e| format!("{}: {e}", out.display()))?;
        let listing = out.with_extension("lines.tsv");
        std::fs::write(&listing, &labelled.lines)
            .map_err(|e| format!("{}: {e}", listing.display()))?;
    }
    if labelled.adds_up {
        Ok(labelled.report)
    } else {
        Err(format!("{}\n{NOT_ADDING_UP}", labelled.report))
    }
}

pub const NOT_ADDING_UP: &str = "!! the labelled lines differ from the diff's count";

#[cfg(test)]
#[path = "report_test.rs"]
mod report_test;
