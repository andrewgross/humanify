//! The `--stats-json` record: the one owner of its shape. Each record
//! derives `Serialize`; the file is serde's pretty JSON (indent 2, no
//! trailing newline), keys in field order.
//!
//! The eval harness reads this file (the run manifest of `eval score` and
//! `eval walk`, the run status and the summary of `eval score`): a field
//! it reads keeps its name and meaning.
//!
//! Absent is not zero: `vendorNaming` is OMITTED when the vendor namer was
//! not asked, `renameClaims` is always written (all-zero included), and
//! `bindingResolutionStats` is always present, `null` when no binding
//! matching ran. Every other `Option` block is omitted when the run did
//! not produce it.

use crate::ordered::OrderedMap;

/// One coverage block's rename counts.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameCounts {
    pub total: u64,
    pub llm: u64,
    pub library_prefix: u64,
    pub fallback: u64,
    pub not_renamed: u64,
    pub nothing_to_rename: u64,
    pub cached: u64,
    pub close_match: u64,
    pub already_named: u64,
    pub failed: u64,
}

/// `RenameCounts & { skippedBySkipList }` — the identifiers row.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentifierCounts {
    pub total: u64,
    pub llm: u64,
    pub library_prefix: u64,
    pub fallback: u64,
    pub not_renamed: u64,
    pub nothing_to_rename: u64,
    pub cached: u64,
    pub close_match: u64,
    pub already_named: u64,
    pub failed: u64,
    pub skipped_by_skip_list: u64,
}

/// The `llm` block of [`CoverageSummary`].
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmCoverage {
    pub total_calls: u64,
    pub retries: u64,
    pub avg_response_time_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
}

/// A count per minted-name family.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MintedFamilies {
    pub class_expr_id: u64,
    pub fn_expr_id: u64,
    pub param: u64,
    pub fn_decl: u64,
    pub var_other: u64,
}

/// The survivors' provenance split: of the minted leftovers the census counts, which have a
/// RECORDED decision behind them — `modelChosen` (a tier deliberately
/// APPLIED the surviving name; carried, protected from re-rolling),
/// `askedKept` (asked, terminal keep), `exhausted` (the retry budget
/// died still-unrenamed — the sweep keeps them targets) — and which
/// have no record at all (`neverAsked`, the real gap class).
/// The tree-walk split is joined by NAME against the
/// run's outcome records (`report::coverage`'s
/// `survivor_provenance_split`), so `neverAsked` is a lower bound
/// there; the in-stage per-binding block (`bindingProvenance`) is
/// exact. The `singleLetters` block is the SINGLE-LETTER SLICE of
/// this split.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvenanceSplit {
    pub total: u64,
    pub model_chosen: u64,
    pub asked_kept: u64,
    pub exhausted: u64,
    pub never_asked: u64,
}

/// The in-stage, PER-BINDING provenance classification
/// (`naming::passes::sweep::classify_bindings`) — the exact half of
/// the meter, computed inside the sweep where binding identity
/// exists: of every eligible, non-carve-out, non-frozen binding,
/// how many were renamed / carried (model-chosen below-floor
/// applies) / asked-and-kept / retry-exhausted / never asked at all.
/// `join` declares how unmarked bindings were classified:
/// `"per-binding"` (the in-era sweep — every class from its own
/// ledger) or `"by-name"` (the deferred sweep's DECLARED
/// approximation — identity does not cross the generate/reconcile
/// text boundary, so its unmarked rows read the by-name join).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BindingProvenance {
    pub join: String,
    pub total: u64,
    pub renamed: u64,
    pub model_chosen: u64,
    pub asked_kept: u64,
    pub exhausted: u64,
    pub never_asked: u64,
}

/// `MintedCensus`, in `summarizeCensus`'s return-literal order.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MintedCensus {
    pub total: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decorated: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_bindings: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_references: Option<Vec<String>>,
    pub by_family: MintedFamilies,
    pub derivable_expr_ids: u64,
    pub zero_ref_expr_ids: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decorated_names: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provenance: Option<ProvenanceSplit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub single_letters: Option<ProvenanceSplit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binding_provenance: Option<BindingProvenance>,
}

