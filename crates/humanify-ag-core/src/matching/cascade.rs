//! The matching cascade, from `filter_by_member_key` through
//! `find_new_functions`. The MUTATION ORDER is load-bearing:
//! `demote_non_injective_matches` and `revoke_crossed_containers`
//! deliberately delete from `matches` but NOT from `resolutions`, and the
//! stats attribution loop runs BEFORE the propagation post-pass. The frozen
//! spec `test/parity/wp21-cascade-synthetic.json` holds the resulting stats
//! and rows; a clean-room "fix" of that staleness would diverge by single
//! digits — so the staleness is preserved and documented here.
//!
//! IDENTITY AND ORDER. Entries are addressed by session-id strings (the
//! index's `entries` Vec IS the build order, so every loop over the
//! fingerprints iterates `entries` in Vec order). `matches` is a
//! [`MatchMap`]: the cascade itself only looks it up, counts it, or
//! re-sorts it before it can reach output bytes (the house rule: hash-map
//! iteration order reaches no decision). `ambiguous` is different:
//! its INSERTION ORDER is a decision input — propagation resolves entries
//! in map order, so an entry's position decides which other entries'
//! claims it sees within an iteration — so it lives in `AmbiguousMatches`
//! (parks append in walk order, and a demote/revoke re-park of a MATCHED
//! prior — which had not parked — appends at the map's END). The one other
//! place iteration order feeds a
//! DECISION is the candidate pool order — the strict `>` in
//! `try_shingle_resolve` keeps the EARLIER candidate on a tie — and pool
//! order comes from the structural-hash bucket lists, which are
//! insertion-ordered `Vec`s.
//!
//! THE PROPAGATION HOOK: `crate::propagation::propagate` runs after the
//! stats attribution, against the SAME ordered ambiguous map the cascade
//! parked into — see `match_functions` for the exact wiring.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde_json::json;

use super::match_map::MatchMap;
use super::statement_context::STMT_SPAN_BUCKETS;
use super::{
    CalleeShape, FingerprintIndex, IndexKind, IndexNode, SHINGLE_SIMILARITY_FLOOR,
    callee_shapes_equal,
};
use crate::matching::statement_context::{StatementContexts, span_bucket};
use crate::propagation::{AmbiguousMatches, PropagationRungCounts};
use crate::similarity::jaccard;

// ---------------------------------------------------------------------------
// Resolutions
// ---------------------------------------------------------------------------

/// Which cascade stage produced a verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Identity,
    MemberKey,
    EnclosingStatement,
    CalleeShapes,
    CallerShapes,
    CalleeHashes,
    TwoHopShapes,
    ShingleSimilarity,
    Ambiguous,
}

impl Resolution {
    /// The resolution's spelling (the artifact dumps carry it).
    pub fn as_str(self) -> &'static str {
        match self {
            Resolution::Identity => "identity",
            Resolution::MemberKey => "memberKey",
            Resolution::EnclosingStatement => "enclosingStatement",
            Resolution::CalleeShapes => "calleeShapes",
            Resolution::CallerShapes => "callerShapes",
            Resolution::CalleeHashes => "calleeHashes",
            Resolution::TwoHopShapes => "twoHopShapes",
            Resolution::ShingleSimilarity => "shingleSimilarity",
            Resolution::Ambiguous => "ambiguous",
        }
    }

    /// The matched form of this resolution, or None for "ambiguous" (which
    /// records no resolution).
    fn matched(self) -> Option<MatchedResolution> {
        match self {
            Resolution::Identity => Some(MatchedResolution::Identity),
            Resolution::MemberKey => Some(MatchedResolution::MemberKey),
            Resolution::EnclosingStatement => Some(MatchedResolution::EnclosingStatement),
            Resolution::CalleeShapes => Some(MatchedResolution::CalleeShapes),
            Resolution::CallerShapes => Some(MatchedResolution::CallerShapes),
            Resolution::CalleeHashes => Some(MatchedResolution::CalleeHashes),
            Resolution::TwoHopShapes => Some(MatchedResolution::TwoHopShapes),
            Resolution::ShingleSimilarity => Some(MatchedResolution::ShingleSimilarity),
            Resolution::Ambiguous => None,
        }
    }
}

/// The stages that produce a match
/// (everything but "ambiguous"), plus the singleton tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchedResolution {
    StructuralHashUnique,
    Identity,
    MemberKey,
    EnclosingStatement,
    CalleeShapes,
    CallerShapes,
    CalleeHashes,
    TwoHopShapes,
    ShingleSimilarity,
}

impl MatchedResolution {
    pub fn as_str(self) -> &'static str {
        match self {
            MatchedResolution::StructuralHashUnique => "structuralHashUnique",
            MatchedResolution::Identity => "identity",
            MatchedResolution::MemberKey => "memberKey",
            MatchedResolution::EnclosingStatement => "enclosingStatement",
            MatchedResolution::CalleeShapes => "calleeShapes",
            MatchedResolution::CallerShapes => "callerShapes",
            MatchedResolution::CalleeHashes => "calleeHashes",
            MatchedResolution::TwoHopShapes => "twoHopShapes",
            MatchedResolution::ShingleSimilarity => "shingleSimilarity",
        }
    }

    /// The stats field each stage bumps.
    fn bump(self, stats: &mut ResolutionStats) {
        match self {
            MatchedResolution::StructuralHashUnique => stats.structural_hash_unique += 1,
            MatchedResolution::Identity => stats.identity_resolved += 1,
            MatchedResolution::MemberKey => stats.member_key_resolved += 1,
            MatchedResolution::EnclosingStatement => stats.enclosing_statement_resolved += 1,
            MatchedResolution::CalleeShapes => stats.callee_shapes_resolved += 1,
            MatchedResolution::CallerShapes => stats.caller_shapes_resolved += 1,
            MatchedResolution::CalleeHashes => stats.callee_hashes_resolved += 1,
            MatchedResolution::TwoHopShapes => stats.two_hop_shapes_resolved += 1,
            MatchedResolution::ShingleSimilarity => stats.shingle_similarity_resolved += 1,
        }
    }
}

// ---------------------------------------------------------------------------
// The stats bag
// ---------------------------------------------------------------------------

/// Why the enclosing-statement
/// rung did not resolve, plus where its arrivals sat (`reachedSpanBuckets`,
/// indexed by [`STMT_SPAN_BUCKETS`]; the "unknown" slot is last).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnclosingStmtAbstainCounts {
    pub no_hash_is_statement: usize,
    pub no_hash_too_long: usize,
    pub no_hash_other: usize,
    pub no_new_holders: usize,
    pub count_mismatch: usize,
    pub partner_filtered: usize,
    pub reached: usize,
    pub resolved_local: usize,
    pub resolved_spanning: usize,
    pub count_mismatch_local: usize,
    pub count_mismatch_spanning: usize,
    pub spanning_parent_agrees: usize,
    pub spanning_parent_disagrees: usize,
    pub spanning_parent_unknown: usize,
    #[serde(serialize_with = "span_buckets")]
    pub reached_span_buckets: [usize; STMT_SPAN_BUCKETS.len()],
}

/// `reachedSpanBuckets`: bucket name → count, in [`STMT_SPAN_BUCKETS`] order.
fn span_buckets<S: serde::Serializer>(counts: &[usize], s: S) -> Result<S::Ok, S::Error> {
    s.collect_map(STMT_SPAN_BUCKETS.iter().zip(counts))
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The whole matching pass's counters.
/// Not used to steer the pipeline; held whole by the frozen spec
/// (`test/parity/wp21-cascade-synthetic.json`) and reported in the run's stats.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolutionStats {
    pub structural_hash_unique: usize,
    pub identity_resolved: usize,
    pub member_key_resolved: usize,
    pub enclosing_statement_resolved: usize,
    pub callee_shapes_resolved: usize,
    pub caller_shapes_resolved: usize,
    pub callee_hashes_resolved: usize,
    pub two_hop_shapes_resolved: usize,
    pub shingle_similarity_resolved: usize,
    pub shingle_unconsultable: usize,
    pub ordinal_resolved: usize,
    pub interchangeable_resolved: usize,
    pub injectivity_demoted: usize,
    pub singleton_rejected: usize,
    pub singleton_unguarded: usize,
    /// Matches refused because the fresh piece is owed to another prior
    /// piece ([`MatchOptions::identity_owner`]). Written only when it
    /// counted something: a pass with no identity evidence has no such key.
    #[serde(skip_serializing_if = "is_zero")]
    pub owed_elsewhere: usize,
    pub still_ambiguous: usize,
    pub unmatched: usize,
    pub propagation_resolved: usize,
    pub propagation_by_rung: PropagationRungCounts,
    pub crossed_container_revoked: usize,
    pub enclosing_stmt_abstain: EnclosingStmtAbstainCounts,
}

// ---------------------------------------------------------------------------
// Options + result shapes
// ---------------------------------------------------------------------------

/// The caller-supplied disambiguator: given
/// an ambiguous old-side id and its candidates, return the single matching
/// candidate (or None). The alias exists because clippy reads the bare
/// form as a very complex type.
pub type AmbiguityResolver<'o> = &'o dyn Fn(&str, &[String]) -> Option<String>;

