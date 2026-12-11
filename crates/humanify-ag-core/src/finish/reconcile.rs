//! Post-split prior-diff reconciliation in its TEXT form.
//!
//! Each emitted split file is reconciled against the prior release's file
//! at the same path: the reconcile tiers ([`crate::naming::reconcile`])
//! scoped to one file (~20 candidates instead of the bundle's ~60,000).
//! Renames land in the file's rename overlay; the TEXT is then rewritten at
//! every identifier position whose name changed (shorthand-aware), never
//! re-generated, and the rewrite must re-parse to the same structural
//! signature or the file ships as emitted. A rename patches the
//! `emitNames` of its own statement and `nameToFiles`; `emitHashes`
//! stay, the statement hash masks names.
//!
//! A file's renames are a proposal until the named text has taken them
//! ([`super::carry`]): the stage's driver hands the ones it refused back
//! as [`Denied`] and those files are reconciled again without them, so a
//! binding has one name in the file, the named text and the ledger.
//!
//! Best-effort throughout: any failure is a DISCARD of that
//! file, never a failed run.
//!
//! The pass halves (perf-inventory item 3): the per-file READ+COMPUTE —
//! read both texts, diff, parse, run the reconcile tiers, rewrite — is
//! pure per-file work (a worker sees only its file's texts, the
//! eligibility set and the file's ledger statement count; it never reads
//! the ledger, which one file's renames patch), so it runs on the rayon
//! pool as plain data out; everything that touches CROSS-FILE state —
//! the ledger patches (`nameToFiles` is shared: one file's patch
//! APPENDS to a list the next file's patch and stale count read), the
//! stale counts, the trail, the claim totals, the changed list and the
//! renames — is re-joined serially in LEDGER FILE order, so the outputs
//! equal a serial run's by construction. The determinism pin over that boundary is
//! `results_are_byte_identical_under_scrambled_completion_order`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use oxc_allocator::Allocator;
use oxc_ast::ast::{BindingPattern, ForStatementLeft, Program, Statement};
use oxc_span::GetSpan;
use oxc_syntax::identifier::{is_identifier_part, is_identifier_start};

use humanify_ag_model::js::cmp_utf16;

use crate::place::ledger::SplitLedger;

use crate::babel_view::DiffLines;
use crate::emit::substitutions::{Substitution, apply_substitutions};
use crate::naming::reconcile::hunks::Differ;
use crate::naming::reconcile::resolve::{IdentSite, identifier_sites, shorthand_key};
use crate::naming::reconcile::{ReconcileOptions, ReconcilePass, reconcile_diff_noise};
use crate::rename::eligibility::Eligibility;
use crate::rename::name_profile::NameProfile;
use crate::rename::validated::RenameState;
use crate::rename::validated::scopes::{BabelScopes, SiteType};
use crate::trail::Anchor;

use super::relink::parse_or_err;
use super::using::is_context_name;
use super::vendor_inherit::file_signature;

/// One rename the pass shipped (`PostSplitRename`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostSplitRename {
    pub file: String,
    pub from_name: String,
    pub to_name: String,
    pub kind: &'static str,
    pub votes: usize,
    pub top_level: bool,
    /// What became of the key the file exports the binding under
    /// ([`super::export_names`]).
    pub key: ExportKey,
    /// The file names this binding by itself — a library import
    /// ([`super::library_names`]), a require of another file or a
    /// context variable of the `using` rewrite ([`super::using`]) — so
    /// the named text has no name to follow it.
    pub per_file: bool,
    /// (bodyOrdinal, nameOrdinal).
    pub locator: Option<(usize, usize)>,
}

/// The export key of a renamed binding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExportKey {
    /// The file exports nothing under the binding's old name.
    #[default]
    NotExported,
    /// The key and its uses in other files took the new name.
    Moved,
    /// The file still exports the binding under its old name.
    Stuck,
}

/// Per file: the renames `(from, to)` the named text refused. The file's
/// reconcile leaves those bindings as they are.
pub type Denied = BTreeMap<String, BTreeSet<(String, String)>>;

/// The pass's counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PostSplitStats {
    pub considered: usize,
    pub changed: usize,
    pub corpus_gated: usize,
    pub discarded: usize,
    /// Files whose `diff` failed (could not start, exited 2, or ran past
    /// its deadline) — apart from `discarded`, which is the parse and
    /// signature discards (audit R3: this used to be counted there,
    /// silently).
    pub diff_failed: usize,
    pub incoherent: usize,
}

/// What the pass did.
#[derive(Clone, Debug, Default)]
pub struct PostSplitResult {
    /// Only the files whose text changed, in ledger order.
    pub changed: Vec<(String, String)>,
    pub renames: Vec<PostSplitRename>,
    pub stats: PostSplitStats,
    /// What the pass recorded into the run's strategy trail, per file in
    /// visit order: the file's path, its text (the rows' spans index it)
    /// and its rows — one entry per binding NODE, never merged with the
    /// naming era's rows (labelled by the file, not
    /// "generated").
    pub trail: Vec<crate::naming::report::diagnostics::ExtraText>,
    /// The validated renames' claim counters (run-wide).
    pub claims: crate::rename::validated::RenameClaimStats,
    /// The first failed `diff` (file, error), in ledger order — what
    /// [`diff_failure_warning`] names.
    pub first_diff_failure: Option<(String, String)>,
}

