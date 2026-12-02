//! The WP2.2 gate's dump: rebuild the TS matches-close.json's rows — the
//! close-match tier's candidate sets, assignment outcomes and corroboration
//! verdicts. The harness runs the tier with the SAME inputs the TS's
//! `buildCloseMatchContext` (prior-version.ts :865-983) gets: the function
//! cascade's final `matches` (post alternation + ordinal + interchangeable
//! pools), the two graphs, and the two fingerprint indexes.
//!
//! Rows anchor: prior spans on `"prior"`, fresh spans on `"fresh"` — oxc
//! spans are already UTF-8 byte offsets, the shape the TS writer converts
//! to at write time. The per-pair corroboration reuses the ported
//! machinery ([`super::close::corroborate`],
//! [`super::statement_align::compute_body_local_transfers`]) — this module
//! owns only the ROW assembly and the two derivations that need no hook
//! inside the tier:
//!
//! - [`derive_close_assignment_events`] — the TS
//!   `deriveCloseAssignmentEvents` (close-match.ts) mirrored: per-candidate
//!   outcomes replayed from the candidate list + the won set. The
//!   derivation is exact because the assignment marks an endpoint used ONLY
//!   on a win; a free-endpoint candidate outside the won set is exactly a
//!   tie abstention. The dump ASSERTS the replay's won set equals
//!   [`super::close::find_close_matches`]'s pairs — a drift between the two
//!   implementations of the derivation is a gate failure, not a silent
//!   mismatch.
//! - the candidate rows — the tier's own scored candidates
//!   ([`super::close::CloseMatchResult::candidates`]).
//!
//! The TS writes the file only when its artifact dump is armed, and skips
//! it entirely when one side has no unmatched functions (the early return
//! precedes the record); the parity dump writes it whenever the tier runs —
//! absent-on-both is agreement in the engine.

use crate::ingest::node_type;
use std::collections::HashMap;

use oxc_ast::AstKind;
use oxc_semantic::Semantic;
use oxc_span::Span;
use serde_json::Value;

use humanify_ag_model::dump::{
    CloseCandidateRow, CloseHintRow, CloseNamePair, ClosePairRow, CloseStatsRow, MatchesCloseFile,
    SpanKey,
};

use crate::hash::serialize::SymbolTables;

use super::close::{self, CloseCandidate, Corroboration};
use super::statement_align::{AlignSide, TransferPair, compute_body_local_transfers, row_json_in};
use super::{IndexNode, row_node_ids};

/// The tier's inputs, all borrowed from [`super::matches_dump`]`s flow.
pub struct CloseDumpSides<'a> {
    pub prior_graph: &'a crate::graph::UnifiedGraph,
    pub fresh_graph: &'a crate::graph::UnifiedGraph,
    pub prior_semantic: &'a Semantic<'a>,
    pub fresh_semantic: &'a Semantic<'a>,
    pub prior_tables: &'a SymbolTables,
    pub fresh_tables: &'a SymbolTables,
    pub prior_index: &'a super::FingerprintIndex<'a>,
    pub fresh_index: &'a super::FingerprintIndex<'a>,
    /// The function cascade's final matches (prior session id → fresh).
    pub fn_matches: &'a HashMap<String, String>,
}

/// Why the close-match dump could not be built.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CloseDumpError {
    /// The replayed outcome's won pairs differ from the assignment.
    #[error(
        "close-dump drift: the outcome replay's won set ({won}) does not equal the assignment ({assigned})"
    )]
    Drift { won: usize, assigned: usize },
    /// A pair's id is not a function entry of its side's index.
    #[error("close-dump: {side} {id} is not a function index entry")]
    NotAFunction { side: &'static str, id: String },
    /// A pair's row JSON is missing.
    #[error("close-dump: row JSON unavailable for {prior} / {fresh}")]
    RowJsonUnavailable { prior: String, fresh: String },
}