/// The caller's answer to "which prior piece is this fresh piece owed
/// to?": the one its identity evidence pairs it with.
pub type IdentityOwner<'o> = &'o dyn Fn(&str) -> Option<String>;

/// How one matching pass runs. The DEFAULT is the full cascade with no
/// resolver and propagation off.
#[derive(Default)]
pub struct MatchOptions<'o> {
    /// Enable call-graph propagation to resolve ambiguous functions using
    /// confirmed matches as constraints. Default false.
    pub enable_propagation: bool,
    /// Caller-supplied disambiguator, tried before all fingerprint stages:
    /// given an ambiguous old-side id and its candidates, return the single
    /// matching candidate (or None).
    pub resolve_ambiguous_candidate: Option<AmbiguityResolver<'o>>,
    /// The identity evidence read from the fresh side. A fresh piece owed
    /// to one prior piece is matched to no other: neither a singleton
    /// bucket nor a rung below the identity rung gives it away.
    pub identity_owner: Option<IdentityOwner<'o>>,
    /// Matched-binding reference evidence for propagation (see
    /// `propagation::ExternalRefEvidence`). Only consulted when
    /// `enable_propagation` is set.
    pub external_ref_evidence: Option<crate::propagation::ExternalRefEvidence>,
}

/// `matches` is keyed by the PRIOR session id
/// ("input.js:L:C" / "module:<name>"), valued by the FRESH session id — the
/// convention the artifact dumps and propagation both read.
#[derive(Debug, Clone, Default)]
pub struct MatchResult {
    pub matches: MatchMap,
    /// The ORDERED map
    /// (`AmbiguousMatches`), because the map's insertion order is a
    /// propagation decision input. Consumers that only size or look up use
    /// `len`/`contains`/`get`; consumers that iterate sort first unless
    /// order is the point.
    pub ambiguous: AmbiguousMatches,
    pub unmatched: Vec<String>,
    pub demoted_priors: BTreeSet<String>,
    pub resolution_stats: ResolutionStats,
    pub pair_resolutions: Vec<PairResolution>,
    pub pair_rejections: Vec<PairRejection>,
}

impl MatchResult {
    /// Every match as a decision trail (`matching::rules::Decision`): the
    /// fresh piece, the prior piece it was matched to, and the deciding
    /// rule of the cross-version profile (the pair row's tier), with what
    /// that rule reads.
    pub fn decisions(&self) -> Vec<crate::matching::rules::Decision> {
        let list = crate::matching::rules::cross_version();
        self.pair_resolutions
            .iter()
            .map(|p| list.decide(p.fresh.clone(), p.prior.clone(), &p.tier))
            .collect()
    }
}

/// One observation row: prior → fresh with the tier that closed it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PairResolution {
    pub prior: String,
    pub fresh: String,
    /// A `MatchedResolution` spelling, or "propagation" for a
    /// pair the propagation post-pass closed, or "ordinal"/"interchangeable"
    /// for the tail tiers.
    pub tier: String,
}

/// One rejection row with its class.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PairRejection {
    pub prior: String,
    pub kind: RejectionKind,
    /// The candidate pool, for stillAmbiguous rows.
    pub candidates: Option<Vec<String>>,
}

/// Why a prior ended unpaired (a `pairRejections` row's kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RejectionKind {
    Unmatched,
    StillAmbiguous,
    Demoted,
    Revoked,
}

impl RejectionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RejectionKind::Unmatched => "unmatched",
            RejectionKind::StillAmbiguous => "stillAmbiguous",
            RejectionKind::Demoted => "demoted",
            RejectionKind::Revoked => "revoked",
        }
    }
}

/// One side of the cascade: the fingerprint index over a graph plus that
/// side's statement contexts (the enclosing-statement rung's evidence).
#[derive(Clone, Copy)]
pub struct Side<'a, 'g> {
    pub index: &'a FingerprintIndex<'g>,
    pub ctx: &'a StatementContexts,
}

impl<'a, 'g> Side<'a, 'g> {
    pub fn new(index: &'a FingerprintIndex<'g>, ctx: &'a StatementContexts) -> Self {
        Side { index, ctx }
    }

    /// The entry fingerprint for a session id.
    fn fingerprint(&self, session_id: &str) -> Option<&super::FunctionFingerprint> {
        self.index
            .entry_of_session(session_id)
            .map(|i| &self.index.entries[i].fingerprint)
    }

    /// The graph row index when this side holds FUNCTIONS (None on a
    /// binding index).
    fn fn_row(&self, session_id: &str) -> Option<usize> {
        if self.index.kind != IndexKind::Functions {
            return None;
        }
        self.index
            .entry_of_session(session_id)
            .and_then(|i| match self.index.entries[i].node {
                IndexNode::Function(row) => Some(row),
                IndexNode::Binding(_) => None,
            })
    }

    /// The function's enclosing-statement
    /// hash or the place of the binding's declaration, from the
    /// precomputed contexts.
    fn context_hash(&self, session_id: &str) -> Option<&str> {
        let i = self.index.entry_of_session(session_id)?;
        self.ctx.context_hash(self.index.entries[i].node)
    }

    /// The place of a function that is its own statement
    /// (`StatementContexts::function_place`).
    fn function_place(&self, session_id: &str) -> Option<&str> {
        let i = self.index.entry_of_session(session_id)?;
        self.ctx.function_place(self.index.entries[i].node)
    }

    /// Undefined on a binding side or when
    /// the row has no scope parent.
    fn scope_parent_session(&self, session_id: &str) -> Option<&str> {
        let row = self.fn_row(session_id)?;
        let parent = self.index.graph.functions[row].scope_parent?;
        self.index.function_session_of_span(parent)
    }
}

/// A byte sort of session-id strings — equal to a UTF-16 code-unit
/// compare for the ASCII ids the pipeline produces (`input.js:L:C`,
/// `module:<name>`).
fn ts_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.as_bytes().cmp(b.as_bytes())
}

/// `(Number(parts[1]) || 0, Number(parts[2]) || 0)`
/// from a `file:line:col` id — "module:x" lands on (0, 0) since `Number`
/// gives NaN there.
// default: legacy, untriaged: a Result error becomes a value here
#[allow(clippy::disallowed_methods)]
fn session_position(session_id: &str) -> (i64, i64) {
    let num_or_zero =
        |part: Option<&str>| -> i64 { part.and_then(|p| p.parse().ok()).unwrap_or(0) };
    let mut parts = session_id.split(':');
    let _file = parts.next();
    let line = num_or_zero(parts.next());
    let col = num_or_zero(parts.next());
    (line, col)
}

/// `al - bl || ac - bc`.
fn by_session_position(a: &str, b: &str) -> std::cmp::Ordering {
    let (al, ac) = session_position(a);
    let (bl, bc) = session_position(b);
    al.cmp(&bl).then(ac.cmp(&bc))
}

/// Elementwise equality over the sorted arrays.
fn arrays_equal(a: &[String], b: &[String]) -> bool {
    a == b
}

// ---------------------------------------------------------------------------
// The filters
// ---------------------------------------------------------------------------

/// May return [] — every candidate
/// contradicting the old memberKey is a contradiction the caller must STOP
/// on, not fall through.
///
/// DELIBERATE asymmetry with `singleton_verdict`, which treats an absent key
/// as missing evidence rather than disagreement: here there are RIVALS, so a
/// candidate that cannot carry the key loses to ones that do — and when all
/// of them lack it, the empty pool parks the prior as ambiguous (a missed
/// match), never a wrong one. With rivals, absence loses to presence;
/// without rivals, absence is not evidence.
fn filter_by_member_key(
    candidates: &[String],
    old_key: Option<&str>,
    new_side: &Side<'_, '_>,
) -> Vec<String> {
    let Some(old_key) = old_key else {
        return candidates.to_vec();
    };
    candidates
        .iter()
        .filter(|id| new_side.fingerprint(id).and_then(|fp| fp.member_key()) == Some(old_key))
        .cloned()
        .collect()
}

/// Blurred callee structural shapes.
fn filter_by_callee_shapes(
    candidates: &[String],
    old_shapes: &[CalleeShape],
    new_side: &Side<'_, '_>,
) -> Vec<String> {
    candidates
        .iter()
        .filter(|id| {
            new_side
                .fingerprint(id)
                .is_some_and(|fp| callee_shapes_equal(old_shapes, fp.callee_shapes()))
        })
        .cloned()
        .collect()
}

/// Blurred caller structural shapes.
fn filter_by_caller_shapes(
    candidates: &[String],
    old_shapes: &[CalleeShape],
    new_side: &Side<'_, '_>,
) -> Vec<String> {
    candidates
        .iter()
        .filter(|id| {
            new_side
                .fingerprint(id)
                .is_some_and(|fp| callee_shapes_equal(old_shapes, fp.caller_shapes()))
        })
        .cloned()
        .collect()
}

