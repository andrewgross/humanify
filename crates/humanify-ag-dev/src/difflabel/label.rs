//! The label of one changed line.
//!
//! Each label belongs to one of the six groups ([`Label::describe`] gives
//! a label's group and meaning). Why some labels sit where they do:
//!
//! - `displaced` is in **kept**, not noise. The line is unchanged input
//!   whose stretch kept its order with every other unchanged stretch of
//!   the file: it did not move. The line diff paired lines of other code
//!   across it (a changed function printed above it now and below it
//!   before) and charged these lines instead of those, and the lines it
//!   would otherwise charge are the other side's same lines in another
//!   place, which is what `kept-moved` is.
//! - **input-moved** is neither an edit nor the pipeline's doing, so it is
//!   in neither real nor noise. From Claude Code 2.1.248 Bun reorders the
//!   statements of a chunk between versions, and the pipeline prints them
//!   in input order: that is `input-reordered`. `input-passed` is code
//!   that stood still while code the input moved passed it.
//! - Code that itself changed chunk and is printed in the same file at
//!   another position is `moved-in-file` unless it is `input-passed`: the
//!   pipeline chose that position. A startup statement keeps its place
//!   when its chunk's startup function is in the same file
//!   (`humanify_ag_core::emit::startup_place`), and keeps its file when
//!   that function is in another file and the previous tree's file sets
//!   the same name, as a part of the function that file exports (the
//!   CommonJS emitter's startup module).
//! - `renamed-by-change` is the part of `renamed` whose differing name is
//!   declared in changed input.
//!
//! The place of an unchanged line is judged through the lines both trees
//! have of its unit ([`links`]); what happened to that place is
//! [`super::order`]'s question. A require or export line is labelled last,
//! from the lines that use it ([`super::users`]).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::order::{Link, Placed, Runs};
use super::truth::Side;
use super::{Origin, Standing, Tree, Truth};

const LOAD_ORDER_PATH: &str = ".humanify/load-order.js";
const MODULE_RECORD_PATH: &str = "vendor/_bun-modules.json";
const ENTRY_PATH: &str = "index.js";

/// Why a line is in the diff. Every changed line gets exactly one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Label {
    InputChanged,
    InputReindented,
    KeptRenamed,
    KeptMoved,
    InputDuplicate,
    InputOutsideUnits,
    MovedFile,
    MovedInFile,
    Renamed,
    Reshaped,
    NotInOtherTree,
    RequireMoved,
    RequireRenamed,
    RequireEdge,
    Export,
    PipelineWritten,
    LinkerMoved,
    ImportsReordered,
    InitCallChanged,
    LinkerRenamed,
    LinkerChanged,
    LinkerUnpaired,
    NoOrigin,
    RequireForChange,
    RequireForKept,
    RequireFollowsNoise,
    ExportForChange,
    ExportForKept,
    ExportFollowsNoise,
    ExportMoved,
    LinkerNewFile,
    LoadOrder,
    EntryMoved,
    EntryNewFile,
    ModuleRecord,
    SharedLine,
    RenamedByChange,
    Repointed,
    InputReordered,
    RequireForInputMove,
    ExportForInputMove,
    Displaced,
    InputRegrouped,
    InputPassed,
}

impl Label {
    pub const ALL: [Label; 44] = [
        Label::InputChanged,
        Label::InputReindented,
        Label::KeptRenamed,
        Label::KeptMoved,
        Label::InputDuplicate,
        Label::InputOutsideUnits,
        Label::MovedFile,
        Label::MovedInFile,
        Label::Renamed,
        Label::Reshaped,
        Label::NotInOtherTree,
        Label::RequireMoved,
        Label::RequireRenamed,
        Label::RequireEdge,
        Label::Export,
        Label::PipelineWritten,
        Label::LinkerMoved,
        Label::ImportsReordered,
        Label::InitCallChanged,
        Label::LinkerRenamed,
        Label::LinkerChanged,
        Label::LinkerUnpaired,
        Label::NoOrigin,
        Label::RequireForChange,
        Label::RequireForKept,
        Label::RequireFollowsNoise,
        Label::ExportForChange,
        Label::ExportForKept,
        Label::ExportFollowsNoise,
        Label::ExportMoved,
        Label::LinkerNewFile,
        Label::LoadOrder,
        Label::EntryMoved,
        Label::EntryNewFile,
        Label::ModuleRecord,
        Label::SharedLine,
        Label::RenamedByChange,
        Label::Repointed,
        Label::InputReordered,
        Label::RequireForInputMove,
        Label::ExportForInputMove,
        Label::Displaced,
        Label::InputRegrouped,
        Label::InputPassed,
    ];