/// The `coverage` block: the counts, then `llm`/`elapsedMs`
/// (when metrics exist), then `mintedCensus`.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageSummary {
    pub functions: RenameCounts,
    pub module_bindings: RenameCounts,
    pub identifiers: IdentifierCounts,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub llm: Option<LlmCoverage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minted_census: Option<MintedCensus>,
}

/// The rename rejection reasons — the vocabulary of
/// `TransferStats.rejected`'s keys.
pub const REJECTION_REASONS: [&str; 8] = [
    "invalid-target",
    "no-binding",
    "target-in-scope",
    "target-visible",
    "capture-in-subtree",
    "target-free-name",
    "shadows-child",
    "stale-binding",
];

/// `Partial<Record<RenameRejectionReason, number>>`: keys appear in the
/// order the reasons were FIRST counted during the run (an insertion-order
/// map), each one of [`REJECTION_REASONS`].
pub type RejectionCounts = OrderedMap<u64>;

/// One match tier's prior-name transfer counts.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferStats {
    pub attempted: u64,
    pub applied: u64,
    pub skipped: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rejected: Option<RejectionCounts>,
}

/// The `transferStats` block: one [`TransferStats`] per match tier.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferStatsByTier {
    pub exact_match: TransferStats,
    pub close_match: TransferStats,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statement_twin: Option<TransferStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry: Option<TransferStats>,
}

/// The `privateNames` block: the class-private member namer
/// (`naming::private_members`), per member — kept (not minted), carried
/// from the previous version, derived from the class, named by the model
/// (`asked`, over `askRequests` requests), or numbered by kind.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateNameStats {
    pub members: u64,
    pub kept: u64,
    pub derived: u64,
    pub numbered: u64,
    pub carried: u64,
    pub refused: u64,
    pub asked: u64,
    pub ask_requests: u64,
}

/// The `namingFloor` block.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamingFloorStats {
    pub derived: u64,
    pub undecorated: u64,
    pub swept: u64,
    pub skipped: u64,
}

/// The `closeMatchStats` block.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseMatchStats {
    pub corroborated_by_alignment: u64,
    pub corroborated_by_shingles: u64,
    pub uncorroborated: u64,
}

/// `ResolutionStats.propagationByRung`.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PropagationByRung {
    pub matched_callee: u64,
    pub matched_caller: u64,
    pub scope_parent: u64,
    pub external_refs: u64,
    pub scope_ordinal: u64,
}

/// The `enclosingStmtAbstain` counts of [`ResolutionStats`];
/// `reachedSpanBuckets` is keyed by the span-bucket labels in bucket order.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnclosingStmtAbstain {
    pub no_hash_is_statement: u64,
    pub no_hash_too_long: u64,
    pub no_hash_other: u64,
    pub no_new_holders: u64,
    pub count_mismatch: u64,
    pub partner_filtered: u64,
    pub reached: u64,
    pub resolved_local: u64,
    pub resolved_spanning: u64,
    pub count_mismatch_local: u64,
    pub count_mismatch_spanning: u64,
    pub spanning_parent_agrees: u64,
    pub spanning_parent_disagrees: u64,
    pub spanning_parent_unknown: u64,
    pub reached_span_buckets: OrderedMap<u64>,
}

/// The `resolutionStats` and `bindingResolutionStats` blocks.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolutionStats {
    pub structural_hash_unique: u64,
    pub identity_resolved: u64,
    pub member_key_resolved: u64,
    pub enclosing_statement_resolved: u64,
    pub callee_shapes_resolved: u64,
    pub caller_shapes_resolved: u64,
    pub callee_hashes_resolved: u64,
    pub two_hop_shapes_resolved: u64,
    pub shingle_similarity_resolved: u64,
    pub shingle_unconsultable: u64,
    pub ordinal_resolved: u64,
    pub interchangeable_resolved: u64,
    pub injectivity_demoted: u64,
    pub singleton_rejected: u64,
    pub singleton_unguarded: u64,
    /// Matches refused because the fresh piece is owed to another prior
    /// piece. Written only when it counted something.
    #[serde(skip_serializing_if = "is_zero")]
    pub owed_elsewhere: u64,
    pub still_ambiguous: u64,
    pub unmatched: u64,
    pub propagation_resolved: u64,
    pub propagation_by_rung: PropagationByRung,
    pub crossed_container_revoked: u64,
    pub enclosing_stmt_abstain: EnclosingStmtAbstain,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// The `vendorNaming` block.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VendorNamingStats {
    pub named: u64,
    pub declined: u64,
    pub echoed: u64,
    pub batches_failed: u64,
}

