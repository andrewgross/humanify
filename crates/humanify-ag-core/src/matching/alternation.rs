//! The function↔binding alternation: module-binding matching plus the
//! reference-identity evidence builder.
//!
//! WHY IT EXISTS: binding matches give ambiguous same-hash function buckets
//! their only remaining identity signal — WHICH matched thing a member
//! references (Bun's export getters have no callees, callers, or matched
//! parents; the referenced value is a function or another binding, so callee
//! edges never see it). Each round's new function matches then strengthen
//! the next binding round (alias chains resolve through earlier rounds).
//!
//! Identity standard: the reference-identity maps are keyed by the
//! resolved symbol, not the name (shadowing-safe) — oxc's `SymbolId`, the
//! same standard the hash placeholders use. Neighbor ids are session-id strings
//! (`input.js:L:C` / `module:<name>`), joined from the graph's spans.
//!
//! Babel's reference semantics:
//! `isReferencedIdentifier` is FALSE for assignment-target writes
//! (`mb = 2`, `mb += 2`, `({x: mb} = o)`, `({mb} = o)`) and TRUE for `mb++`
//! and `for (mb of xs)` — exactly the `binding.referencePaths` model
//! [`crate::graph::babel_reference_node_ids`] implements, so evidence
//! collection reuses that helper wholesale.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use oxc_ast::{AstKind, ast::Expression};
use oxc_semantic::{AstNodes, Semantic, SymbolId};
use oxc_span::{GetSpan, Span};

use crate::graph::{ModuleBindingNode, UnifiedGraph};

use super::cascade::{MatchOptions, MatchResult, match_functions};
use super::statement_context::StatementContexts;
use super::{FingerprintIndex, IndexNode, build_binding_fingerprint_index};
use crate::propagation::{AmbiguousMatches, ExternalRefEvidence};

// ---------------------------------------------------------------------------
// Matchability
// ---------------------------------------------------------------------------

/// A binding can participate in hash-based
/// cross-version matching when it HAS a fingerprint and its declaration is
/// not a function/arrow/class-EXPRESSION declarator (those go through the
/// function cascade with var-name transfers; matching them here by init
/// hash would compete with the better-informed function matcher). The
/// fingerprint half is the row's `fingerprint_hash` (the index builder
/// filters the same field, matching.rs `build_binding_fingerprint_index`).
pub fn is_matchable_binding(binding: &ModuleBindingNode) -> bool {
    binding.fingerprint_hash.is_some() && binding.declarator_init.is_matchable()
}

// ---------------------------------------------------------------------------
// Session-id joins
// ---------------------------------------------------------------------------

/// span → session id for every row of one graph (functions
/// `input.js:L:C`, module bindings `module:<name>`). The graph carries
/// spans, so the join is built once per side. Every internal-callee /
/// caller span names a graph row by construction (the graph builds the
/// edges from its own rows), so a miss cannot happen — a miss is dropped.
pub(crate) fn session_join(graph: &UnifiedGraph) -> HashMap<(u32, u32), String> {
    let mut join: HashMap<(u32, u32), String> =
        HashMap::with_capacity(graph.functions.len() + graph.module_bindings.len());
    for f in &graph.functions {
        join.insert((f.span.start, f.span.end), f.session_id.clone());
    }
    for b in &graph.module_bindings {
        join.insert((b.span.start, b.span.end), b.session_id.clone());
    }
    join
}

/// The session ids of a span list (a binding's internal callees, or its
/// callers) through a side's join.
pub(crate) fn neighbor_ids(spans: &[Span], join: &HashMap<(u32, u32), String>) -> Vec<String> {
    spans
        .iter()
        .filter_map(|s| join.get(&(s.start, s.end)).cloned())
        .collect()
}

// ---------------------------------------------------------------------------
// The identity resolver
// ---------------------------------------------------------------------------

/// The canonical set key for a list of session ids —
/// deduped and sorted (a byte sort; session ids are ASCII), `|`-joined.
fn ids_key(ids: &[String]) -> String {
    let unique: BTreeSet<&String> = ids.iter().collect();
    unique.into_iter().cloned().collect::<Vec<_>>().join("|")
}