/// Exact callee hashes.
fn filter_by_callee_hashes(
    candidates: &[String],
    old_hashes: &[String],
    new_side: &Side<'_, '_>,
) -> Vec<String> {
    candidates
        .iter()
        .filter(|id| {
            new_side
                .fingerprint(id)
                .is_some_and(|fp| arrays_equal(old_hashes, fp.callee_hashes()))
        })
        .cloned()
        .collect()
}

fn filter_by_two_hop_shapes(
    candidates: &[String],
    old_shapes: &[String],
    new_side: &Side<'_, '_>,
) -> Vec<String> {
    candidates
        .iter()
        .filter(|id| {
            new_side
                .fingerprint(id)
                .is_some_and(|fp| arrays_equal(old_shapes, fp.two_hop_shapes()))
        })
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------
// The shingle tiebreaker
// ---------------------------------------------------------------------------

/// Jaccard similarity between the old
/// function's shingle set and each candidate's; accept the best iff it
/// clears the floor and beats the runner-up. Strict `>` comparisons — the
/// EARLIER candidate wins a tie (pool order is decision input).
fn try_shingle_resolve(
    old_id: &str,
    candidates: &[String],
    old_side: &Side<'_, '_>,
    new_side: &Side<'_, '_>,
) -> Option<String> {
    // Only when both sides are function sides.
    let old_row = old_side.fn_row(old_id)?;
    if new_side.index.kind != IndexKind::Functions {
        return None;
    }

    let old_shingles = old_side.index.compute_shingle_set(old_row);
    if old_shingles.is_empty() {
        return None;
    }

    let mut best_id: Option<String> = None;
    let mut best_sim = -1.0f64;
    let mut second_best_sim = -1.0f64;
    for cand_id in candidates {
        let Some(new_row) = new_side.fn_row(cand_id) else {
            continue;
        };
        let sim = jaccard(&old_shingles, &new_side.index.compute_shingle_set(new_row));
        if sim > best_sim {
            second_best_sim = best_sim;
            best_sim = sim;
            best_id = Some(cand_id.clone());
        } else if sim > second_best_sim {
            second_best_sim = sim;
        }
    }

    // Accept if above threshold and clearly better than runner-up.
    match best_id {
        Some(id) if best_sim >= SHINGLE_SIMILARITY_FLOOR && best_sim > second_best_sim => Some(id),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The calleeHash cascade
// ---------------------------------------------------------------------------

enum CalleeHashOutcome {
    Match {
        id: String,
        resolution: MatchedResolution,
    },
    /// A stage filtered every candidate out — stop, don't widen.
    Contradiction,
    /// Narrowed (or unchanged) but still >1 candidates.
    Ambiguous { pool: Vec<String> },
}

/// Exact callee hashes, then two-hop
/// shapes.
fn try_callee_hash_cascade(
    candidates: &[String],
    old_fp: &super::FunctionFingerprint,
    new_side: &Side<'_, '_>,
) -> CalleeHashOutcome {
    let callee_hash_candidates =
        filter_by_callee_hashes(candidates, old_fp.callee_hashes(), new_side);
    if callee_hash_candidates.is_empty() {
        return CalleeHashOutcome::Contradiction;
    }
    if callee_hash_candidates.len() == 1 {
        return CalleeHashOutcome::Match {
            id: callee_hash_candidates[0].clone(),
            resolution: MatchedResolution::CalleeHashes,
        };
    }

    let two_hop_candidates =
        filter_by_two_hop_shapes(&callee_hash_candidates, old_fp.two_hop_shapes(), new_side);
    if two_hop_candidates.is_empty() {
        return CalleeHashOutcome::Contradiction;
    }
    if two_hop_candidates.len() == 1 {
        return CalleeHashOutcome::Match {
            id: two_hop_candidates[0].clone(),
            resolution: MatchedResolution::TwoHopShapes,
        };
    }

    CalleeHashOutcome::Ambiguous {
        pool: two_hop_candidates,
    }
}

// ---------------------------------------------------------------------------
// The identity resolver
// ---------------------------------------------------------------------------

/// Run the caller-supplied identity
/// resolver; record the match when unique.
fn try_identity_resolve(
    old_id: &str,
    candidates: &[String],
    resolver: Option<AmbiguityResolver<'_>>,
    matches: &mut MatchMap,
) -> bool {
    let Some(resolver) = resolver else {
        return false;
    };
    if let Some(resolved) = resolver(old_id, candidates)
        && candidates.contains(&resolved)
    {
        matches.insert(old_id.to_string(), resolved);
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// The enclosing-statement rung and its bookkeeping
// ---------------------------------------------------------------------------

/// Record one arrival at the rung and return its
/// enclosing-statement hash, or None with the reason counted. Classifies
/// BEFORE asking for the hash — the hash is cached and returns a bare None,
/// so why it was None is only knowable here, and it asks the same owner the
/// cap itself uses (`statement_usability`), so the counter cannot disagree
/// with the rule that did the excluding.
fn record_arrival(
    old_id: &str,
    old_side: &Side<'_, '_>,
    abstain: &mut EnclosingStmtAbstainCounts,
) -> Option<String> {
    abstain.reached += 1;
    // The function's statement context — absent on a binding side
    // (noNode, "unknown" bucket).
    let fn_ctx = old_side
        .fn_row(old_id)
        .and_then(|row| old_side.ctx.fn_context(row));
    let (usability_lines, is_own_statement) = match fn_ctx {
        Some(ctx) => (
            match ctx.usability {
                super::statement_context::StmtUsability::Ok { lines }
                | super::statement_context::StmtUsability::TooLong { lines } => Some(lines),
                super::statement_context::StmtUsability::NoNode => None,
            },
            ctx.is_own_statement,
        ),
        None => (None, false),
    };
    // An own-statement function counts under "unknown", the LAST bucket
    // slot; any other under its statement's span bucket.
    let bucket = if is_own_statement {
        STMT_SPAN_BUCKETS.len() - 1
    } else {
        span_bucket(usability_lines)
    };
    abstain.reached_span_buckets[bucket] += 1;

    let hash = old_side.context_hash(old_id).map(str::to_string);
    if hash.is_some() {
        return hash;
    }
    if is_own_statement {
        abstain.no_hash_is_statement += 1;
    } else if matches!(
        fn_ctx.map(|c| c.usability),
        Some(super::statement_context::StmtUsability::TooLong { .. })
    ) {
        abstain.no_hash_too_long += 1;
    } else {
        abstain.no_hash_other += 1;
    }
    None
}

/// How many distinct enclosing-statement
/// NODES the holders sit in (binding holders contribute nothing: they
/// have no function row).
fn distinct_statements(holders: &[String], side: &Side<'_, '_>) -> usize {
    let mut nodes: HashSet<oxc_semantic::NodeId> = HashSet::new();
    for id in holders {
        if let Some(row) = side.fn_row(id)
            && let Some(ctx) = side.ctx.fn_context(row)
            && let Some(node) = ctx.stmt_node_id
        {
            nodes.insert(node);
        }
    }
    nodes.len()
}

/// Does a spanning pair's enclosing
/// function agree with a match already made? Undercounts agreement — the
/// matches map is still filling — so read `disagrees` as a floor on the
/// error rate, not a rate.
fn record_parent_agreement(
    old_id: &str,
    new_id: &str,
    old_side: &Side<'_, '_>,
    new_side: &Side<'_, '_>,
    matches: &HashMap<String, String>,
    abstain: &mut EnclosingStmtAbstainCounts,
) {
    let old_parent = old_side.scope_parent_session(old_id);
    let new_parent = new_side.scope_parent_session(new_id);
    let (Some(old_parent), Some(new_parent)) = (old_parent, new_parent) else {
        abstain.spanning_parent_unknown += 1;
        return;
    };
    match matches.get(old_parent) {
        None => abstain.spanning_parent_unknown += 1,
        Some(claimed) if claimed == new_parent => abstain.spanning_parent_agrees += 1,
        Some(_) => abstain.spanning_parent_disagrees += 1,
    }
}

/// Resolve a bucket member by its
/// enclosing statement's rename-invariant hash. RESOLVER semantics, not a
/// filter — an enclosing statement legitimately drifts between versions, so
/// a no-holder falls through to the next stage.
///
/// Unique on both sides → the 1:1 claim. EQUAL counts above one → the
/// members are semantically interchangeable, so pair by source ordinal (the
/// bucket-level frame, not candidate-level, so every old member computes the
/// SAME bijection). Unequal counts stay ambiguous.
///
/// A binding's context is its place (`statement_context::place_keys`), which
/// one binding of a side at most has: a binding is claimed 1:1 or not at
/// all, and its order among the bundle's like declarations decides nothing.
fn try_enclosing_statement_resolve(
    old_id: &str,
    candidates: &[String],
    old_fp: &super::FunctionFingerprint,
    old_side: &Side<'_, '_>,
    new_side: &Side<'_, '_>,
    matches: &mut MatchMap,
    abstain: &mut EnclosingStmtAbstainCounts,
) -> Option<String> {
    let hash = record_arrival(old_id, old_side, abstain)?;

    let old_bucket = bucket_session_ids(old_side.index, old_fp.structural_hash());
    let new_bucket = bucket_session_ids(new_side.index, old_fp.structural_hash());
    // The ordinal frame is bucket-level (not candidate-level) so every old
    // member of the group computes the SAME bijection regardless of its own
    // upstream candidate filtering.
    let old_holders: Vec<String> = old_bucket
        .iter()
        .filter(|id| old_side.context_hash(id) == Some(hash.as_str()))
        .cloned()
        .collect();
    let new_holders: Vec<String> = new_bucket
        .iter()
        .filter(|id| new_side.context_hash(id) == Some(hash.as_str()))
        .cloned()
        .collect();
    if new_holders.is_empty() {
        abstain.no_new_holders += 1;
        return None;
    }
    // A group is LOCAL only when every holder on BOTH sides sits in one
    // statement. Anything else pools unrelated statements that merely hash
    // the same, and pairing those by source position is bundle-scale
    // positional assignment.
    let is_local = distinct_statements(&old_holders, old_side) <= 1
        && distinct_statements(&new_holders, new_side) <= 1;
    if old_holders.len() != new_holders.len() {
        abstain.count_mismatch += 1;
        if is_local {
            abstain.count_mismatch_local += 1;
        } else {
            abstain.count_mismatch_spanning += 1;
        }
        return None;
    }

    let mut old_ordered = old_holders;
    let mut new_ordered = new_holders;
    old_ordered.sort_by(|a, b| by_session_position(a, b));
    new_ordered.sort_by(|a, b| by_session_position(a, b));
    let position = old_ordered.iter().position(|id| id == old_id);
    let matched = position.and_then(|i| new_ordered.get(i)).cloned();
    // A member filtered from THIS old's candidates was rejected by stronger
    // evidence upstream (memberKey contradiction) — never claim across it.
    if let Some(matched) = matched
        && candidates.contains(&matched)
    {
        if is_local {
            abstain.resolved_local += 1;
        } else {
            abstain.resolved_spanning += 1;
            record_parent_agreement(old_id, &matched, old_side, new_side, matches, abstain);
        }
        return Some(matched);
    }
    abstain.partner_filtered += 1;
    None
}

/// The session ids of one structural-hash bucket, in bucket-insertion order
/// (empty for an unknown hash): the side's reference-store lookup
/// (`matching::store`).
fn bucket_session_ids<'g>(index: &FingerprintIndex<'g>, hash: &str) -> Vec<String> {
    use crate::matching::store::ReferenceStore;
    index
        .candidates(hash)
        .iter()
        .map(|&i| index.entries[i].session_id.clone())
        .collect()
}

/// The prior functions whose structural hash a fresh function shares.
pub(crate) fn prior_copies(
    old_index: &FingerprintIndex<'_>,
    new_index: &FingerprintIndex<'_>,
    fresh_id: &str,
) -> Vec<String> {
    let Some(entry) = new_index.entry_of_session(fresh_id) else {
        return Vec::new();
    };
    let hash = new_index.entries[entry].fingerprint.structural_hash();
    bucket_session_ids(old_index, hash)
}

// ---------------------------------------------------------------------------
// resolveMatch + resolveDeepStages
// ---------------------------------------------------------------------------

/// What one resolve rung did with the pool it was handed.
enum Step {
    /// One candidate: the match, and the resolution it records.
    Match(String, Resolution),
    /// Stop: park the prior ambiguous with the pool this rung was handed
    /// (a candidate rejected by stronger evidence must not win at a weaker
    /// rung).
    Park,
    /// More than one candidate left: the next rung gets this pool.
    Narrow(Vec<String>),
    /// No evidence here: the next rung gets the same pool.
    Pass,
}

/// What a rung may read and write: the prior piece, both sides, the match
/// list (read by the enclosing-statement rung's bookkeeping; written only
/// by the interpreter, or by the identity resolver it calls), the stats.
struct RungCtx<'c, 's, 'a, 'g> {
    old_id: &'c str,
    old_fp: &'c super::FunctionFingerprint,
    old_side: &'c Side<'a, 'g>,
    new_side: &'c Side<'a, 'g>,
    matches: &'c mut MatchMap,
    stats: &'c mut ResolutionStats,
    resolver: Option<AmbiguityResolver<'s>>,
}

/// Is `fresh_id` owed to a prior piece other than `old_id`?
fn owed_elsewhere(owner: Option<IdentityOwner<'_>>, old_id: &str, fresh_id: &str) -> bool {
    owner
        .and_then(|owner| owner(fresh_id))
        .is_some_and(|prior| prior != old_id)
}

type Rung = fn(&mut RungCtx<'_, '_, '_, '_>, &[String]) -> Step;

/// A filter rung's verdict: none left parks, one matches, more narrows.
fn filtered(pool: Vec<String>, resolution: Resolution) -> Step {
    match pool.len() {
        0 => Step::Park,
        1 => Step::Match(pool.into_iter().next().expect("one"), resolution),
        _ => Step::Narrow(pool),
    }
}

/// Caller-supplied identity resolution runs first — it carries evidence
/// the fingerprint fields cannot (e.g. correspondence under an existing
/// match result), which stays discriminating even when candidates wrap
/// structurally identical code.
fn rung_identity(c: &mut RungCtx<'_, '_, '_, '_>, pool: &[String]) -> Step {
    if try_identity_resolve(c.old_id, pool, c.resolver, c.matches) {
        let id = c.matches.get(c.old_id).cloned().expect("just inserted");
        return Step::Match(id, Resolution::Identity);
    }
    Step::Pass
}

/// memberKey disambiguation: runs before callee shapes. Every candidate
/// carrying a different memberKey than the old function is a
/// contradiction: stop.
fn rung_member_key(c: &mut RungCtx<'_, '_, '_, '_>, pool: &[String]) -> Step {
    filtered(
        filter_by_member_key(pool, c.old_fp.member_key(), c.new_side),
        Resolution::MemberKey,
    )
}

fn rung_enclosing_statement(c: &mut RungCtx<'_, '_, '_, '_>, pool: &[String]) -> Step {
    match try_enclosing_statement_resolve(
        c.old_id,
        pool,
        c.old_fp,
        c.old_side,
        c.new_side,
        c.matches,
        &mut c.stats.enclosing_stmt_abstain,
    ) {
        Some(id) => Step::Match(id, Resolution::EnclosingStatement),
        None => Step::Pass,
    }
}

/// calleeShapes: blurred callee structural shapes.
fn rung_callee_shapes(c: &mut RungCtx<'_, '_, '_, '_>, pool: &[String]) -> Step {
    filtered(
        filter_by_callee_shapes(pool, c.old_fp.callee_shapes(), c.new_side),
        Resolution::CalleeShapes,
    )
}

/// callerShapes: blurred caller structural shapes (upstream context).
fn rung_caller_shapes(c: &mut RungCtx<'_, '_, '_, '_>, pool: &[String]) -> Step {
    filtered(
        filter_by_caller_shapes(pool, c.old_fp.caller_shapes(), c.new_side),
        Resolution::CallerShapes,
    )
}

/// The depth-2 rung: calleeHashes then
/// twoHopShapes as ONE rung (a contradiction at either parks the pool the
/// rung started from).
fn rung_callee_hashes(c: &mut RungCtx<'_, '_, '_, '_>, pool: &[String]) -> Step {
    match try_callee_hash_cascade(pool, c.old_fp, c.new_side) {
        CalleeHashOutcome::Match { id, resolution } => Step::Match(
            id,
            match resolution {
                MatchedResolution::CalleeHashes => Resolution::CalleeHashes,
                _ => Resolution::TwoHopShapes,
            },
        ),
        CalleeHashOutcome::Contradiction => Step::Park,
        CalleeHashOutcome::Ambiguous { pool: narrowed } => Step::Narrow(narrowed),
    }
}

/// shingleSimilarity: Jaccard similarity tiebreaker. A binding index has
/// no `functions` map, so on the binding cascade the tier cannot run —
/// COUNT that, so its zero is never read as "consulted, found nothing".
fn rung_shingle_similarity(c: &mut RungCtx<'_, '_, '_, '_>, pool: &[String]) -> Step {
    if c.new_side.index.kind != IndexKind::Functions {
        c.stats.shingle_unconsultable += 1;
    }
    match try_shingle_resolve(c.old_id, pool, c.old_side, c.new_side) {
        Some(id) => Step::Match(id, Resolution::ShingleSimilarity),
        None => Step::Pass,
    }
}

/// The cross-version profile's resolve rungs (`matching::rules::RESOLVE`,
/// whose specs say what each reads), paired with their code, in the order
/// `resolve_match` runs them. THE ORDER IS
/// LOAD-BEARING; `rules_test` holds this list and the spec list in step.
const RESOLVE_RUNGS: [(&crate::matching::rules::RuleSpec, Rung); 7] = {
    use crate::matching::rules::RESOLVE;
    [
        (&RESOLVE[0], rung_identity),
        (&RESOLVE[1], rung_member_key),
        (&RESOLVE[2], rung_enclosing_statement),
        (&RESOLVE[3], rung_callee_shapes),
        (&RESOLVE[4], rung_caller_shapes),
        (&RESOLVE[5], rung_callee_hashes),
        (&RESOLVE[6], rung_shingle_similarity),
    ]
};

#[cfg(test)]
/// The names of the rungs [`resolve_match`] executes, in order.
pub(crate) fn resolve_rung_names() -> Vec<&'static str> {
    RESOLVE_RUNGS.iter().map(|(spec, _)| spec.name).collect()
}

/// The disambiguation cascade — the resolve
/// rungs in order ([`RESOLVE_RUNGS`]). Each ambiguous park uses the pool
/// the FAILING rung was handed; a match is inserted here, once.
#[allow(clippy::too_many_arguments)]
fn resolve_match(
    old_id: &str,
    candidates: &[String],
    old_fp: &super::FunctionFingerprint,
    old_side: &Side<'_, '_>,
    new_side: &Side<'_, '_>,
    matches: &mut MatchMap,
    ambiguous: &mut AmbiguousMatches,
    stats: &mut ResolutionStats,
    resolver: Option<AmbiguityResolver<'_>>,
    owner: Option<IdentityOwner<'_>>,
) -> Resolution {
    let mut ctx = RungCtx {
        old_id,
        old_fp,
        old_side,
        new_side,
        matches,
        stats,
        resolver,
    };
    // The caller's pool is borrowed until a rung narrows it: the cascade
    // copies a pool only to park it (most priors match or narrow first).
    let mut pool: std::borrow::Cow<'_, [String]> = std::borrow::Cow::Borrowed(candidates);
    for (_, rung) in RESOLVE_RUNGS {
        match rung(&mut ctx, &pool) {
            Step::Match(id, _) if owed_elsewhere(owner, old_id, &id) => {
                ctx.matches.remove(old_id);
                ctx.stats.owed_elsewhere += 1;
                ambiguous.insert(old_id.to_string(), pool.into_owned());
                return Resolution::Ambiguous;
            }
            Step::Match(id, resolution) => {
                ctx.matches.insert(old_id.to_string(), id);
                return resolution;
            }
            Step::Park => {
                ambiguous.insert(old_id.to_string(), pool.into_owned());
                return Resolution::Ambiguous;
            }
            Step::Narrow(narrowed) => pool = std::borrow::Cow::Owned(narrowed),
            Step::Pass => {}
        }
    }
    // Still ambiguous.
    ambiguous.insert(old_id.to_string(), pool.into_owned());
    Resolution::Ambiguous
}

// ---------------------------------------------------------------------------
// The singleton guard
// ---------------------------------------------------------------------------

/// `unguarded` is deliberately distinct from
/// `accept`: both let the match through, but they are not the same claim.
/// `accept` means the guard examined version-stable evidence and found no
/// contradiction; `unguarded` means there was nothing to examine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SingletonVerdict {
    Reject,
    Accept,
    Unguarded,
}

/// Contradiction check for zero-corroboration
/// singleton accepts, using only version-stable signals — memberKey,
/// propertyAccesses, externalCalls. A signal absent on either side is
/// missing evidence, not an opposing signal; only explicit disagreement
/// rejects. **It reports when it had no evidence at all, and that is not a
/// detail** — `buildBindingFullFingerprint` sets neither `memberKey` nor
/// `features`, so on the module-binding cascade this can only ever return
/// `unguarded` (11,094 accepts examined 0 times on 2.1.215→216).
fn singleton_verdict(
    old_fp: &super::FunctionFingerprint,
    new_fp: Option<&super::FunctionFingerprint>,
) -> SingletonVerdict {
    let Some(new_fp) = new_fp else {
        return SingletonVerdict::Unguarded;
    };
    let both_member_keys = old_fp.member_key().is_some() && new_fp.member_key().is_some();
    let old_features = old_fp.features();
    let new_features = new_fp.features();
    let both_features = old_features.is_some() && new_features.is_some();
    if !both_member_keys && !both_features {
        return SingletonVerdict::Unguarded;
    }
    if both_member_keys && old_fp.member_key() != new_fp.member_key() {
        return SingletonVerdict::Reject;
    }
    if let (Some(old_features), Some(new_features)) = (old_features, new_features)
        && (!arrays_equal(
            &old_features.property_accesses,
            &new_features.property_accesses,
        ) || !arrays_equal(&old_features.external_calls, &new_features.external_calls))
    {
        return SingletonVerdict::Reject;
    }
    SingletonVerdict::Accept
}

// ---------------------------------------------------------------------------
// The matching state and the pass loop
// ---------------------------------------------------------------------------

/// `resolutions` is deliberately NOT kept in
/// sync with `matches` by the post-passes — the staleness is load-bearing
/// (module doc).
struct MatchingState<'s, 'a, 'g> {
    old: Side<'a, 'g>,
    new: Side<'a, 'g>,
    resolver: Option<AmbiguityResolver<'s>>,
    owner: Option<IdentityOwner<'s>>,
    matches: MatchMap,
    /// ORDERED (see module doc):
    /// the propagation pass resolves entries in map order, so the insertion
    /// order is a decision input, not a representation detail.
    ambiguous: AmbiguousMatches,
    unmatched: Vec<String>,
    demoted_priors: BTreeSet<String>,
    stats: ResolutionStats,
    resolutions: HashMap<String, MatchedResolution>,
    /// Pairs revoked by crossed containers, recorded before deletion (the
    /// artifact dump's rejection rows need the pair, which is gone after).
    revoked: Vec<(String, String)>,
}

/// New-side hash-bucket candidates for an
/// old fingerprint.
fn candidates_for_hash(structural_hash: &str, new_side: &Side<'_, '_>) -> Vec<String> {
    bucket_session_ids(new_side.index, structural_hash)
}

/// The per-old-id matching loop — uniqueHash
/// accept or the disambiguation cascade, in old-index entry order.
fn run_matching_pass(state: &mut MatchingState<'_, '_, '_>) {
    for entry_idx in 0..state.old.index.entries.len() {
        let old_id = state.old.index.entries[entry_idx].session_id.clone();
        let old_fp = &state.old.index.entries[entry_idx].fingerprint;
        let candidates = candidates_for_hash(old_fp.structural_hash(), &state.new);

        if candidates.is_empty() {
            state.unmatched.push(old_id);
            state.stats.unmatched += 1;
            continue;
        }

        if candidates.len() == 1 && owed_elsewhere(state.owner, &old_id, &candidates[0]) {
            state.unmatched.push(old_id);
            state.stats.unmatched += 1;
            state.stats.owed_elsewhere += 1;
            continue;
        }

        if candidates.len() == 1 {
            // A singleton bucket matches with zero cascade corroboration —
            // exactly where a deleted helper and an unrelated added helper
            // auto-match. Reject when a version-stable signal contradicts,
            // and COUNT the accepts where there was no signal to consult,
            // so the guard's silence is never mistaken for its approval.
            let verdict = singleton_verdict(old_fp, state.new.fingerprint(&candidates[0]));
            match verdict {
                SingletonVerdict::Reject => {
                    state.unmatched.push(old_id);
                    state.stats.unmatched += 1;
                    state.stats.singleton_rejected += 1;
                }
                SingletonVerdict::Unguarded => {
                    state.stats.singleton_unguarded += 1;
                    state.matches.insert(old_id.clone(), candidates[0].clone());
                    state
                        .resolutions
                        .insert(old_id, MatchedResolution::StructuralHashUnique);
                }
                SingletonVerdict::Accept => {
                    state.matches.insert(old_id.clone(), candidates[0].clone());
                    state
                        .resolutions
                        .insert(old_id, MatchedResolution::StructuralHashUnique);
                }
            }
            continue;
        }

        // Multiple candidates — use the disambiguation cascade.
        let resolution = resolve_match(
            &old_id,
            &candidates,
            old_fp,
            &state.old,
            &state.new,
            &mut state.matches,
            &mut state.ambiguous,
            &mut state.stats,
            state.resolver,
            state.owner,
        );
        if let Some(matched) = resolution.matched() {
            state.resolutions.insert(old_id, matched);
        }
    }
}

/// Enforce injectivity — a new-side
/// function claimed by more than one old-side function is a contradiction.
/// Demote every claimant back to ambiguous with its full hash-bucket
/// candidate list. NOTE: `resolutions` is deliberately NOT deleted here (the
/// staleness is load-bearing).
fn demote_non_injective_matches(state: &mut MatchingState<'_, '_, '_>) {
    // claimants keyed by new id; the groups are visited in FIRST-CLAIM
    // order — the outcome is order-independent (every over-claimed group
    // is demoted whole), but the
    // house rule keeps the walk deterministic anyway.
    let mut claimant_order: Vec<String> = Vec::new();
    let mut claimants: HashMap<String, Vec<String>> = HashMap::new();
    for entry_idx in 0..state.old.index.entries.len() {
        let old_id = &state.old.index.entries[entry_idx].session_id;
        if let Some(new_id) = state.matches.get(old_id) {
            let list = claimants.entry(new_id.clone()).or_insert_with(|| {
                claimant_order.push(new_id.clone());
                Vec::new()
            });
            list.push(old_id.clone());
        }
    }

    for new_id in claimant_order {
        let old_ids = &claimants[&new_id];
        if old_ids.len() <= 1 {
            continue;
        }
        for old_id in old_ids {
            state.demoted_priors.insert(old_id.clone());
            state.matches.remove(old_id);
            let candidates = state
                .old
                .fingerprint(old_id)
                .map(|fp| fp.structural_hash().to_string())
                .map(|hash| candidates_for_hash(&hash, &state.new))
                .unwrap_or_default();
            state.ambiguous.insert(old_id.clone(), candidates);
            state.stats.injectivity_demoted += 1;
        }
    }
}

/// The enclosing-statement-resolved pairs
/// whose two containers matched to DIFFERENT things — the pairing crossed
/// containers. Iterated in old-entry order; the consumer sorts.
fn crossed_container_ids(state: &MatchingState<'_, '_, '_>) -> Vec<String> {
    let mut crossed: Vec<String> = Vec::new();
    for entry_idx in 0..state.old.index.entries.len() {
        let old_id = &state.old.index.entries[entry_idx].session_id;
        let Some(new_id) = state.matches.get(old_id) else {
            continue;
        };
        if state.resolutions.get(old_id).copied() != Some(MatchedResolution::EnclosingStatement) {
            continue;
        }
        let (Some(old_parent), Some(new_parent)) = (
            state.old.scope_parent_session(old_id),
            state.new.scope_parent_session(new_id),
        ) else {
            continue;
        };
        match state.matches.get(old_parent) {
            Some(parent_went) if parent_went != new_parent => crossed.push(old_id.clone()),
            _ => {}
        }
    }
    crossed
}

/// Revoke matches whose pair sits in
/// containers that matched to DIFFERENT things, and return them to the
/// ambiguous pool for propagation. Runs BEFORE the stats attribution, or
/// `enclosingStatementResolved` counts matches this pass then took away.
/// The pool is the RAW bucket — NOT filtered by excludeIds: propagation
/// excludes candidates already claimed by another old id, so handing it the
/// whole bucket is correct rather than generous.
fn revoke_crossed_containers(state: &mut MatchingState<'_, '_, '_>) {
    let crossed = crossed_container_ids(state);
    for old_id in &crossed {
        let fresh_id = state.matches.get(old_id).cloned();
        if let Some(fresh_id) = fresh_id {
            state.revoked.push((old_id.clone(), fresh_id));
        }
        state.matches.remove(old_id);
        state.resolutions.remove(old_id);
        let pool = state
            .old
            .fingerprint(old_id)
            .map(|fp| bucket_session_ids(state.new.index, fp.structural_hash()))
            .unwrap_or_default();
        if !pool.is_empty() {
            state.ambiguous.insert(old_id.clone(), pool);
        }
    }
    state.stats.crossed_container_revoked = crossed.len();
}

// ---------------------------------------------------------------------------
// matchFunctions — THE ORCHESTRATOR
// ---------------------------------------------------------------------------

/// Matches functions from an old version to a
/// new version using the disambiguation cascade. Mutation order is
/// load-bearing — pass, demote, REVOKE, stats attribution, stillAmbiguous,
/// (propagation stub), observation rows.
pub fn match_functions(
    old_index: &FingerprintIndex<'_>,
    new_index: &FingerprintIndex<'_>,
    old_ctx: &StatementContexts,
    new_ctx: &StatementContexts,
    options: MatchOptions<'_>,
) -> MatchResult {
    // Resolution stage per matched old id. Stats are accumulated only after
    // injectivity enforcement so demoted matches never count as resolved.
    let mut state = MatchingState {
        old: Side::new(old_index, old_ctx),
        new: Side::new(new_index, new_ctx),
        resolver: options.resolve_ambiguous_candidate,
        owner: options.identity_owner,
        matches: MatchMap::new(),
        ambiguous: AmbiguousMatches::new(),
        unmatched: Vec::new(),
        demoted_priors: BTreeSet::new(),
        stats: ResolutionStats::default(),
        resolutions: HashMap::new(),
        revoked: Vec::new(),
    };
    run_matching_pass(&mut state);
    demote_non_injective_matches(&mut state);

    // Revoke BEFORE attributing, or `enclosingStatementResolved` counts
    // matches this pass then took away — 12,997 reported against 93 revoked,
    // with nothing saying the first number included the second.
    revoke_crossed_containers(&mut state);
    for entry_idx in 0..old_index.entries.len() {
        let old_id = &old_index.entries[entry_idx].session_id;
        if state.matches.contains_key(old_id)
            && let Some(resolution) = state.resolutions.get(old_id).copied()
        {
            resolution.bump(&mut state.stats);
        }
    }
    state.stats.still_ambiguous = state.ambiguous.len();

    // Post-pass: call-graph propagation to resolve remaining ambiguity.
    // The ambiguous map's INSERTION ORDER is decision input (entries
    // entered ambiguity during the run pass in walk order, and a
    // demote/revoke re-park APPENDS at the map's end) — `state.ambiguous`
    // IS that map, so propagation consumes it directly. Reconstructing the
    // order from the old index's entry order instead would
    // re-position every re-parked prior at its index position, mid-map,
    // which changes which entries see whose claims within an iteration.
    if options.enable_propagation && !state.ambiguous.is_empty() {
        let outcome = crate::propagation::propagate(
            &mut state.matches,
            &mut state.ambiguous,
            old_index,
            new_index,
            crate::propagation::PropagationOptions {
                max_iterations: None,
                external_ref_evidence: options.external_ref_evidence.clone(),
            },
        );
        state.stats.propagation_resolved = outcome.resolved;
        state.stats.propagation_by_rung = outcome.by_rung;
        state.stats.still_ambiguous -= outcome.resolved;
    }

    let mut result = MatchResult {
        matches: state.matches,
        ambiguous: state.ambiguous,
        unmatched: state.unmatched,
        demoted_priors: state.demoted_priors,
        resolution_stats: state.stats,
        pair_resolutions: Vec::new(),
        pair_rejections: Vec::new(),
    };

    // Observation rows for the artifact dump: pairs with tiers, rejections
    // by class. Sorted by prior id, so no map iteration order reaches the
    // dump bytes.
    result.pair_resolutions = result
        .matches
        .iter()
        .map(|(prior, fresh)| PairResolution {
            prior: prior.clone(),
            fresh: fresh.clone(),
            tier: state
                .resolutions
                .get(prior)
                .map(|r| r.as_str())
                .unwrap_or("propagation")
                .to_string(),
        })
        .collect();
    result
        .pair_resolutions
        .sort_by(|a, b| ts_cmp(&a.prior, &b.prior));

    let mut ambiguous_rows: Vec<PairRejection> = result
        .ambiguous
        .iter()
        .map(|(prior, candidates)| PairRejection {
            prior: prior.clone(),
            kind: RejectionKind::StillAmbiguous,
            candidates: {
                let mut sorted = candidates.clone();
                sorted.sort_by(|a, b| ts_cmp(a, b));
                Some(sorted)
            },
        })
        .collect();
    ambiguous_rows.sort_by(|a, b| ts_cmp(&a.prior, &b.prior));

    let mut demoted_rows: Vec<PairRejection> = result
        .demoted_priors
        .iter()
        .map(|prior| PairRejection {
            prior: prior.clone(),
            kind: RejectionKind::Demoted,
            candidates: None,
        })
        .collect();
    demoted_rows.sort_by(|a, b| ts_cmp(&a.prior, &b.prior));

    let mut revoked_rows: Vec<PairRejection> = state
        .revoked
        .iter()
        .map(|(prior, _)| PairRejection {
            prior: prior.clone(),
            kind: RejectionKind::Revoked,
            candidates: None,
        })
        .collect();
    revoked_rows.sort_by(|a, b| ts_cmp(&a.prior, &b.prior));

    result.pair_rejections = result
        .unmatched
        .iter()
        .map(|prior| PairRejection {
            prior: prior.clone(),
            kind: RejectionKind::Unmatched,
            candidates: None,
        })
        .chain(ambiguous_rows)
        .chain(demoted_rows)
        .chain(revoked_rows)
        .collect();

    result
}

// ---------------------------------------------------------------------------
// The tail tiers: ordinal and interchangeable pools
// ---------------------------------------------------------------------------

/// Final tie-break for buckets no
/// evidence can crack. Runs AFTER binding alternation and propagation so
/// no genuine evidence is pre-empted. Two rules:
///
/// 1. A function that is its own statement and has a place
///    (`statement_context::place_keys`) is the candidate that stands in the
///    same place ([`pair_by_place`]).
/// 2. A bucket none of whose members has a place: equal unmatched counts,
///    every member carrying identical distinguishing features → pair by
///    source order. A bucket with a placed member is not paired by its
///    order in the bundle: one function gone from one run of look-alikes
///    and one new in another would shift every function between them.
pub fn resolve_ambiguous_by_ordinal(
    match_result: &mut MatchResult,
    old_side: &Side<'_, '_>,
    new_side: &Side<'_, '_>,
) -> usize {
    let mut matched_new: HashSet<String> = match_result.matches.values().cloned().collect();
    let by_place = pair_by_place(match_result, &mut matched_new, old_side, new_side);

    // The hashes of the still-ambiguous priors (a Set — order-free). Sort
    // the keys anyway so no map order reaches the pass.
    let mut old_ids: Vec<&String> = match_result.ambiguous.iter().map(|(k, _)| k).collect();
    old_ids.sort_by(|a, b| ts_cmp(a, b));
    let mut hashes: BTreeSet<String> = BTreeSet::new();
    for old_id in old_ids {
        if let Some(hash) = old_side
            .fingerprint(old_id)
            .map(|fp| fp.structural_hash().to_string())
        {
            hashes.insert(hash);
        }
    }

    let mut resolved = by_place;
    for hash in hashes {
        resolved += ordinal_pair_bucket(&hash, match_result, &matched_new, old_side, new_side);
    }
    match_result
        .pair_resolutions
        .sort_by(|a, b| ts_cmp(&a.prior, &b.prior));
    match_result.resolution_stats.ordinal_resolved += resolved;
    match_result.resolution_stats.still_ambiguous = match_result.ambiguous.len();
    resolved
}

/// Rule 1 of [`resolve_ambiguous_by_ordinal`]: every still-ambiguous
/// prior function with a place takes the candidate of its pool that
/// stands in that place, when no other prior has taken it. A contested
/// (demoted) prior is left alone, as in rule 2.
fn pair_by_place(
    match_result: &mut MatchResult,
    matched_new: &mut HashSet<String>,
    old_side: &Side<'_, '_>,
    new_side: &Side<'_, '_>,
) -> usize {
    let mut old_ids: Vec<String> = match_result
        .ambiguous
        .iter()
        .map(|(k, _)| k.clone())
        .collect();
    old_ids.sort_by(|a, b| ts_cmp(a, b));
    let mut resolved = 0;
    for old_id in old_ids {
        if match_result.demoted_priors.contains(&old_id) {
            continue;
        }
        let Some(place) = old_side.function_place(&old_id) else {
            continue;
        };
        let partner = match_result.ambiguous.get(&old_id).and_then(|pool| {
            let mut there = pool
                .iter()
                .filter(|id| new_side.function_place(id) == Some(place));
            there.next().filter(|_| there.next().is_none()).cloned()
        });
        let Some(new_id) = partner.filter(|id| !matched_new.contains(id)) else {
            continue;
        };
        match_result.matches.insert(old_id.clone(), new_id.clone());
        match_result.ambiguous.remove(&old_id);
        matched_new.insert(new_id.clone());
        match_result.pair_resolutions.push(PairResolution {
            prior: old_id,
            fresh: new_id,
            tier: "ordinal".to_string(),
        });
        resolved += 1;
    }
    resolved
}

/// Pair one bucket by source order when all
/// the ordinal gates hold.
fn ordinal_pair_bucket(
    hash: &str,
    match_result: &mut MatchResult,
    matched_new: &HashSet<String>,
    old_side: &Side<'_, '_>,
    new_side: &Side<'_, '_>,
) -> usize {
    let old_bucket = bucket_session_ids(old_side.index, hash);
    let new_bucket = bucket_session_ids(new_side.index, hash);
    if old_bucket.is_empty() || old_bucket.len() != new_bucket.len() {
        return 0;
    }
    // A member with a place is paired by its place or not at all.
    if old_bucket
        .iter()
        .any(|id| old_side.function_place(id).is_some())
        || new_bucket
            .iter()
            .any(|id| new_side.function_place(id).is_some())
    {
        return 0;
    }
    // Every member must still be undecided on both sides — a partially
    // matched bucket means evidence existed for someone, and ordinal pairing
    // of the remainder would shift against it.
    if old_bucket
        .iter()
        .any(|id| match_result.matches.contains_key(id) || !match_result.ambiguous.contains(id))
    {
        return 0;
    }
    if new_bucket.iter().any(|id| matched_new.contains(id)) {
        return 0;
    }
    // A contested (demoted) prior must not be pair-by-position resolved.
    if old_bucket
        .iter()
        .any(|id| match_result.demoted_priors.contains(id))
    {
        return 0;
    }

    let mut keys: BTreeSet<Option<String>> = BTreeSet::new();
    for id in &old_bucket {
        keys.insert(evidence_key(old_side, id));
    }
    for id in &new_bucket {
        keys.insert(evidence_key(new_side, id));
    }
    if keys.len() != 1 || keys.contains(&None) {
        return 0;
    }

    let mut old_ordered = old_bucket;
    let mut new_ordered = new_bucket;
    old_ordered.sort_by(|a, b| by_session_position(a, b));
    new_ordered.sort_by(|a, b| by_session_position(a, b));
    for (old_id, new_id) in old_ordered.iter().zip(new_ordered.iter()) {
        match_result.matches.insert(old_id.clone(), new_id.clone());
        match_result.ambiguous.remove(old_id);
        match_result.pair_resolutions.push(PairResolution {
            prior: old_id.clone(),
            fresh: new_id.clone(),
            tier: "ordinal".to_string(),
        });
    }
    old_ordered.len()
}

/// A certified interchangeable pool —
/// ambiguous priors sharing one exact candidate set, reciprocal (equal
/// counts, every candidate unmatched), every member on BOTH sides carrying
/// the same non-null evidence key. CERTIFIES who may enter a
/// stable-assignment tier; assigns nothing itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterchangeablePool {
    /// Prior-side ids, session-position order (stable per artifact).
    pub priors: Vec<String>,
    /// Fresh-side candidate ids, session-position order.
    pub candidates: Vec<String>,
    /// The single evidence key every member shares.
    pub evidence_key: String,
}

