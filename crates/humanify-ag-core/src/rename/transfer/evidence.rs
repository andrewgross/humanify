//! The RENAME half of the prior-version match: the exact matches' name
//! translation, the close context's transfer fields, the module-scope
//! references, the function var-name transfers, the binding renames and the
//! prior binding / function roles. The match EVIDENCE half (cascades, close
//! tier, alternation) is `crate::prior::match_prior_version`; this module
//! turns its results into the inputs the transfer tiers apply — every list
//! in the order the tiers consume it in.
//!
//! Placeholder slots are read through the babel-order token walk
//! (`statement_align::placeholder_table`): the
//! graph's own `placeholder_bindings` come from the canonical walk, whose
//! slot ORDER differs (alphabetical keys) — the pairing is the same, but
//! `translate_prior_names` iterates the prior table in first-occurrence
//! order and the exact-match tier applies the pairs in that order.

use std::collections::{BTreeSet, HashMap, HashSet};

use oxc_ast::AstKind;
use oxc_semantic::{NodeId, Semantic, SymbolId};
use serde_json::Value;

use super::TransferError;
use crate::graph::UnifiedGraph;
use crate::hash::serialize::SymbolTables;
use crate::matching::cascade::prior_copies;
use crate::matching::statement_align::{
    SideIndex, build_side_index, placeholder_table, row_json_in,
};
use crate::naming::private_members::PriorSpelling;
use crate::prior::MatchStage;
use crate::rename::validated::RenameState;
use crate::rename::validated::scopes::{BScopeId, BindingId};
use crate::twins::role::{BindingRole, RoleSide, compute_binding_role, compute_function_role};

use super::lifecycle::TransferPair;

/// One side's JSON + node lookups for its function rows.
pub struct SideRows<'a, 's> {
    pub graph: &'a UnifiedGraph,
    pub semantic: &'a Semantic<'s>,
    pub tables: &'a SymbolTables,
    index: SideIndex<'a>,
    row_nodes: HashMap<(u32, u32), (NodeId, AstKind<'a>)>,
    pub session_join: HashMap<(u32, u32), String>,
    fn_by_session: HashMap<&'a str, usize>,
}

impl<'a, 's> SideRows<'a, 's> {
    pub fn build(
        graph: &'a UnifiedGraph,
        semantic: &'a Semantic<'s>,
        tables: &'a SymbolTables,
        program_json: &'a Value,
    ) -> SideRows<'a, 's> {
        SideRows {
            graph,
            semantic,
            tables,
            index: build_side_index(semantic, program_json),
            row_nodes: crate::matching::row_node_ids(&graph.functions, semantic.nodes()),
            session_join: crate::matching::alternation::session_join(graph),
            fn_by_session: graph.function_rows_by_session(),
        }
    }

    /// The function row's own ESTree node (`fn.path.node`).
    pub fn row_json(&self, fn_row: usize) -> Option<&'a Value> {
        let span = self.graph.functions[fn_row].span;
        let (_, kind) = self.row_nodes.get(&(span.start, span.end))?;
        row_json_in(&self.index, span, kind)
    }

    pub fn fn_of_session(&self, session_id: &str) -> Option<usize> {
        self.fn_by_session.get(session_id).copied()
    }

    /// The function row's babel node id.
    pub fn row_node(&self, fn_row: usize) -> Option<NodeId> {
        let span = self.graph.functions[fn_row].span;
        self.row_nodes
            .get(&(span.start, span.end))
            .map(|(id, _)| *id)
    }

    pub fn role_side(&self) -> RoleSide<'_, 's> {
        RoleSide {
            semantic: self.semantic,
            tables: self.tables,
            session_join: &self.session_join,
        }
    }

    pub fn function_role(&self, fn_row: usize) -> Option<BindingRole> {
        let json = self.row_json(fn_row)?;
        Some(compute_function_role(
            &self.graph.functions[fn_row],
            json,
            &self.role_side(),
        ))
    }

    pub fn binding_role(&self, module_row: usize) -> BindingRole {
        compute_binding_role(&self.graph.module_bindings[module_row], &self.role_side())
    }
}

/// One exact match: (fresh fn row, translated pairs — `None` when every
/// slot is already named alike).
pub type ExactTransfer = (usize, Option<Vec<TransferPair>>);

