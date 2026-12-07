//! Unbound references get a stable name.
//!
//! A minifier can leave a short name that nothing in the program declares
//! and no host defines: Bun rewrites an ES module's free `module` to a
//! renamer name (`typeof R4_ == "object" && R4_ && !R4_.nodeType && R4_`),
//! and code after a `return` can read names whose declarations were
//! dropped. The renamer draws a new name every build, and no later stage
//! renames a reference that has no binding. This step gives each such name
//! a fixed one, `unbound1`, `unbound2`, … numbered inside the function
//! that holds all its uses (innermost functions first, so a function's
//! numbers depend on nothing outside it), on the formatted text and
//! before the function graph is built (the match key keeps free names as
//! written).
//!
//! Renaming a free reference changes a global lookup, so every condition
//! below has to hold, and a name that fails one is left and counted
//! ([`UnboundLeft`]):
//!
//! - the run's name profile is a minifier's;
//! - no scope of the whole program declares the name;
//! - it is at most [`MAX_NAME_UNITS`] long, in the renamer alphabet;
//! - it is not a global of any known host ([`is_known_global`]);
//! - every use is one of ([`Evidence`]): in unreachable code; part of the
//!   free-module test (`typeof N == "object" && N && !N.nodeType && N`);
//!   or behind a `typeof N` test and the name is not one a library is
//!   known to install as a global (`LIBRARY_GLOBALS`);
//! - an assignment to it is in unreachable code.
//!
//! The new name is itself unbound, so a `typeof` test answers the same and
//! a bare read throws the same error. Two names in one function get two
//! numbers, and a number a declared or free name of the program already
//! wears is skipped.

use std::collections::BTreeSet;

use oxc_ast::AstKind;
use oxc_ast::ast::{Statement, UnaryOperator};
use oxc_semantic::{NodeId, Semantic};
use oxc_span::{GetSpan, Span};
use oxc_syntax::operator::LogicalOperator;

use crate::ingest::Ingest;
use crate::modules::known_globals::is_known_global;
use crate::rename::name_profile::NameProfile;

/// The longest name the rule reads as the renamer's (UTF-16 units): three
/// characters name over 200,000 bindings of one scope.
pub const MAX_NAME_UNITS: usize = 3;

/// The stem of every name this step writes.
pub const UNBOUND_STEM: &str = "unbound";

/// Short names a library or a host installs as a global and code tests
/// with `typeof` before use (jQuery, lodash, Leaflet, Q, Ramda, mithril,
/// d3, socket.io, analytics tags, mini-program hosts, NW.js, Titanium,
/// Opera, userscript hosts, the Node and Bun REPL's module names). An open
/// list: a `typeof` test alone is no evidence for one of these.
const LIBRARY_GLOBALS: &[&str] = &[
    "$", "$$", "_", "L", "Q", "R", "P", "m", "d3", "io", "ga", "ko", "tf", "p5", "Rx", "Vue",
    "fbq", "wx", "qq", "my", "tt", "jd", "ks", "uni", "dd", "has", "nw", "Ti", "GM", "opr", "App",
    "fs", "os", "vm", "v8", "dns", "net", "sys", "tls", "tty", "url", "ffi", "jsc",
];

/// Why a rename is safe.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Evidence {
    /// Every use follows a `return`, `throw`, `break` or `continue` of
    /// its own statement list.
    Unreachable,
    /// The uses are the free-module test and nothing else.
    FreeModuleIdiom,
    /// Every use is the operand of `typeof`, or behind a `typeof` test of
    /// the same name.
    TypeofGuarded,
}

/// Why a short unbound name was left as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Short {
    /// Only a `typeof` test guards it and a library may install the name.
    LibraryGlobalName,
    /// A reachable use has no `typeof` test of the name before it.
    UnguardedUse,
    /// Reachable code assigns to it.
    LiveWrite,
}

/// One name renamed.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct UnboundRename {
    pub from: String,
    pub to: String,
    pub references: usize,
    pub evidence: Evidence,
}

/// One short unbound name left as written.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct UnboundLeft {
    pub name: String,
    pub references: usize,
    pub why: Short,
}

/// What the step did, in text order of each name's first use.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct UnboundReport {
    pub renamed: Vec<UnboundRename>,
    pub left: Vec<UnboundLeft>,
}