    /// `(name, group, what it means)`.
    pub fn describe(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Label::InputChanged => (
                "input-changed",
                "real",
                "from input code that changed, is new, or was removed, with no like line on the other side",
            ),
            Label::InputReindented => (
                "input-reindented",
                "real",
                "the other side has the same text at another indentation: the code around it was nested differently",
            ),
            Label::KeptRenamed => (
                "kept-renamed",
                "kept",
                "from changed input; the other side has the line in the same hunk, only identifiers differ",
            ),
            Label::KeptMoved => (
                "kept-moved",
                "kept",
                "from changed input; the other side has the line in another hunk, identifiers aside",
            ),
            Label::InputDuplicate => (
                "input-duplicate",
                "unknown",
                "from input code whose text occurs more than once, so it has no certain pair",
            ),
            Label::InputOutsideUnits => (
                "input-outside-units",
                "unknown",
                "from an input import or export statement",
            ),
            Label::MovedFile => (
                "moved-file",
                "noise",
                "unchanged input, same text, now in another file",
            ),
            Label::MovedInFile => (
                "moved-in-file",
                "noise",
                "unchanged input, same text, same file, another position",
            ),
            Label::Renamed => (
                "renamed",
                "noise",
                "unchanged input, only identifiers differ",
            ),
            Label::Reshaped => (
                "reshaped",
                "noise",
                "unchanged input, the pipeline printed other code for it",
            ),
            Label::NotInOtherTree => (
                "not-in-other-tree",
                "noise",
                "unchanged input the other tree has no located lines for",
            ),
            Label::RequireMoved => (
                "require-moved",
                "noise",
                "a require line the file has on both sides, at another position",
            ),
            Label::RequireRenamed => (
                "require-renamed",
                "noise",
                "a require of the same module under another local name",
            ),
            Label::RequireEdge => (
                "require-edge",
                "wiring",
                "a require the file did not have, with no changed line known to use it",
            ),
            Label::Export => (
                "export-line",
                "wiring",
                "an export line with no changed line known to read it",
            ),
            Label::PipelineWritten => (
                "pipeline-written",
                "wiring",
                "other text the pipeline wrote (headers, glue)",
            ),
            Label::LinkerMoved => (
                "linker-moved",
                "noise",
                "linker text the paired input file also has, at another position",
            ),
            Label::ImportsReordered => (
                "imports-reordered",
                "noise",
                "a linker init call the paired input file also has, at another position: the bundler wrote the same imports in another order",
            ),
            Label::InitCallChanged => (
                "init-call-changed",
                "wiring",
                "a linker init call of a chunk the paired input file does not call on the other side: the bundler grouped the code into other chunks",
            ),
            Label::LinkerRenamed => (
                "linker-renamed",
                "noise",
                "linker text the paired input file has with other identifiers",
            ),
            Label::LinkerChanged => (
                "linker-changed",
                "real",
                "linker text the paired input file has no counterpart for: its imports or declarations changed",
            ),
            Label::LinkerUnpaired => (
                "linker-unpaired",
                "unknown",
                "linker text of an unpaired input file that shares code with the other version: the bundler grouped the code into other chunks",
            ),
            Label::NoOrigin => (
                "no-origin",
                "unknown",
                "a file or line the layout record does not cover",
            ),
            Label::RequireForChange => (
                "require-for-change",
                "real",
                "a require the file did not have, used by a line of changed input",
            ),
            Label::RequireForKept => (
                "require-for-kept",
                "kept",
                "a require the file did not have, used by a kept line and by no line of plain change",
            ),
            Label::RequireFollowsNoise => (
                "require-follows-noise",
                "noise",
                "a require the file did not have, used only by noise lines",
            ),
            Label::ExportForChange => (
                "export-for-change",
                "real",
                "an export line read by a line of changed input",
            ),
            Label::ExportForKept => (
                "export-for-kept",
                "kept",
                "an export line read by a kept line and by no line of plain change",
            ),
            Label::ExportFollowsNoise => (
                "export-follows-noise",
                "noise",
                "an export line read only by noise lines",
            ),
            Label::ExportMoved => (
                "export-moved",
                "noise",
                "an export line the file has on both sides, at another position",
            ),
            Label::LinkerNewFile => (
                "linker-new-file",
                "real",
                "linker text of an input file none of whose code is in the other version",
            ),
            Label::EntryMoved => (
                "entry-moved",
                "noise",
                "the entry file's require of a file both trees have, at another position",
            ),
            Label::EntryNewFile => (
                "entry-new-file",
                "real",
                "the entry file's require of a file only this tree has",
            ),
            Label::ModuleRecord => (
                "module-record",
                "wiring",
                "a line of the vendor module record: names the bundle gave",
            ),
            Label::SharedLine => (
                "shared-line",
                "real",
                "the closing line of unchanged code inside changed code, printed differently: the rest of the line is the changed code's",
            ),
            Label::RenamedByChange => (
                "renamed-by-change",
                "noise",
                "unchanged input, only identifiers differ, and a differing name is declared in changed input: the name did not carry over the edit",
            ),
            Label::Repointed => (
                "repointed",
                "real",
                "unchanged input whose name now refers to other code: the old name is still declared, and the new one is declared in changed input",
            ),
            Label::InputReordered => (
                "input-reordered",
                "input-moved",
                "unchanged input, same text, same file, another position: the input has it in another order among its chunk's unchanged code, and the output follows; any other code it changed order with is code the input moved to another chunk",
            ),
            Label::RequireForInputMove => (
                "require-for-input-move",
                "input-moved",
                "a require the file did not have, used by a line the input moved and by no line of change",
            ),
            Label::ExportForInputMove => (
                "export-for-input-move",
                "input-moved",
                "an export line read by a line the input moved and by no line of change",
            ),
            Label::InputRegrouped => (
                "input-regrouped",
                "input-moved",
                "unchanged input, same text, now in another file: the input has its statement in another module, or in another chunk when its module is not known; a name the line reads from another file may be written through that file's import name on one side",
            ),
            Label::InputPassed => (
                "input-passed",
                "input-moved",
                "unchanged input, same text, same file, in the same order with all code the input did not reorder: every stretch it changed order with is code of another chunk that the input moved past it, and the line diff charged these lines instead",
            ),
            Label::Displaced => (
                "displaced",
                "kept",
                "unchanged input, same text, same file, in the same order among the file's unchanged code: the line diff paired lines of other code across it and charged these lines instead",
            ),
            Label::LoadOrder => (
                "load-order",
                "wiring",
                "a line of the load-order file: the bundler's start order",
            ),
        }
    }
}