/// Contested (demoted) priors are
/// propagation's to re-resolve, never a pool's.
pub fn certify_interchangeable_pools(
    match_result: &MatchResult,
    old_side: &Side<'_, '_>,
    new_side: &Side<'_, '_>,
) -> Vec<InterchangeablePool> {
    let matched_new: HashSet<String> = match_result.matches.values().cloned().collect();
    let by_candidates = group_priors_by_candidate_set(&match_result.ambiguous);
    let mut pools: Vec<InterchangeablePool> = Vec::new();
    // Visited sorted by the candidate-set KEY (byte sort for these ASCII
    // ids).
    for (key, priors) in &by_candidates {
        if priors
            .iter()
            .any(|id| match_result.demoted_priors.contains(id))
        {
            continue;
        }
        let candidates: Vec<String> = key.split(',').map(str::to_string).collect();
        if let Some(pool) = certify_one_pool(&candidates, priors, &matched_new, old_side, new_side)
        {
            pools.push(pool);
        }
    }
    pools
}

/// Group ambiguous priors by their
/// sorted candidate-set key. The BTreeMap gives the sorted-key iteration.
fn group_priors_by_candidate_set(ambiguous: &AmbiguousMatches) -> BTreeMap<String, Vec<String>> {
    let mut by_candidates: BTreeMap<String, Vec<String>> = BTreeMap::new();
    // Sort the keys so no map order reaches the grouping (every consumer
    // position-sorts its output).
    let mut rows: Vec<(&String, &Vec<String>)> = ambiguous.iter().collect();
    rows.sort_by(|a, b| ts_cmp(a.0, b.0));
    for (old_id, candidates) in rows {
        let mut sorted = candidates.clone();
        sorted.sort_by(|a, b| ts_cmp(a, b));
        let key = sorted.join(",");
        by_candidates.entry(key).or_default().push(old_id.clone());
    }
    by_candidates
}