impl UnboundReport {
    /// One line for the run log; None when there is nothing to say.
    pub fn summary(&self) -> Option<String> {
        if self.renamed.is_empty() && self.left.is_empty() {
            return None;
        }
        let refs: usize = self.renamed.iter().map(|r| r.references).sum();
        Some(format!(
            "Unbound names: {} renamed ({} references), {} left as written (evidence short)",
            self.renamed.len(),
            refs,
            self.left.len()
        ))
    }
}

/// The formatted text with every unbound renamer name the evidence covers
/// renamed, and the record of each decision. A text that does not parse,
/// or a run whose input is not minified, comes back unchanged.
pub fn name_unbound(text: &str, profile: NameProfile) -> (String, UnboundReport) {
    let (text, report, _) = rename(text, profile);
    (text, report)
}

fn rename(text: &str, profile: NameProfile) -> (String, UnboundReport, Vec<(Span, String)>) {
    let unchanged = || (text.to_string(), UnboundReport::default(), Vec::new());
    if profile == NameProfile::NotMinified {
        return unchanged();
    }
    let allocator = oxc_allocator::Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    if !ingest.errors.is_empty() {
        return unchanged();
    }
    let program = ProgramFacts::read(ingest.semantic());
    let mut report = UnboundReport::default();
    let mut numbering = Numbering::new(ingest.semantic());
    let mut edits: Vec<(Span, String)> = Vec::new();
    let mut accepted: Vec<(Candidate<'_>, Evidence, Vec<NodeId>)> = Vec::new();
    for candidate in program.candidates() {
        match program.judge(&candidate) {
            Err(why) => report.left.push(UnboundLeft {
                name: candidate.name.to_string(),
                references: candidate.uses.len(),
                why,
            }),
            Ok(evidence) => {
                let path = program.function_path(&candidate);
                accepted.push((candidate, evidence, path));
            }
        }
    }
    // Innermost functions first: a function's numbers then depend on
    // nothing outside it.
    accepted.sort_by_key(|(c, _, path)| (std::cmp::Reverse(path.len()), c.first_use()));
    let mut renamed: Vec<(u32, UnboundRename)> = Vec::new();
    for (candidate, evidence, path) in accepted {
        let to = numbering.next(path);
        edits.extend(candidate.uses.iter().map(|u| program.edit(u, &to)));
        renamed.push((
            candidate.first_use(),
            UnboundRename {
                from: candidate.name.to_string(),
                to,
                references: candidate.uses.len(),
                evidence,
            },
        ));
    }
    renamed.sort_by_key(|(at, _)| *at);
    report.renamed = renamed.into_iter().map(|(_, r)| r).collect();
    (apply_edits(text, edits.clone()), report, edits)
}

/// [`name_unbound`] over a formatted file, its statement and function
/// starts moved with the text.
pub fn name_unbound_in(
    formatted: &mut crate::format::Formatted,
    profile: NameProfile,
) -> UnboundReport {
    let (text, report, edits) = rename(&formatted.text, profile);
    if edits.is_empty() {
        return report;
    }
    let moved = MovedOffsets::of(&edits);
    for (start, _) in &mut formatted.statement_origins {
        *start = moved.at(*start);
    }
    for (start, _) in &mut formatted.function_origins {
        *start = moved.at(*start);
    }
    formatted.text = text;
    report
}

/// Where an offset of the text before the edits stands after them.
struct MovedOffsets {
    /// Each edit's start with the bytes every edit up to and including it
    /// added, in text order.
    grown: Vec<(u32, u32)>,
}

impl MovedOffsets {
    fn of(edits: &[(Span, String)]) -> Self {
        let mut sorted: Vec<(u32, u32)> = edits
            .iter()
            .map(|(span, to)| (span.start, to.len() as u32 - span.size()))
            .collect();
        sorted.sort_unstable();
        let mut total = 0;
        for (_, grown) in &mut sorted {
            total += *grown;
            *grown = total;
        }
        Self { grown: sorted }
    }

    /// An offset at or before an edit's start keeps that edit's growth
    /// out; no offset the callers hold is inside a renamed name.
    fn at(&self, offset: u32) -> u32 {
        let before = self.grown.partition_point(|(start, _)| *start < offset);
        match before.checked_sub(1).and_then(|i| self.grown.get(i)) {
            Some((_, grown)) => offset + grown,
            None => offset,
        }
    }
}

/// Splice the replacements into the text, last first.
fn apply_edits(text: &str, mut edits: Vec<(Span, String)>) -> String {
    edits.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
    let mut out = text.to_string();
    for (span, to) in edits {
        out.replace_range(span.start as usize..span.end as usize, &to);
    }
    out
}

/// Whether the name is one the renamer could have drawn.
fn is_renamer_shaped(name: &str) -> bool {
    let b = name.as_bytes();
    let word = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'$';
    (1..=MAX_NAME_UNITS).contains(&b.len())
        && b.first().is_some_and(|c| !c.is_ascii_digit())
        && b.iter().all(word)
}

/// One use of an unbound name.
struct Use {
    node: NodeId,
    span: Span,
    write: bool,
}

/// One short unbound name that is no known global, with its uses in text
/// order.
struct Candidate<'s> {
    name: &'s str,
    uses: Vec<Use>,
}