/// One output line of an unchanged unit.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct UnitLine<'a> {
    offset: u32,
    path: &'a str,
    line: u32,
}

type UnitLines<'a> = BTreeMap<u32, Vec<UnitLine<'a>>>;

/// A unit's lines in one tree, for a unit the two trees print on
/// different numbers of lines.
struct LineSet<'a> {
    exact: BTreeSet<(&'a str, &'a str)>,
    trimmed: BTreeSet<&'a str>,
    masked: BTreeSet<String>,
}

pub struct Labeller<'a> {
    truth: &'a Truth,
    from: &'a Tree,
    to: &'a Tree,
    /// Per side (from, to), per pair.
    unit_lines: [UnitLines<'a>; 2],
    sets: RefCell<BTreeMap<(bool, u32), LineSet<'a>>>,
    /// Per side, per input file.
    linker_lines: [BTreeMap<u32, Vec<Place<'a>>>; 2],
    /// Per side and group (an input file's linker text, an output file's
    /// require lines): how each of its lines is found on the other side.
    wiring: RefCell<BTreeMap<(bool, String), BTreeMap<Place<'a>, Found>>>,
    /// Per side (from, to), per pair: the module of the split that
    /// declares its statements' names; `None` when several do.
    modules: [BTreeMap<u32, Option<u32>>; 2],
    /// Per module of the from tree, the module of the to tree that it
    /// is: each holds most of the other's unchanged statements.
    same_module: BTreeMap<u32, u32>,
    /// Per output file, the lines of unchanged units both trees have in
    /// it; taken when the file's runs are made.
    links: RefCell<BTreeMap<&'a str, Vec<Link>>>,
    /// Per output file, what happened to the place of each run of such
    /// lines.
    runs: RefCell<BTreeMap<&'a str, Runs>>,
    /// Per side (from, to), per output file: the lines the diff holds,
    /// rising.
    charged: [BTreeMap<&'a str, Vec<u32>>; 2],
    /// Per side (from, to), per output file: the names it requires other
    /// files under.
    import_names: RefCell<BTreeMap<(bool, &'a str), BTreeSet<&'a str>>>,
}

/// The line with every identifier-like word replaced by `$`.
pub(super) fn masked(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_word = false;
    let mut word_is_name = false;
    for c in line.chars() {
        let word_char = c.is_alphanumeric() || c == '_' || c == '$';
        if word_char && !in_word {
            word_is_name = !c.is_ascii_digit();
            if word_is_name {
                out.push('$');
            }
        }
        if !word_char || !word_is_name {
            out.push(c);
        }
        in_word = word_char;
    }
    out
}

/// The other tree's lines of one wiring kind in a path it may not have.
fn wiring_lines_in<'a>(tree: &'a Tree, path: &str, kind: Label) -> Vec<Place<'a>> {
    match tree.files_with_rows().find(|p| *p == path) {
        Some(own) => wiring_lines(tree, own, kind),
        None => Vec::new(),
    }
}

fn wiring(text: &str) -> Label {
    let text = text.trim_start();
    let declares = ["const ", "var ", "let "]
        .iter()
        .any(|k| text.starts_with(k));
    let exports = [
        "module.exports",
        "exports.",
        "Object.defineProperty(module.exports",
        "Object.defineProperty(exports",
    ];
    if declares && text.contains("= require(") {
        Label::RequireEdge
    } else if exports.iter().any(|e| text.starts_with(e)) {
        Label::Export
    } else {
        Label::PipelineWritten
    }
}

/// The name a statement calls with no arguments, as the linker writes
/// a chunk's init: `name();` or `(0, module.name)();`.
fn init_callee(text: &str) -> Option<&str> {
    let callee = text.trim().strip_suffix("();")?;
    let callee = callee
        .strip_prefix("(0, ")
        .and_then(|c| c.strip_suffix(')'))
        .unwrap_or(callee);
    let named = !callee.is_empty()
        && callee
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$' | '.'));
    named.then(|| callee.rsplit('.').next().unwrap_or(callee))
}

/// The identifier-like words of a line.
fn words(text: &str) -> impl Iterator<Item = &str> {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    text.split(move |c| !word(c)).filter(|w| !w.is_empty())
}

/// The key of an export table's entry: `KEY: () => value,`.
fn table_key(text: &str) -> Option<&str> {
    let (key, _) = text.trim_start().split_once(": () => ")?;
    let named = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'));
    named.then_some(key)
}

fn is_init_call(text: &str) -> bool {
    init_callee(text).is_some()
}

fn unit_lines<'a>(tree: &'a Tree, side: &Side) -> UnitLines<'a> {
    let mut out = UnitLines::new();
    for path in tree.files_with_rows() {
        for (line, origin) in tree.lines_with_origin(path) {
            let Origin::At(file, offset) = origin else {
                continue;
            };
            if let Standing::Unchanged(pair) = side.at(tree.input_name(file), offset) {
                out.entry(pair)
                    .or_default()
                    .push(UnitLine { offset, path, line });
            }
        }
    }
    out.values_mut().for_each(|lines| lines.sort_unstable());
    out
}