/// The certificate gates for one pool; None when
/// any gate fails.
fn certify_one_pool(
    candidates: &[String],
    priors: &[String],
    matched_new: &HashSet<String>,
    old_side: &Side<'_, '_>,
    new_side: &Side<'_, '_>,
) -> Option<InterchangeablePool> {
    if priors.len() != candidates.len() {
        return None;
    }
    if candidates.iter().any(|id| matched_new.contains(id)) {
        return None;
    }
    let mut keys: BTreeSet<Option<String>> = BTreeSet::new();
    for id in priors {
        keys.insert(evidence_key(old_side, id));
    }
    for id in candidates {
        keys.insert(evidence_key(new_side, id));
    }
    if keys.len() != 1 {
        return None;
    }
    let only = keys.into_iter().next().flatten()?;
    let mut priors_sorted = priors.to_vec();
    let mut candidates_sorted = candidates.to_vec();
    priors_sorted.sort_by(|a, b| by_session_position(a, b));
    candidates_sorted.sort_by(|a, b| by_session_position(a, b));
    Some(InterchangeablePool {
        priors: priors_sorted,
        candidates: candidates_sorted,
        evidence_key: only,
    })
}

/// Prior-anchored assignment over
/// certified interchangeable pools. Inside a certified pool any pairing is
/// semantically valid, so the pairing maximizes agreement with
/// ALREADY-MATCHED surroundings. Certification snapshots matched candidates
/// ONCE, but pools can overlap — a candidate claimed by an earlier pool must
/// void every later pool that contains it (a pool losing a candidate has
/// lost its reciprocity certificate — abstain, never assign the remainder).
pub fn assign_interchangeable_pools(
    match_result: &mut MatchResult,
    old_side: &Side<'_, '_>,
    new_side: &Side<'_, '_>,
) -> usize {
    let pools = certify_interchangeable_pools(match_result, old_side, new_side);
    if pools.is_empty() {
        return 0;
    }
    let old_nav = build_anchor_nav(old_side);
    let new_nav = build_anchor_nav(new_side);
    let mut claimed: HashSet<String> = match_result.matches.values().cloned().collect();
    let mut resolved = 0;
    for pool in &pools {
        if pool.candidates.iter().any(|id| claimed.contains(id)) {
            continue;
        }
        resolved += assign_one_pool(pool, match_result, &old_nav, &new_nav);
        claimed.extend(pool.candidates.iter().cloned());
    }
    match_result
        .pair_resolutions
        .sort_by(|a, b| ts_cmp(&a.prior, &b.prior));
    match_result.resolution_stats.interchangeable_resolved += resolved;
    match_result.resolution_stats.still_ambiguous = match_result.ambiguous.len();
    resolved
}