/// Translate prior-side neighbor ids through
/// the matches so far and return the canonical key — or None when any
/// neighbor is unmatched or there are no neighbors (no identity evidence).
fn map_neighbor_ids(
    prior_ids: &[String],
    neighbor_matches: &HashMap<String, String>,
) -> Option<String> {
    if prior_ids.is_empty() {
        return None;
    }
    let mut mapped: Vec<String> = Vec::with_capacity(prior_ids.len());
    for id in prior_ids {
        let matched = neighbor_matches.get(id)?;
        mapped.push(matched.clone());
    }
    Some(ids_key(&mapped))
}

/// The single candidate whose neighbor key
/// equals `expected_key` — None when none fits or MORE than one does
/// (strict by design, precision over recall).
fn find_unique_by_key(
    expected_key: &str,
    candidates: &[String],
    new_by_id: &BTreeMap<String, &ModuleBindingNode>,
    ids_of: impl Fn(&ModuleBindingNode) -> Vec<String>,
) -> Option<String> {
    let mut found: Option<&String> = None;
    for cand_id in candidates {
        let Some(candidate) = new_by_id.get(cand_id) else {
            continue;
        };
        if ids_key(&ids_of(candidate)) != expected_key {
            continue;
        }
        if found.is_some() {
            return None; // more than one candidate fits
        }
        found = Some(cand_id);
    }
    found.cloned()
}

// ---------------------------------------------------------------------------
// The prepared setup
// ---------------------------------------------------------------------------

/// The binding cascade's inputs, shared
/// across alternation rounds: the two filtered indexes, the by-id maps
/// (session id → graph row) and the span→session-id joins
/// (`neighbor_ids`' lookup).
pub struct BindingMatchSetup<'g> {
    pub prior_index: FingerprintIndex<'g>,
    pub new_index: FingerprintIndex<'g>,
    pub prior_by_id: BTreeMap<String, &'g ModuleBindingNode>,
    pub new_by_id: BTreeMap<String, &'g ModuleBindingNode>,
    prior_join: HashMap<(u32, u32), String>,
    new_join: HashMap<(u32, u32), String>,
    /// Fresh function session id → the fresh matchable bindings it reads.
    new_read_by: HashMap<String, Vec<String>>,
}

/// What the readers say of the prior bindings under one set of matches
/// ([`BindingMatchSetup::identity_pairs`]).
#[derive(Debug, Default)]
pub struct IdentityPairs {
    by_prior: BTreeMap<String, String>,
    by_fresh: BTreeMap<String, String>,
}

impl IdentityPairs {
    /// The fresh binding that is the prior binding `prior_id`.
    pub fn partner(&self, prior_id: &str) -> Option<&str> {
        self.by_prior.get(prior_id).map(String::as_str)
    }

    /// The prior binding the fresh binding `fresh_id` is owed to: the one
    /// prior binding whose partner it is. A fresh binding two prior
    /// bindings claim is owed to neither.
    pub fn owner(&self, fresh_id: &str) -> Option<&str> {
        self.by_fresh.get(fresh_id).map(String::as_str)
    }
}