/// Build the matches-close.json content, or `None` when the tier would not
/// run at all (one side has no unmatched functions — the TS returns before
/// the tier and never records; absent-on-both is agreement).
///
/// `program_json` is each side's program JSON
/// ([`crate::ingest::program_estree_json`]) — the rows' JSON and the snap
/// gate's content lookups.
pub fn close_dump(
    sides: &CloseDumpSides<'_>,
    prior_program_json: &Value,
    fresh_program_json: &Value,
) -> Result<Option<MatchesCloseFile>, CloseDumpError> {
    close_dump_with_context(sides, prior_program_json, fresh_program_json).map(|(file, _)| file)
}

/// One won close pair as the TRANSFER stage reads it (TS `CloseMatchInfo`,
/// the fields the mechanical tiers consume), in assignment order — the TS
/// `closeMatchContext` Map's insertion order.
#[derive(Debug, Clone, PartialEq)]
pub struct ClosePairContext {
    pub prior_id: String,
    pub fresh_id: String,
    /// Content-corroborated (alignment or shingles); uncorroborated pairs
    /// carry no transfers.
    pub corroborated: bool,
    /// TS `nameTransfers`: the signature-position pairs first (binding
    /// None — positional), then the body-local alignment pairs (each
    /// carrying its slot's resolved symbol).
    pub name_transfers: Vec<TransferPair>,
    /// The prior name of each private member use in the pair's aligned
    /// statements (the `#name` node in the fresh text); empty when
    /// uncorroborated.
    pub private_names: Vec<(Span, String)>,
}

/// One pair's dump row, its name transfers and its private names.
type PairRow = (ClosePairRow, Vec<TransferPair>, Vec<(Span, String)>);