/// Neighbor/caller/callee lookups for anchor-affinity
/// scoring.
#[derive(Debug, Default)]
struct AnchorNav {
    prev: HashMap<String, String>,
    next: HashMap<String, String>,
    callees: HashMap<String, Vec<String>>,
    callers: HashMap<String, Vec<String>>,
    callee_set: HashMap<String, HashSet<String>>,
    caller_set: HashMap<String, HashSet<String>>,
}

/// Ids sorted by session position (stable —
/// ties keep build order), then the internal-callee edges off the function
/// rows (a binding index has none).
fn build_anchor_nav(side: &Side<'_, '_>) -> AnchorNav {
    let mut nav = AnchorNav::default();
    let mut ids: Vec<String> = side
        .index
        .entries
        .iter()
        .map(|e| e.session_id.clone())
        .collect();
    ids.sort_by(|a, b| by_session_position(a, b));
    for i in 0..ids.len() {
        if i > 0 {
            nav.prev.insert(ids[i].clone(), ids[i - 1].clone());
        }
        if i < ids.len() - 1 {
            nav.next.insert(ids[i].clone(), ids[i + 1].clone());
        }
    }
    if side.index.kind == IndexKind::Functions {
        for row in 0..side.index.graph.functions.len() {
            let id = side.index.graph.functions[row].session_id.clone();
            let mut seen: HashSet<String> = HashSet::new();
            for span in &side.index.graph.functions[row].internal_callees {
                let Some(callee_id) = side.index.function_session_of_span(*span) else {
                    continue;
                };
                if !seen.insert(callee_id.to_string()) {
                    continue;
                }
                let callee_id = callee_id.to_string();
                nav.callees
                    .entry(id.clone())
                    .or_default()
                    .push(callee_id.clone());
                nav.callers
                    .entry(callee_id.clone())
                    .or_default()
                    .push(id.clone());
                nav.callee_set
                    .entry(id.clone())
                    .or_default()
                    .insert(callee_id.clone());
                nav.caller_set
                    .entry(callee_id.clone())
                    .or_default()
                    .insert(id.clone());
            }
        }
    }
    nav
}