/// The loud line for failed `diff`s (audit R3): those files kept their
/// fresh names, so the tree differs from a run where `diff` worked.
/// Print-only — no decision reads it.
pub fn diff_failure_warning(result: &PostSplitResult) -> Option<String> {
    let (file, error) = result.first_diff_failure.as_ref()?;
    Some(format!(
        "WARNING: post-split reconcile: diff failed on {} file(s), which kept their fresh \
names (first: {file}: {error}) — this tree differs from a run where diff worked; re-run it",
        result.stats.diff_failed
    ))
}

// The ledger patches
// ---------------------------------------------------------------------------

/// The ledger slot of each located rename of `file`: the statement that
/// declares the renamed binding.
fn slots_of<'r>(
    ledger: &SplitLedger,
    file: &str,
    renames: &'r [PostSplitRename],
) -> BTreeMap<usize, Vec<&'r PostSplitRename>> {
    let order = ledger.order.iter().enumerate();
    let slots: Vec<usize> = order.filter(|(_, f)| *f == file).map(|(i, _)| i).collect();
    let mut by_slot: BTreeMap<usize, Vec<&PostSplitRename>> = BTreeMap::new();
    for rename in renames.iter().filter(|r| !r.per_file) {
        let slot = rename.locator.and_then(|(ordinal, _)| slots.get(ordinal));
        if let Some(slot) = slot {
            by_slot.entry(*slot).or_default().push(rename);
        }
    }
    by_slot
}

/// `patchEmitNames`: re-point one slot at the shipped names; a slot's
/// key is every declared name, sorted and comma-joined. Returns the
/// renames whose old name the slot held.
fn patch_emit_names<'r>(
    entry: &mut Option<String>,
    renames: &[&'r PostSplitRename],
) -> Vec<&'r PostSplitRename> {
    let Some(current) = entry else {
        return Vec::new();
    };
    let mut applied = Vec::new();
    let mut parts: Vec<String> = current
        .split(',')
        .map(|name| match renames.iter().find(|r| r.from_name == name) {
            Some(rename) => {
                applied.push(*rename);
                rename.to_name.clone()
            }
            None => name.to_string(),
        })
        .collect();
    if !applied.is_empty() {
        parts.sort_by(|a, b| cmp_utf16(a, b));
        *current = parts.join(",");
    }
    applied
}

/// `patchNameHomes`: move each renamed name's home entries, all removals
/// first, counts preserved.
fn patch_name_homes(ledger: &mut SplitLedger, file: &str, applicable: &[&PostSplitRename]) {
    let homes = &mut ledger.name_to_files.0;
    let position =
        |homes: &[(String, Vec<String>)], name: &str| homes.iter().position(|(k, _)| k == name);
    let mut to_add: Vec<(String, usize)> = Vec::new();
    for rename in applicable {
        let Some(at) = position(homes, &rename.from_name) else {
            continue;
        };
        let Some(own) = homes[at].1.iter().position(|f| f == file) else {
            continue;
        };
        homes[at].1.remove(own);
        // An emptied name leaves the record; a later assignment of it
        // appends (JS `delete` then `obj[k] = v`).
        if homes[at].1.is_empty() {
            homes.remove(at);
        }
        match to_add.iter_mut().find(|(n, _)| *n == rename.to_name) {
            Some((_, c)) => *c += 1,
            None => to_add.push((rename.to_name.clone(), 1)),
        }
    }
    for (to_name, count) in to_add {
        let extra = std::iter::repeat_n(file.to_string(), count);
        match position(homes, &to_name) {
            Some(at) => homes[at].1.extend(extra),
            None => humanify_ag_model::llm::js_assign(homes, to_name, extra.collect()),
        }
    }
}

/// `patchLedger`: each located rename patches the statement that
/// declares its binding, and that statement only — the same name in
/// another statement of the file is another binding. Returns how many
/// slots still hold a renamed binding's old name (0 on a sound run).
pub(super) fn patch_ledger(
    ledger: &mut SplitLedger,
    file: &str,
    renames: &[PostSplitRename],
) -> usize {
    let mut stale = 0;
    let mut moved: Vec<&PostSplitRename> = Vec::new();
    for (slot, renames) in slots_of(ledger, file, renames) {
        let Some(entry) = ledger.emit_names.get_mut(slot) else {
            continue;
        };
        let applied = patch_emit_names(entry, &renames);
        let targets: HashSet<&str> = applied.iter().map(|r| r.to_name.as_str()).collect();
        let names = entry.as_deref().unwrap_or_default();
        let left = |r: &&&PostSplitRename| {
            !targets.contains(r.from_name.as_str()) && names.split(',').any(|n| n == r.from_name)
        };
        stale += applied.iter().filter(left).count();
        moved.extend(applied);
    }
    patch_name_homes(ledger, file, &moved);
    stale
}