impl Candidate<'_> {
    fn first_use(&self) -> u32 {
        self.uses.first().map_or(0, |u| u.span.start)
    }
}

/// How one use sits in the free-module test.
#[derive(PartialEq, Eq)]
enum Role {
    TypeofOperand,
    NodeTypeRead,
    AndOperand,
    Other,
}

/// What the rule reads off the parsed program.
struct ProgramFacts<'s, 'a> {
    semantic: &'s Semantic<'a>,
    /// Unreachable spans, sorted and disjoint.
    dead: Vec<Span>,
}

impl<'s, 'a> ProgramFacts<'s, 'a> {
    fn read(semantic: &'s Semantic<'a>) -> Self {
        Self {
            semantic,
            dead: unreachable_spans(semantic),
        }
    }

    /// The short unbound names that are no known global, by first use.
    fn candidates(&self) -> Vec<Candidate<'s>> {
        let scoping = self.semantic.scoping();
        let nodes = self.semantic.nodes();
        let mut out: Vec<Candidate<'s>> = Vec::new();
        for (name, ids) in scoping.root_unresolved_references() {
            let name = name.as_str();
            if !is_renamer_shaped(name) || is_known_global(name) {
                continue;
            }
            let mut uses: Vec<Use> = ids
                .iter()
                .map(|id| {
                    let reference = scoping.get_reference(*id);
                    Use {
                        node: reference.node_id(),
                        span: nodes.kind(reference.node_id()).span(),
                        write: reference.is_write(),
                    }
                })
                .collect();
            uses.sort_by_key(|u| u.span.start);
            out.push(Candidate { name, uses });
        }
        out.sort_by_key(Candidate::first_use);
        out
    }

    fn is_dead(&self, span: Span) -> bool {
        let at = self.dead.partition_point(|d| d.end <= span.start);
        self.dead
            .get(at)
            .is_some_and(|d| d.start <= span.start && span.end <= d.end)
    }

    /// The evidence that covers every use of the name, or why none does.
    fn judge(&self, candidate: &Candidate<'_>) -> Result<Evidence, Short> {
        let live: Vec<&Use> = candidate
            .uses
            .iter()
            .filter(|u| !self.is_dead(u.span))
            .collect();
        if live.is_empty() {
            return Ok(Evidence::Unreachable);
        }
        if live.iter().any(|u| u.write) {
            return Err(Short::LiveWrite);
        }
        let tests: Vec<Span> = live.iter().filter_map(|u| self.typeof_test(u)).collect();
        if !live.iter().all(|u| self.is_guarded(u, &tests)) {
            return Err(Short::UnguardedUse);
        }
        if self.is_free_module_test(&live) {
            return Ok(Evidence::FreeModuleIdiom);
        }
        if LIBRARY_GLOBALS.contains(&candidate.name) {
            return Err(Short::LibraryGlobalName);
        }
        Ok(Evidence::TypeofGuarded)
    }

    /// The `typeof N` expression this use is the operand of.
    fn typeof_test(&self, u: &Use) -> Option<Span> {
        match self.semantic.nodes().parent_kind(u.node) {
            AstKind::UnaryExpression(e) if e.operator == UnaryOperator::Typeof => Some(e.span),
            _ => None,
        }
    }

    fn role(&self, u: &Use) -> Role {
        match self.semantic.nodes().parent_kind(u.node) {
            AstKind::UnaryExpression(e) if e.operator == UnaryOperator::Typeof => {
                Role::TypeofOperand
            }
            AstKind::StaticMemberExpression(m)
                if m.property.name == "nodeType" && m.object.span() == u.span =>
            {
                Role::NodeTypeRead
            }
            AstKind::LogicalExpression(e) if e.operator == LogicalOperator::And => Role::AndOperand,
            _ => Role::Other,
        }
    }

    /// The uses are `typeof N`, `N.nodeType` and bare `&&` operands, with
    /// at least one of each of the first two.
    fn is_free_module_test(&self, live: &[&Use]) -> bool {
        let roles: Vec<Role> = live.iter().map(|u| self.role(u)).collect();
        roles.contains(&Role::TypeofOperand)
            && roles.contains(&Role::NodeTypeRead)
            && !roles.contains(&Role::Other)
    }

    /// The use is a `typeof` operand, or sits where a `typeof` test of the
    /// name was evaluated first: the right side of an `&&`, or a branch of
    /// a conditional or an `if`, inside the same function.
    fn is_guarded(&self, u: &Use, tests: &[Span]) -> bool {
        if self.typeof_test(u).is_some() {
            return true;
        }
        let nodes = self.semantic.nodes();
        let mut child = u.span;
        for kind in nodes.ancestor_kinds(u.node) {
            let tested = match kind {
                AstKind::Function(_) | AstKind::ArrowFunctionExpression(_) => return false,
                AstKind::LogicalExpression(e)
                    if e.operator == LogicalOperator::And && e.right.span() == child =>
                {
                    Some(e.left.span())
                }
                AstKind::ConditionalExpression(e) if e.test.span() != child => Some(e.test.span()),
                AstKind::IfStatement(s) if s.test.span() != child => Some(s.test.span()),
                _ => None,
            };
            if tested.is_some_and(|t| tests.iter().any(|x| t.start <= x.start && x.end <= t.end)) {
                return true;
            }
            child = kind.span();
        }
        false
    }

    /// The functions that enclose every use, outermost first.
    fn function_path(&self, candidate: &Candidate<'_>) -> Vec<NodeId> {
        let nodes = self.semantic.nodes();
        let path_of = |u: &Use| -> Vec<NodeId> {
            let mut path: Vec<NodeId> = nodes
                .ancestor_ids(u.node)
                .filter(|id| {
                    matches!(
                        nodes.kind(*id),
                        AstKind::Function(_) | AstKind::ArrowFunctionExpression(_)
                    )
                })
                .collect();
            path.reverse();
            path
        };
        let mut uses = candidate.uses.iter();
        let mut common = uses.next().map(path_of).unwrap_or_default();
        for u in uses {
            let path = path_of(u);
            let shared = common.iter().zip(&path).take_while(|(a, b)| a == b).count();
            common.truncate(shared);
        }
        common
    }

    /// The replacement for one use: the new name, behind its key when the
    /// use is a shorthand property.
    fn edit(&self, u: &Use, to: &str) -> (Span, String) {
        let shorthand = match self.semantic.nodes().parent_kind(u.node) {
            AstKind::ObjectProperty(p) => p.shorthand,
            AstKind::AssignmentTargetPropertyIdentifier(_) => true,
            _ => false,
        };
        let text = self.semantic.source_text();
        let from = &text[u.span.start as usize..u.span.end as usize];
        let replacement = if shorthand {
            format!("{from}: {to}")
        } else {
            to.to_string()
        };
        (u.span, replacement)
    }
}