/// One corroborated-or-not close pair, as the close tier and the
/// suggestion step read it.
#[derive(Debug, Clone)]
pub struct CloseInfo {
    pub fresh_fn: usize,
    pub prior_id: String,
    pub corroborated: bool,
    pub name_transfers: Vec<TransferPair>,
    /// The module-scope names the function references on each side
    /// (insertion order).
    pub prior_externals: Vec<String>,
    pub new_externals: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingRename {
    pub old_name: String,
    pub new_name: String,
    pub scope: BScopeId,
    /// The binding the match evidence was collected on (the validated
    /// owner's `stale-binding` guard).
    pub binding: Option<BindingId>,
}

/// Everything the transfer tiers read from the match stage.
pub struct TransferEvidence {
    /// applyExactMatches: (fresh fn row, translated pairs) per match, in
    /// match order. `None` = every slot already named alike.
    pub exact: Vec<ExactTransfer>,
    /// The previous names of private members used in exact-matched
    /// functions and in the aligned statements of close-matched ones.
    pub private_spellings: Vec<PriorSpelling>,
    /// (fresh method row, its class's name pair) per exact-matched method
    /// of a declared class, in match order: testimony for the class name.
    pub class_names: Vec<(usize, TransferPair)>,
    /// buildCloseMatchContext's pairs, assignment order.
    pub close: Vec<CloseInfo>,
    /// deriveBindingRenames (cascade order) then the function var-name
    /// transfers (exact-match order, then close pairs).
    pub binding_renames: Vec<BindingRename>,
    /// How many of `binding_renames` came from the binding cascade (the
    /// twins' claimed set is the cascade's old names only).
    pub cascade_renames: usize,
    pub prior_binding_roles: HashMap<String, BindingRole>,
    pub prior_function_roles: HashMap<String, BindingRole>,
    /// prior fn session → fresh fn session (the roles' callee veto).
    pub fn_matches: HashMap<String, String>,
    /// The close-matched fresh ids (excluded from function-head pins).
    pub close_matched_ids: HashSet<String>,
}

/// Build the transfer inputs. `fresh_state` is the fresh text's rename
/// state BEFORE any tier ran (names = crawl-time names), `prior_state` a
/// state over the prior text (only its scope lookups are read).
pub fn collect_evidence(
    stage: &MatchStage<'_, '_>,
    fresh: &SideRows<'_, '_>,
    prior: &SideRows<'_, '_>,
    fresh_state: &RenameState,
    prior_state: &RenameState,
) -> Result<TransferEvidence, TransferError> {
    let function_result = stage.function_result;
    let mut exact = exact_transfers(stage, fresh, prior, fresh_state)?;
    let class_names = class_name_pairs(stage, fresh, prior, fresh_state);
    let close = close_infos(stage, fresh, prior, fresh_state, prior_state);
    exact.extend(repeated_copy_transfers(
        stage,
        fresh,
        prior,
        fresh_state,
        &close,
    ));
    let (binding_renames, cascade_renames, matched_prior_binding_ids) =
        binding_renames(stage, fresh, prior, fresh_state, &close)?;
    let consumed: HashSet<&str> = binding_renames
        .iter()
        .map(|r| r.new_name.as_str())
        .collect();
    let prior_binding_roles = prior_binding_roles(prior, &matched_prior_binding_ids, &consumed);
    let excluded_prior_ids: HashSet<&str> = function_result
        .matches
        .keys()
        .map(String::as_str)
        .chain(close.iter().map(|c| c.prior_id.as_str()))
        .collect();
    let prior_function_roles = prior_function_roles(prior, &excluded_prior_ids, &consumed);
    let close_matched_ids = close
        .iter()
        .map(|c| fresh.graph.functions[c.fresh_fn].session_id.clone())
        .collect();
    Ok(TransferEvidence {
        exact,
        private_spellings: private_spellings(stage, fresh, prior),
        class_names,
        close,
        binding_renames,
        cascade_renames,
        prior_binding_roles,
        prior_function_roles,
        fn_matches: function_result.matches.to_hash_map(),
        close_matched_ids,
    })
}

/// The exact matches' translation half: [`translate_prior_names`] per
/// match, in match order.
fn exact_transfers(
    stage: &MatchStage<'_, '_>,
    fresh: &SideRows<'_, '_>,
    prior: &SideRows<'_, '_>,
    fresh_state: &RenameState,
) -> Result<Vec<ExactTransfer>, TransferError> {
    let matches = &stage.function_result.matches;
    let pairs: Vec<(usize, usize)> = matches
        .iter_ordered()
        .filter_map(|(prior_id, new_id)| {
            Some((prior.fn_of_session(prior_id)?, fresh.fn_of_session(new_id)?))
        })
        .collect();
    // Reading the slots off each pair's JSON is pure and runs on the
    // pool; the rename state is read here, in match order.
    let rows: Vec<_> = pairs
        .iter()
        .map(|&(p, n)| (prior.row_json(p), fresh.row_json(n)))
        .collect();
    let (prior_symbols, fresh_symbols) = (prior.tables, fresh.tables);
    let slots = crate::par::map_ordered(&rows, |&(p, n)| {
        Some(slot_renames((p?, prior_symbols), (n?, fresh_symbols)))
    });
    let mut exact = Vec::with_capacity(pairs.len());
    for ((prior_fn, new_fn), slots) in pairs.into_iter().zip(slots) {
        let of_pair = ((prior, prior_fn), (fresh, new_fn));
        exact.push((new_fn, transfer_pairs(of_pair, fresh_state, slots)?));
    }
    Ok(exact)
}

/// The previous name of every private member use inside an exact-matched
/// function or an aligned statement of a close-matched one, in source
/// order.
fn private_spellings(
    stage: &MatchStage<'_, '_>,
    fresh: &SideRows<'_, '_>,
    prior: &SideRows<'_, '_>,
) -> Vec<PriorSpelling> {
    let mut found: Vec<(String, oxc_span::Span, String)> = Vec::new();
    for (prior_id, new_id) in stage.function_result.matches.iter_ordered() {
        let rows = (prior.fn_of_session(prior_id), fresh.fn_of_session(new_id));
        let (Some(prior_fn), Some(new_fn)) = rows else {
            continue;
        };
        if let (Some(old), Some(new)) = (prior.row_json(prior_fn), fresh.row_json(new_fn)) {
            crate::twins::gates::collect_private_pairs(new, old, &mut found);
        }
    }
    let mut found: Vec<(oxc_span::Span, String)> =
        found.into_iter().map(|(_, at, was)| (at, was)).collect();
    for pair in stage.close_pairs {
        found.extend(pair.private_names.iter().cloned());
    }
    found.sort_by(|a, b| (a.0.start, &a.1).cmp(&(b.0.start, &b.1)));
    found.dedup();
    let spelling = |(span, name): (oxc_span::Span, String)| PriorSpelling { span, name };
    found.into_iter().map(spelling).collect()
}

/// Fewer prior copies than this say too little about a text's names.
const MIN_PRIOR_COPIES: usize = 2;

/// Whether every name of the fresh arrow function is declared inside it.
fn arrow_owning_its_names(fresh: &SideRows<'_, '_>, f: usize) -> bool {
    let span = fresh.graph.functions[f].span;
    let arrow = fresh.row_node(f).is_some_and(|node| {
        matches!(
            fresh.semantic.nodes().kind(node),
            AstKind::ArrowFunctionExpression(_)
        )
    });
    let Some(json) = fresh.row_json(f) else {
        return false;
    };
    let scoping = fresh.semantic.scoping();
    let inside = |symbol: SymbolId| {
        let declared = scoping.symbol_span(symbol);
        span.start <= declared.start && declared.end <= span.end
    };
    arrow
        && placeholder_table(json, fresh.tables)
            .iter()
            .all(|(_, symbol, _)| symbol.is_some_and(inside))
}

/// The one prior function to take names from when every one of the
/// copies carries the same names.
fn copy_with_shared_names(prior: &SideRows<'_, '_>, copies: &[&String]) -> Option<usize> {
    let names = |id: &String| -> Option<Vec<(String, String)>> {
        let json = prior.row_json(prior.fn_of_session(id)?)?;
        let table = placeholder_table(json, prior.tables);
        Some(
            table
                .into_iter()
                .map(|(slot, _, name)| (slot, name))
                .collect(),
        )
    };
    let first = names(copies.first()?)?;
    let alike = copies[1..]
        .iter()
        .all(|id| names(id).as_ref() == Some(&first));
    alike.then(|| prior.fn_of_session(copies[0])).flatten()
}

/// Names for the arrow functions the matcher paired with nothing whose
/// text the prior holds in several copies. The copies that count are
/// the prior ones left unpaired too, or all of them when none is left:
/// when they carry one set of names, whichever copy the function were
/// paired with, these are its names.
fn repeated_copy_transfers(
    stage: &MatchStage<'_, '_>,
    fresh: &SideRows<'_, '_>,
    prior: &SideRows<'_, '_>,
    fresh_state: &RenameState,
    close: &[CloseInfo],
) -> Vec<ExactTransfer> {
    let matches = &stage.function_result.matches;
    let paired: HashSet<&str> = matches
        .iter_ordered()
        .map(|(_, new)| new.as_str())
        .collect();
    let paired_prior: HashSet<&str> = (matches.iter_ordered().map(|(old, _)| old.as_str()))
        .chain(close.iter().map(|c| c.prior_id.as_str()))
        .collect();
    let close: HashSet<usize> = close.iter().map(|c| c.fresh_fn).collect();
    let mut out = Vec::new();
    for (f, row) in fresh.graph.functions.iter().enumerate() {
        if paired.contains(row.session_id.as_str())
            || close.contains(&f)
            || !arrow_owning_its_names(fresh, f)
        {
            continue;
        }
        let copies = prior_copies(stage.prior.index, stage.fresh.index, &row.session_id);
        let unpaired = |id: &&String| !paired_prior.contains(id.as_str());
        let mut open: Vec<&String> = copies.iter().filter(unpaired).collect();
        if open.is_empty() {
            open = copies.iter().collect();
        }
        let enough = copies.len() >= MIN_PRIOR_COPIES;
        let Some(prior_fn) = enough
            .then(|| copy_with_shared_names(prior, &open))
            .flatten()
        else {
            continue;
        };
        if let Ok(Some(pairs)) = translate_prior_names(prior, prior_fn, fresh, f, fresh_state) {
            out.push((f, Some(pairs)));
        }
    }
    out
}

/// The class-name testimony of every exact-matched method.
fn class_name_pairs(
    stage: &MatchStage<'_, '_>,
    fresh: &SideRows<'_, '_>,
    prior: &SideRows<'_, '_>,
    fresh_state: &RenameState,
) -> Vec<(usize, TransferPair)> {
    let matches = &stage.function_result.matches;
    matches
        .iter_ordered()
        .filter_map(|(prior_id, new_id)| {
            let (prior_fn, new_fn) = (prior.fn_of_session(prior_id)?, fresh.fn_of_session(new_id)?);
            let pair = class_name_pair(prior, prior_fn, fresh, new_fn, fresh_state)?;
            Some((new_fn, pair))
        })
        .collect()
}

/// The close context's transfer fields, in assignment order.
fn close_infos(
    stage: &MatchStage<'_, '_>,
    fresh: &SideRows<'_, '_>,
    prior: &SideRows<'_, '_>,
    fresh_state: &RenameState,
    prior_state: &RenameState,
) -> Vec<CloseInfo> {
    let fresh_refs = RefSites::build(fresh_state);
    let prior_refs = RefSites::build(prior_state);
    let mut close = Vec::with_capacity(stage.close_pairs.len());
    for ctx in stage.close_pairs {
        let (Some(fresh_fn), Some(prior_fn)) = (
            fresh.fn_of_session(&ctx.fresh_id),
            prior.fn_of_session(&ctx.prior_id),
        ) else {
            continue;
        };
        let name_transfers = ctx
            .name_transfers
            .iter()
            .map(|t| TransferPair {
                old_name: t.old_name.clone(),
                new_name: t.new_name.clone(),
                binding: t
                    .binding
                    .and_then(|s| fresh_state.view().binding_of_symbol(s)),
            })
            .collect();
        close.push(CloseInfo {
            fresh_fn,
            prior_id: ctx.prior_id.clone(),
            corroborated: ctx.corroborated,
            name_transfers,
            prior_externals: module_scope_refs(prior_state, &prior_refs, prior, prior_fn),
            new_externals: module_scope_refs(fresh_state, &fresh_refs, fresh, fresh_fn),
        });
    }
    close
}

/// The binding renames (the cascade's matches, in match order) plus the
/// function var-name transfers (exact matches, then corroborated
/// close pairs). Returns the list, the cascade's share, and the matched
/// prior binding ids.
fn binding_renames(
    stage: &MatchStage<'_, '_>,
    fresh: &SideRows<'_, '_>,
    prior: &SideRows<'_, '_>,
    fresh_state: &RenameState,
    close: &[CloseInfo],
) -> Result<(Vec<BindingRename>, usize, HashSet<String>), TransferError> {
    let mut renames: Vec<BindingRename> = Vec::new();
    let mut matched_prior_ids: HashSet<String> = HashSet::new();
    if let (Some(result), Some(setup)) = (stage.binding_result, stage.binding_setup) {
        for (prior_id, new_id) in result.matches.iter_ordered() {
            matched_prior_ids.insert(prior_id.clone());
            let (Some(prior_b), Some(next_b)) =
                (setup.prior_by_id.get(prior_id), setup.new_by_id.get(new_id))
            else {
                continue;
            };
            let binding = fresh_state
                .view()
                .binding_of_symbol(next_b.symbol)
                .ok_or_else(|| TransferError::NoBabelBinding {
                    name: next_b.name.clone(),
                })?;
            let scope = fresh_state.scope_of_binding(binding);
            renames.push(BindingRename {
                old_name: next_b.name.clone(),
                new_name: prior_b.name.clone(),
                scope,
                binding: fresh_state.get_binding(scope, &next_b.name),
            });
        }
    }
    let cascade = renames.len();
    if !fresh.graph.module_bindings.is_empty() {
        for (prior_id, new_id) in stage.function_result.matches.iter_ordered() {
            if let (Some(p), Some(n)) = (prior.fn_of_session(prior_id), fresh.fn_of_session(new_id))
                && let Some(r) = extract_var_name_rename(prior, p, fresh, n, fresh_state)
            {
                renames.push(r);
            }
        }
        for info in close {
            if !info.corroborated || var_decl_name(fresh, info.fresh_fn).is_none() {
                continue;
            }
            if let Some(p) = prior.fn_of_session(&info.prior_id)
                && let Some(r) =
                    extract_var_name_rename(prior, p, fresh, info.fresh_fn, fresh_state)
            {
                renames.push(r);
            }
        }
    }
    Ok((renames, cascade, matched_prior_ids))
}

/// Role evidence for prior module bindings
/// whose name has no destination yet.
fn prior_binding_roles(
    prior: &SideRows<'_, '_>,
    matched_prior_ids: &HashSet<String>,
    consumed: &HashSet<&str>,
) -> HashMap<String, BindingRole> {
    let mut roles = HashMap::new();
    for (i, b) in prior.graph.module_bindings.iter().enumerate() {
        if matched_prior_ids.contains(&b.session_id) || consumed.contains(b.name.as_str()) {
            continue;
        }
        roles.insert(b.name.clone(), prior.binding_role(i));
    }
    roles
}

/// Unmatched prior function-declaration
/// heads; a name declared twice is excluded outright.
fn prior_function_roles(
    prior: &SideRows<'_, '_>,
    excluded_prior_ids: &HashSet<&str>,
    consumed: &HashSet<&str>,
) -> HashMap<String, BindingRole> {
    let mut roles = HashMap::new();
    let mut declared: HashSet<String> = HashSet::new();
    for (i, f) in prior.graph.functions.iter().enumerate() {
        let Some(name) = function_declaration_name(prior, i) else {
            continue;
        };
        if !declared.insert(name.clone()) {
            roles.remove(&name);
            continue;
        }
        if excluded_prior_ids.contains(f.session_id.as_str()) || consumed.contains(name.as_str()) {
            continue;
        }
        if let Some(role) = prior.function_role(i) {
            roles.insert(name, role);
        }
    }
    roles
}

/// Bridge the prior function's humanified names
/// onto the new function's minified ones through the shared placeholder
/// slots, keyed by SLOT (each pair carries the new side's resolved
/// binding — two bindings can share a minified name). Fails when the two
/// slot sets differ (equal hashes guarantee
/// equal slot sets, so a mismatch is a stale or corrupt mapping).
fn translate_prior_names(
    prior: &SideRows<'_, '_>,
    prior_fn: usize,
    fresh: &SideRows<'_, '_>,
    new_fn: usize,
    fresh_state: &RenameState,
) -> Result<Option<Vec<TransferPair>>, TransferError> {
    let rows = prior.row_json(prior_fn).zip(fresh.row_json(new_fn));
    let slots = rows.map(|(p, n)| slot_renames((p, prior.tables), (n, fresh.tables)));
    transfer_pairs(((prior, prior_fn), (fresh, new_fn)), fresh_state, slots)
}

/// One slot whose name changes: the new side's symbol, its minified name
/// and the prior name.
type SlotRename = (Option<SymbolId>, String, String);

/// The slots of a function pair that carry another name on each side, in
/// the prior's slot order; the two slot counts when the slots differ.
fn slot_renames(
    (prior_json, prior_symbols): (&Value, &SymbolTables),
    (new_json, new_symbols): (&Value, &SymbolTables),
) -> Result<Vec<SlotRename>, (usize, usize)> {
    let prior_table = placeholder_table(prior_json, prior_symbols);
    let new_table = placeholder_table(new_json, new_symbols);
    let new_by_slot: HashMap<&str, (Option<SymbolId>, &str)> = new_table
        .iter()
        .map(|(slot, sym, name)| (slot.as_str(), (*sym, name.as_str())))
        .collect();
    let misaligned = (prior_table.len(), new_table.len());
    if prior_table.len() != new_table.len() {
        return Err(misaligned);
    }
    let mut renames = Vec::new();
    for (slot, _, prior_name) in &prior_table {
        let &(symbol, new_name) = new_by_slot.get(slot.as_str()).ok_or(misaligned)?;
        if new_name != prior_name {
            renames.push((symbol, new_name.to_string(), prior_name.clone()));
        }
    }
    Ok(renames)
}

/// One side of a function pair: its rows and the function's row.
type FnRow<'r, 'a, 's> = (&'r SideRows<'a, 's>, usize);