// ---------------------------------------------------------------------------
// One file
// ---------------------------------------------------------------------------

/// `identifierTokenAt(line, col)`: the ECMAScript IdentifierName standing
/// at UTF-16 column `col` (ID_Start/`$`/`_`, then ID_Continue/`$`/ZWNJ/ZWJ).
/// Not ASCII-only — that read mangled `café` into `caféé`.
pub(crate) fn ident_at(line: &str, col: usize) -> Option<String> {
    let units: Vec<u16> = line.encode_utf16().collect();
    let rest = String::from_utf16_lossy(units.get(col..)?);
    let mut chars = rest.chars();
    let first = chars.next().filter(|&c| is_identifier_start(c))?;
    let mut token = String::from(first);
    token.extend(chars.take_while(|&c| is_identifier_part(c)));
    Some(token)
}

/// `renameSubstitutionText(path, newName)`.
pub(crate) fn substitution_text(shorthand_key: Option<&str>, new_name: &str) -> String {
    match shorthand_key {
        Some(key) => format!("{key}: {new_name}"),
        None => new_name.to_string(),
    }
}

/// Every occurrence span of a renamed binding → its final name
/// (declaration, identifier references, write targets), keyed by span
/// start.
fn renamed_occurrences(state: &RenameState, source: &str) -> HashMap<u32, String> {
    let view = state.view();
    let mut out = HashMap::new();
    let mut seen = HashSet::new();
    for applied in state.applied_renames() {
        if !seen.insert(applied.binding) {
            continue;
        }
        let b = view.binding(applied.binding);
        let final_name = state.name_of(applied.binding).to_string();
        let original = &source[b.id_span.start as usize..b.id_span.end as usize];
        if original == final_name {
            continue;
        }
        let spans = std::iter::once(b.id_span)
            .chain(
                b.refs
                    .iter()
                    .filter(|r| r.ty == SiteType::Identifier)
                    .map(|r| r.span),
            )
            .chain(b.violation_targets.iter().flatten().copied());
        for span in spans {
            out.insert(span.start, final_name.clone());
        }
    }
    out
}

/// `collectSubstitutions`: every Identifier node whose current name is not
/// the token standing at its `loc` in the text.
fn collect_substitutions(
    semantic: &oxc_semantic::Semantic<'_>,
    sites: &[IdentSite<'_>],
    lines: &DiffLines<'_>,
    renamed: &HashMap<u32, String>,
    text_lines: &[&str],
) -> Vec<Substitution> {
    let mut subs = Vec::new();
    for site in sites {
        let (line, col) = lines.loc(site.start);
        let Some(text) = text_lines.get(line - 1) else {
            continue;
        };
        let current = match renamed.get(&site.start) {
            Some(name) if site.resolvable() => name.as_str(),
            _ => site.name,
        };
        let Some(token) = ident_at(text, col) else {
            continue;
        };
        if token == current {
            continue;
        }
        subs.push(Substitution {
            line,
            col,
            from: token,
            to: substitution_text(shorthand_key(semantic, site).as_deref(), current),
        });
    }
    subs
}

/// `text` with every identifier position of every binding `state`
/// renamed rewritten to its final name (shorthand-aware), never
/// re-generated — the ONE text-rewrite owner of a per-file rename pass:
/// this reconcile and the per-file library-import names
/// (`finish::library_names`). The caller proves the result is the same
/// program (`file_signature`).
pub(crate) fn rewrite_renamed_text(
    semantic: &oxc_semantic::Semantic<'_>,
    state: &RenameState,
    text: &str,
    lines: &DiffLines<'_>,
) -> String {
    let renamed = renamed_occurrences(state, text);
    let text_lines: Vec<&str> = text.split('\n').collect();
    let sites = identifier_sites(semantic, state);
    let subs = collect_substitutions(semantic, &sites, lines, &renamed, &text_lines);
    let owned: Vec<String> = text_lines.iter().map(|l| l.to_string()).collect();
    apply_substitutions(&owned, &subs)
}

/// Names a binding pattern declares (oxc's own walk).
fn pattern_names(p: &BindingPattern<'_>, out: &mut HashSet<String>) {
    out.extend(
        p.get_binding_identifiers()
            .iter()
            .map(|id| id.name.to_string()),
    );
}

/// `topLevelNames(ast)`: `t.getBindingIdentifiers` of each top-level
/// statement — a function declaration's PARAMS included (Babel's keys
/// table walks `params`), and a label.
fn top_level_names(program: &Program<'_>) -> HashSet<String> {
    let mut out = HashSet::new();
    for stmt in &program.body {
        match stmt {
            Statement::VariableDeclaration(d) => {
                for decl in &d.declarations {
                    pattern_names(&decl.id, &mut out);
                }
            }
            Statement::FunctionDeclaration(f) => {
                if let Some(id) = &f.id {
                    out.insert(id.name.to_string());
                }
                for p in &f.params.items {
                    pattern_names(&p.pattern, &mut out);
                }
                if let Some(rest) = &f.params.rest {
                    pattern_names(&rest.rest.argument, &mut out);
                }
            }
            Statement::ClassDeclaration(c) => {
                if let Some(id) = &c.id {
                    out.insert(id.name.to_string());
                }
            }
            Statement::LabeledStatement(l) => {
                out.insert(l.label.name.to_string());
            }
            Statement::ForInStatement(f) => left_names(&f.left, &mut out),
            Statement::ForOfStatement(f) => left_names(&f.left, &mut out),
            _ => {}
        }
    }
    out
}

fn left_names(left: &ForStatementLeft<'_>, out: &mut HashSet<String>) {
    match left {
        ForStatementLeft::VariableDeclaration(d) => {
            for decl in &d.declarations {
                pattern_names(&decl.id, out);
            }
        }
        other => target_names(other.to_assignment_target(), out),
    }
}

fn target_names(t: &oxc_ast::ast::AssignmentTarget<'_>, out: &mut HashSet<String>) {
    use oxc_ast::ast::{AssignmentTarget, AssignmentTargetMaybeDefault, AssignmentTargetProperty};
    let maybe = |m: &AssignmentTargetMaybeDefault<'_>, out: &mut HashSet<String>| match m {
        AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(d) => {
            target_names(&d.binding, out)
        }
        other => target_names(other.to_assignment_target(), out),
    };
    match t {
        AssignmentTarget::AssignmentTargetIdentifier(id) => {
            out.insert(id.name.to_string());
        }
        AssignmentTarget::ArrayAssignmentTarget(a) => {
            for el in a.elements.iter().flatten() {
                maybe(el, out);
            }
            if let Some(rest) = &a.rest {
                target_names(&rest.target, out);
            }
        }
        AssignmentTarget::ObjectAssignmentTarget(o) => {
            for prop in &o.properties {
                match prop {
                    AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(p) => {
                        out.insert(p.binding.name.to_string());
                    }
                    AssignmentTargetProperty::AssignmentTargetPropertyProperty(p) => {
                        maybe(&p.binding, out)
                    }
                }
            }
            if let Some(rest) = &o.rest {
                target_names(&rest.target, out);
            }
        }
        _ => {}
    }
}