/// Agreement between a prior member and a fresh
/// candidate through already-matched surroundings — neighbors weight 1,
/// callers/callees weight 2.
fn anchor_affinity(
    prior_id: &str,
    fresh_id: &str,
    matches: &HashMap<String, String>,
    old_nav: &AnchorNav,
    new_nav: &AnchorNav,
) -> i64 {
    let mut score = 0i64;
    let prev_match: Option<&String> = old_nav.prev.get(prior_id).and_then(|id| matches.get(id));
    if prev_match.is_some() && prev_match == new_nav.prev.get(fresh_id) {
        score += 1;
    }
    let next_match: Option<&String> = old_nav.next.get(prior_id).and_then(|id| matches.get(id));
    if next_match.is_some() && next_match == new_nav.next.get(fresh_id) {
        score += 1;
    }
    score += 2 * anchor_hits(
        old_nav.callers.get(prior_id),
        matches,
        new_nav.caller_set.get(fresh_id),
    ) as i64;
    score += 2 * anchor_hits(
        old_nav.callees.get(prior_id),
        matches,
        new_nav.callee_set.get(fresh_id),
    ) as i64;
    score
}

fn anchor_hits(
    prior_side: Option<&Vec<String>>,
    matches: &HashMap<String, String>,
    fresh_side: Option<&HashSet<String>>,
) -> usize {
    let (Some(prior_side), Some(fresh_side)) = (prior_side, fresh_side) else {
        return 0;
    };
    prior_side
        .iter()
        .filter(|id| matches.get(*id).is_some_and(|m| fresh_side.contains(m)))
        .count()
}