/// The slot renames of one function pair, each on the new side's binding.
fn transfer_pairs(
    ((prior, prior_fn), (fresh, new_fn)): (FnRow<'_, '_, '_>, FnRow<'_, '_, '_>),
    fresh_state: &RenameState,
    slots: Option<Result<Vec<SlotRename>, (usize, usize)>>,
) -> Result<Option<Vec<TransferPair>>, TransferError> {
    let at = || fresh.graph.functions[new_fn].session_id.clone();
    let slots = slots.ok_or_else(|| TransferError::RowJsonUnavailable {
        prior: prior.graph.functions[prior_fn].session_id.clone(),
        fresh: at(),
    })?;
    let slots = slots.map_err(|(prior, new)| TransferError::PlaceholdersMisaligned {
        at: at(),
        prior,
        new,
    })?;
    let pairs: Vec<TransferPair> = slots
        .into_iter()
        .map(|(symbol, old_name, new_name)| TransferPair {
            old_name,
            new_name,
            binding: symbol.and_then(|s| fresh_state.view().binding_of_symbol(s)),
        })
        .collect();
    Ok((!pairs.is_empty()).then_some(pairs))
}

/// The declared class a method row sits directly in: (id symbol, name).
fn class_of_method(side: &SideRows<'_, '_>, fn_row: usize) -> Option<(SymbolId, String)> {
    let nodes = side.semantic.nodes();
    let mut cur = side.row_node(fn_row)?;
    loop {
        let parent = nodes.parent_id(cur);
        match nodes.kind(parent) {
            AstKind::MethodDefinition(_) | AstKind::ClassBody(_) if parent != cur => cur = parent,
            AstKind::Class(class) if class.is_declaration() => {
                let id = class.id.as_ref()?;
                return Some((id.symbol_id.get()?, id.name.to_string()));
            }
            _ => return None,
        }
    }
}