/// One binding declaration: (top-level statement index, name, start, line).
struct Decl {
    stmt: usize,
    name: String,
    start: u32,
    line: usize,
}

/// The statement index holding `pos` (spans inclusive at both ends, as
/// `statementOf`'s binary search).
pub(crate) fn statement_of(spans: &[(u32, u32)], pos: u32) -> Option<usize> {
    let (mut lo, mut hi) = (0i64, spans.len() as i64 - 1);
    while lo <= hi {
        let mid = ((lo + hi) >> 1) as usize;
        if pos < spans[mid].0 {
            hi = mid as i64 - 1;
        } else if pos > spans[mid].1 {
            lo = mid as i64 + 1;
        } else {
            return Some(mid);
        }
    }
    None
}

/// `declarationIndex(ast)`: every binding declaration, scopes in
/// traversal order, each scope's bindings in `Object.keys` order.
fn declaration_index(
    view: &BabelScopes,
    program: &Program<'_>,
    lines: &DiffLines<'_>,
) -> Vec<Decl> {
    let spans: Vec<(u32, u32)> = program
        .body
        .iter()
        .map(|s| (s.span().start, s.span().end))
        .collect();
    let mut out = Vec::new();
    for (si, map) in view.initial_maps.iter().enumerate() {
        for (name, binding) in map {
            let b = view.binding(*binding);
            if b.owner.0 as usize != si {
                continue;
            }
            let start = b.id_span.start;
            if let Some(stmt) = statement_of(&spans, start) {
                out.push(Decl {
                    stmt,
                    name: name.clone(),
                    start,
                    line: lines.line(start),
                });
            }
        }
    }
    out
}

/// The (statement, nameOrdinal) of the binding declared at `start` in
/// a split file's text, against the file's ledger statements; `None`
/// for a declaration above them. The ordinal counts the same-named
/// declarations of the statement before it, as the bundle carry finds
/// it.
pub(super) fn locate_declaration(
    view: &BabelScopes,
    program: &Program<'_>,
    lines: &DiffLines<'_>,
    start: u32,
    written: Written<'_>,
) -> Option<(usize, usize)> {
    let header = program.body.len().checked_sub(written.count())?;
    let decls = declaration_index(view, program, lines);
    let me = decls.iter().find(|d| d.start == start)?;
    written.place(header, &decls, me)
}

/// One parse of a file for [`locate_renames`]: its declarations.
struct DeclSide<'s, 'a> {
    view: &'s BabelScopes,
    program: &'s Program<'a>,
    lines: &'s DiffLines<'s>,
}