/// [`close_dump`] plus the per-pair transfer contexts.
pub fn close_dump_with_context(
    sides: &CloseDumpSides<'_>,
    prior_program_json: &Value,
    fresh_program_json: &Value,
) -> Result<(Option<MatchesCloseFile>, Vec<ClosePairContext>), CloseDumpError> {
    // The content-lookup indexes: built ONCE per side (720 pairs share
    // them; a per-pair build cost 2.5s × 2 × 720 — the close dump's
    // runtime).
    let (prior_json_index, fresh_json_index) = super::statement_align::build_side_indexes(
        (sides.prior_semantic, prior_program_json),
        (sides.fresh_semantic, fresh_program_json),
    );
    let matched_prior: std::collections::HashSet<&String> = sides.fn_matches.keys().collect();
    let matched_fresh: std::collections::HashSet<&String> = sides.fn_matches.values().collect();
    // The TS's unmatched lists: graph-row order (the Map key order the
    // candidate scoring iterates in — load-bearing for tie order).
    let unmatched_prior: Vec<String> = sides
        .prior_graph
        .functions
        .iter()
        .filter(|f| !matched_prior.contains(&f.session_id))
        .map(|f| f.session_id.clone())
        .collect();
    let unmatched_fresh: Vec<String> = sides
        .fresh_graph
        .functions
        .iter()
        .filter(|f| !matched_fresh.contains(&f.session_id))
        .map(|f| f.session_id.clone())
        .collect();
    if unmatched_prior.is_empty() || unmatched_fresh.is_empty() {
        return Ok((None, Vec::new()));
    }

    // The real assignment + the skip counters (the tier itself); its
    // scored candidates are the candidate rows.
    let real = close::find_close_matches(
        &unmatched_prior,
        &unmatched_fresh,
        sides.prior_index,
        sides.fresh_index,
        None,
    );

    let events = derive_close_assignment_events(&real.candidates, &real.pairs);
    // Drift detector: the replay's won set must BE the assignment. A
    // mismatch means the two derivation implementations disagree — a gate
    // that compares rows built on a broken derivation is worse than no
    // gate.
    let won: std::collections::HashSet<(&str, &str)> = events
        .iter()
        .filter(|e| e.outcome == "won")
        .map(|e| (e.candidate.old_id.as_str(), e.candidate.new_id.as_str()))
        .collect();
    let assigned: std::collections::HashSet<(&str, &str)> = real
        .pairs
        .iter()
        .map(|p| (p.prior_id.as_str(), p.fresh_id.as_str()))
        .collect();
    if won != assigned {
        return Err(CloseDumpError::Drift {
            won: won.len(),
            assigned: assigned.len(),
        });
    }

    // Per-pair rows (assignment order — the TS's context insertion order;
    // the writer's sort makes the file order canonical either way).
    let prior_row_by_session: HashMap<&str, usize> = sides
        .prior_graph
        .functions
        .iter()
        .enumerate()
        .map(|(i, f)| (f.session_id.as_str(), i))
        .collect();
    let fresh_row_by_session: HashMap<&str, usize> = sides
        .fresh_graph
        .functions
        .iter()
        .enumerate()
        .map(|(i, f)| (f.session_id.as_str(), i))
        .collect();
    let prior_row_ids = row_node_ids(&sides.prior_graph.functions, sides.prior_semantic.nodes());
    let fresh_row_ids = row_node_ids(&sides.fresh_graph.functions, sides.fresh_semantic.nodes());

    let mut stats = CloseStatsRow::default();
    let mut pair_rows: Vec<ClosePairRow> = Vec::new();
    let mut contexts: Vec<ClosePairContext> = Vec::new();
    for pair in &real.pairs {
        let (Some(&prior_row), Some(&fresh_row)) = (
            prior_row_by_session.get(pair.prior_id.as_str()),
            fresh_row_by_session.get(pair.fresh_id.as_str()),
        ) else {
            // The TS skips a pair whose ids are missing from the function
            // maps — no row, no stats counter.
            continue;
        };
        let (row, name_transfers, private_names) = pair_row(
            sides,
            pair,
            PairRowCtx {
                prior_row,
                fresh_row,
                prior_row_ids: &prior_row_ids,
                fresh_row_ids: &fresh_row_ids,
                prior_json_index: &prior_json_index,
                fresh_json_index: &fresh_json_index,
            },
        )?;
        stats_row_bump(&mut stats, &row.verdict);
        contexts.push(ClosePairContext {
            prior_id: pair.prior_id.clone(),
            fresh_id: pair.fresh_id.clone(),
            corroborated: row.verdict != "uncorroborated",
            name_transfers,
            private_names,
        });
        pair_rows.push(row);
    }

    let mut candidate_rows: Vec<CloseCandidateRow> = events
        .iter()
        .map(|e| CloseCandidateRow {
            prior: session_span(sides.prior_graph, &e.candidate.old_id, "prior"),
            fresh: session_span(sides.fresh_graph, &e.candidate.new_id, "fresh"),
            score: e.candidate.score,
            score_bits: f64_bits_hex(e.candidate.score),
            rank: e.rank as u64,
            outcome: e.outcome.to_string(),
        })
        .collect();
    sort_rows(&mut candidate_rows, &mut pair_rows);

    Ok((
        Some(MatchesCloseFile {
            schema_version: 1,
            candidates: candidate_rows,
            pairs: pair_rows,
            stats,
            skipped_old: real.skipped_old as u64,
            skipped_new: real.skipped_new as u64,
        }),
        contexts,
    ))
}

/// The span key for a graph row's session id — the sentinel (-1/-1) when
/// the id is absent (the TS `spanOf` fallback).
fn session_span(graph: &crate::graph::UnifiedGraph, session_id: &str, label: &str) -> SpanKey {
    let span = graph
        .functions
        .iter()
        .find(|f| f.session_id == session_id)
        .map(|f| f.span);
    match span {
        Some(s) => SpanKey {
            text: label.to_string(),
            start: i64::from(s.start),
            end: i64::from(s.end),
        },
        None => SpanKey {
            text: label.to_string(),
            start: -1,
            end: -1,
        },
    }
}