impl VendorNamingStats {
    /// Did the namer receive any request at all?
    pub fn attempted(&self) -> bool {
        self.named + self.declined + self.echoed + self.batches_failed > 0
    }
}

/// `RenameClaimStats.byGuard`.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameClaimGuards {
    pub target_in_scope: u64,
    pub target_visible: u64,
    pub shadows_child: u64,
}

/// The `renameClaims` block.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameClaimStats {
    pub ledger_only_rejections: u64,
    pub by_guard: RenameClaimGuards,
    pub claims_recorded: u64,
}

pub use crate::pipeline::{PipelineSelectionRecord, ToolchainPieceRecord};

/// Which split method the bundle got (`place::method`):
/// `module-markers`, `prior-layout`, `fresh-grouping`, or `not-split`
/// (a bundle layout the split does not read — the named output was
/// written unsplit), the reason, and the module markers' coverage of
/// the app code when it was measured.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitMethodStats {
    pub method: String,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker_coverage: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker_modules: Option<u64>,
    pub threshold: f64,
}

/// The collision-retry counters (`ProcessorReport`'s lane half +
/// `SweepResult`'s re-ask half, summed over the sweeps): counters that
/// exist but nothing could read are a floor nobody can audit
/// (docs/measurement-pitfalls.md, rule 8).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaskStats {
    pub unrecoverable_rejections: u64,
    pub late_rejections: u64,
    pub invalid_suggestion_finishes: u64,
    pub all_failed_windows: u64,
    pub sweep_reasked: u64,
    pub sweep_reask_applied: u64,
    pub sweep_reask_dropped: u64,
    /// The BACKUPS the lanes took after a rejected answer: colliding
    /// answers an all-failed window
    /// cut off before their round-2, handed to the barrier's
    /// disclosed re-ask. ABSENT on earlier scorecards (the `reask`
    /// precedent).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collision_handoffs: Option<u64>,
    /// Answers whose lane round-2 collided again, handed to the
    /// barrier's disclosed re-ask.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lane_end_handoffs: Option<u64>,
    /// Collisions the lane tail repaired with the suffix ladder (the
    /// processor's `remaining` contention events).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ladder_at_lane_end: Option<u64>,
    /// Collisions the barrier repaired with the suffix ladder once its
    /// re-ask budget was spent (the `wave` contention events).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ladder_at_barrier: Option<u64>,
}