/// Which ledger statement each statement of a written file is, and
/// which piece of it.
#[derive(Clone, Copy)]
pub(super) struct Written<'w> {
    /// The file's ledger statements: the last ones of its body.
    pub(super) ledger_statements: usize,
    /// Of a file that holds a startup function in pieces: every written
    /// statement, the pieces included.
    pub(super) pieces: Option<&'w [WrittenStatement]>,
}

impl Written<'_> {
    /// How many statements the file holds after its header.
    fn count(&self) -> usize {
        self.pieces.map_or(self.ledger_statements, <[_]>::len)
    }

    /// A body statement after a header of `header` statements.
    fn at(&self, header: usize, stmt: usize) -> Option<WrittenStatement> {
        let after = stmt.checked_sub(header)?;
        match self.pieces {
            Some(pieces) => pieces.get(after).copied().filter(|w| !w.apart),
            None => Some(WrittenStatement::of(after, 0)),
        }
    }

    /// The ledger statement that declares `me` and how many declarations
    /// of its name the statement holds before it, its pieces read in the
    /// order they run.
    fn place(&self, header: usize, decls: &[Decl], me: &Decl) -> Option<(usize, usize)> {
        let mine = self.at(header, me.stmt)?;
        let earlier = |d: &&Decl| {
            let theirs = self.at(header, d.stmt);
            theirs.is_some_and(|t| t.statement == mine.statement)
                && d.name == me.name
                && theirs.map(|t| (t.piece, d.start)) < Some((mine.piece, me.start))
        };
        Some((mine.statement, decls.iter().filter(earlier).count()))
    }
}

/// `locateRenames`: each rename's (bodyOrdinal, nameOrdinal) against the
/// file's ledger statements (the LAST statements of the body; a startup
/// function written in pieces is one of them, its pieces read in the
/// order they run).
///
/// The bundle carry looks the binding up among the BUNDLE statement's
/// declarations named `from_name` — and the bundle still holds the FRESH
/// names. So the nameOrdinal is counted in the fresh parse: the renamed
/// declaration is found in the rewritten parse (by its new name and line)
/// and mapped to the fresh parse by its rank in source order (a rename
/// never adds, drops or reorders a declaration). Counting in the rewritten
/// file instead mis-carried a chain: after X `a`→`b`,
/// Y `b`→`c` read as the 2nd `b` of the statement, which in the bundle is
/// a third binding W.
fn locate_renames(
    fresh: &DeclSide<'_, '_>,
    rewritten: &DeclSide<'_, '_>,
    renames: &mut [PostSplitRename],
    decl_lines: &[usize],
    written: Written<'_>,
    imports: &HashSet<u32>,
) {
    let Some(header) = rewritten.program.body.len().checked_sub(written.count()) else {
        return;
    };
    let by_start = |side: &DeclSide<'_, '_>| {
        let mut decls = declaration_index(side.view, side.program, side.lines);
        decls.sort_by_key(|d| d.start);
        decls
    };
    let re_decls = by_start(rewritten);
    let fresh_decls = by_start(fresh);
    if re_decls.len() != fresh_decls.len() {
        return; // not the same program: abstain (no locator)
    }
    for (i, rename) in renames.iter_mut().enumerate() {
        let Some(rank) = re_decls
            .iter()
            .position(|d| d.name == rename.to_name && d.line == decl_lines[i])
        else {
            continue;
        };
        let own = re_decls[rank].stmt < header
            || imports.contains(&re_decls[rank].start)
            || (is_context_name(&rename.from_name) && is_context_name(&rename.to_name));
        if own {
            rename.per_file = true;
            continue;
        }
        let me = &fresh_decls[rank];
        if me.name != rename.from_name || me.stmt != re_decls[rank].stmt {
            continue;
        }
        rename.locator = written.place(header, &fresh_decls, me);
    }
}

/// What one file's reconciliation did (`FileOutcome`).
#[derive(Default)]
struct FileOutcome {
    text: Option<String>,
    renames: Vec<PostSplitRename>,
    corpus_gated: bool,
    discarded: bool,
    /// The `diff` subprocess failed (never a parse discard).
    diff_failed: Option<String>,
}

fn discarded() -> FileOutcome {
    FileOutcome {
        discarded: true,
        ..FileOutcome::default()
    }
}

/// One file's reconcile as PURE per-file work (the rayon item): the
/// outcome plus the trail rows and claim counters the pass recorded
/// while it ran. Plain data only — the oxc nodes it parsed stay on the
/// worker (they are not `Sync`); [`post_split_reconcile`] re-joins these
/// in ledger file order.
#[derive(Default)]
struct FileWork {
    outcome: FileOutcome,
    trail: Option<crate::naming::report::diagnostics::ExtraText>,
    claims: crate::rename::validated::RenameClaimStats,
}

impl FileWork {
    /// A pre-compute failure (`FileOutcome::discarded`, nothing
    /// recorded) — an error becomes a discard.
    fn failed() -> FileWork {
        FileWork {
            outcome: discarded(),
            trail: None,
            claims: crate::rename::validated::RenameClaimStats::default(),
        }
    }