/// The per-pair lookup structures, bundled to keep [`pair_row`]'s argument
/// list short.
struct PairRowCtx<'a> {
    prior_row: usize,
    fresh_row: usize,
    prior_row_ids: &'a HashMap<(u32, u32), (oxc_semantic::NodeId, AstKind<'a>)>,
    fresh_row_ids: &'a HashMap<(u32, u32), (oxc_semantic::NodeId, AstKind<'a>)>,
    prior_json_index: &'a super::statement_align::SideIndex<'a>,
    fresh_json_index: &'a super::statement_align::SideIndex<'a>,
}

/// One won pair's assembled row (its corroboration verdict included).
#[allow(clippy::too_many_lines)]
fn pair_row(
    sides: &CloseDumpSides<'_>,
    pair: &close::CloseMatchPair,
    ctx: PairRowCtx<'_>,
) -> Result<PairRow, CloseDumpError> {
    let prior_span = sides.prior_graph.functions[ctx.prior_row].span;
    let fresh_span = sides.fresh_graph.functions[ctx.fresh_row].span;
    // The function INDEX row (the shingle sets' addressing) — the graph row
    // for a function entry.
    let prior_fn_idx = match sides
        .prior_index
        .entry_of_session(&pair.prior_id)
        .map(|i| &sides.prior_index.entries[i].node)
    {
        Some(IndexNode::Function(idx)) => *idx,
        _ => {
            return Err(CloseDumpError::NotAFunction {
                side: "prior",
                id: pair.prior_id.clone(),
            });
        }
    };
    let fresh_fn_idx = match sides
        .fresh_index
        .entry_of_session(&pair.fresh_id)
        .map(|i| &sides.fresh_index.entries[i].node)
    {
        Some(IndexNode::Function(idx)) => *idx,
        _ => {
            return Err(CloseDumpError::NotAFunction {
                side: "fresh",
                id: pair.fresh_id.clone(),
            });
        }
    };

    // The rows' JSON: each row's node in its side's program JSON.
    let prior_json = ctx
        .prior_row_ids
        .get(&(prior_span.start, prior_span.end))
        .and_then(|(_, kind)| row_json_in(ctx.prior_json_index, prior_span, kind));
    let fresh_json = ctx
        .fresh_row_ids
        .get(&(fresh_span.start, fresh_span.end))
        .and_then(|(_, kind)| row_json_in(ctx.fresh_json_index, fresh_span, kind));
    let (Some(prior_json), Some(fresh_json)) = (prior_json, fresh_json) else {
        return Err(CloseDumpError::RowJsonUnavailable {
            prior: pair.prior_id.clone(),
            fresh: pair.fresh_id.clone(),
        });
    };

    let prior_align = AlignSide::build(
        sides.prior_semantic,
        sides.prior_tables,
        ctx.prior_json_index,
        prior_json,
        prior_span,
    );
    let fresh_align = AlignSide::build(
        sides.fresh_semantic,
        sides.fresh_tables,
        ctx.fresh_json_index,
        fresh_json,
        fresh_span,
    );
    let alignment = compute_body_local_transfers(&prior_align, &fresh_align);
    let verdict = close::corroborate(
        alignment.aligned_statements,
        prior_fn_idx,
        fresh_fn_idx,
        sides.prior_index,
        sides.fresh_index,
    );

    // TS `nameTransfers` (:940-947): signature-position pairs FIRST (they
    // win on collision downstream), then the body-local ones — empty when
    // uncorroborated.
    let signature = if verdict == Corroboration::Uncorroborated {
        Vec::new()
    } else {
        vet_signature_by_body(
            partial_transfer(prior_json, fresh_json),
            &signature_params(prior_json),
            &signature_params(fresh_json),
            &alignment.hints,
        )
    };
    let name_transfers: Vec<TransferPair> = if verdict == Corroboration::Uncorroborated {
        Vec::new()
    } else {
        signature
            .iter()
            .map(|(new_name, prior_name)| TransferPair {
                old_name: new_name.clone(),
                new_name: prior_name.clone(),
                binding: None,
            })
            .chain(alignment.transfers.iter().cloned())
            .collect()
    };
    let transfers: Vec<CloseNamePair> = name_transfers
        .iter()
        .map(|t| CloseNamePair {
            old_name: t.old_name.clone(),
            new_name: t.new_name.clone(),
        })
        .collect();

    // TS `buildPriorNameHints` (:1237): the folded per-identifier hints —
    // transferred names excluded, shadowing siblings that disagree dropped,
    // snap eligibility AND-folded across occurrences.
    let (hints, snaps) = fold_hints(&alignment.hints, &transfers);

    let row = ClosePairRow {
        prior: SpanKey {
            text: "prior".to_string(),
            start: i64::from(prior_span.start),
            end: i64::from(prior_span.end),
        },
        fresh: SpanKey {
            text: "fresh".to_string(),
            start: i64::from(fresh_span.start),
            end: i64::from(fresh_span.end),
        },
        verdict: verdict_label(verdict).to_string(),
        aligned_statements: alignment.aligned_statements as u64,
        total_new_statements: alignment.total_new_statements as u64,
        transfers,
        hints,
        snaps,
    };
    let private_names = if verdict == Corroboration::Uncorroborated {
        Vec::new()
    } else {
        alignment.private_names
    };
    Ok((row, name_transfers, private_names))
}