impl BindingMatchSetup<'_> {
    /// The same-hash bucket disambiguator, for every prior binding at
    /// once. A prior and a fresh binding of one bucket correspond when:
    ///
    /// 1. the prior's referenced neighbors all map, under
    ///    `neighbor_matches` (matched functions plus bindings matched in
    ///    earlier rounds), exactly onto one candidate's — callee neighbors
    ///    first, referencing functions second; or, failing that,
    /// 2. its matched readers agree: every reader of the prior that has a
    ///    match reads one and the same candidate, and every matched reader
    ///    of that candidate read the prior. An edited or new reader has no
    ///    match and says nothing; a prior with no matched reader has no
    ///    partner by this rule.
    pub fn identity_pairs(&self, neighbor_matches: &HashMap<String, String>) -> IdentityPairs {
        use crate::matching::store::ReferenceStore;
        // Matches are one to one; were two priors to share a fresh piece,
        // the smaller id is read, whatever the map's order.
        let mut by_prior_id: Vec<(&str, &str)> = neighbor_matches
            .iter()
            .map(|(prior, fresh)| (prior.as_str(), fresh.as_str()))
            .collect();
        by_prior_id.sort_unstable();
        let mut prior_of: HashMap<&str, &str> = HashMap::with_capacity(by_prior_id.len());
        for (prior, fresh) in by_prior_id {
            prior_of.entry(fresh).or_insert(prior);
        }
        let mut pairs = IdentityPairs::default();
        let mut claims: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut buckets: HashMap<&str, Vec<String>> = HashMap::new();
        for entry in &self.prior_index.entries {
            let old_id = entry.session_id.as_str();
            let Some(prior) = self.prior_by_id.get(old_id) else {
                continue;
            };
            let hash = entry.fingerprint.structural_hash();
            let candidates = buckets.entry(hash).or_insert_with(|| {
                self.new_index
                    .candidates(hash)
                    .iter()
                    .map(|&i| self.new_index.entries[i].session_id.clone())
                    .collect()
            });
            let found = self
                .exact_neighbors(prior, candidates, neighbor_matches)
                .or_else(|| self.agreed_readers(prior, neighbor_matches, &prior_of));
            if let Some(fresh_id) = found {
                pairs.by_prior.insert(old_id.to_string(), fresh_id);
            }
        }
        for (prior_id, fresh_id) in &pairs.by_prior {
            claims.entry(fresh_id).or_default().push(prior_id);
        }
        pairs.by_fresh = claims
            .into_iter()
            .filter(|(_, priors)| priors.len() == 1)
            .map(|(fresh_id, priors)| (fresh_id.to_string(), priors[0].to_string()))
            .collect();
        pairs
    }

    /// Rule 1 of [`Self::identity_pairs`].
    fn exact_neighbors(
        &self,
        prior: &ModuleBindingNode,
        candidates: &[String],
        neighbor_matches: &HashMap<String, String>,
    ) -> Option<String> {
        let resolve = |prior_spans: &[Span], cand_spans: fn(&ModuleBindingNode) -> &[Span]| {
            let prior_ids = neighbor_ids(prior_spans, &self.prior_join);
            let expected_key = map_neighbor_ids(&prior_ids, neighbor_matches)?;
            find_unique_by_key(&expected_key, candidates, &self.new_by_id, |cand| {
                neighbor_ids(cand_spans(cand), &self.new_join)
            })
        };
        resolve(&prior.internal_callees, |b| &b.internal_callees)
            .or_else(|| resolve(&prior.callers, |b| &b.callers))
    }

    /// Rule 2 of [`Self::identity_pairs`]. `prior_of` is `neighbor_matches`
    /// read from the fresh side.
    fn agreed_readers(
        &self,
        prior: &ModuleBindingNode,
        neighbor_matches: &HashMap<String, String>,
        prior_of: &HashMap<&str, &str>,
    ) -> Option<String> {
        let prior_readers: BTreeSet<String> = neighbor_ids(&prior.callers, &self.prior_join)
            .into_iter()
            .collect();
        let mapped: Vec<&String> = prior_readers
            .iter()
            .filter_map(|r| neighbor_matches.get(r))
            .collect();
        let reads = |reader: &String, binding: &String| {
            self.new_read_by
                .get(reader)
                .is_some_and(|read| read.contains(binding))
        };
        let same_bucket = |id: &&String| {
            self.new_by_id
                .get(*id)
                .is_some_and(|b| b.fingerprint_hash == prior.fingerprint_hash)
        };
        let mut fits = self
            .new_read_by
            .get(*mapped.first()?)?
            .iter()
            .filter(same_bucket)
            .filter(|c| mapped.iter().all(|m| reads(m, c)));
        let fresh_id = fits.next()?;
        if fits.next().is_some() {
            return None;
        }
        let fresh = self.new_by_id.get(fresh_id)?;
        let agreed = neighbor_ids(&fresh.callers, &self.new_join)
            .iter()
            .filter_map(|reader| prior_of.get(reader.as_str()))
            .all(|prior_reader| prior_readers.contains(*prior_reader));
        agreed.then(|| fresh_id.clone())
    }
}