    /// The `diff` itself failed: counted and warned on its own (audit R3).
    fn diff_failed(error: String) -> FileWork {
        FileWork {
            outcome: FileOutcome {
                diff_failed: Some(error),
                ..FileOutcome::default()
            },
            ..FileWork::default()
        }
    }
}

/// Which names one file's reconcile may restore.
struct FileRules<'r> {
    profile: NameProfile,
    /// Which of the prior file's names are restored nowhere.
    prior_names: &'r std::sync::Arc<crate::rename::prior_names::PriorNameRule>,
    /// The renames the named text refused this file.
    denied: Option<&'r BTreeSet<(String, String)>>,
}

/// `reconcileOneFile`. Infallible: any failure is a discard of this
/// file, never a failed run — and what the pass already recorded (the
/// trail rows, the claim counters) stays recorded wherever the file
/// lands, exactly as when these were pushed into the shared result
/// before the failure.
fn reconcile_one_file(
    file: &str,
    fresh: &str,
    prior: &str,
    eligible: &Eligibility,
    rules: FileRules<'_>,
    written: Written<'_>,
    differ: &dyn Differ,
) -> FileWork {
    let FileRules {
        profile,
        prior_names,
        denied,
    } = rules;
    let diff_text = match differ.normal_diff(prior, fresh) {
        Ok(text) => text,
        Err(error) => return FileWork::diff_failed(error.0),
    };
    if diff_text.is_empty() {
        return FileWork::default();
    }
    let allocator = Allocator::default();
    let Ok(ingest) = parse_or_err(&allocator, fresh) else {
        return FileWork::failed();
    };
    let Some(baseline) = file_signature(fresh) else {
        return FileWork::failed();
    };
    let lines = DiffLines::new(fresh);
    let mut state = RenameState::with_trail(
        ingest.semantic(),
        Anchor::Generated,
        crate::trail::StrategyTrail::enabled(),
        profile,
    );
    state.set_prior_name_rule(prior_names.clone());
    if let Some(denied) = denied {
        state.refuse_renames(std::sync::Arc::new(denied.clone()));
    }
    let opts = ReconcileOptions::pipeline(ReconcilePass::SplitFile, prior);
    let result = reconcile_diff_noise(ingest.semantic(), &mut state, &diff_text, eligible, &opts);
    // Recorded as the pass ran — whatever the file's fate below.
    let rows = state.trail().entries().to_vec();
    let trail = (!rows.is_empty()).then(|| crate::naming::report::diagnostics::ExtraText {
        file: file.to_string(),
        text: fresh.to_string(),
        rows,
    });
    let claims = state.claim_stats();
    let finish = |outcome| FileWork {
        outcome,
        trail,
        claims,
    };
    if result.prior_too_dissimilar {
        return finish(FileOutcome {
            corpus_gated: true,
            ..FileOutcome::default()
        });
    }
    if result.renames.is_empty() {
        return finish(FileOutcome::default());
    }
    let rewritten = rewrite_renamed_text(ingest.semantic(), &state, fresh, &lines);
    // The saving is only real if the rewritten TEXT is the same program.
    if file_signature(&rewritten).as_deref() != Some(baseline.as_str()) {
        return finish(discarded());
    }
    let re_alloc = Allocator::default();
    let Ok(reparsed) = parse_or_err(&re_alloc, &rewritten) else {
        return finish(discarded());
    };
    let declared = top_level_names(reparsed.program);
    let mut renames: Vec<PostSplitRename> = result
        .renames
        .iter()
        .map(|r| PostSplitRename {
            file: file.to_string(),
            from_name: r.from_name.clone(),
            to_name: r.to_name.clone(),
            kind: r.kind.as_str(),
            votes: r.votes,
            top_level: declared.contains(&r.to_name),
            key: ExportKey::NotExported,
            per_file: false,
            locator: None,
        })
        .collect();
    let decl_lines: Vec<usize> = result.renames.iter().map(|r| r.decl_line).collect();
    let re_lines = DiffLines::new(&rewritten);
    let re_view = BabelScopes::build(reparsed.semantic());
    let fresh_view = BabelScopes::build(ingest.semantic());
    let scoping = reparsed.semantic().scoping();
    let imports: HashSet<u32> = super::library_names::library_import_symbols(reparsed.semantic())
        .into_iter()
        .map(|symbol| scoping.symbol_span(symbol).start)
        .collect();
    locate_renames(
        &DeclSide {
            view: &fresh_view,
            program: ingest.program,
            lines: &lines,
        },
        &DeclSide {
            view: &re_view,
            program: reparsed.program,
            lines: &re_lines,
        },
        &mut renames,
        &decl_lines,
        written,
        &imports,
    );
    finish(FileOutcome {
        text: Some(rewritten),
        renames,
        corpus_gated: false,
        discarded: false,
        diff_failed: None,
    })
}