/// An unchanged method says which class it belongs to: the class it sits
/// in now is the class it sat in before. The pair is testimony for the
/// class's name; the vote step decides whether it is applied.
fn class_name_pair(
    prior: &SideRows<'_, '_>,
    prior_fn: usize,
    fresh: &SideRows<'_, '_>,
    new_fn: usize,
    fresh_state: &RenameState,
) -> Option<TransferPair> {
    let (_, prior_name) = class_of_method(prior, prior_fn)?;
    let (symbol, new_name) = class_of_method(fresh, new_fn)?;
    let binding = fresh_state.view().binding_of_symbol(symbol)?;
    (new_name != prior_name).then_some(TransferPair {
        old_name: new_name,
        new_name: prior_name,
        binding: Some(binding),
    })
}

/// The function row's parent declarator (skipping parentheses — babel has
/// no ParenthesizedExpression node) when its id is a plain identifier:
/// (declarator node, id symbol, id name).
fn var_declarator_of(side: &SideRows<'_, '_>, fn_row: usize) -> Option<(NodeId, SymbolId, String)> {
    let nodes = side.semantic.nodes();
    let mut cur = side.row_node(fn_row)?;
    loop {
        let parent = nodes.parent_id(cur);
        if parent == cur {
            return None;
        }
        match nodes.kind(parent) {
            AstKind::ParenthesizedExpression(_) => cur = parent,
            AstKind::VariableDeclarator(d) => {
                let oxc_ast::ast::BindingPattern::BindingIdentifier(id) = &d.id else {
                    return None;
                };
                // The function must be the INIT (not inside the id).
                return Some((parent, id.symbol_id.get()?, id.name.to_string()));
            }
            _ => return None,
        }
    }
}