fn verdict_label(verdict: Corroboration) -> &'static str {
    match verdict {
        Corroboration::Alignment => "alignment",
        Corroboration::Shingles => "shingles",
        Corroboration::Uncorroborated => "uncorroborated",
    }
}

fn stats_row_bump(stats: &mut CloseStatsRow, verdict: &str) {
    match verdict {
        "alignment" => stats.corroborated_by_alignment += 1,
        "shingles" => stats.corroborated_by_shingles += 1,
        _ => stats.uncorroborated += 1,
    }
}

/// TS `computePartialTransfer` (:1300) over the two rows' ESTree JSON: the
/// fn name (declarations/expressions only — methods carry none, matching
/// the TS's `getFunctionNameId`) and parameter i to parameter i, keyed by
/// the NEW name (an occupied key is OVERWRITTEN in place, insertion order
/// kept — the TS Record semantics). Only differing names transfer.
fn partial_transfer(prior_row: &Value, fresh_row: &Value) -> Vec<(String, String)> {
    let row_kind = node_type;
    let mut transfers: Vec<(String, String)> = Vec::new();
    let mut index_of: HashMap<String, usize> = HashMap::new();
    let mut record = |new_name: String, prior_name: String| match index_of.get(&new_name) {
        Some(&i) => transfers[i].1 = prior_name,
        None => {
            index_of.insert(new_name.clone(), transfers.len());
            transfers.push((new_name, prior_name));
        }
    };

    let name_of = |row: &Value| -> Option<String> {
        if !matches!(row_kind(row), "FunctionDeclaration" | "FunctionExpression") {
            return None;
        }
        row.get("id")
            .and_then(|id| id.get("name"))
            .and_then(Value::as_str)
            .map(str::to_string)
    };

    // The fn name (TS :1308-1312).
    if let (Some(prior_name), Some(new_name)) = (name_of(prior_row), name_of(fresh_row))
        && prior_name != new_name
    {
        record(new_name, prior_name);
    }

    // Parameter i to parameter i (TS :1314-1324): a simple parameter by
    // position, a destructured one name by name when both sides
    // destructure the same shape.
    for (prior_param, fresh_param) in row_params(prior_row).iter().zip(row_params(fresh_row)) {
        let (Some(prior_slots), Some(fresh_slots)) =
            (param_slots(prior_param), param_slots(fresh_param))
        else {
            continue;
        };
        if prior_slots.shape != fresh_slots.shape {
            continue;
        }
        for (prior_name, new_name) in prior_slots.names.into_iter().zip(fresh_slots.names) {
            if prior_name != new_name {
                record(new_name, prior_name);
            }
        }
    }
    transfers
}