/// Filters to matchable bindings and
/// builds the cascade inputs — None when either side has nothing matchable.
/// The index builder runs over the whole graph, so the filter lands after
/// the build via [`FingerprintIndex::retain_entries`].
pub fn prepare_binding_matching<'g>(
    prior_graph: &'g UnifiedGraph,
    new_graph: &'g UnifiedGraph,
) -> Option<BindingMatchSetup<'g>> {
    // The check is on the RAW list, before matchability.
    if new_graph.module_bindings.is_empty() {
        return None;
    }
    let matchable = |graph: &'g UnifiedGraph| -> Vec<&'g ModuleBindingNode> {
        graph
            .module_bindings
            .iter()
            .filter(|b| is_matchable_binding(b))
            .collect()
    };
    let prior_matchable = matchable(prior_graph);
    let new_matchable = matchable(new_graph);
    if prior_matchable.is_empty() || new_matchable.is_empty() {
        return None;
    }

    // The retain predicate: binding rows whose span is in the matchable
    // set (the builder already drops fingerprint-less rows; this adds the
    // declarator-init half).
    let keys = |rows: &[&'g ModuleBindingNode]| -> HashSet<(u32, u32)> {
        rows.iter().map(|b| (b.span.start, b.span.end)).collect()
    };
    let prior_keys = keys(&prior_matchable);
    let new_keys = keys(&new_matchable);
    let keep = |graph: &'g UnifiedGraph, allowed: HashSet<(u32, u32)>| {
        move |entry: &super::IndexEntry| match entry.node {
            IndexNode::Binding(row) => {
                let span = graph.module_bindings[row].span;
                allowed.contains(&(span.start, span.end))
            }
            IndexNode::Function(_) => false,
        }
    };
    let prior_index =
        build_binding_fingerprint_index(prior_graph).retain_entries(keep(prior_graph, prior_keys));
    let new_index =
        build_binding_fingerprint_index(new_graph).retain_entries(keep(new_graph, new_keys));

    let by_id = |rows: &[&'g ModuleBindingNode]| -> BTreeMap<String, &'g ModuleBindingNode> {
        rows.iter().map(|b| (b.session_id.clone(), *b)).collect()
    };
    let new_join = session_join(new_graph);
    let mut new_read_by: HashMap<String, Vec<String>> = HashMap::new();
    for b in &new_matchable {
        let readers: BTreeSet<String> = neighbor_ids(&b.callers, &new_join).into_iter().collect();
        for reader in readers {
            new_read_by
                .entry(reader)
                .or_default()
                .push(b.session_id.clone());
        }
    }
    Some(BindingMatchSetup {
        prior_index,
        new_index,
        prior_by_id: by_id(&prior_matchable),
        new_by_id: by_id(&new_matchable),
        prior_join: session_join(prior_graph),
        new_join,
        new_read_by,
    })
}

// ---------------------------------------------------------------------------
// Binding identity rounds
// ---------------------------------------------------------------------------

/// The binding cascade iterates identity
/// rounds to a fixpoint — bindings matched in one round become evidence
/// for their neighbors in the next (alias chains). Each round's resolver
/// is monotone (mappings never change), so previously resolved buckets
/// resolve identically and new evidence only adds matches.
pub const MAX_IDENTITY_ROUNDS: usize = 4;

