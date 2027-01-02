//! Carry the post-split reconcile's renames into the bundle.
//!
//! `.humanify/humanified.js` is the NEXT release's prior; without the carry
//! the tree and the bundle disagree by exactly the post-split renames.
//! Every rename is carried or REFUSED, with the reason: the stage's
//! driver takes a refused rename back out of its file
//! ([`super::driver::reconcile_post_split`]), so no binding has one name
//! in the tree and another here. Refused: a rename whose file still
//! exports the binding under its old key ([`super::export_names`]), one
//! that cannot be located, and one the bundle's scopes refuse. A
//! binding the file names by itself (a library import, a context variable
//! of the `using` rewrite) is neither: the bundle has no such name. A rename is located by the ledger's
//! `emitIndexes` (file slot → bundle statement) and its `nameOrdinal`
//! among same-named declarations in that statement; nothing is guessed,
//! and a rewrite that re-parses to another structural signature carries
//! nothing.

use humanify_ag_model::ordered::bump;
use std::collections::{BTreeMap, HashMap};

use oxc_allocator::Allocator;
use oxc_semantic::Semantic;
use oxc_span::GetSpan;

use crate::place::ledger::SplitLedger;

use crate::babel_view::DiffLines;
use crate::emit::substitutions::{Substitution, apply_substitutions};
use crate::naming::reconcile::resolve::{identifier_sites, shorthand_key};
use crate::rename::validated::scopes::BScopeId;
use crate::rename::validated::{RenameRequest, RenameState, TrailSpec};
use crate::trail::Anchor;

use super::reconcile::{ExportKey, PostSplitRename, ident_at, statement_of, substitution_text};
use super::relink::parse_or_err;
use super::vendor_inherit::SignedText;

#[cfg(test)]
mod carry_test;

/// What the carry did.
#[derive(Clone, Debug, Default)]
pub struct CarryResult {
    /// The rewritten bundle, or None when nothing was carried or a rename
    /// was refused.
    pub code: Option<SignedText>,
    pub carried: usize,
    /// Reason → count, in first-occurrence order.
    pub abstained: Vec<(String, usize)>,
    /// The renames the bundle did not take: index into the renames
    /// given, and why. A binding the file names by itself is not here.
    pub refused: Vec<(usize, String)>,
    /// Renames of bindings the files name by themselves.
    pub per_file: usize,
    /// The validated renames' claim counters (run-wide).
    pub claims: crate::rename::validated::RenameClaimStats,
}

fn set(abstained: &mut Vec<(String, usize)>, reason: &str, n: usize) {
    match abstained.iter_mut().find(|(r, _)| r == reason) {
        Some((_, v)) => *v = n,
        None => abstained.push((reason.to_string(), n)),
    }
}

/// The bundle's top-level statement spans — the wrapper body the run's
/// bundle `layout` finds (by SHAPE: the split already settled the input
/// gate on the run's original bundle, and this is the split's own
/// shipped text renamed). `expected` is the ledger's statement count; a
/// wrapper holding any other count is NOT the text the ledger describes,
/// and the carry abstains rather than guess. No fallback to the program
/// body.
///
/// The rule "the first function (pre-order) whose block body holds
/// exactly `expected` statements" is not used: it agrees with the layout
/// on Bun only because the wrapper is the outermost function, and
/// otherwise goes on to an inner function with that count and carries
/// renames into the wrong statements.
pub(crate) fn wrapper_body(
    layout: crate::toolchain::BundleLayout,
    program: &oxc_ast::ast::Program<'_>,
    semantic: &Semantic<'_>,
    expected: usize,
) -> Result<Vec<(u32, u32)>, &'static str> {
    let wrapper = layout
        .recognize_wrapper(program, semantic)
        .ok_or("wrapper-body-not-found")?;
    let view =
        crate::emit::cjs::wrapper_view(semantic, wrapper.span).ok_or("wrapper-body-not-found")?;
    if view.body.statements.len() != expected {
        return Err("wrapper-statement-count-mismatch");
    }
    Ok(view
        .body
        .statements
        .iter()
        .map(|s| (s.span().start, s.span().end))
        .collect())
}