/// The numbers handed out so far.
struct Numbering {
    /// Every declared and every free name of the program as read.
    taken: BTreeSet<String>,
    /// Each assigned number with the function path it was assigned on.
    assigned: Vec<(Vec<NodeId>, usize)>,
}

impl Numbering {
    fn new(semantic: &Semantic<'_>) -> Self {
        let scoping = semantic.scoping();
        let mut taken: BTreeSet<String> = scoping.symbol_names().map(str::to_string).collect();
        taken.extend(
            scoping
                .root_unresolved_references()
                .keys()
                .map(|k| k.as_str().to_string()),
        );
        Self {
            taken,
            assigned: Vec::new(),
        }
    }

    /// The lowest free number on this function path: one no name of the
    /// program wears and no other unbound name of an enclosing or enclosed
    /// function was given.
    fn next(&mut self, path: Vec<NodeId>) -> String {
        let related = |other: &[NodeId]| {
            let shared = other.iter().zip(&path).take_while(|(a, b)| a == b).count();
            shared == other.len() || shared == path.len()
        };
        let mut n = 1;
        loop {
            let name = format!("{UNBOUND_STEM}{n}");
            let used = self.taken.contains(&name)
                || self.assigned.iter().any(|(p, k)| *k == n && related(p));
            if !used {
                self.assigned.push((path, n));
                return name;
            }
            n += 1;
        }
    }
}