/// The binding cascade's match rounds.
/// Round 0 resolves with the function matches alone; rounds 1.. add each
/// round's own binding matches to the evidence and stop at the first
/// non-growth.
pub fn run_binding_match_rounds(
    prior_index: &FingerprintIndex<'_>,
    new_index: &FingerprintIndex<'_>,
    prior_ctx: &StatementContexts,
    new_ctx: &StatementContexts,
    setup: &BindingMatchSetup<'_>,
    fn_matches: &HashMap<String, String>,
) -> MatchResult {
    // The evidence union is rebuilt per round from the function matches
    // plus THAT round's binding matches — not accumulated across rounds,
    // so a hypothetical match loss cannot leak stale evidence.
    let round = |neighbor_matches: &HashMap<String, String>| {
        let pairs = setup.identity_pairs(neighbor_matches);
        let partner = |old_id: &str, _: &[String]| pairs.partner(old_id).map(str::to_string);
        let owner = |fresh_id: &str| pairs.owner(fresh_id).map(str::to_string);
        match_functions(
            prior_index,
            new_index,
            prior_ctx,
            new_ctx,
            MatchOptions {
                resolve_ambiguous_candidate: Some(&partner),
                identity_owner: Some(&owner),
                ..MatchOptions::default()
            },
        )
    };
    let mut result = round(fn_matches);
    for _round in 1..MAX_IDENTITY_ROUNDS {
        let mut neighbor_matches = fn_matches.clone();
        neighbor_matches.extend(result.matches.iter().map(|(k, v)| (k.clone(), v.clone())));
        let next = round(&neighbor_matches);
        let grew = next.matches.len() > result.matches.len();
        result = next;
        if !grew {
            break;
        }
    }
    result
}

// ---------------------------------------------------------------------------
// Graph sides (the evidence builder's per-side inputs)
// ---------------------------------------------------------------------------

/// One side's reference-identity inputs: the holders and the
/// resolved-reference table, computed once (`build`).
pub struct GraphSide<'g> {
    pub graph: &'g UnifiedGraph,
    /// session id → `graph.functions` row index.
    fn_by_session: HashMap<&'g str, usize>,
    /// symbol → the fn session id whose value the binding holds
    /// (over ALL of the side's functions).
    /// BTreeMap: the merge into the identity map reads it by iteration
    /// (holder overwrites binding ids), so the order must be defined.
    holders: BTreeMap<SymbolId, String>,
    /// Every resolved reference that survives babel's referencePaths
    /// predicate ([`crate::graph::babel_reference_node_ids`]), as
    /// (start, end, symbol), sorted by (start, end) — a function's refs
    /// are the entries inside its span (`collect_referenced_binding_ids`;
    /// a subtree IS the span range for well-nested spans).
    refs: Vec<(u32, u32, SymbolId)>,
}

impl<'g> GraphSide<'g> {
    pub fn build(graph: &'g UnifiedGraph, semantic: &Semantic<'_>) -> GraphSide<'g> {
        let fn_by_session = graph.function_rows_by_session();
        let holders = holding_session_ids(graph, semantic);
        let nodes = semantic.nodes();
        let mut refs: Vec<(u32, u32, SymbolId)> = Vec::new();
        let scoping = semantic.scoping();
        for i in 0..scoping.symbols_len() {
            let symbol = SymbolId::new(i);
            for node_id in crate::graph::babel_reference_node_ids(semantic, symbol) {
                let span = nodes.get_node(node_id).span();
                refs.push((span.start, span.end, symbol));
            }
        }
        refs.sort_unstable_by_key(|r| (r.0, r.1));
        GraphSide {
            graph,
            fn_by_session,
            holders,
            refs,
        }
    }

    /// The function row for a session id, when the side holds it.
    fn fn_row_of_session(&self, session_id: &str) -> Option<usize> {
        self.fn_by_session.get(session_id).copied()
    }

    /// The probe's surface: the raw resolved-reference rows inside `span`,
    /// each with its symbol — the caller joins against the matchable /
    /// holder identity maps to see WHICH lookups miss (the empty-oldRefs
    /// bisection surface).
    pub(crate) fn raw_refs(&self, span: oxc_span::Span) -> Vec<(u32, u32, SymbolId)> {
        let lo = self.refs.partition_point(|r| r.0 < span.start);
        self.refs[lo..]
            .iter()
            .take_while(|&&(start, _, _)| start < span.end)
            .filter(|&&(_, end, _)| end <= span.end)
            .map(|&(start, end, symbol)| (start, end, symbol))
            .collect()
    }

    /// The probe's surface: symbol → the holder fn's session id.
    pub(crate) fn holders(&self) -> &BTreeMap<SymbolId, String> {
        &self.holders
    }

    /// The module-binding /
    /// function-holder session ids `fn_row` references, resolved per
    /// OCCURRENCE (a name lookup from the function root would mis-resolve
    /// shadowed occurrences). The inverse walk: the side's reference table
    /// is partitioned to the fn's span range (a reference inside the fn's
    /// subtree ⇔ its span is contained in the fn's span).
    pub(crate) fn collect_referenced_binding_ids(
        &self,
        fn_row: usize,
        ids_by_binding: &HashMap<SymbolId, String>,
    ) -> BTreeSet<String> {
        let span = self.graph.functions[fn_row].span;
        let lo = self.refs.partition_point(|r| r.0 < span.start);
        let mut refs = BTreeSet::new();
        for &(start, end, symbol) in &self.refs[lo..] {
            if start >= span.end {
                break;
            }
            if end > span.end {
                continue; // a container whose span straddles the fn — not a subtree member
            }
            if let Some(id) = ids_by_binding.get(&symbol) {
                refs.insert(id.clone());
            }
        }
        refs
    }
}