/// One located rename: its place among the renames given and its bundle
/// statement index.
struct Target<'r> {
    index: usize,
    rename: &'r PostSplitRename,
    stmt: usize,
}

impl CarryResult {
    /// The rewritten bundle's text.
    pub fn text(&self) -> Option<&str> {
        self.code.as_ref().map(SignedText::text)
    }

    fn refuse(&mut self, index: usize, reason: &str) {
        bump(&mut self.abstained, reason);
        self.refused.push((index, reason.to_string()));
    }

    /// Every rename refused for one reason: the bundle as a whole could
    /// not take them.
    fn refuse_all(&mut self, renames: &[PostSplitRename], reason: &str) {
        self.refused.clear();
        for (index, _) in renames.iter().enumerate().filter(|(_, r)| !r.per_file) {
            self.refused.push((index, reason.to_string()));
        }
        set(&mut self.abstained, reason, self.refused.len());
        self.carried = 0;
    }
}

fn resolve_targets<'r>(
    renames: &'r [PostSplitRename],
    ledger: &SplitLedger,
    body_len: usize,
    result: &mut CarryResult,
) -> Vec<Target<'r>> {
    let order = &ledger.order;
    let mut slots: HashMap<&str, Vec<usize>> = HashMap::new();
    for (slot, file) in order.iter().enumerate() {
        slots.entry(file.as_str()).or_default().push(slot);
    }
    let indexes = ledger.emit_indexes.as_ref();
    let mut targets = Vec::new();
    for (index, rename) in renames.iter().enumerate() {
        if rename.per_file {
            result.per_file += 1;
            continue;
        }
        if rename.key == ExportKey::Stuck {
            result.refuse(index, "export-key-did-not-move");
            continue;
        }
        let Some((body_ordinal, _)) = rename.locator else {
            result.refuse(index, "no-locator");
            continue;
        };
        let slot = slots
            .get(rename.file.as_str())
            .and_then(|s| s.get(body_ordinal))
            .copied();
        let (Some(slot), Some(indexes)) = (slot, indexes) else {
            let reason = if indexes.is_some() {
                "slot-out-of-range"
            } else {
                "ledger-has-no-emit-indexes"
            };
            result.refuse(index, reason);
            continue;
        };
        match indexes.get(slot).filter(|i| **i < body_len) {
            Some(&stmt) => targets.push(Target {
                index,
                rename,
                stmt,
            }),
            None => result.refuse(index, "bundle-index-out-of-range"),
        }
    }
    targets
}

/// `bundleDeclarations`: every binding declared inside a wrapper-body
/// statement, keyed (statement, name), in start order, with its scope.
fn bundle_declarations(
    state: &RenameState,
    body: &[(u32, u32)],
) -> BTreeMap<(usize, String), Vec<(u32, BScopeId)>> {
    let view = state.view();
    let mut out: BTreeMap<(usize, String), Vec<(u32, BScopeId)>> = BTreeMap::new();
    for (si, map) in view.initial_maps.iter().enumerate() {
        for (name, binding) in map {
            let b = view.binding(*binding);
            if b.owner.0 as usize != si {
                continue;
            }
            if let Some(stmt) = statement_of(body, b.id_span.start) {
                out.entry((stmt, name.clone()))
                    .or_default()
                    .push((b.id_span.start, BScopeId(si as u32)));
            }
        }
    }
    for list in out.values_mut() {
        list.sort_by_key(|(start, _)| *start);
    }
    out
}

/// `occurrencesOf`: the declaration, every reference, every write target —
/// each must hold the old name in the TEXT, else None (abstain).
fn occurrences_of(
    state: &RenameState,
    binding: crate::rename::validated::scopes::BindingId,
    from: &str,
    to: &str,
    lines: &DiffLines<'_>,
    text_lines: &[&str],
    shorthand_keys: &HashMap<u32, Option<String>>,
) -> Option<Vec<Substitution>> {
    let b = state.view().binding(binding);
    let starts = std::iter::once(b.id_span.start)
        .chain(b.refs.iter().map(|r| r.span.start))
        .chain(b.violation_targets.iter().flatten().map(|s| s.start));
    let mut subs = Vec::new();
    for start in starts {
        let (line, col) = lines.loc(start);
        let text = text_lines.get(line - 1)?;
        if ident_at(text, col).as_deref() != Some(from) {
            return None;
        }
        let key = shorthand_keys.get(&start).and_then(Option::as_deref);
        subs.push(Substitution {
            line,
            col,
            from: from.to_string(),
            to: substitution_text(key, to),
        });
    }
    Some(subs)
}