/// The wave-era retention gauges (docs/perf-inventory.md, ranked
/// inventory item 1): what the naming waves'
/// `Run` held at era end, per owner, in estimated deep heap bytes —
/// the numbers that split a fresh run's ~58 GB between the candidate
/// owners. Deterministic estimates (a String is its buffer plus its
/// header; container slack is not counted), so run-to-run deltas are
/// real.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveGaugesStats {
    /// Name strings the function contexts'
    /// used-identifier Sets hold at run end (shared layers counted
    /// once).
    pub context_set_names: u64,
    /// The window gauge: the most rendered prompts alive at
    /// once.
    pub peak_live_dispatches: u64,
    /// [`Self::peak_live_dispatches`]' byte total.
    pub peak_live_prompt_bytes: u64,
    /// The stored strategy material: every function pass's retained
    /// context (binding infos, callee signatures, callsites, context
    /// vars, taken-name sets). The SUM of the six `strategy*Bytes`
    /// constituents below (each additive the same `reask` way — absent on
    /// earlier scorecards).
    pub strategy_bytes: u64,
    /// The split of `strategyBytes`: the phase's binding infos.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy_bindings_bytes: Option<u64>,
    /// The split of `strategyBytes`: the taken-name snapshots the
    /// strategies hold, each distinct snapshot counted once by
    /// pointer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy_taken_bytes: Option<u64>,
    /// The split of `strategyBytes`: the callee signature snippets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy_callee_bytes: Option<u64>,
    /// The split of `strategyBytes`: the callsites.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy_callsite_bytes: Option<u64>,
    /// The split of `strategyBytes`: the capped context vars.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy_context_var_bytes: Option<u64>,
    /// The split of `strategyBytes`: the module strategies' batch and
    /// windowed-name lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy_module_bytes: Option<u64>,
    /// The taken sets' `contextSetNames`-style count: name strings the strategies' retained taken
    /// snapshots hold, distinct snapshots counted once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taken_set_names: Option<u64>,
    /// The per-node contexts: binding maps, phase orders, applied-name
    /// records, the nodes' reports.
    pub ctx_bytes: u64,
    /// The used-identifier layers (shared `Arc`s, counted once) plus
    /// every context's own barrier-edit sets and the renamed-name
    /// layers.
    pub used_set_bytes: u64,
    /// The recorded names.
    pub name_record_bytes: u64,
    /// The run's small maps: the winners, the per-functionId round
    /// counter, the module used-names Set, the graph-era tables.
    pub bookkeeping_bytes: u64,
}

/// The prompt guard's counters (`naming::shown`): per
/// prompt site, identifiers ASKED and those the shown code did NOT
/// contain (`*Unshown` — every site windows its subjects by
/// construction, so non-zero is a finding), plus the sweep's
/// refusals (targets never asked because their window lacked them).
/// Counts sum over the run's sweeps.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptGuardStats {
    pub fn_asked: u64,
    pub fn_unshown: u64,
    pub retry_asked: u64,
    pub retry_unshown: u64,
    pub module_asked: u64,
    pub module_unshown: u64,
    pub sweep_asked: u64,
    pub sweep_unshown: u64,
    pub sweep_refused: u64,
    /// The first unshown / refused identifiers, `site:name`.
    pub examples: Vec<String>,
}

/// The `providerErrors` block: LLM calls that failed after every retry, the
/// run's total and per namer. Each one is a hole in the names — the run
/// is fail-soft and still exits 0 — so the eval refuses a card whose
/// run lost any. Counts are CALLS
/// (a batch is one call).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderErrorStats {
    pub total: u64,
    /// The function/identifier waves and the sweeps (`outcome.errors`).
    pub naming: u64,
    /// The module namer (`ModuleNamingReport::failed_calls`).
    pub modules: u64,
    /// The vendor namer (`VendorNamingStats::batches_failed`).
    pub vendor: u64,
    /// The split's file/folder namer (`failed_batches`).
    pub split: u64,
    /// The split's tree reviser (one call per split).
    pub tree_reviser: u64,
}