/// The binding that holds each function's value, identity-guarded — the
/// resolved binding's declaration site must be this exact function or its
/// declarator. Arms (each follows Babel's binding resolution):
///
/// 1. FUNCTION DECLARATION (`function g(){}`): the name symbol whose
///    declaration is this Function node. The declaration parents are the
///    program/export/block wrappers — a named expression's self-name
///    registers under a declarator/method parent and is excluded here
///    (its row is held by arm 2 through the DECLARATOR's binding).
///    Redeclared declarations (`function g(){} function g(){}`) keep only
///    the first — babel's `binding.path` points at the first declaration,
///    so the second fails the `binding.path.node === path.node` guard;
///    oxc's `symbol_declaration` is the first declaration, so the second
///    is simply never this symbol's declaration node.
/// 2. `var f = <function-like>`: the DECLARATOR id's symbol, guarded by
///    the symbol's declaration being this declarator (babel's
///    `binding.path.node === parent.node`) and the id being a plain
///    identifier. Redeclared `var x; var x = () => 1` contributes NOTHING:
///    babel resolves `x` to the FIRST declarator,
///    which has no init — so the thunk's guard fails; oxc
///    keys the same first declarator, whose init is None, so arm 2 skips.
///
/// Methods, class declarations and assignments (`x = () => 1`) have no
/// holding binding (babel answers null in every arm).
fn holding_session_ids(
    graph: &UnifiedGraph,
    semantic: &Semantic<'_>,
) -> BTreeMap<SymbolId, String> {
    let nodes: &AstNodes<'_> = semantic.nodes();
    let scoping = semantic.scoping();
    let fn_idx_by_span: HashMap<(u32, u32), usize> = graph
        .functions
        .iter()
        .enumerate()
        .map(|(i, f)| ((f.span.start, f.span.end), i))
        .collect();
    let mut out: BTreeMap<SymbolId, String> = BTreeMap::new();
    for i in 0..scoping.symbols_len() {
        let symbol = SymbolId::new(i);
        let decl_id = scoping.symbol_declaration(symbol);
        match nodes.get_node(decl_id).kind() {
            AstKind::VariableDeclarator(decl) => {
                let Some(init) = decl.init.as_ref().map(crate::babel_view::unparen) else {
                    continue;
                };
                let fn_span = match init {
                    Expression::FunctionExpression(f) => f.span,
                    Expression::ArrowFunctionExpression(a) => a.span,
                    _ => continue,
                };
                // `t.isIdentifier(parent.node.id)` + the identity guard: a
                // destructured declarator's sub-symbol's declaration is not
                // this identifier's span.
                let oxc_ast::ast::BindingPattern::BindingIdentifier(id) = &decl.id else {
                    continue;
                };
                if id.span != scoping.symbol_span(symbol) {
                    continue;
                }
                if let Some(&row) = fn_idx_by_span.get(&(fn_span.start, fn_span.end)) {
                    out.insert(symbol, graph.functions[row].session_id.clone());
                }
            }
            AstKind::Function(f) => {
                let Some(id) = f.id.as_ref() else {
                    continue;
                };
                if id.span != scoping.symbol_span(symbol) {
                    continue;
                }
                // The declaration parents (babel isFunctionDeclaration's
                // reach — program, export wrappers, and every statement
                // list: babel types a wrapper body BlockStatement where
                // oxc types FunctionBody, and a case/static-block clause
                // reaches the same way; a declarator/method parent is an
                // EXPRESSION). The self-registration fns live inside
                // Bun's wrapper body — WITHOUT the FunctionBody arm every
                // wrapper-inner declaration misses the holder map and its
                // referencing fns starve the externalRefs rung.
                let parent_id = nodes.parent_id(decl_id);
                let is_declaration = parent_id != decl_id
                    && matches!(
                        nodes.get_node(parent_id).kind(),
                        AstKind::Program(_)
                            | AstKind::ExportDeclaration(_)
                            | AstKind::ExportFromDeclaration(_)
                            | AstKind::ExportNamedDeclaration(_)
                            | AstKind::ExportDefaultDeclaration(_)
                            | AstKind::BlockStatement(_)
                            | AstKind::FunctionBody(_)
                            | AstKind::SwitchCase(_)
                            | AstKind::StaticBlock(_)
                    );
                if !is_declaration {
                    continue;
                }
                if let Some(&row) = fn_idx_by_span.get(&(f.span.start, f.span.end)) {
                    out.insert(symbol, graph.functions[row].session_id.clone());
                }
            }
            _ => {}
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Reference-identity evidence
// ---------------------------------------------------------------------------

/// One side's reference-identity map —
/// module-binding ids first (the MATCHABLE by-id map, `setup.prior_by_id`),
/// function-holder ids second, the holder OVERWRITING on collision (a
/// binding that is both — `var t = () => x` — resolves to the function
/// id, whose match set grows through alternation). Same merge order on
/// both sides.
pub(crate) fn reference_ids_by_binding(
    by_id: Option<&BTreeMap<String, &ModuleBindingNode>>,
    side: &GraphSide<'_>,
) -> HashMap<SymbolId, String> {
    let mut ids: HashMap<SymbolId, String> = HashMap::new();
    if let Some(by_id) = by_id {
        for (session_id, node) in by_id {
            ids.insert(node.symbol, session_id.clone());
        }
    }
    for (symbol, session_id) in &side.holders {
        ids.insert(*symbol, session_id.clone());
    }
    ids
}

/// Reference-identity evidence for
/// the ambiguous functions and their candidates — None when there is
/// nothing to build on (no ambiguity, no confirmed matches yet, or no
/// identity map on either side). A reference can hit a matchable module
/// binding OR a binding that holds a graph function (Bun's export thunks
/// reference functions without calling them, so callee edges never see
/// them). Refs are collected per binding IDENTITY (the resolved symbol),
/// the same precision standard vote propagation uses.
pub fn build_external_ref_evidence(
    ambiguous: &AmbiguousMatches,
    prior: &GraphSide<'_>,
    new: &GraphSide<'_>,
    setup: Option<&BindingMatchSetup<'_>>,
    binding_matches: &HashMap<String, String>,
    fn_matches: &HashMap<String, String>,
) -> Option<ExternalRefEvidence> {
    if ambiguous.is_empty() {
        return None;
    }
    if binding_matches.is_empty() && fn_matches.is_empty() {
        return None;
    }
    let prior_ids = reference_ids_by_binding(setup.map(|s| &s.prior_by_id), prior);
    let new_ids = reference_ids_by_binding(setup.map(|s| &s.new_by_id), new);
    if prior_ids.is_empty() || new_ids.is_empty() {
        return None;
    }

    // The confirmed-match union: bindings then functions (disjoint key
    // namespaces, so the later insert's precedence is unobservable). BTreeMap: keyed
    // lookups only.
    let mut ref_matches: BTreeMap<String, String> = binding_matches
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    ref_matches.extend(fn_matches.iter().map(|(k, v)| (k.clone(), v.clone())));

    let mut old_refs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut new_refs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut candidate_ids: BTreeSet<String> = BTreeSet::new();
    // Sorted key snapshot: the loop only fills keyed maps, so iteration
    // order cannot reach a decision — but unordered iteration is forbidden
    // outright (house rule).
    let mut ambiguous_rows: Vec<(&String, &Vec<String>)> = ambiguous.iter().collect();
    ambiguous_rows.sort_by(|a, b| a.0.cmp(b.0));
    for (old_id, candidates) in ambiguous_rows {
        let Some(row) = prior.fn_row_of_session(old_id) else {
            continue;
        };
        old_refs.insert(
            old_id.clone(),
            prior.collect_referenced_binding_ids(row, &prior_ids),
        );
        candidate_ids.extend(candidates.iter().cloned());
    }
    for cand_id in candidate_ids {
        if let Some(row) = new.fn_row_of_session(&cand_id) {
            let refs = new.collect_referenced_binding_ids(row, &new_ids);
            new_refs.insert(cand_id, refs);
        }
    }
    Some(ExternalRefEvidence {
        old_refs,
        new_refs,
        ref_matches,
    })
}

// ---------------------------------------------------------------------------
// The alternation loop
// ---------------------------------------------------------------------------

/// Cap on function↔binding
/// alternation rounds (first round included).
pub const MAX_ALTERNATION_ROUNDS: usize = 3;

/// The alternation's two results.
#[derive(Debug, Clone)]
pub struct AlternationOutcome {
    pub function_result: MatchResult,
    pub binding_result: Option<MatchResult>,
}

/// Alternates the
/// function and binding cascades to a capped fixpoint. Runs even without
/// matchable bindings — matched-FUNCTION references alone crack
/// export-thunk buckets (the evidence builder's `setup` is optional).
/// Growth is checked on the FUNCTION side; the binding result always
/// reflects the final function matches.
#[allow(clippy::too_many_arguments)]
pub fn alternate_function_and_binding_matching(
    initial_function_result: MatchResult,
    prior_index: &FingerprintIndex<'_>,
    new_index: &FingerprintIndex<'_>,
    prior_ctx: &StatementContexts,
    new_ctx: &StatementContexts,
    prior: &GraphSide<'_>,
    new: &GraphSide<'_>,
    setup: Option<&BindingMatchSetup<'_>>,
) -> AlternationOutcome {
    let mut function_result = initial_function_result;
    let mut binding_result = setup.map(|s| {
        let _ph = crate::profiling::phase("match:bindings");
        run_binding_match_rounds(
            &s.prior_index,
            &s.new_index,
            prior_ctx,
            new_ctx,
            s,
            &function_result.matches,
        )
    });

    for _round in 1..MAX_ALTERNATION_ROUNDS {
        if function_result.ambiguous.is_empty() {
            break;
        }
        let ph = crate::profiling::phase("match:evidence");
        let evidence = build_external_ref_evidence(
            &function_result.ambiguous,
            prior,
            new,
            setup,
            binding_result
                .as_ref()
                .map_or(&HashMap::new(), |r| &r.matches),
            &function_result.matches,
        );
        drop(ph);
        let Some(evidence) = evidence else {
            break;
        };
        let ph = crate::profiling::phase("match:functions");
        let next = match_functions(
            prior_index,
            new_index,
            prior_ctx,
            new_ctx,
            MatchOptions {
                enable_propagation: true,
                external_ref_evidence: Some(evidence),
                ..MatchOptions::default()
            },
        );
        drop(ph);
        let kept = next.matches.len() > function_result.matches.len();
        if !kept {
            break;
        }
        function_result = next;
        if let Some(s) = setup {
            let _ph = crate::profiling::phase("match:bindings");
            binding_result = Some(run_binding_match_rounds(
                &s.prior_index,
                &s.new_index,
                prior_ctx,
                new_ctx,
                s,
                &function_result.matches,
            ));
        }
    }

    AlternationOutcome {
        function_result,
        binding_result,
    }
}

#[cfg(test)]
mod alternation_test;