/// A row's parameters. Method rows carry the function under `value`
/// (oxc nests; babel has one node).
fn row_params(row: &Value) -> &[Value] {
    row.get("value")
        .and_then(|v| v.get("params"))
        .or_else(|| row.get("params"))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Every name a row's parameters bind, in source order.
fn signature_params(row: &Value) -> Vec<Option<String>> {
    row_params(row)
        .iter()
        .filter_map(param_slots)
        .flat_map(|slots| slots.names)
        .map(Some)
        .collect()
}

/// The names one parameter binds, in source order, and the shape that
/// holds them: empty for a simple parameter, else the pattern's brackets,
/// holes, rests and object keys.
struct ParamSlots {
    shape: String,
    names: Vec<String>,
}

/// None for a parameter with a form this does not read (a computed key,
/// a member target).
fn param_slots(param: &Value) -> Option<ParamSlots> {
    let mut slots = ParamSlots {
        shape: String::new(),
        names: Vec::new(),
    };
    let simple = match node_type(param) {
        "AssignmentPattern" => param.get("left"),
        "RestElement" => param.get("argument"),
        _ => Some(param),
    }?;
    if node_type(simple) == "Identifier" {
        slots.names.push(simple.get("name")?.as_str()?.to_string());
        return Some(slots);
    }
    walk_pattern(param, &mut slots)?;
    Some(slots)
}

fn walk_pattern(node: &Value, slots: &mut ParamSlots) -> Option<()> {
    match node_type(node) {
        "Identifier" => {
            slots.shape.push('_');
            slots.names.push(node.get("name")?.as_str()?.to_string());
        }
        "AssignmentPattern" => walk_pattern(node.get("left")?, slots)?,
        "RestElement" => {
            slots.shape.push_str("...");
            walk_pattern(node.get("argument")?, slots)?;
        }
        "ArrayPattern" => {
            slots.shape.push('[');
            for element in node.get("elements")?.as_array()? {
                if element.is_null() {
                    slots.shape.push('-');
                } else {
                    walk_pattern(element, slots)?;
                }
                slots.shape.push(',');
            }
            slots.shape.push(']');
        }
        "ObjectPattern" => {
            slots.shape.push('{');
            for property in node.get("properties")?.as_array()? {
                if node_type(property) == "RestElement" {
                    walk_pattern(property, slots)?;
                } else {
                    slots.shape.push_str(&pattern_key(property)?);
                    slots.shape.push(':');
                    walk_pattern(property.get("value")?, slots)?;
                }
                slots.shape.push(',');
            }
            slots.shape.push('}');
        }
        _ => return None,
    }
    Some(())
}

/// A pattern property's written key; None when it is computed.
fn pattern_key(property: &Value) -> Option<String> {
    if property.get("computed").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let key = property.get("key")?;
    match node_type(key) {
        "Identifier" => Some(key.get("name")?.as_str()?.to_string()),
        _ => Some(key.get("value")?.to_string()),
    }
}

/// exp225: the positional signature pairs, checked against what the
/// aligned body says. Position is a guess the moment a release inserts or
/// removes a parameter — every later one shifts and inherits its
/// neighbour's name. A fresh parameter's unanimous body hint is stronger
/// evidence (an unchanged statement uses it exactly where the prior used
/// that name), so:
///
/// - a positional pair whose fresh parameter the body hints to a DIFFERENT
///   name is dropped, and so is one whose prior name the body hints to a
///   different fresh parameter (that name has a better owner);
/// - a fresh parameter left without a pair whose body hint names a prior
///   PARAMETER nobody else takes inherits it (the parameter moved).
///
/// The function's own name pair is not a parameter and is kept as is.
pub(crate) fn vet_signature_by_body(
    signature: Vec<(String, String)>,
    prior_params: &[Option<String>],
    fresh_params: &[Option<String>],
    hints: &[super::statement_align::NameHint],
) -> Vec<(String, String)> {
    let is_fresh_param = |n: &str| fresh_params.iter().flatten().any(|p| p == n);
    let is_prior_param = |n: &str| prior_params.iter().flatten().any(|p| p == n);
    // Unanimous per fresh parameter (a name hinted twice with different
    // prior names says nothing).
    let mut hint_of: Vec<(&str, Option<&str>)> = Vec::new();
    for h in hints {
        if !is_fresh_param(&h.new_name) {
            continue;
        }
        match hint_of.iter_mut().find(|(n, _)| *n == h.new_name) {
            Some((_, prior)) if *prior != Some(h.prior_name.as_str()) => *prior = None,
            Some(_) => {}
            None => hint_of.push((&h.new_name, Some(&h.prior_name))),
        }
    }
    let hint = |n: &str| hint_of.iter().find(|(f, _)| *f == n).and_then(|(_, p)| *p);
    let claimed_elsewhere = |fresh: &str, prior: &str| {
        hint_of
            .iter()
            .any(|(f, p)| *f != fresh && *p == Some(prior))
    };
    let mut kept: Vec<(String, String)> = signature
        .into_iter()
        .filter(|(fresh, prior)| {
            if !is_fresh_param(fresh) {
                return true; // the function's own name
            }
            match hint(fresh) {
                Some(h) => h == prior,
                None => !claimed_elsewhere(fresh, prior),
            }
        })
        .collect();
    for fresh in fresh_params.iter().flatten() {
        let Some(prior) = hint(fresh) else { continue };
        let paired = kept.iter().any(|(f, _)| f == fresh);
        let taken = kept.iter().any(|(_, p)| p == prior);
        if !paired && !taken && prior != fresh && is_prior_param(prior) {
            kept.push((fresh.clone(), prior.to_string()));
        }
    }
    kept
}

/// TS `buildPriorNameHints` (:1237) + `accumulateHint` (:1209): per
/// minified name, a first sighting seeds it; a shadowing sibling with a
/// DIFFERENT prior name marks it ambiguous (dropped); a repeat ANDs the
/// snap eligibility. Transferred names are excluded (they appear as
/// already-renamed context). Returns (hints, snaps) in first-sighting
/// order — the writer's sort makes the file order canonical.
fn fold_hints(
    hints: &[super::statement_align::NameHint],
    transfers: &[CloseNamePair],
) -> (Vec<CloseHintRow>, Vec<CloseHintRow>) {
    let transferred: std::collections::HashSet<&str> =
        transfers.iter().map(|t| t.old_name.as_str()).collect();
    struct HintAccum {
        prior_name: Option<String>,
        snap: bool,
    }
    let mut by_name: Vec<(String, HintAccum)> = Vec::new();
    let mut index_of: HashMap<String, usize> = HashMap::new();
    for hint in hints {
        if transferred.contains(hint.new_name.as_str()) {
            continue;
        }
        match index_of.get(&hint.new_name) {
            Some(&i) => {
                if by_name[i].1.prior_name.as_deref() != Some(hint.prior_name.as_str()) {
                    by_name[i].1 = HintAccum {
                        prior_name: None,
                        snap: false,
                    };
                } else {
                    by_name[i].1.snap = by_name[i].1.snap && hint.snap_eligible;
                }
            }
            None => {
                index_of.insert(hint.new_name.clone(), by_name.len());
                by_name.push((
                    hint.new_name.clone(),
                    HintAccum {
                        prior_name: Some(hint.prior_name.clone()),
                        snap: hint.snap_eligible,
                    },
                ));
            }
        }
    }
    let mut hint_rows = Vec::new();
    let mut snap_rows = Vec::new();
    for (new_name, acc) in &by_name {
        let Some(prior_name) = &acc.prior_name else {
            continue;
        };
        hint_rows.push(CloseHintRow {
            new_name: new_name.clone(),
            prior_name: prior_name.clone(),
            snap_eligible: acc.snap,
        });
        if acc.snap {
            snap_rows.push(CloseHintRow {
                new_name: new_name.clone(),
                prior_name: prior_name.clone(),
                snap_eligible: true,
            });
        }
    }
    (hint_rows, snap_rows)
}

/// One candidate's fate in the greedy assignment — the TS
/// `CloseAssignmentEvent` (close-match.ts) mirrored. KEEP-IN-SYNC with the
/// TS derivation: the two must label the same candidate lists the same
/// way, or the drift assertion above fires.
struct CloseAssignmentEvent<'c> {
    candidate: &'c CloseCandidate,
    rank: usize,
    outcome: &'static str,
}