/// A unit's lines in each output file, in the unit's order.
fn by_path<'a>(lines: &[UnitLine<'a>]) -> BTreeMap<&'a str, Vec<UnitLine<'a>>> {
    let mut out: BTreeMap<&str, Vec<UnitLine<'a>>> = BTreeMap::new();
    for line in lines {
        out.entry(line.path).or_default().push(*line);
    }
    out
}

/// The lines of one output file that both trees have of a unit they
/// print on different numbers of lines: every line when the file has
/// the same number on both sides, else the unit's first lines and its
/// last lines there for as long as their text is the same. A statement
/// that is the last one of a startup function on one side carries the
/// function's closing line there, which is why a unit can print on
/// another number of lines.
fn same_lines<'a>(
    from: &[UnitLine<'a>],
    to: &[UnitLine<'a>],
    same_text: &dyn Fn(&UnitLine<'a>, &UnitLine<'a>) -> bool,
) -> Vec<(UnitLine<'a>, UnitLine<'a>)> {
    if from.len() == to.len() {
        return from.iter().copied().zip(to.iter().copied()).collect();
    }
    let same = |(a, b): &(&UnitLine<'a>, &UnitLine<'a>)| same_text(a, b);
    let first = from.iter().zip(to).take_while(same).count();
    let (rest_from, rest_to) = (&from[first..], &to[first..]);
    let last = rest_from.iter().rev().zip(rest_to.iter().rev());
    let last = last.take_while(same).count();
    let firsts = from.iter().zip(to).take(first);
    let lasts = from[from.len() - last..].iter().zip(&to[to.len() - last..]);
    firsts.chain(lasts).map(|(a, b)| (*a, *b)).collect()
}

/// Per output file, the lines both trees have in it of one unit: every
/// line of a unit they print on the same number of lines, else the
/// lines [`same_lines`] pairs.
fn links<'a>(lines: &[UnitLines<'a>; 2], trees: [&'a Tree; 2]) -> BTreeMap<&'a str, Vec<Link>> {
    let text = |tree: &'a Tree, at: &UnitLine<'a>| tree.line(at.path, at.line).unwrap_or("");
    let same_text = |a: &UnitLine<'a>, b: &UnitLine<'a>| text(trees[0], a) == text(trees[1], b);
    let mut out: BTreeMap<&str, Vec<Link>> = BTreeMap::new();
    for (pair, from) in &lines[0] {
        let Some(to) = lines[1].get(pair) else {
            continue;
        };
        let pairs: Vec<(UnitLine<'a>, UnitLine<'a>)> = if from.len() == to.len() {
            let both = from.iter().copied().zip(to.iter().copied());
            both.filter(|(a, b)| a.path == b.path).collect()
        } else {
            let (from, to) = (by_path(from), by_path(to));
            let in_both = from.iter().filter_map(|(path, a)| Some((a, to.get(path)?)));
            in_both
                .flat_map(|(a, b)| same_lines(a, b, &same_text))
                .collect()
        };
        for (a, b) in pairs {
            out.entry(a.path).or_default().push(Link {
                line: (a.line, b.line),
                byte: (a.offset, b.offset),
                pair: *pair,
            });
        }
    }
    out
}

/// Per unchanged pair, the module its statements are in.
fn pair_modules(tree: &Tree, side: &Side) -> BTreeMap<u32, Option<u32>> {
    let mut out: BTreeMap<u32, Option<u32>> = BTreeMap::new();
    for ((file, byte), module) in tree.module_bytes() {
        if let Standing::Unchanged(pair) = side.at(tree.input_name(*file), *byte) {
            let seen = out.entry(pair).or_insert(Some(*module));
            if *seen != Some(*module) {
                *seen = None;
            }
        }
    }
    out
}

/// Each module of the from tree with the module of the to tree that
/// holds most of its unchanged pairs, when that module's choice is this
/// one.
fn same_modules(modules: &[BTreeMap<u32, Option<u32>>; 2]) -> BTreeMap<u32, u32> {
    let mut shared: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for (pair, from) in &modules[0] {
        if let (Some(a), Some(Some(b))) = (from, modules[1].get(pair)) {
            *shared.entry((*a, *b)).or_default() += 1;
        }
    }
    let scores: Vec<(u32, u32, u32)> = shared.into_iter().map(|((a, b), n)| (a, b, n)).collect();
    super::truth::mutual_best(&scores).into_iter().collect()
}

type Place<'a> = (&'a str, u32);

/// Per input file, the lines the linker wrote for it.
fn linker_lines(tree: &Tree) -> BTreeMap<u32, Vec<Place<'_>>> {
    let mut out: BTreeMap<u32, Vec<Place<'_>>> = BTreeMap::new();
    for path in tree.files_with_rows() {
        for (line, origin) in tree.lines_with_origin(path) {
            if let Origin::Linker(file) = origin {
                out.entry(file).or_default().push((path, line));
            }
        }
    }
    out
}

/// A file's lines of one wiring kind: its require or its export lines.
fn wiring_lines<'a>(tree: &'a Tree, path: &'a str, kind: Label) -> Vec<Place<'a>> {
    tree.lines_with_origin(path)
        .filter(|(line, origin)| {
            let text = tree.line(path, *line).unwrap_or("");
            *origin == Origin::Pipeline && wiring(text) == kind
        })
        .map(|(line, _)| (path, line))
        .collect()
}

/// The name a require line gives the file it loads.
fn require_name(text: &str) -> Option<&str> {
    let (declared, _) = text.split_once(" = require(")?;
    declared.trim_start().split(' ').nth(1)
}