/// Reads one file of a tree by its path from the tree root.
pub type ReadFile<'i> = &'i (dyn Fn(&str) -> Option<String> + Sync);

/// What the pass is given. The read closures
/// run on the rayon pool's workers (the per-file reads), so they must be
/// `Sync` — they are shared, immutable-side reads of the two trees.
pub struct PostSplitInput<'i> {
    /// The split ledger (patched in place).
    pub ledger: &'i mut SplitLedger,
    pub read_fresh: ReadFile<'i>,
    pub read_prior: ReadFile<'i>,
    pub eligible: &'i Eligibility,
    /// The run's minifier name profile (the reconcile gate's half-mint
    /// check, the carried rule).
    pub name_profile: NameProfile,
    /// Which of the prior files' names the pass restores nowhere
    /// (`rename::prior_names`).
    pub prior_names: &'i crate::rename::prior_names::PriorNameRule,
    /// `--disable post-split-reconcile`.
    pub disabled: bool,
    /// How a file pair is diffed: the system `diff` the shell hands in
    /// (`humanify_ag_io::diff`); a test may hand in a failing one.
    pub differ: &'i dyn Differ,
    /// Per file that holds a startup function in pieces: what each of
    /// its written statements is ([`WrittenStatement`]), in written
    /// order.
    pub pieces: &'i HashMap<String, Vec<WrittenStatement>>,
}

/// What the files that hold a startup function in pieces hold, from the
/// emit's record of each written file.
pub fn written_statements(
    files: &[crate::emit::cjs::FileLines],
) -> HashMap<String, Vec<WrittenStatement>> {
    let mut out = HashMap::new();
    for lines in files {
        let Some(pieces) = lines.pieces() else {
            continue;
        };
        let written = pieces.into_iter();
        let written = written.map(|of| match of {
            Some((statement, piece)) => WrittenStatement::of(statement, piece),
            None => WrittenStatement::APART,
        });
        out.insert(lines.path.clone(), written.collect());
    }
    out
}

/// A statement of a file that holds a startup function in pieces
/// ([`crate::emit::startup_place`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrittenStatement {
    /// Which of the file's ledger statements it is or is a piece of, in
    /// the order the file starts them.
    pub statement: usize,
    /// Which piece of that statement it is, in the order they run.
    pub piece: u32,
    /// A piece of a function with pieces in other files: the file alone
    /// does not say where its names stand in the named text, so a
    /// rename in it has no place there.
    pub apart: bool,
}

impl WrittenStatement {
    /// A piece of a function with pieces in other files.
    pub const APART: WrittenStatement = WrittenStatement {
        statement: usize::MAX,
        piece: 0,
        apart: true,
    };

    /// Piece `piece` of the file's ledger statement `statement`.
    pub fn of(statement: usize, piece: u32) -> WrittenStatement {
        WrittenStatement {
            statement,
            piece,
            apart: false,
        }
    }
}

/// What the per-file half reads: the ledger's files and how many
/// statements each holds, the two trees, and the rules.
pub struct FileReads<'i> {
    pub files: Vec<String>,
    pub statements: HashMap<String, usize>,
    pub read_fresh: ReadFile<'i>,
    pub read_prior: ReadFile<'i>,
    pub eligible: &'i Eligibility,
    pub name_profile: NameProfile,
    pub prior_names: std::sync::Arc<crate::rename::prior_names::PriorNameRule>,
    pub differ: &'i dyn Differ,
    /// Per file that holds a startup function in pieces: what each of
    /// its written statements is, in written order.
    pub pieces: Option<&'i HashMap<String, Vec<WrittenStatement>>>,
}

impl<'i> FileReads<'i> {
    /// The reads of one pass over `ledger`'s files.
    pub fn of(
        ledger: &SplitLedger,
        trees: (ReadFile<'i>, ReadFile<'i>),
        eligible: &'i Eligibility,
        names: (NameProfile, &crate::rename::prior_names::PriorNameRule),
        differ: &'i dyn Differ,
    ) -> FileReads<'i> {
        let mut statements: HashMap<String, usize> = HashMap::new();
        for f in &ledger.order {
            *statements.entry(f.clone()).or_insert(0) += 1;
        }
        FileReads {
            files: ledger.files.clone(),
            statements,
            read_fresh: trees.0,
            read_prior: trees.1,
            eligible,
            name_profile: names.0,
            prior_names: std::sync::Arc::new(names.1.clone()),
            differ,
            pieces: None,
        }
    }

    fn one(&self, file: &str, denied: &Denied) -> Option<FileWork> {
        // The reads run on the worker: both trees are immutable here and
        // a file's texts are its per-item input.
        let (Some(fresh), Some(prior)) = ((self.read_fresh)(file), (self.read_prior)(file)) else {
            return None;
        };
        let written = Written {
            ledger_statements: self.statements.get(file).copied().unwrap_or(0),
            pieces: self.pieces.and_then(|p| p.get(file)).map(Vec::as_slice),
        };
        Some(reconcile_one_file(
            file,
            &fresh,
            &prior,
            self.eligible,
            FileRules {
                profile: self.name_profile,
                prior_names: &self.prior_names,
                denied: denied.get(file),
            },
            written,
            self.differ,
        ))
    }
}