fn var_decl_name(side: &SideRows<'_, '_>, fn_row: usize) -> Option<String> {
    var_declarator_of(side, fn_row).map(|(_, _, name)| name)
}

/// Both functions are declarator inits — the
/// holding var's name transfers (same-name pairs too). The scope is
/// the one that OWNS the binding (a block `var` hoists past the
/// declarator's own scope).
fn extract_var_name_rename(
    prior: &SideRows<'_, '_>,
    prior_fn: usize,
    fresh: &SideRows<'_, '_>,
    new_fn: usize,
    fresh_state: &RenameState,
) -> Option<BindingRename> {
    let prior_name = var_decl_name(prior, prior_fn)?;
    let (declarator, _, new_name) = var_declarator_of(fresh, new_fn)?;
    let from = fresh_state.view().scope_of_node(declarator);
    let binding = fresh_state.get_binding(from, &new_name)?;
    Some(BindingRename {
        old_name: new_name,
        new_name: prior_name,
        scope: fresh_state.scope_of_binding(binding),
        binding: Some(binding),
    })
}

/// A FunctionDeclaration row's id name.
fn function_declaration_name(side: &SideRows<'_, '_>, fn_row: usize) -> Option<String> {
    let span = side.graph.functions[fn_row].span;
    match side.row_nodes.get(&(span.start, span.end))?.1 {
        AstKind::Function(f) if f.r#type == oxc_ast::ast::FunctionType::FunctionDeclaration => {
            f.id.as_ref().map(|id| id.name.to_string())
        }
        _ => None,
    }
}