/// A line with every read through one of `import_names` written as a
/// plain name: `(0, file.name)(x)` and `file.name` both as `name`.
pub(super) fn unqualified(text: &str, import_names: &BTreeSet<&str>) -> String {
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(is_word) {
        let word_end = rest[start..]
            .find(|c| !is_word(c))
            .map_or(rest.len(), |e| start + e);
        let (word, after) = (&rest[start..word_end], &rest[word_end..]);
        let member = after.strip_prefix('.').filter(|a| a.starts_with(is_word));
        out.push_str(&rest[..start]);
        let qualifier = !out.ends_with('.') && import_names.contains(word);
        match member.filter(|_| qualifier) {
            Some(member) => {
                let name_end = member.find(|c| !is_word(c)).unwrap_or(member.len());
                let called = out.ends_with("(0, ") && member[name_end..].starts_with(')');
                if called {
                    out.truncate(out.len() - "(0, ".len());
                }
                out.push_str(&member[..name_end]);
                rest = &member[name_end + usize::from(called)..];
            }
            None => {
                out.push_str(word);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// What a require line loads.
fn require_target(text: &str) -> String {
    text.split_once("require(")
        .map_or("", |(_, rest)| rest)
        .to_string()
}

/// How a line of one side is found on the other.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Found {
    SameText,
    SameKey,
    Missing,
}

fn counts<'t>(items: impl Iterator<Item = &'t str>) -> BTreeMap<&'t str, u32> {
    let mut out = BTreeMap::new();
    for item in items {
        *out.entry(item).or_default() += 1;
    }
    out
}

/// Per line of `mine` (`(text, key)`): whether the other side has a line
/// of that text left for it, else one of that key.
pub(super) fn match_lines(mine: &[(&str, String)], theirs: &[(&str, String)]) -> Vec<Found> {
    let their_texts = counts(theirs.iter().map(|l| l.0));
    let my_texts = counts(mine.iter().map(|l| l.0));
    let unmatched = |lines: &[(&str, String)], other: &BTreeMap<&str, u32>| -> Vec<bool> {
        let mut seen: BTreeMap<&str, u32> = BTreeMap::new();
        let mut left = Vec::with_capacity(lines.len());
        for line in lines {
            let n = seen.entry(line.0).or_default();
            *n += 1;
            left.push(*n > other.get(line.0).copied().unwrap_or(0));
        }
        left
    };
    let (mine_left, theirs_left) = (unmatched(mine, &their_texts), unmatched(theirs, &my_texts));
    let their_keys = counts(
        theirs
            .iter()
            .zip(&theirs_left)
            .filter(|(_, left)| **left)
            .map(|(l, _)| l.1.as_str()),
    );
    let mut seen: BTreeMap<&str, u32> = BTreeMap::new();
    mine.iter()
        .zip(mine_left)
        .map(|(line, left)| {
            if !left {
                return Found::SameText;
            }
            let n = seen.entry(line.1.as_str()).or_default();
            *n += 1;
            if *n <= their_keys.get(line.1.as_str()).copied().unwrap_or(0) {
                Found::SameKey
            } else {
                Found::Missing
            }
        })
        .collect()
}

fn compare(mine: &str, theirs: &str, same_path: bool) -> Label {
    if mine == theirs {
        if same_path {
            Label::MovedInFile
        } else {
            Label::MovedFile
        }
    } else if mine.trim() == theirs.trim() {
        Label::InputReindented
    } else if masked(mine) == masked(theirs) {
        Label::Renamed
    } else {
        Label::Reshaped
    }
}

impl<'a> Labeller<'a> {
    pub fn new(truth: &'a Truth, from: &'a Tree, to: &'a Tree) -> Labeller<'a> {
        let unit_lines = [unit_lines(from, &truth.from), unit_lines(to, &truth.to)];
        let modules = [pair_modules(from, &truth.from), pair_modules(to, &truth.to)];
        Labeller {
            same_module: same_modules(&modules),
            modules,
            truth,
            from,
            to,
            links: RefCell::new(links(&unit_lines, [from, to])),
            unit_lines,
            sets: RefCell::new(BTreeMap::new()),
            linker_lines: [linker_lines(from), linker_lines(to)],
            wiring: RefCell::new(BTreeMap::new()),
            runs: RefCell::new(BTreeMap::new()),
            charged: [BTreeMap::new(), BTreeMap::new()],
            import_names: RefCell::new(BTreeMap::new()),
        }
    }

    /// The labeller knowing the lines the diff holds, each as (to side,
    /// path, line): a run of lines none of which the diff keeps is then
    /// no reason another run is in the diff ([`Runs`]).
    pub fn charging(mut self, lines: impl Iterator<Item = (bool, &'a str, u32)>) -> Labeller<'a> {
        for (to_side, path, line) in lines {
            let of_side = &mut self.charged[usize::from(to_side)];
            of_side.entry(path).or_default().push(line);
        }
        for lines in self.charged.iter_mut().flat_map(BTreeMap::values_mut) {
            lines.sort_unstable();
            lines.dedup();
        }
        self
    }

    /// Which line a line of one side is among the lines the diff keeps
    /// of its file; `None`: the diff holds it.
    fn kept_rank(&self, to_side: bool, path: &str, line: u32) -> Option<u32> {
        let held = self.charged[usize::from(to_side)].get(path);
        let held = held.map_or(&[][..], Vec::as_slice);
        let before = held.partition_point(|l| *l < line);
        (held.get(before) != Some(&line)).then(|| line - before as u32)
    }

    /// Whether the diff keeps a line of a run of `length` lines as the
    /// line it is on the other side. The lines a diff keeps pair up in
    /// order, so a kept line of each side is the same line when both are
    /// the same number among their file's kept lines.
    fn keeps_a_line(&self, path: &str, first: (u32, u32), length: u32) -> bool {
        (0..length).any(|k| {
            let from = self.kept_rank(false, path, first.0 + k);
            from.is_some() && from == self.kept_rank(true, path, first.1 + k)
        })
    }

    fn tree(&self, to_side: bool) -> &'a Tree {
        if to_side { self.to } else { self.from }
    }

    fn text(&self, to_side: bool, at: &UnitLine<'a>) -> &'a str {
        self.tree(to_side).line(at.path, at.line).unwrap_or("")
    }

    fn against_set(
        &self,
        to_side: bool,
        pair: u32,
        theirs: &[UnitLine<'a>],
        path: &str,
        text: &str,
    ) -> Label {
        let mut sets = self.sets.borrow_mut();
        let set = sets.entry((to_side, pair)).or_insert_with(|| LineSet {
            exact: theirs
                .iter()
                .map(|l| (self.text(!to_side, l), l.path))
                .collect(),
            trimmed: theirs
                .iter()
                .map(|l| self.text(!to_side, l).trim())
                .collect(),
            masked: theirs
                .iter()
                .map(|l| masked(self.text(!to_side, l)))
                .collect(),
        });
        if set.exact.contains(&(text, path)) {
            Label::MovedInFile
        } else if set
            .exact
            .range((text, "")..)
            .next()
            .is_some_and(|(t, _)| *t == text)
        {
            Label::MovedFile
        } else if set.trimmed.contains(text.trim()) {
            Label::InputReindented
        } else if set.masked.contains(&masked(text)) {
            Label::Renamed
        } else {
            Label::Reshaped
        }
    }

    fn side(&self, to_side: bool) -> &'a Side {
        if to_side {
            &self.truth.to
        } else {
            &self.truth.from
        }
    }

    /// Whether a name that differs between two lines of one unchanged
    /// unit belongs to changed input: a top-level name declared there,
    /// or a local of the changed code the unit is inside.
    fn renamed_by_change(
        &self,
        to_side: bool,
        texts: (&str, &str),
        input: &str,
        offset: u32,
    ) -> bool {
        let declared_in_change = |to_side: bool, name: &str| -> Option<bool> {
            let tree = self.tree(to_side);
            let (file, byte) = tree.declared_at(name)?;
            let standing = self.side(to_side).at(tree.input_name(file), byte);
            Some(standing == Standing::Changed)
        };
        let mut local = false;
        for (mine, theirs) in words(texts.0).zip(words(texts.1)) {
            if mine == theirs {
                continue;
            }
            match (
                declared_in_change(to_side, mine),
                declared_in_change(!to_side, theirs),
            ) {
                (Some(true), _) | (_, Some(true)) => return true,
                (None, None) => local = true,
                _ => {}
            }
        }
        local && self.side(to_side).inside_changed(input, offset)
    }

    /// Whether a name that differs between two lines of one unchanged
    /// unit refers to other code: the older name is declared in both
    /// trees, and the newer one only in the newer tree, in changed input.
    fn repointed(&self, to_side: bool, texts: (&str, &str)) -> bool {
        let (from, to) = (self.tree(false), self.tree(true));
        let new_code = |name: &str| {
            let at = to.declared_at(name);
            at.is_some_and(|(file, byte)| {
                self.truth.to.at(to.input_name(file), byte) == Standing::Changed
            })
        };
        words(texts.0).zip(words(texts.1)).any(|(mine, theirs)| {
            let (old, new) = if to_side {
                (theirs, mine)
            } else {
                (mine, theirs)
            };
            old != new
                && from.declared_at(old).is_some()
                && to.declared_at(old).is_some()
                && from.declared_at(new).is_none()
                && new_code(new)
        })
    }

    fn renamed(&self, to_side: bool, texts: (&str, &str), input: &str, offset: u32) -> Label {
        if self.repointed(to_side, texts) {
            Label::Repointed
        } else if self.renamed_by_change(to_side, texts, input, offset) {
            Label::RenamedByChange
        } else {
            Label::Renamed
        }
    }

    /// The label of a line its unit has on both sides in one file, by
    /// what happened to the place of the run of lines it is in. A line
    /// that [`links`] pairs with no line of the other side stays
    /// `moved-in-file`.
    fn moved_in_file(&self, to_side: bool, at: UnitLine<'a>) -> Label {
        let mut runs = self.runs.borrow_mut();
        let of_file = runs.entry(at.path).or_insert_with(|| {
            let links = self.links.borrow_mut().remove(at.path).unwrap_or_default();
            let input = |pair| {
                let files = (
                    self.truth.place(false, pair)?.0,
                    self.truth.place(true, pair)?.0,
                );
                Some((files, self.truth.changed_chunk(pair)))
            };
            let known = self.charged.iter().any(|side| side.contains_key(at.path));
            let charged =
                |line: (u32, u32), length: u32| known && !self.keeps_a_line(at.path, line, length);
            Runs::of(links, &input, &charged)
        });
        match of_file.at(to_side, at.line) {
            Some(Placed::InputMoved) => Label::InputReordered,
            Some(Placed::Kept) => Label::Displaced,
            Some(Placed::Passed) => Label::InputPassed,
            Some(Placed::PipelineMoved) | None => Label::MovedInFile,
        }
    }

    /// Whether the input has a pair's statements in another module than
    /// it had: both modules are known and are not the same module, or
    /// one is not known and the input has the pair in another chunk.
    /// A statement's module is the one the layout record's `modules` list
    /// says declares its names; a statement with no declared name, or
    /// whose names several modules declare, has no known module. A line
    /// that moved file and is not regrouped stays `moved-file`.
    fn regrouped(&self, pair: u32) -> bool {
        let module = |side: usize| self.modules[side].get(&pair).copied().flatten();
        match (module(0), module(1)) {
            (Some(from), Some(to)) => self.same_module.get(&from) != Some(&to),
            _ => self.truth.changed_chunk(pair),
        }
    }

    /// A file's lines with every read through one of the file's import
    /// names written as a plain name.
    fn unqualified(&self, to_side: bool, at: &UnitLine<'a>) -> String {
        let mut names = self.import_names.borrow_mut();
        let of_file = names.entry((to_side, at.path)).or_insert_with(|| {
            let tree = self.tree(to_side);
            let lines = wiring_lines(tree, at.path, Label::RequireEdge);
            let name = |(path, line): Place<'a>| require_name(tree.line(path, line)?);
            lines.into_iter().filter_map(name).collect()
        });
        unqualified(self.text(to_side, at), of_file)
    }

    /// Whether a line differs from its unit's line in another file of
    /// the other tree only in how it writes its reads of other files:
    /// the statement changed file, and what is a plain name in the file
    /// that declares it is read through an import name anywhere else.
    fn requalified_in_another_file(&self, to_side: bool, pair: u32, at: UnitLine<'a>) -> bool {
        let side = usize::from(to_side);
        let (Some(mine), Some(theirs)) = (
            self.unit_lines[side].get(&pair),
            self.unit_lines[1 - side].get(&pair),
        ) else {
            return false;
        };
        let plain = self.unqualified(to_side, &at);
        let same = |other: &UnitLine<'a>| {
            other.path != at.path && self.unqualified(!to_side, other) == plain
        };
        match mine.binary_search(&at) {
            Ok(i) if mine.len() == theirs.len() => same(&theirs[i]),
            _ => theirs.iter().any(same),
        }
    }

    /// The label of a line of an unchanged unit. A regrouped statement's
    /// line whose text differs from the other side's only in how it writes
    /// a read of another file (`beta(z)` and `(0, m.beta)(z)`) is
    /// `input-regrouped` too: the change of file is the whole difference.
    /// The same line of a statement the pipeline moved stays `reshaped`.
    fn unchanged(&self, to_side: bool, pair: u32, at: UnitLine<'a>, input: &str) -> Label {
        match self.unchanged_by_text(to_side, pair, at, input) {
            Label::MovedFile if self.regrouped(pair) => Label::InputRegrouped,
            Label::Reshaped
                if self.regrouped(pair) && self.requalified_in_another_file(to_side, pair, at) =>
            {
                Label::InputRegrouped
            }
            Label::MovedInFile => self.moved_in_file(to_side, at),
            label => label,
        }
    }

    fn unchanged_by_text(&self, to_side: bool, pair: u32, at: UnitLine<'a>, input: &str) -> Label {
        let side = usize::from(to_side);
        let (Some(mine), Some(theirs)) = (
            self.unit_lines[side].get(&pair),
            self.unit_lines[1 - side].get(&pair),
        ) else {
            return Label::NotInOtherTree;
        };
        let text = self.text(to_side, &at);
        if mine.len() != theirs.len() {
            return self.against_set(to_side, pair, theirs, at.path, text);
        }
        let Ok(i) = mine.binary_search(&at) else {
            return Label::NoOrigin;
        };
        let other = self.text(!to_side, &theirs[i]);
        match compare(text, other, theirs[i].path == at.path) {
            Label::Renamed => self.renamed(to_side, (text, other), input, at.offset),
            label => label,
        }
    }

    fn keyed(
        &self,
        to_side: bool,
        lines: &[Place<'a>],
        key: &dyn Fn(bool, &str) -> String,
    ) -> Vec<(&'a str, String)> {
        let text = |place: &Place<'a>| self.tree(to_side).line(place.0, place.1).unwrap_or("");
        let keyed = |p| (text(p), key(to_side, text(p)));
        lines.iter().map(keyed).collect()
    }

    /// How a wiring line is found on the other side, among its group's
    /// lines there.
    fn found(
        &self,
        to_side: bool,
        group: String,
        at: Place<'a>,
        lines: impl FnOnce() -> (Vec<Place<'a>>, Vec<Place<'a>>),
        key: &dyn Fn(bool, &str) -> String,
    ) -> Found {
        let mut wiring = self.wiring.borrow_mut();
        let found = wiring.entry((to_side, group)).or_insert_with(|| {
            let (mine, theirs) = lines();
            let matched = match_lines(
                &self.keyed(to_side, &mine, key),
                &self.keyed(!to_side, &theirs, key),
            );
            mine.into_iter().zip(matched).collect()
        });
        found.get(&at).copied().unwrap_or(Found::Missing)
    }

    fn linker(&self, to_side: bool, file: u32, at: Place<'a>) -> Label {
        let side = usize::from(to_side);
        let name = self.tree(to_side).input_name(file);
        let lines = || {
            let partner = self
                .truth
                .paired_file(to_side, name)
                .and_then(|other| self.tree(!to_side).input_index(other));
            let of = |side: usize, file: Option<u32>| {
                file.and_then(|f| self.linker_lines[side].get(&f))
                    .cloned()
                    .unwrap_or_default()
            };
            (of(side, Some(file)), of(1 - side, partner))
        };
        if self.truth.paired_file(to_side, name).is_none() {
            return if self.truth.has_unchanged_code(to_side, name) {
                Label::LinkerUnpaired
            } else {
                Label::LinkerNewFile
            };
        }
        let text = self.tree(to_side).line(at.0, at.1).unwrap_or("");
        let key = |side: bool, text: &str| self.linker_key(side, text);
        match self.found(to_side, format!("linker {name}"), at, lines, &key) {
            Found::SameText if is_init_call(text) => Label::ImportsReordered,
            Found::SameText => Label::LinkerMoved,
            Found::SameKey => Label::LinkerRenamed,
            Found::Missing if self.called_chunk(to_side, text).is_some() => Label::InitCallChanged,
            Found::Missing => Label::LinkerChanged,
        }
    }

    /// The input file whose init a linker line calls, named as the to
    /// side names it; `None` when the line is no known init's call.
    fn called_chunk(&self, to_side: bool, text: &str) -> Option<String> {
        let tree = self.tree(to_side);
        let name = tree.input_name(tree.init_chunk(init_callee(text)?)?);
        Some(match self.truth.paired_file(to_side, name) {
            _ if to_side => format!("call {name}"),
            Some(partner) => format!("call {partner}"),
            None => format!("call of the from side {name}"),
        })
    }

    /// What pairs a linker line with one of the other side: the chunk an
    /// init call calls, else the line with its names set aside.
    fn linker_key(&self, to_side: bool, text: &str) -> String {
        self.called_chunk(to_side, text)
            .or_else(|| table_key(text).map(|key| format!("entry {key}")))
            .unwrap_or_else(|| masked(text))
    }

    fn require(&self, to_side: bool, at: Place<'a>) -> Label {
        let key = |_: bool, text: &str| require_target(text);
        let lines = || self.wiring_lines(to_side, at.0, Label::RequireEdge);
        match self.found(to_side, format!("require {}", at.0), at, lines, &key) {
            Found::SameText => Label::RequireMoved,
            Found::SameKey => Label::RequireRenamed,
            Found::Missing => Label::RequireEdge,
        }
    }

    fn wiring_lines(
        &self,
        to_side: bool,
        path: &'a str,
        kind: Label,
    ) -> (Vec<Place<'a>>, Vec<Place<'a>>) {
        (
            wiring_lines(self.tree(to_side), path, kind),
            wiring_lines_in(self.tree(!to_side), path, kind),
        )
    }

    fn export(&self, to_side: bool, at: Place<'a>) -> Label {
        let key = |_: bool, _: &str| String::new();
        let lines = || self.wiring_lines(to_side, at.0, Label::Export);
        match self.found(to_side, format!("export {}", at.0), at, lines, &key) {
            Found::SameText => Label::ExportMoved,
            Found::SameKey | Found::Missing => Label::Export,
        }
    }

    fn pipeline(&self, to_side: bool, at: Place<'a>) -> Label {
        match wiring(self.tree(to_side).line(at.0, at.1).unwrap_or("")) {
            Label::RequireEdge => self.require(to_side, at),
            Label::Export => self.export(to_side, at),
            other => other,
        }
    }

    /// The label of a line the layout record does not cover.
    fn uncovered(&self, to_side: bool, path: &str, line: u32) -> Label {
        let text = self.tree(to_side).line(path, line).unwrap_or("");
        let required = text
            .strip_prefix("require(\"./")
            .and_then(|rest| rest.strip_suffix("\");"));
        match (path, required) {
            (LOAD_ORDER_PATH, _) => Label::LoadOrder,
            (MODULE_RECORD_PATH, _) => Label::ModuleRecord,
            (ENTRY_PATH, Some(file)) if self.tree(!to_side).has(file) => Label::EntryMoved,
            (ENTRY_PATH, Some(_)) => Label::EntryNewFile,
            _ => Label::NoOrigin,
        }
    }

    /// The label of one line (1-based) of a file of one tree.
    pub fn label(&self, to_side: bool, path: &'a str, line: u32) -> Label {
        let tree = self.tree(to_side);
        let side = if to_side {
            &self.truth.to
        } else {
            &self.truth.from
        };
        match tree.origin(path, line) {
            None => self.uncovered(to_side, path, line),
            Some(Origin::Pipeline) => self.pipeline(to_side, (path, line)),
            Some(Origin::Linker(file)) => self.linker(to_side, file, (path, line)),
            Some(Origin::At(file, offset)) => match side.at(tree.input_name(file), offset) {
                Standing::Unchanged(pair) => {
                    let at = UnitLine { offset, path, line };
                    let label = self.unchanged(to_side, pair, at, tree.input_name(file));
                    let closes = tree
                        .line(path, line)
                        .is_some_and(|t| t.trim_start().starts_with(['}', ')', ']']));
                    let shared = label == Label::Reshaped
                        && closes
                        && side.inside_changed(tree.input_name(file), offset);
                    if shared { Label::SharedLine } else { label }
                }
                Standing::Duplicate => Label::InputDuplicate,
                Standing::Changed => Label::InputChanged,
                Standing::OutsideUnits => Label::InputOutsideUnits,
                Standing::UnknownFile => Label::NoOrigin,
            },
        }
    }
}

#[cfg(test)]
#[path = "label_test.rs"]
mod label_test;