/// Every file's reconcile, nothing written yet: the proposal the
/// stage's driver settles with the named text.
pub struct Reconciled {
    files: Vec<String>,
    works: Vec<Option<FileWork>>,
}

/// The per-file half: a PURE per-file map (see the module docs), run on
/// the rayon pool in [`crate::par::map_ordered`]'s input-order pattern —
/// plain data out, results in ledger file order.
pub fn reconcile_files(reads: &FileReads<'_>, denied: &Denied) -> Reconciled {
    let works = crate::par::map_ordered(&reads.files, |file| reads.one(file, denied));
    Reconciled {
        files: reads.files.clone(),
        works,
    }
}

impl Reconciled {
    /// Reconcile `again` once more, now with `denied`; every other
    /// file's result stands.
    pub fn redo(&mut self, reads: &FileReads<'_>, denied: &Denied, again: &BTreeSet<String>) {
        let at: Vec<usize> = (0..self.files.len())
            .filter(|&i| again.contains(&self.files[i]))
            .collect();
        let redone = crate::par::map_ordered(&at, |&i| reads.one(&self.files[i], denied));
        for (i, work) in at.into_iter().zip(redone) {
            self.works[i] = work;
        }
    }

    /// Ship `file` as the split wrote it: its renames are dropped, what
    /// the pass recorded stays.
    pub fn drop_renames(&mut self, file: &str) {
        let at = self.files.iter().position(|f| f == file);
        if let Some(work) = at.and_then(|i| self.works[i].as_mut()) {
            work.outcome.text = None;
            work.outcome.renames.clear();
            work.outcome.discarded = true;
        }
    }

    fn outcomes(&self) -> impl Iterator<Item = (&str, &FileOutcome)> {
        let works = self.files.iter().zip(&self.works);
        works.filter_map(|(file, work)| Some((file.as_str(), &work.as_ref()?.outcome)))
    }

    /// The rewritten files, in ledger order.
    pub fn texts(&self) -> impl Iterator<Item = (&str, &str)> {
        self.outcomes()
            .filter_map(|(file, outcome)| Some((file, outcome.text.as_deref()?)))
    }

    /// Every proposed rename, in ledger file order.
    pub fn renames(&self) -> Vec<PostSplitRename> {
        let rewritten = self.outcomes().filter(|(_, o)| o.text.is_some());
        rewritten.flat_map(|(_, o)| o.renames.clone()).collect()
    }

    /// Record what became of each renamed binding's export key.
    pub fn set_keys(&mut self, key_of: &dyn Fn(&PostSplitRename) -> ExportKey) {
        for work in self.works.iter_mut().flatten() {
            for rename in &mut work.outcome.renames {
                rename.key = key_of(rename);
            }
        }
    }

    /// The cross-file half, serially in ledger file order so the outputs
    /// equal a serial run's by construction: the ledger patches, the
    /// stale counts, the trail, the claim totals, the changed list and
    /// the renames.
    pub fn join(self, ledger: &mut SplitLedger) -> PostSplitResult {
        let mut result = PostSplitResult::default();
        for (file, work) in self.files.iter().zip(self.works) {
            let Some(work) = work else {
                continue;
            };
            result.stats.considered += 1;
            if work.outcome.corpus_gated {
                result.stats.corpus_gated += 1;
            }
            if work.outcome.discarded {
                result.stats.discarded += 1;
            }
            if let Some(error) = work.outcome.diff_failed {
                result.stats.diff_failed += 1;
                result
                    .first_diff_failure
                    .get_or_insert_with(|| (file.clone(), error));
            }
            if let Some(trail) = work.trail {
                result.trail.push(trail);
            }
            crate::naming::driver::add_claims(&mut result.claims, &work.claims);
            let Some(text) = work.outcome.text else {
                continue;
            };
            let renames = work.outcome.renames;
            result.changed.push((file.clone(), text));
            result.stats.changed += 1;
            result.stats.incoherent += patch_ledger(ledger, file, &renames);
            result.renames.extend(renames);
        }
        result
    }
}

/// `postSplitReconcile(input)`: every file reconciled and joined, with
/// nothing denied. The stage's driver runs the two halves itself, with
/// the named text between them.
pub fn post_split_reconcile(input: PostSplitInput<'_>) -> PostSplitResult {
    if input.disabled {
        return PostSplitResult::default();
    }
    let mut reads = FileReads::of(
        input.ledger,
        (input.read_fresh, input.read_prior),
        input.eligible,
        (input.name_profile, input.prior_names),
        input.differ,
    );
    reads.pieces = Some(input.pieces);
    reconcile_files(&reads, &Denied::new()).join(input.ledger)
}

#[cfg(test)]
mod reconcile_test;