/// TS `deriveCloseAssignmentEvents`: replay the decision order (stable
/// descending sort) against the won set. Endpoints are marked used only
/// when a pair WINS, so a skip's cause is observable: a taken endpoint, or
/// — endpoints free and not in the won set — exactly the tie rule's
/// abstention.
fn derive_close_assignment_events<'c>(
    candidates: &'c [CloseCandidate],
    pairs: &[close::CloseMatchPair],
) -> Vec<CloseAssignmentEvent<'c>> {
    // The assignment's own sort: descending score, STABLE (`sort_by` is a
    // stable merge sort; NaN cannot occur — the cosine's norms are
    // positive by its early return).
    let mut order: Vec<&CloseCandidate> = candidates.iter().collect();
    order.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let won: std::collections::HashSet<(&str, &str)> = pairs
        .iter()
        .map(|p| (p.prior_id.as_str(), p.fresh_id.as_str()))
        .collect();
    let mut used_old: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut used_new: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut events = Vec::with_capacity(order.len());
    for (i, candidate) in order.iter().enumerate() {
        let key = (candidate.old_id.as_str(), candidate.new_id.as_str());
        if won.contains(&key) {
            used_old.insert(candidate.old_id.as_str());
            used_new.insert(candidate.new_id.as_str());
            events.push(CloseAssignmentEvent {
                candidate,
                rank: i + 1,
                outcome: "won",
            });
        } else if used_old.contains(candidate.old_id.as_str())
            || used_new.contains(candidate.new_id.as_str())
        {
            events.push(CloseAssignmentEvent {
                candidate,
                rank: i + 1,
                outcome: "abstained:taken",
            });
        } else {
            events.push(CloseAssignmentEvent {
                candidate,
                rank: i + 1,
                outcome: "abstained:tie",
            });
        }
    }
    events
}

/// The f64's IEEE bits, hex — the TS `f64BitsHex` (close-match.ts) exactly:
/// lowercase hex, no padding (`0x0` for zero).
fn f64_bits_hex(score: f64) -> String {
    format!("0x{:x}", score.to_bits())
}

/// The file's canonical row order (the TS writer's): candidates and pairs
/// by (prior, fresh) span key — `SpanKey`'s derived Ord is (text, start,
/// end), the TS `spanKeyOrder`.
fn sort_rows(candidates: &mut [CloseCandidateRow], pairs: &mut [ClosePairRow]) {
    candidates.sort_by(|a, b| (&a.prior, &a.fresh).cmp(&(&b.prior, &b.fresh)));
    pairs.sort_by(|a, b| (&a.prior, &a.fresh).cmp(&(&b.prior, &b.fresh)));
    for row in pairs.iter_mut() {
        row.transfers
            .sort_by(|a, b| (&a.old_name, &a.new_name).cmp(&(&b.old_name, &b.new_name)));
        row.hints.sort_by(|a, b| a.new_name.cmp(&b.new_name));
        row.snaps.sort_by(|a, b| a.new_name.cmp(&b.new_name));
    }
}

#[cfg(test)]
mod close_dump_test;