/// Whether the statement always leaves its list (control does not reach
/// the next one).
fn ends_the_list(statement: &Statement<'_>) -> bool {
    matches!(
        statement,
        Statement::ReturnStatement(_)
            | Statement::ThrowStatement(_)
            | Statement::BreakStatement(_)
            | Statement::ContinueStatement(_)
    )
}

/// The statements of one list that follow its first `return`, `throw`,
/// `break` or `continue`: the ones that are not function declarations go
/// to `dead`, the function declarations (hoisted, so callable from above)
/// to `hoisted`.
fn split_after_terminator<'a>(
    statements: &[Statement<'a>],
    dead: &mut Vec<Span>,
    hoisted: &mut Vec<(oxc_semantic::SymbolId, Span)>,
) {
    let Some(at) = statements.iter().position(ends_the_list) else {
        return;
    };
    for statement in &statements[at + 1..] {
        match statement {
            Statement::FunctionDeclaration(f) => {
                if let Some(symbol) = f.id.as_ref().and_then(|id| id.symbol_id.get()) {
                    hoisted.push((symbol, f.span));
                }
            }
            other => dead.push(other.span()),
        }
    }
}

/// Every span of the program that cannot run: the statements after a
/// terminator of their list, and each function declared there whose every
/// reference is itself in such a span or in its own body.
fn unreachable_spans(semantic: &Semantic<'_>) -> Vec<Span> {
    let mut dead: Vec<Span> = Vec::new();
    let mut hoisted: Vec<(oxc_semantic::SymbolId, Span)> = Vec::new();
    for node in semantic.nodes().iter() {
        let statements: &[Statement<'_>] = match node.kind() {
            AstKind::Program(p) => &p.body,
            AstKind::FunctionBody(b) => &b.statements,
            AstKind::BlockStatement(b) => &b.body,
            AstKind::SwitchCase(c) => &c.consequent,
            AstKind::StaticBlock(b) => &b.body,
            _ => continue,
        };
        split_after_terminator(statements, &mut dead, &mut hoisted);
    }
    add_uncalled_functions(semantic, &mut dead, hoisted);
    dead.sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
    let mut merged: Vec<Span> = Vec::new();
    for span in dead {
        if merged.last().is_none_or(|last| span.start >= last.end) {
            merged.push(span);
        }
    }
    merged
}

/// Add each hoisted function no reachable code refers to, until no more
/// can be added.
fn add_uncalled_functions(
    semantic: &Semantic<'_>,
    dead: &mut Vec<Span>,
    mut hoisted: Vec<(oxc_semantic::SymbolId, Span)>,
) {
    let scoping = semantic.scoping();
    let nodes = semantic.nodes();
    let inside =
        |spans: &[Span], at: Span| spans.iter().any(|s| s.start <= at.start && at.end <= s.end);
    loop {
        let before = hoisted.len();
        hoisted.retain(|(symbol, own)| {
            let uncalled = scoping
                .get_resolved_reference_ids(*symbol)
                .iter()
                .all(|id| {
                    let at = nodes.kind(scoping.get_reference(*id).node_id()).span();
                    inside(std::slice::from_ref(own), at) || inside(dead, at)
                });
            if uncalled {
                dead.push(*own);
            }
            !uncalled
        });
        if hoisted.len() == before {
            return;
        }
    }
}

#[cfg(test)]
mod unbound_test;