/// The whole `--stats-json` object. The `reask` and `waveGauges` blocks
/// are nested so the top level stays byte-stable.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvalStats {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage: Option<CoverageSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer_stats: Option<TransferStatsByTier>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prior_version_applied: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prior_version_already_named: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prior_version_bindings_applied: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub naming_floor: Option<NamingFloorStats>,
    /// The `privateNames` block. ALWAYS written on runs from
    /// this writer; ABSENT on every earlier recorded scorecard — the
    /// `reask` precedent, verbatim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private_names: Option<PrivateNameStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub close_match_stats: Option<CloseMatchStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution_stats: Option<ResolutionStats>,
    pub binding_resolution_stats: Option<ResolutionStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor_naming: Option<VendorNamingStats>,
    pub rename_claims: RenameClaimStats,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<PipelineSelectionRecord>,
    /// The `reask` block. ALWAYS written on runs from this writer
    /// (all-zero included); ABSENT on earlier recorded scorecards,
    /// which stay loadable — Option expresses exactly that
    /// absent-is-not-zero state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reask: Option<ReaskStats>,
    /// The `waveGauges` block. ALWAYS written on runs
    /// from this writer (all-zero included); ABSENT on every earlier
    /// recorded scorecard — the `reask` precedent, verbatim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wave_gauges: Option<WaveGaugesStats>,
    /// The `toolchain` block: the plugin pieces the run
    /// used and why each was chosen. ALWAYS written on runs from this
    /// writer; ABSENT on every earlier recorded scorecard — the
    /// `reask` precedent, verbatim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toolchain: Option<Vec<ToolchainPieceRecord>>,
    /// The `promptGuard` block: does each prompt show
    /// what it asks about. ALWAYS written on runs from this writer;
    /// ABSENT on every earlier recorded scorecard — the `reask`
    /// precedent, verbatim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_guard: Option<PromptGuardStats>,
    /// The `splitMethod` block: which split method the
    /// bundle got, from what it contains, and why. Written on `--split`
    /// runs; ABSENT on runs without `--split` and on every earlier
    /// recorded scorecard — the `reask` precedent, verbatim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_method: Option<SplitMethodStats>,
    /// The `providerErrors` block. ALWAYS written on runs
    /// from this writer (all-zero included); ABSENT on every earlier
    /// recorded scorecard — the `reask` precedent, verbatim. Absent is
    /// UNKNOWN to the eval, never zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_errors: Option<ProviderErrorStats>,
    /// The `config` block (config sweep step 4): the run's
    /// whole resolved configuration, the API key redacted — the
    /// CLI's `Config::record`, verbatim. ALWAYS written on runs from
    /// this writer; ABSENT on every earlier recorded scorecard — the
    /// `reask` precedent, verbatim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<serde_json::Value>,
    /// The `libraryMatching` block: what the
    /// library decision came to — `used` (an explicit or stored index),
    /// `built`, `skipped` (no index for the bundle's kind) or `off` —
    /// with the bundle's kind and the index id, so a run that skipped
    /// library names cannot pass for a names run. ALWAYS written on
    /// runs from this writer; ABSENT on every earlier recorded
    /// scorecard — the `reask` precedent, verbatim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library_matching: Option<serde_json::Value>,
    /// The `llmCalls` block: every LLM call's
    /// fate per namer — the call ledger's `outcomes` (answered /
    /// failed / per-identifier answer verdicts; byte-identical with
    /// the model held fixed), `transport` (served / sent / retries by
    /// reason / failures by kind / tokens) and `timing` (latency
    /// percentiles — wall clock). DIAGNOSTICS, never a KPI. ALWAYS
    /// written on runs from this writer; ABSENT on every earlier
    /// recorded scorecard — the `reask` precedent, verbatim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub llm_calls: Option<crate::call_ledger::CallStats>,
    /// The `inputLink` block: how a Bun
    /// code-split input was linked into one program (chunks linked,
    /// eager / lazy, inits, lazy loads, names renamed apart). Written
    /// ONLY when the input was such a layout; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_link: Option<serde_json::Value>,
    /// The `unboundNames` block: every unbound renamer name the run gave
    /// a fixed name, with the evidence, and every one it left, with why.
    /// Written only when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unbound_names: Option<serde_json::Value>,
    /// The `minifiedLeftovers` block: how many identifiers of the output
    /// still wear the minifier's name, by reason (the app text, the vendor
    /// bodies, the unbound names left, the vendor bodies left unformatted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minified_leftovers: Option<serde_json::Value>,
    /// The `initNames` block: the lazy-init wrappers that wear an init
    /// name of the previous tree, by what vouches for it (the init's
    /// unique hash, the module's statements, the name alone), and the
    /// prior init names refused. Written when the run records modules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub init_names: Option<serde_json::Value>,
}

impl EvalStats {
    /// The file bytes: pretty JSON (indent 2), no trailing newline.
    pub fn to_file_text(&self) -> String {
        serde_json::to_string_pretty(self).expect("the stats record serializes")
    }
}