/// Greedy max-affinity assignment; deterministic
/// tie-break by paired session order (the certificate returns both sides
/// position-sorted).
fn assign_one_pool(
    pool: &InterchangeablePool,
    match_result: &mut MatchResult,
    old_nav: &AnchorNav,
    new_nav: &AnchorNav,
) -> usize {
    let mut pairs: Vec<(usize, usize, i64)> = Vec::new();
    for pi in 0..pool.priors.len() {
        for fi in 0..pool.candidates.len() {
            pairs.push((
                pi,
                fi,
                anchor_affinity(
                    &pool.priors[pi],
                    &pool.candidates[fi],
                    &match_result.matches,
                    old_nav,
                    new_nav,
                ),
            ));
        }
    }
    // Highest score first, then prior index, then fresh index.
    pairs.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1)));
    let mut used_p: HashSet<usize> = HashSet::new();
    let mut used_f: HashSet<usize> = HashSet::new();
    let mut resolved = 0;
    for (pi, fi, _) in pairs {
        if used_p.contains(&pi) || used_f.contains(&fi) {
            continue;
        }
        used_p.insert(pi);
        used_f.insert(fi);
        let prior = pool.priors[pi].clone();
        let fresh = pool.candidates[fi].clone();
        match_result.matches.insert(prior.clone(), fresh.clone());
        match_result.pair_resolutions.push(PairResolution {
            prior,
            fresh,
            tier: "interchangeable".to_string(),
        });
        match_result.ambiguous.remove(&pool.priors[pi]);
        resolved += 1;
    }
    resolved
}

/// The distinguishing-feature vector of one
/// fingerprint, or None when absent. Every feature the cascade itself
/// distinguishes on, twoHop included — omitting it let two pools narrowed by
/// DIFFERENT two-hop evidence certify as "identical evidence" and overlap
/// (the injectivity hole's enabler). The key's JSON spelling is free (serde
/// sorts map keys): it is compared for EQUALITY within a run and is not
/// frozen as bytes.
fn evidence_key(side: &Side<'_, '_>, id: &str) -> Option<String> {
    let fp = side.fingerprint(id)?;
    let shapes = |shapes: &[CalleeShape]| -> serde_json::Value {
        serde_json::Value::Array(
            shapes
                .iter()
                .map(|s| {
                    json!({
                        "arity": s.arity,
                        "cfgType": s.cfg_type.as_str(),
                        "complexity": s.complexity,
                        "hasExternalCalls": s.has_external_calls,
                    })
                })
                .collect(),
        )
    };
    Some(
        json!([
            fp.member_key(),
            shapes(fp.callee_shapes()),
            shapes(fp.caller_shapes()),
            fp.callee_hashes(),
            fp.two_hop_shapes(),
        ])
        .to_string(),
    )
}

// ---------------------------------------------------------------------------
// The observation helpers
// ---------------------------------------------------------------------------

/// Consumed by the harnesses.
pub fn get_match_stats(result: &MatchResult) -> MatchStats {
    let matched = result.matches.len();
    let ambiguous = result.ambiguous.len();
    let unmatched = result.unmatched.len();
    let total = matched + ambiguous + unmatched;
    let match_rate = if total > 0 {
        matched as f64 / total as f64
    } else {
        0.0
    };
    MatchStats {
        matched,
        ambiguous,
        unmatched,
        total,
        match_rate,
    }
}

/// What [`get_match_stats`] returns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatchStats {
    pub matched: usize,
    pub ambiguous: usize,
    pub unmatched: usize,
    pub total: usize,
    pub match_rate: f64,
}

/// Functions in the new index with no match
/// in the old index — likely added in this version. New-index entry order.
pub fn find_new_functions(
    _old_index: &FingerprintIndex<'_>,
    new_index: &FingerprintIndex<'_>,
    match_result: &MatchResult,
) -> Vec<String> {
    let mut matched_new_ids: HashSet<String> = match_result.matches.values().cloned().collect();
    let ambiguous_candidates: Vec<String> = match_result
        .ambiguous
        .iter()
        .flat_map(|(_, candidates)| candidates.iter().cloned())
        .collect();
    for c in ambiguous_candidates {
        matched_new_ids.insert(c);
    }
    new_index
        .entries
        .iter()
        .filter(|entry| !matched_new_ids.contains(&entry.session_id))
        .map(|entry| entry.session_id.clone())
        .collect()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod cascade_test;