/// Carry `renames` into the bundle text. On an `Err` (the bundle does
/// not parse) nothing was carried. `layout` is the
/// run's bundle layout (the toolchain's P9 piece): it says where the
/// bundle's top-level statements are.
pub fn carry_renames_into_bundle(
    signed: &SignedText,
    ledger: &SplitLedger,
    renames: &[PostSplitRename],
    layout: crate::toolchain::BundleLayout,
) -> Result<CarryResult, crate::ingest::ParseError> {
    let bundle = signed.text();
    let mut result = CarryResult::default();
    if renames.is_empty() {
        return Ok(result);
    }
    let allocator = Allocator::default();
    let ingest = parse_or_err(&allocator, bundle)?;
    let order_len = ledger.order.len();
    let body = match wrapper_body(layout, ingest.program, ingest.semantic(), order_len) {
        Ok(body) => body,
        Err(reason) => {
            result.refuse_all(renames, reason);
            return Ok(result);
        }
    };
    let targets = resolve_targets(renames, ledger, body.len(), &mut result);
    let mut state = RenameState::for_replay(ingest.semantic(), Anchor::Shipped);
    crate::naming::published_names::hold_published(ingest.semantic(), &mut state);
    let decls = bundle_declarations(&state, &body);
    let lines = DiffLines::new(bundle);
    let text_lines: Vec<&str> = bundle.split('\n').collect();
    let shorthand_keys: HashMap<u32, Option<String>> = identifier_sites(ingest.semantic(), &state)
        .iter()
        .filter(|site| site.resolvable())
        .map(|site| (site.start, shorthand_key(ingest.semantic(), site)))
        .collect();
    let mut subs: Vec<Substitution> = Vec::new();
    for target in &targets {
        let r = target.rename;
        let ordinal = r.locator.map_or(usize::MAX, |(_, n)| n);
        let scope = decls
            .get(&(target.stmt, r.from_name.clone()))
            .and_then(|list| list.get(ordinal))
            .map(|(_, s)| *s);
        let Some(binding) = scope.and_then(|s| state.get_binding(s, &r.from_name)) else {
            result.refuse(target.index, "binding-not-found");
            continue;
        };
        let scope = scope.expect("found above");
        let Some(occurrences) = occurrences_of(
            &state,
            binding,
            &r.from_name,
            &r.to_name,
            &lines,
            &text_lines,
            &shorthand_keys,
        ) else {
            result.refuse(target.index, "occurrence-not-in-text");
            continue;
        };
        let attempt = state.attempt_validated_rename(
            RenameRequest {
                scope,
                old_name: &r.from_name,
                new_name: &r.to_name,
                expected: None,
            },
            TrailSpec::Untrailed {
                why: "bundle-carry",
            },
        );
        if !attempt.applied {
            let reason = attempt.reason.map_or("", |x| x.as_str());
            result.refuse(target.index, &format!("rename-rejected:{reason}"));
            continue;
        }
        subs.extend(occurrences);
        result.carried += 1;
    }
    result.claims = state.claim_stats();
    // A caller takes a refused rename back and asks again: the bundle is
    // written, and proven sound, once none is refused.
    if result.carried == 0 || !result.refused.is_empty() {
        return Ok(result);
    }
    let owned: Vec<String> = text_lines.iter().map(|l| l.to_string()).collect();
    let code = apply_substitutions(&owned, &subs);
    result.code = signed.same_program_in(code);
    if result.code.is_none() {
        result.abstained.clear();
        result.refuse_all(renames, "rewrite-unsound");
    }
    Ok(result)
}