/// Every Babel reference site of one text, sorted by start: (start, end,
/// the referenced binding's crawl-time name).
pub struct RefSites {
    sites: Vec<(u32, u32, String)>,
}

impl RefSites {
    pub fn build(state: &RenameState) -> RefSites {
        let view = state.view();
        let mut sites: Vec<(u32, u32, String)> = Vec::new();
        for b in &view.bindings {
            for site in &b.refs {
                sites.push((site.span.start, site.span.end, b.name.clone()));
            }
        }
        sites.sort();
        RefSites { sites }
    }

    /// The names of the reference sites inside `[start, end]`.
    fn names_within(&self, start: u32, end: u32) -> impl Iterator<Item = &str> {
        let from = self.sites.partition_point(|s| s.0 < start);
        self.sites[from..]
            .iter()
            .take_while(move |s| s.0 <= end)
            .filter(move |s| s.1 <= end)
            .map(|s| s.2.as_str())
    }
}

/// The names referenced inside the function
/// that resolve — by NAME, from the function's own scope — to a binding
/// declared in an ANCESTOR scope. Only resolved references can qualify
/// (an unresolved one has no binding up the function's chain), so the
/// Babel reference sites are the whole candidate set.
fn module_scope_refs(
    state: &RenameState,
    refs: &RefSites,
    side: &SideRows<'_, '_>,
    fn_row: usize,
) -> Vec<String> {
    let span = side.graph.functions[fn_row].span;
    let Some(node) = side.row_node(fn_row) else {
        return Vec::new();
    };
    let fn_scope = state.view().scope_of_node(node);
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut out = Vec::new();
    for name in refs.names_within(span.start, span.end) {
        if !seen.insert(name) {
            continue;
        }
        if let Some(b) = state.get_binding(fn_scope, name)
            && state.scope_of_binding(b) != fn_scope
        {
            out.push(name.to_string());
        }
    }
    out
}

#[cfg(test)]
mod evidence_test;
