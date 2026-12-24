//! Validated rename.
//!
//! Every path that renames a binding — prior-version transfers, votes, the
//! LLM, the floor passes — goes through ONE applier with the same legality
//! rules (unguarded transfer paths shipped `let NH` twice and a
//! parameter named `delete`). The rules, in the order they are checked:
//!
//! 1. `stale-binding` — the caller's evidence binding no longer holds the
//!    old name (checked first, only when the caller passes one);
//! 2. `invalid-target` — not a legal ASCII identifier, a reserved word, or
//!    a global builtin;
//! 3. `no-binding` — the old name is not bound in the given scope's map;
//! 4. `target-in-scope` — the new name is already bound there;
//! 5. `target-visible` — an ancestor binding of the new name is referenced
//!    or written inside this scope's block (the 2.1.166 capture);
//! 6. `target-free-name` — the file reads the new name as a global;
//! 7. `shadows-child` — a scope between one of the binding's references and
//!    this scope binds the new name.
//!
//! (`capture-in-subtree` is the shadowing variant's own rule.)
//!
//! ## The overlay
//!
//! oxc's `Scoping` cannot be resealed, so names are NOT written to it. This
//! module owns a private per-binding name OVERLAY plus Babel's per-scope
//! binding maps (current names), and [`RenameState::attempt_validated_rename`]
//! / [`RenameState::attempt_shadowing_rename`] are their only writers.
//! Everything else reads names through [`RenameState::name_of`]. The render
//! (`core::emit`) applies the overlay once, from [`RenameState::finish`].
//!
//! ## One scope table, no eras
//!
//! There is ONE scope table, so every rename is visible to every guard by
//! construction and no claim ledger is needed. `RenameClaimStats` keeps its
//! serialized counter shape, and `ledger_only_rejections` is structurally
//! zero.

use std::collections::{BTreeMap, BTreeSet};

use oxc_semantic::{Semantic, SymbolId};

use crate::modules::soundness::{EvalWithTaint, is_binding_eval_taint_frozen};
use crate::rename::floor::is_below_floor_name;
use crate::rename::name_profile::NameProfile;
use crate::rename::prior_names::{InitNameHold, PriorNameRule};
use crate::trail::{Anchor, Attempt, Outcome, StrategyTrail, Tier, TrailTarget};
use crate::twins::init_pair::InitEvidence;

pub mod scopes;
pub mod target;

#[cfg(test)]
pub(crate) mod test_support;

use scopes::{BScopeId, BabelScopes, BindingId, Site};
use target::is_valid_rename_target;

/// Why a rename was rejected.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum RejectionReason {
    InvalidTarget,
    NoBinding,
    TargetInScope,
    TargetVisible,
    CaptureInSubtree,
    TargetFreeName,
    ShadowsChild,
    StaleBinding,
    /// The binding's own name IS a module export name.
    ExportedName,
    /// The binding is declared inside a names-mode placed module
    /// (library-names plan step 4): library-placed code keeps the
    /// minifier's names as-is, so nothing may rename it.
    LibraryPlaced,
    /// The new name is one the previous run left as the minifier wrote
    /// it ([`crate::rename::prior_names`]): no name to carry.
    PriorLeftover,
    /// The new name is a prior module's init name and nothing of this
    /// wrapper's module says it is that module
    /// ([`crate::rename::prior_names::InitNameHold`]).
    PriorInitName,
    /// The named text refused this very rename: the split file keeps
    /// the binding's name ([`crate::finish::reconcile::Denied`]).
    NamedTextRefused,
}

impl RejectionReason {
    /// The reason code the trail records.
    pub fn as_str(self) -> &'static str {
        match self {
            RejectionReason::InvalidTarget => "invalid-target",
            RejectionReason::NoBinding => "no-binding",
            RejectionReason::TargetInScope => "target-in-scope",
            RejectionReason::TargetVisible => "target-visible",
            RejectionReason::CaptureInSubtree => "capture-in-subtree",
            RejectionReason::TargetFreeName => "target-free-name",
            RejectionReason::ShadowsChild => "shadows-child",
            RejectionReason::StaleBinding => "stale-binding",
            RejectionReason::ExportedName => "exported-name",
            RejectionReason::LibraryPlaced => "library-placed",
            RejectionReason::PriorLeftover => "prior-leftover",
            RejectionReason::PriorInitName => "prior-init-name",
            RejectionReason::NamedTextRefused => "named-text-refused",
        }
    }
}

/// Who holds a name a rename wanted ([`RenameState::name_holder`]), with
/// the holding binding's kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NameHolder {
    /// A binding of the renamed binding's own scope (a sibling).
    SameScope(scopes::BindingKind),
    /// A binding of an enclosing scope.
    Enclosing(scopes::BindingKind),
    /// A binding of an inner scope the renamed binding is read from.
    Inner(scopes::BindingKind),
    /// A free (global) name.
    Global,
}

/// `RenameAttempt`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[must_use]
pub struct RenameAttempt {
    pub applied: bool,
    pub reason: Option<RejectionReason>,
}

impl RenameAttempt {
    fn applied() -> RenameAttempt {
        RenameAttempt {
            applied: true,
            reason: None,
        }
    }

    fn rejected(reason: RejectionReason) -> RenameAttempt {
        RenameAttempt {
            applied: false,
            reason: Some(reason),
        }
    }
}

/// The rename claim counters, in their serialized shape. `claims_recorded` counts
/// applied renames; the ledger-only fields are structurally zero here (one
/// scope table; see the module docs).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize)]
pub struct RenameClaimStats {
    #[serde(rename = "ledgerOnlyRejections")]
    pub ledger_only_rejections: u64,
    #[serde(rename = "byGuard")]
    pub by_guard: ClaimGuards,
    #[serde(rename = "claimsRecorded")]
    pub claims_recorded: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize)]
pub struct ClaimGuards {
    #[serde(rename = "targetInScope")]
    pub target_in_scope: u64,
    #[serde(rename = "targetVisible")]
    pub target_visible: u64,
    #[serde(rename = "shadowsChild")]
    pub shadows_child: u64,
}

/// One applied rename, in apply order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AppliedRename {
    pub binding: BindingId,
    pub old_name: String,
    pub new_name: String,
}

/// A validated rename request: the scope, the old name, the new name and,
/// optionally, the binding the caller expects to hold the old name.
#[derive(Clone, Copy, Debug)]
pub struct RenameRequest<'n> {
    pub scope: BScopeId,
    pub old_name: &'n str,
    pub new_name: &'n str,
    /// The binding the caller's EVIDENCE was collected on; a different
    /// binding under the old name rejects (`stale-binding`).
    pub expected: Option<BindingId>,
}

/// How the applier records an attempt on the trail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrailSpec {
    /// The dominant shape (the owned-pair transfer, the binding cascade, the
    /// LLM apply): when a binding held the old name, record
    /// `{tier, applied|rejected, reason (raw code on rejection), newName}` —
    /// through `record` for a settling tier, `record_post_pass` for a post
    /// pass.
    Standard { tier: Tier, post_pass: bool },
    /// The caller records its own row (a mapped reason, an abstain) through
    /// [`RenameState::record`]. Counted.
    CallerRecords { tier: Tier },
    /// No trail row, for the paths that record elsewhere (uniquify,
    /// identity renames, library prefix → the dump's name records). Counted.
    Untrailed { why: &'static str },
}

impl TrailSpec {
    /// A settling tier's standard row.
    pub fn settling(tier: Tier) -> TrailSpec {
        TrailSpec::Standard {
            tier,
            post_pass: false,
        }
    }

    /// A post pass's standard row.
    pub fn post_pass(tier: Tier) -> TrailSpec {
        TrailSpec::Standard {
            tier,
            post_pass: true,
        }
    }
}

/// The trail-opt-out counters (a tier cannot run untrailed unseen).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrailOptOuts {
    pub caller_records: BTreeMap<Tier, u64>,
    pub untrailed: BTreeMap<&'static str, u64>,
}

/// What a finished rename pass hands on: the names to render, the apply
/// log, and the counters/trail for the next pass or the dump.
pub struct RenameOutcome {
    /// Every renamed oxc symbol with its final name, in symbol order.
    pub symbol_names: Vec<(SymbolId, String)>,
    pub applied: Vec<AppliedRename>,
    pub trail: StrategyTrail,
    pub claims: RenameClaimStats,
    pub opt_outs: TrailOptOuts,
    /// The CURRENT names of bindings whose LLM retry budget died while
    /// they were still unrenamed (the decision ledger's [`Decision::Exhausted`]
    /// rows, minus any a later pass went on to rename). The deferred sweep
    /// joins these BY NAME to keep the identifiers sweep targets — the one
    /// identity that survives the generate/reconcile text boundary.
    pub exhausted_names: Vec<String>,
}

/// One binding's ask-ledger state (the decision ledger: "look up whether
/// we already renamed the item" replaces "does the name look packed").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decision {
    /// The binding was asked this run and settled on a TERMINAL outcome
    /// without a rename (the model declined, answered the same name, or
    /// every suggestion was junk). Do not ask again this run.
    Kept,
    /// The ask happened but the retry budget died while the name was still
    /// unrenamed (a collision no disclosed re-ask could fix). The binding
    /// is NOT properly renamed — it stays a sweep target.
    Exhausted,
}

/// Whether `name` is a class-private member's (`#name`).
pub fn is_private_name(name: &str) -> bool {
    name.starts_with('#')
}

/// Whether `#word` is a legal private name: a legal identifier other than
/// `constructor`. A global's name is legal, since `#crypto` hides nothing.
pub fn is_valid_private_word(word: &str) -> bool {
    word != "constructor" && target::is_valid_identifier(word)
}

/// Whether the binding now called `old_name` may be called `new_name`: a
/// class-private member takes a legal private name, everything else a
/// valid rename target.
fn is_valid_target_for(old_name: &str, new_name: &str) -> bool {
    match (old_name.strip_prefix('#'), new_name.strip_prefix('#')) {
        (Some(_), Some(word)) => is_valid_private_word(word),
        (None, None) => is_valid_rename_target(new_name),
        _ => false,
    }
}

/// The rename state of one parsed text: the Babel scope view, the name
/// overlay, the current scope maps, the carried-names registry, the ask
/// ledger and the trail. The ONLY writer of names.
pub struct RenameState {
    view: BabelScopes,
    anchor: Anchor,
    /// The overlay: per binding, the current name when renamed.
    names: Vec<Option<String>>,
    /// Babel's `scope.bindings`, current names: name → (order, binding).
    maps: Vec<BTreeMap<String, (u64, BindingId)>>,
    /// Per scope: the table's version, bumped by every change to its map
    /// (a rename, a re-crawl) — equal versions mean equal tables.
    versions: Vec<u64>,
    next_version: u64,
    next_order: u64,
    /// The carried names: bindings whose APPLIED name is below the floor.
    carried: BTreeSet<BindingId>,
    /// Bindings declared inside a names-mode placed module (the
    /// library-layout spans): nothing may rename them — not the
    /// prior-version transfer, not the waves, not the reconcile — the
    /// split places the module at the index's vendor path verbatim, and
    /// byte-identity across versions is the mode's whole point. Empty in
    /// every other mode. The lazy-init helper's ONE binding is exempted
    /// by the plumbing pass that owns its mask.
    library_held: BTreeSet<BindingId>,
    /// Bindings that wear a name the library index restored and that are
    /// not held ([`Self::name_library_spans`]).
    library_named: BTreeSet<BindingId>,
    /// The lazy-init wrappers the run's init name hold covers, each with
    /// its module ([`crate::rename::prior_names::InitNameHold`]).
    init_held: BTreeMap<BindingId, usize>,
    /// The decision ledger: per binding, whether an LLM ask settled it
    /// this run. Written by the ask lanes (the waves' `Tier::Llm` rows,
    /// the sweep's `Tier::CoverageSweep` rows — NOT the deterministic
    /// floor/transfer/reconcile rows, whose leftovers the sweep exists to
    /// re-ask). Read by the sweep's target selection.
    decisions: BTreeMap<BindingId, Decision>,
    /// Each symbol's name in the text the run started from, for a state
    /// over a later naming of that text; None for a state over the input
    /// text itself, whose crawl-time names are the input names.
    input_names: Option<Vec<String>>,
    claims: RenameClaimStats,
    applied: Vec<AppliedRename>,
    trail: StrategyTrail,
    opt_outs: TrailOptOuts,
    /// The run's minifier name profile — the carried rule's "below the
    /// floor" is its shape question (`rename::name_profile`). None only
    /// for a [`RenameState::for_replay`] state, which asks no shape question.
    profile: Option<NameProfile>,
}

impl RenameState {
    /// A fresh state over a parsed text, with an armed trail.
    pub fn new(semantic: &Semantic<'_>, anchor: Anchor, profile: NameProfile) -> RenameState {
        RenameState::with_trail(semantic, anchor, StrategyTrail::enabled(), profile)
    }

    /// A state that asks NO name-shape question (toolchain review R24): the
    /// finish's relink (scope lookups only — "is this free reference
    /// shadowed here?") and its bundle carry (a REPLAY of renames already
    /// decided and applied in the split tree). Renames apply under every
    /// guard, with the same trail; the carried-names record — kept only
    /// for the coverage sweep, which never follows a replay — is not kept.
    /// Asking it for a profile ([`RenameState::name_profile`], which every
    /// naming-pass shape question does) is a bug and panics.
    pub fn for_replay(semantic: &Semantic<'_>, anchor: Anchor) -> RenameState {
        RenameState::build(semantic, anchor, StrategyTrail::enabled(), None)
    }

    /// A state that continues an earlier pass's trail (the trail is one
    /// recorder across the naming, reconcile and sweep passes).
    pub fn with_trail(
        semantic: &Semantic<'_>,
        anchor: Anchor,
        trail: StrategyTrail,
        profile: NameProfile,
    ) -> RenameState {
        RenameState::build(semantic, anchor, trail, Some(profile))
    }

    fn build(
        semantic: &Semantic<'_>,
        anchor: Anchor,
        trail: StrategyTrail,
        profile: Option<NameProfile>,
    ) -> RenameState {
        let view = BabelScopes::build(semantic);
        let maps: Vec<BTreeMap<String, (u64, BindingId)>> = view
            .initial_maps
            .iter()
            .map(|entries| {
                entries
                    .iter()
                    .enumerate()
                    .map(|(i, (name, b))| (name.clone(), (i as u64, *b)))
                    .collect()
            })
            .collect();
        let mut maps = maps;
        for (scope, members) in view.private_maps.iter().enumerate() {
            let after = maps[scope].len() as u64;
            for (i, (name, b)) in members.iter().enumerate() {
                maps[scope].insert(name.clone(), (after + i as u64, *b));
            }
        }
        let next_order = maps.iter().map(|m| m.len() as u64).max().unwrap_or(0);
        // A pass that continues a trail holds the wrappers by the names
        // the earlier pass gave them.
        let by_name = &trail.prior_names.inits.by_name;
        let init_held = if by_name.is_empty() {
            BTreeMap::new()
        } else {
            (view.bindings.iter().enumerate())
                .filter_map(|(i, b)| Some((BindingId(i as u32), *by_name.get(&b.name)?)))
                .collect()
        };
        RenameState {
            names: vec![None; view.bindings.len()],
            versions: vec![0; maps.len()],
            next_version: 1,
            view,
            anchor,
            maps,
            next_order,
            carried: BTreeSet::new(),
            library_held: BTreeSet::new(),
            library_named: BTreeSet::new(),
            init_held,
            decisions: BTreeMap::new(),
            input_names: None,
            claims: trail.claims,
            applied: Vec::new(),
            trail,
            opt_outs: TrailOptOuts::default(),
            profile,
        }
    }

    /// The run's minifier name profile, for every shape question asked
    /// against this state's names.
    pub fn name_profile(&self) -> NameProfile {
        self.profile.expect(
            "a naming pass carries the run's name profile (a replay state asks no shape question)",
        )
    }

    // -- reads ---------------------------------------------------------------

    /// The Babel scope view (scopes, bindings, sites — crawl-time).
    pub fn view(&self) -> &BabelScopes {
        &self.view
    }

    /// A binding's CURRENT name — the one accessor every module reads.
    pub fn name_of(&self, binding: BindingId) -> &str {
        self.names[binding.0 as usize]
            .as_deref()
            .unwrap_or(&self.view.binding(binding).name)
    }

    /// Tell a state over a later naming of the run's text what each
    /// symbol was called in the input (symbol order: a rename changes no
    /// symbol's place).
    pub fn set_input_names(&mut self, names: Vec<String>) {
        self.input_names = Some(names);
    }

    /// The name the binding had in the text the run started from: its
    /// crawl-time name for a state over that text, else the recorded
    /// input name of its symbol. None when this state cannot know (a
    /// later text with no input names told, a binding with no symbol).
    pub fn input_name_of(&self, binding: BindingId) -> Option<&str> {
        let b = self.view.binding(binding);
        match &self.input_names {
            Some(names) => names.get(b.symbol?.index()).map(String::as_str),
            None => (self.anchor == Anchor::Fresh).then_some(b.name.as_str()),
        }
    }

    /// The current name of the binding an oxc symbol declares.
    pub fn name_of_symbol(&self, symbol: SymbolId) -> Option<&str> {
        self.view.binding_of_symbol(symbol).map(|b| self.name_of(b))
    }

    /// `scope.bindings[name]` (current names).
    pub fn binding_in(&self, scope: BScopeId, name: &str) -> Option<BindingId> {
        self.maps[scope.0 as usize].get(name).map(|&(_, b)| b)
    }

    /// `Object.entries(scope.bindings)` — current names in Babel's map
    /// order (registration order; a rename moves the name to the end).
    pub fn bindings_in(&self, scope: BScopeId) -> Vec<(String, BindingId)> {
        self.entries_in(scope, false)
    }

    /// The class-private members `scope` declares, under their current
    /// names (`#name`), in the order [`RenameState::bindings_in`] gives
    /// variables. Empty for a scope that is not a class.
    pub fn private_members_in(&self, scope: BScopeId) -> Vec<(String, BindingId)> {
        self.entries_in(scope, true)
    }

    /// One scope's entries of one namespace: the class-private members or
    /// everything else.
    fn entries_in(&self, scope: BScopeId, private: bool) -> Vec<(String, BindingId)> {
        let mut entries: Vec<(u64, &String, BindingId)> = self.maps[scope.0 as usize]
            .iter()
            .filter(|(n, _)| is_private_name(n) == private)
            .map(|(n, &(o, b))| (o, n, b))
            .collect();
        entries.sort();
        entries
            .into_iter()
            .map(|(_, n, b)| (n.clone(), b))
            .collect()
    }

    /// The CURRENT names of the bindings `scope` holds that were RENAMED
    /// earlier in this run (the transfer, the waves — any applied rename),
    /// in registration order: the names a same-scope ask must avoid. The
    /// one owner of "what is named in this scope" — an ask's avoid-list
    /// reads it (naming/waves/processor.rs) so a TAKEN name is never
    /// dropped as eligible-and-about-to-be-renamed.
    pub fn renamed_names_in(&self, scope: BScopeId) -> Vec<String> {
        let mut entries: Vec<(u64, &String)> = self.maps[scope.0 as usize]
            .iter()
            .filter(|&(n, &(_, b))| !is_private_name(n) && self.names[b.0 as usize].is_some())
            .map(|(n, &(o, _))| (o, n))
            .collect();
        entries.sort();
        entries.into_iter().map(|(_, n)| n.clone()).collect()
    }

    /// The version of `scope`'s table: unchanged between two reads exactly
    /// when [`RenameState::bindings_in`] reads the same entries — what a
    /// cached snapshot of the table keys on.
    pub fn table_version(&self, scope: BScopeId) -> u64 {
        self.versions[scope.0 as usize]
    }

    fn bump_version(&mut self, scope: usize) {
        self.versions[scope] = self.next_version;
        self.next_version += 1;
    }

    /// A Babel RE-CRAWL of the scopes `recrawled` selects: each scope's
    /// table goes back to registration (AST) order under the CURRENT names
    /// — the order a freshly crawled Scope object's `Object.keys` shows.
    /// The naming waves read the selected scopes in that order, so every
    /// rename made before the re-crawl (the transfer stage's) no longer sits
    /// at the end of those tables; renames after it move names to the end
    /// again.
    pub fn recrawl_order(&mut self, recrawled: impl Fn(BScopeId) -> bool) {
        let scopes: Vec<BScopeId> = (0..self.view.initial_maps.len())
            .map(|i| BScopeId(i as u32))
            .filter(|&s| recrawled(s))
            .collect();
        self.recrawl_scopes(&scopes);
    }

    /// [`RenameState::recrawl_order`] over an explicit scope list.
    pub fn recrawl_scopes(&mut self, scopes: &[BScopeId]) {
        for &sid in scopes {
            let i = sid.0 as usize;
            self.bump_version(i);
            let entries = &self.view.initial_maps[i];
            let map = &mut self.maps[i];
            for (order, (_, b)) in entries.iter().enumerate() {
                let current = self.names[b.0 as usize]
                    .as_deref()
                    .unwrap_or(&self.view.bindings[b.0 as usize].name);
                if let Some(slot) = map.get_mut(current)
                    && slot.1 == *b
                {
                    slot.0 = order as u64;
                }
            }
        }
    }

    /// `scope.getBinding(name)` over the current maps.
    pub fn get_binding(&self, scope: BScopeId, name: &str) -> Option<BindingId> {
        scopes::resolve_in(
            &self.view.scopes,
            name,
            scope,
            |sid, n| self.binding_in(sid, n),
            |b| self.view.binding(b).kind,
        )
    }

    /// `binding.scope` — the scope a binding was registered in.
    pub fn scope_of_binding(&self, binding: BindingId) -> BScopeId {
        self.view.binding(binding).owner
    }

    /// The trail target of a binding in this state's text.
    pub fn trail_target(&self, binding: BindingId) -> TrailTarget {
        TrailTarget {
            anchor: self.anchor,
            decl_span: self.view.binding(binding).id_span,
        }
    }

    pub fn trail(&self) -> &StrategyTrail {
        &self.trail
    }

    /// Every applied rename so far, in apply order.
    pub fn applied(&self) -> &[AppliedRename] {
        &self.applied
    }

    pub fn claim_stats(&self) -> RenameClaimStats {
        self.claims
    }

    /// `carriedNames.isCarried`.
    pub fn is_carried(&self, binding: BindingId) -> bool {
        self.carried.contains(&binding)
    }

    /// `carriedNames.recordedCount`.
    pub fn carried_count(&self) -> usize {
        self.carried.len()
    }

    /// `carriedNames.record` — for tiers that settle a below-floor name
    /// WITHOUT a rename (the binding cascade's same-name settle).
    pub fn record_carried(&mut self, binding: BindingId) {
        self.carried.insert(binding);
    }

    /// Library-hold a binding: declared inside a names-mode placed
    /// module, never renamable ([`RenameState::library_held`]). Marked
    /// once per state, from the naming run's library layout, BEFORE any
    /// transfer or wave runs.
    pub fn mark_library_held(&mut self, binding: BindingId) {
        self.library_held.insert(binding);
    }

    /// Hold every binding whose declaring identifier lies inside one of
    /// `spans` (the placed library modules, in this text's coordinates).
    pub fn hold_library_spans(&mut self, spans: &[(u32, u32)]) {
        if spans.is_empty() {
            return;
        }
        let library = Coverage::of(spans);
        let held: Vec<BindingId> = self
            .view()
            .bindings
            .iter()
            .enumerate()
            .filter(|(_, binding)| library.holds(binding.id_span.start, binding.id_span.end))
            .map(|(i, _)| BindingId(i as u32))
            .collect();
        self.library_held.extend(held);
    }

    /// The plumbing pass's ONE exemption: it owns the lazy-init helper's
    /// mask (`__esm`), applied module-wide over whatever name anything
    /// else chose — the one rename inside a placed module that must run.
    pub fn release_library_hold(&mut self, binding: BindingId) {
        self.library_held.remove(&binding);
    }

    /// Whether `binding` is library-held ([`RenameState::library_held`]):
    /// the sweep's target selection reads this to never ask about
    /// library-placed code.
    pub fn is_library_held(&self, binding: BindingId) -> bool {
        self.library_held.contains(&binding)
    }

    /// Note the bindings declared at `spans` (sorted, this text's
    /// coordinates) as wearing a name the library index restored without
    /// holding them: no rename is refused them.
    pub fn name_library_spans(&mut self, spans: &[(u32, u32)]) {
        if spans.is_empty() {
            return;
        }
        let named = (self.view.bindings.iter().enumerate())
            .filter(|(_, b)| {
                spans
                    .binary_search(&(b.id_span.start, b.id_span.end))
                    .is_ok()
            })
            .map(|(i, _)| BindingId(i as u32));
        self.library_named.extend(named);
    }

    /// The same note for a later naming of the text, each binding by the
    /// place of its symbol ([`Self::library_named_symbols`]).
    pub fn name_library_symbols(&mut self, symbols: &BTreeSet<u32>) {
        if symbols.is_empty() {
            return;
        }
        let named = (self.view.bindings.iter().enumerate())
            .filter(|(_, b)| {
                b.symbol
                    .is_some_and(|s| symbols.contains(&(s.index() as u32)))
            })
            .map(|(i, _)| BindingId(i as u32));
        self.library_named.extend(named);
    }

    /// Whether the binding wears a name the library index restored: one
    /// the run holds, or one noted by [`Self::name_library_spans`].
    pub fn is_library_named(&self, binding: BindingId) -> bool {
        self.library_held.contains(&binding) || self.library_named.contains(&binding)
    }

    /// The bindings that wear a name the library index restored, each by
    /// the place of its symbol in the program: the one identity a binding
    /// keeps in every naming of the text.
    pub fn library_named_symbols(&self) -> BTreeSet<u32> {
        (self.library_held.iter())
            .chain(&self.library_named)
            .filter_map(|&b| self.view.binding(b).symbol)
            .map(|s| s.index() as u32)
            .collect()
    }

    // -- the decision ledger --------------------------------------------------

    /// Whether an LLM ask settled this binding this run on a terminal
    /// keep (declined / same-name / junk). The sweep's target selection
    /// reads this: a decided binding is never re-asked.
    pub fn is_decided(&self, binding: BindingId) -> bool {
        self.decisions.get(&binding) == Some(&Decision::Kept)
    }

    /// Whether this binding's LLM retry budget died while it was still
    /// unrenamed — it is NOT properly renamed and STAYS a sweep target.
    pub fn is_exhausted(&self, binding: BindingId) -> bool {
        self.decisions.get(&binding) == Some(&Decision::Exhausted)
    }

    /// The ledger's rows (binding, decision) — the meter's read.
    pub fn decisions(&self) -> impl Iterator<Item = (BindingId, Decision)> + '_ {
        self.decisions.iter().map(|(b, d)| (*b, *d))
    }

    /// The CURRENT names of the retry-exhausted still-unrenamed bindings.
    /// The one cross-text hand-off the ledger has: the deferred sweep
    /// joins these BY NAME to keep the identifiers targets, and the
    /// coverage meter's survivor split reads them as the `exhausted`
    /// class.
    pub fn exhausted_names(&self) -> Vec<String> {
        self.decisions
            .iter()
            .filter(|(b, d)| **d == Decision::Exhausted && !self.is_renamed(**b))
            .map(|(b, _)| self.name_of(*b).to_string())
            .collect()
    }

    /// The retry-budget give-up (the wave barrier's and the sweep's
    /// shared last resort): overrides an ask mark so the identifier
    /// remains targetable.
    pub fn mark_exhausted(&mut self, binding: BindingId) {
        self.decisions.insert(binding, Decision::Exhausted);
    }

    /// The wave barrier's identity bookkeeping: an identifier the lane
    /// ASKED about and kept (the model answered the same name, nothing
    /// could be applied): a terminal keep, recorded without a trail row.
    pub fn mark_asked(&mut self, binding: BindingId) {
        if self.decisions.get(&binding) != Some(&Decision::Exhausted) {
            self.decisions.insert(binding, Decision::Kept);
        }
    }

    /// Whether any tier APPLIED a rename to this binding this run, or it
    /// is carried (a deliberately applied below-floor name). "Already
    /// renamed" is the ledger's first half; the sweep never re-targets a
    /// renamed binding.
    pub fn is_renamed(&self, binding: BindingId) -> bool {
        self.applied.iter().any(|r| r.binding == binding) || self.carried.contains(&binding)
    }

    pub fn applied_renames(&self) -> &[AppliedRename] {
        &self.applied
    }

    pub fn opt_outs(&self) -> &TrailOptOuts {
        &self.opt_outs
    }

    // -- export involvement --------------------------------------------------

    /// `isExportInvolved`: the binding's path sits under an export
    /// declaration, or one of its reference paths is an export specifier's
    /// local.
    pub fn is_export_involved(&self, binding: BindingId) -> bool {
        let b = self.view.binding(binding);
        b.export_ancestor.is_some() || b.specifier_referenced
    }

    /// `isExportDeclarationId`.
    pub fn is_export_declaration_id(&self, binding: BindingId) -> bool {
        self.view.binding(binding).export_declaration_id
    }

    // -- soundness (the rename freeze's consumer) ------------------------------

    /// `isBindingEvalTaintFrozen`: renaming the binding is unsound because
    /// it is visible at a `with` / direct-`eval` site — the binding's
    /// scope's function parent is tainted, or it is module-level and any
    /// site exists.
    pub fn is_eval_taint_frozen(&self, binding: BindingId, taint: &EvalWithTaint) -> bool {
        let owner = self.view.binding(binding).owner;
        let fn_span = self
            .view
            .function_parent(owner)
            .map(|s| self.view.scope(s).span);
        is_binding_eval_taint_frozen(fn_span, taint)
    }

    // -- the rules -------------------------------------------------------------

    /// `getRenameRejection`: the reason a rename must not be applied, or
    /// None when it is safe.
    pub fn get_rename_rejection(
        &self,
        scope: BScopeId,
        old_name: &str,
        new_name: &str,
    ) -> Option<RejectionReason> {
        if !is_valid_target_for(old_name, new_name) {
            return Some(RejectionReason::InvalidTarget);
        }
        let Some(binding) = self.binding_in(scope, old_name) else {
            return Some(RejectionReason::NoBinding);
        };
        // An export name is the module's API: the binding a
        // named export DECLARES keeps its name. Specifier locals and
        // `export default function f` stay renameable — their external name
        // is printed separately and does not change.
        if self.view.binding(binding).exports_own_name {
            return Some(RejectionReason::ExportedName);
        }
        if self.binding_in(scope, new_name).is_some() {
            return Some(RejectionReason::TargetInScope);
        }
        if self.would_capture_outer_reference(scope, new_name) {
            return Some(RejectionReason::TargetVisible);
        }
        // A rename may never bind a previously-free name (review C1).
        if self.view.globals.contains(new_name) {
            return Some(RejectionReason::TargetFreeName);
        }
        if self.would_rename_shadow_in_child_scope(scope, old_name, new_name) {
            return Some(RejectionReason::ShadowsChild);
        }
        None
    }

    /// `wouldRenameShadowInChildScope`: a scope between one of the
    /// binding's reads or writes and `scope` binds `new_name`. The walk
    /// climbs until it meets `scope` (or runs off the root). The binding's
    /// own initialized declarator is a write too: `catch (x) { var err =
    /// e; }` renamed `err` → `x` prints `var x = x`, whose initializer
    /// assigns the catch param, not the hoisted var (the mirror of
    /// the capture guard).
    pub fn would_rename_shadow_in_child_scope(
        &self,
        scope: BScopeId,
        old_name: &str,
        new_name: &str,
    ) -> bool {
        let Some(binding) = self.binding_in(scope, old_name) else {
            return false;
        };
        let b = self.view.binding(binding);
        b.refs
            .iter()
            .chain(&b.violations)
            .map(|site| site.scope)
            .chain(b.initialized_declarator.map(|(_, s)| s))
            .any(|site_scope| self.binds_between(site_scope, scope, new_name))
    }

    /// Some scope from `from` up to (excluding) `stop` binds `name`.
    fn binds_between(&self, from: BScopeId, stop: BScopeId, name: &str) -> bool {
        self.binding_between(from, stop, name).is_some()
    }

    /// The first binding of `name` in a scope from `from` up to
    /// (excluding) `stop`.
    fn binding_between(&self, from: BScopeId, stop: BScopeId, name: &str) -> Option<BindingId> {
        let mut cur = Some(from);
        while let Some(s) = cur.filter(|s| *s != stop) {
            if let Some(b) = self.binding_in(s, name) {
                return Some(b);
            }
            cur = self.view.scope(s).parent;
        }
        None
    }

    /// WHO holds `new_name`, seen from the binding `old_name` of `scope` —
    /// what a collision re-ask discloses: a binding of the
    /// same scope, of an enclosing scope, of an inner scope the binding is
    /// read from (`shadows-child`), or a global. `reason` is the
    /// rejection being explained, when there is one: a `shadows-child`
    /// rejection names the inner binding even where an enclosing scope
    /// also has the name. None when nothing the scopes know holds it (a
    /// name taken only by the run's bookkeeping).
    pub fn name_holder(
        &self,
        scope: BScopeId,
        old_name: &str,
        new_name: &str,
        reason: Option<RejectionReason>,
    ) -> Option<NameHolder> {
        let inner = || {
            let own = self.binding_in(scope, old_name)?;
            let b = self.view.binding(own);
            b.refs
                .iter()
                .chain(&b.violations)
                .find_map(|site| self.binding_between(site.scope, scope, new_name))
                .map(|h| NameHolder::Inner(self.view.binding(h).kind))
        };
        if reason == Some(RejectionReason::ShadowsChild) {
            return inner();
        }
        if let Some(b) = self.binding_in(scope, new_name) {
            return Some(NameHolder::SameScope(self.view.binding(b).kind));
        }
        if let Some(b) = self.resolve_outer_binding(scope, new_name) {
            return Some(NameHolder::Enclosing(self.view.binding(b).kind));
        }
        inner().or_else(|| {
            self.view
                .globals
                .contains(new_name)
                .then_some(NameHolder::Global)
        })
    }

    /// `wouldCaptureOuterReference`: the binding `new_name` resolves to
    /// from an ancestor of `scope` (a raw map walk) has a read or write
    /// inside `scope`'s block — position containment, inclusive.
    fn would_capture_outer_reference(&self, scope: BScopeId, new_name: &str) -> bool {
        let Some(outer) = self.resolve_outer_binding(scope, new_name) else {
            return false;
        };
        let block = self.view.scope(scope).span;
        let b = self.view.binding(outer);
        let inside = |span: oxc_span::Span| span.start >= block.start && span.end <= block.end;
        // The outer binding's OWN initialized `var` declaration inside the
        // block is a write too: Annex B lets a catch body redeclare `var x`,
        // the declaration hoists but its initializer runs in the catch, so a
        // catch param renamed to `x` swallows it.
        b.refs
            .iter()
            .chain(&b.violations)
            .any(|site| inside(site.span))
            || b.initialized_declarator
                .is_some_and(|(span, _)| inside(span))
    }

    /// `resolveOuterBinding`: the first ancestor map holding the name.
    fn resolve_outer_binding(&self, scope: BScopeId, name: &str) -> Option<BindingId> {
        let mut cur = self.view.scope(scope).parent;
        while let Some(s) = cur {
            if let Some(b) = self.binding_in(s, name) {
                return Some(b);
            }
            cur = self.view.scope(s).parent;
        }
        None
    }

    /// `referencesOwnerInside`: a read or write of `owner` whose node sits
    /// strictly inside `block_scope`'s block (the node itself does not
    /// count).
    fn references_owner_inside(&self, owner: BindingId, block_scope: BScopeId) -> bool {
        let scope = self.view.scope(block_scope);
        let b = self.view.binding(owner);
        let inside = |site: &Site| {
            site.node != scope.node
                && site.span.start >= scope.span.start
                && site.span.end <= scope.span.end
        };
        b.refs.iter().chain(&b.violations).any(inside)
    }

    /// Which prior names this state's carrying tiers are refused
    /// ([`crate::rename::prior_names`]). Every later pass state built
    /// from this one's trail refuses the same.
    pub fn set_prior_name_rule(&mut self, rule: std::sync::Arc<PriorNameRule>) {
        self.trail.prior_names.rule = rule;
    }

    /// The renames `(from, to)` this state's carrying tiers are refused
    /// because the named text did not take them
    /// ([`crate::finish::reconcile::Denied`]).
    pub fn refuse_renames(&mut self, denied: std::sync::Arc<BTreeSet<(String, String)>>) {
        self.trail.prior_names.denied = denied;
    }

    /// Which prior init names this state's lazy-init wrappers may carry
    /// ([`InitNameHold`]); the wrappers are found by where the text
    /// declares them. Every later pass state built from this one's trail
    /// holds the same wrappers, by the names this state leaves them.
    pub fn set_init_name_hold(&mut self, hold: std::sync::Arc<InitNameHold>) {
        self.init_held = (self.view.bindings.iter().enumerate())
            .filter_map(|(i, b)| Some((BindingId(i as u32), *hold.by_decl.get(&b.id_span.start)?)))
            .collect();
        self.trail.prior_names.inits = hold;
    }

    /// Record that `module`'s wrapper may carry the prior init name
    /// `name`: evidence the naming stage reads only after the transfer
    /// (`naming::module_names::init_identity::carry_by_own_statements`).
    pub fn allow_init_name(&mut self, module: usize, name: &str, evidence: InitEvidence) {
        let hold = std::sync::Arc::make_mut(&mut self.trail.prior_names.inits);
        if let Some(allowed) = hold.allowed.get_mut(module) {
            allowed.insert(name.to_string(), evidence);
        }
    }

    /// The module whose lazy-init wrapper `binding` is, when the run's
    /// init name hold covers it.
    pub fn init_held_module(&self, binding: BindingId) -> Option<usize> {
        self.init_held.get(&binding).copied()
    }

    // -- the writers -------------------------------------------------------------

    /// `attemptValidatedRename`: validate and apply, recording the attempt
    /// per `spec`. Callers decide what a rejection means (skip the
    /// transfer, fall back to the LLM, try a conflict-free variant, ...).
    pub fn attempt_validated_rename(
        &mut self,
        request: RenameRequest<'_>,
        spec: TrailSpec,
    ) -> RenameAttempt {
        let trail_binding = self.binding_in(request.scope, request.old_name);
        let attempt = match self.prior_name_refusal(request, spec, trail_binding) {
            Some(reason) => RenameAttempt::rejected(reason),
            None => self.validate_and_apply(request, false),
        };
        self.record_standard(spec, trail_binding, request, attempt);
        attempt
    }

    /// Why this attempt may not carry its name from the previous tree, if
    /// it may not: a tier that applies prior names, asking to replace the
    /// binding's name with one the previous run left as the minifier
    /// wrote it, or to give a lazy-init wrapper a prior init name its
    /// module does not vouch for ([`crate::rename::prior_names`]). A
    /// binding that already wears the name is left alone: nothing is
    /// carried there. The refusal is noted for the run's end. The binding
    /// keeps its name and its place in the ask ledger, so the passes that
    /// ask the model see it as not yet named.
    fn prior_name_refusal(
        &mut self,
        request: RenameRequest<'_>,
        spec: TrailSpec,
        binding: Option<BindingId>,
    ) -> Option<RejectionReason> {
        let tier = match spec {
            TrailSpec::Standard { tier, .. } | TrailSpec::CallerRecords { tier } => tier,
            TrailSpec::Untrailed { .. } => return None,
        };
        let binding = binding?;
        if request.old_name == request.new_name || !tier.carries_prior_name() {
            return None;
        }
        let carry = &mut self.trail.prior_names;
        let denied = |pairs: &BTreeSet<(String, String)>| {
            let pair = (request.old_name.to_string(), request.new_name.to_string());
            pairs.contains(&pair)
        };
        if !carry.denied.is_empty() && denied(&carry.denied) {
            return Some(RejectionReason::NamedTextRefused);
        }
        if carry.rule.refuses(request.new_name) {
            carry.refused.note(request.old_name, request.new_name);
            return Some(RejectionReason::PriorLeftover);
        }
        let module = *self.init_held.get(&binding)?;
        if !carry.inits.refuses(module, request.new_name) {
            return None;
        }
        let input_name = self.view.binding(binding).name.clone();
        carry
            .init_refused
            .insert((input_name, request.new_name.to_string()));
        Some(RejectionReason::PriorInitName)
    }

    /// [`Self::attempt_validated_rename`] for the restoration capture's
    /// own answers (`naming::restore`): the ONE writer the library
    /// hold lets through. The hold protects a placed module's names from
    /// every route that GUESSES (the transfer, the waves, the reconcile,
    /// the sweep); restoration names them from the index's own answer —
    /// the thing the hold protects the module FOR — so it applies through
    /// the same validation with the hold's rejection lifted. Every other
    /// guard (capture, collisions, eligibility, exports) applies.
    pub fn attempt_restored_rename(&mut self, request: RenameRequest<'_>) -> RenameAttempt {
        let trail_binding = self.binding_in(request.scope, request.old_name);
        let attempt = self.validate_and_apply(request, true);
        self.record_standard(
            TrailSpec::settling(Tier::Restoration),
            trail_binding,
            request,
            attempt,
        );
        attempt
    }

    fn validate_and_apply(
        &mut self,
        request: RenameRequest<'_>,
        allow_library_held: bool,
    ) -> RenameAttempt {
        let RenameRequest {
            scope,
            old_name,
            new_name,
            expected,
        } = request;
        // The names mode's placed modules stay exactly as the minifier
        // left them (the guard's single choke point: every route —
        // transfer, waves, reconcile, votes — applies through here);
        // the restoration answer is the one writer it lets through.
        if !allow_library_held
            && let Some(binding) = self.binding_in(scope, old_name)
            && self.library_held.contains(&binding)
        {
            return RenameAttempt::rejected(RejectionReason::LibraryPlaced);
        }
        if expected.is_some() && self.binding_in(scope, old_name) != expected {
            return RenameAttempt::rejected(RejectionReason::StaleBinding);
        }
        if let Some(reason) = self.get_rename_rejection(scope, old_name, new_name) {
            return RenameAttempt::rejected(reason);
        }
        let binding = self
            .binding_in(scope, old_name)
            .expect("the no-binding rule passed");
        // The rename updates `scope`'s map; for an export-involved binding
        // it updates the map of the binding's own scope, as Babel's
        // `scope.rename` does. (Babel's renamer also SPLITS an
        // `export var/let/const` — unreachable here: those bindings are
        // export names, refused above.)
        let map_scope = if self.fast_rename_allowed(binding) {
            scope
        } else {
            self.view.binding(binding).owner
        };
        self.rebind(map_scope, old_name, new_name, binding);
        self.post_check(scope, old_name, new_name);
        self.claims.claims_recorded += 1;
        // Provenance rule: a below-floor name deliberately APPLIED is
        // carried — the sweep must not re-roll it this run. A replay state
        // has no profile and no sweep after it: nothing to record.
        if let Some(profile) = self.profile
            && is_below_floor_name(profile, new_name)
            && let Some(carried) = self.binding_in(scope, new_name)
        {
            self.carried.insert(carried);
        }
        self.log_applied(binding, old_name, new_name);
        RenameAttempt::applied()
    }

    /// `attemptShadowingRename`: rename a class/function EXPRESSION's own
    /// id to the name of the outer binding it is assigned to — the
    /// deliberate shadow `X = class X {}` — keeping every other guard and
    /// adding the subtree-capture check. Never falls back to Babel's renamer.
    pub fn attempt_shadowing_rename(
        &mut self,
        inner: BindingId,
        owner: BindingId,
        new_name: &str,
        spec: TrailSpec,
    ) -> RenameAttempt {
        let scope = self.view.binding(inner).owner;
        let old_name = self.name_of(inner).to_string();
        let request = RenameRequest {
            scope,
            old_name: &old_name,
            new_name,
            expected: None,
        };
        let trail_binding = self.binding_in(scope, &old_name);
        let attempt = self.validate_shadowing(owner, request);
        self.record_standard(spec, trail_binding, request, attempt);
        attempt
    }

    fn validate_shadowing(
        &mut self,
        owner: BindingId,
        request: RenameRequest<'_>,
    ) -> RenameAttempt {
        let RenameRequest {
            scope,
            old_name,
            new_name,
            ..
        } = request;
        if !is_valid_rename_target(new_name) {
            return RenameAttempt::rejected(RejectionReason::InvalidTarget);
        }
        let Some(binding) = self
            .binding_in(scope, old_name)
            .filter(|_| self.name_of(owner) == new_name)
        else {
            return RenameAttempt::rejected(RejectionReason::NoBinding);
        };
        if self.view.binding(binding).exports_own_name {
            return RenameAttempt::rejected(RejectionReason::ExportedName);
        }
        if self.binding_in(scope, new_name).is_some() {
            return RenameAttempt::rejected(RejectionReason::TargetInScope);
        }
        if self.references_owner_inside(owner, scope) {
            return RenameAttempt::rejected(RejectionReason::CaptureInSubtree);
        }
        if self.would_rename_shadow_in_child_scope(scope, old_name, new_name) {
            return RenameAttempt::rejected(RejectionReason::ShadowsChild);
        }
        if !self.fast_rename_allowed(binding) {
            // An export-involved inner id is refused.
            return RenameAttempt::rejected(RejectionReason::TargetInScope);
        }
        self.rebind(scope, old_name, new_name, binding);
        self.post_check(scope, old_name, new_name);
        self.claims.claims_recorded += 1;
        self.log_applied(binding, old_name, new_name);
        RenameAttempt::applied()
    }

    /// The in-place rename's gate: not export-involved, or the export
    /// declaration's own id (which renames in place).
    fn fast_rename_allowed(&self, binding: BindingId) -> bool {
        !self.is_export_involved(binding) || self.is_export_declaration_id(binding)
    }

    /// The map update both rename paths make on ONE scope:
    /// `scope.bindings[new] = binding; delete scope.bindings[old]` — the new
    /// key lands at the END of the map order. The overlay takes the new
    /// name. The only callers validated the target first, and the assertion
    /// keeps it that way.
    fn rebind(&mut self, scope: BScopeId, old_name: &str, new_name: &str, binding: BindingId) {
        assert!(
            is_valid_target_for(old_name, new_name),
            "invalid rename target {new_name:?} reached the applier — callers must validate first"
        );
        self.bump_version(scope.0 as usize);
        let map = &mut self.maps[scope.0 as usize];
        map.remove(old_name);
        map.insert(new_name.to_string(), (self.next_order, binding));
        self.next_order += 1;
        self.names[binding.0 as usize] = Some(new_name.to_string());
    }

    /// The post-rename spot check: the binding must now live under the new
    /// name in `scope`, and nothing under the old. A split binding here is
    /// a bug minutes before the output parse gate — fail loud.
    fn post_check(&self, scope: BScopeId, old_name: &str, new_name: &str) {
        let new_present = self.binding_in(scope, new_name).is_some();
        let old_present = self.binding_in(scope, old_name).is_some();
        assert!(
            new_present && !old_present,
            "rename {old_name}→{new_name} left scope bindings inconsistent \
             (new present: {new_present}, old present: {old_present})"
        );
    }

    fn log_applied(&mut self, binding: BindingId, old: &str, new: &str) {
        self.applied.push(AppliedRename {
            binding,
            old_name: old.to_string(),
            new_name: new.to_string(),
        });
    }

    // -- the trail ---------------------------------------------------------------

    fn record_standard(
        &mut self,
        spec: TrailSpec,
        trail_binding: Option<BindingId>,
        request: RenameRequest<'_>,
        attempt: RenameAttempt,
    ) {
        let (tier, post_pass) = match spec {
            TrailSpec::Standard { tier, post_pass } => (tier, post_pass),
            TrailSpec::CallerRecords { tier } => {
                *self.opt_outs.caller_records.entry(tier).or_insert(0) += 1;
                return;
            }
            TrailSpec::Untrailed { why } => {
                *self.opt_outs.untrailed.entry(why).or_insert(0) += 1;
                return;
            }
        };
        let Some(binding) = trail_binding else {
            return;
        };
        let outcome = if attempt.applied {
            Outcome::Applied
        } else {
            Outcome::Rejected
        };
        let mut row = Attempt::new(tier, outcome).proposed(request.new_name);
        if let Some(reason) = attempt.reason {
            row = row.reason(reason.as_str());
        }
        self.record(binding, request.old_name, row, post_pass);
    }

    /// Record a non-rename outcome (a vote, an abstain, a caller-shaped
    /// rejection) for a binding — the trail's only other writer. An
    /// LLM-ASK row (`Tier::Llm`, `Tier::CoverageSweep`) also writes the
    /// decision ledger: the binding was asked, and (unless a retry budget
    /// later overrides it with [`RenameState::mark_exhausted`]) it is not
    /// to be asked again this run. Deterministic rows (floor, transfer,
    /// reconcile, votes) do NOT — the sweep exists to re-ask their
    /// leftovers.
    pub fn record(
        &mut self,
        binding: BindingId,
        old_name: &str,
        attempt: Attempt,
        post_pass: bool,
    ) {
        // The ledger half: an LLM-ask row marks the binding kept, unless a
        // retry budget already exhausted it (that mark is terminal — the
        // identifier stays targetable, later rows cannot flip it back).
        if attempt.outcome != Outcome::Vote
            && matches!(attempt.tier, Tier::Llm | Tier::CoverageSweep)
            && self.decisions.get(&binding) != Some(&Decision::Exhausted)
        {
            self.decisions.insert(binding, Decision::Kept);
        }
        if attempt.outcome == Outcome::Vote
            && let (Some(&module), Some(name)) =
                (self.init_held.get(&binding), &attempt.proposed_name)
        {
            let exact = attempt.tier == Tier::ExactMatch;
            (self.trail.prior_names).note_init_vote(module, name, exact);
        }
        let target = self.trail_target(binding);
        if post_pass {
            self.trail.record_post_pass(target, old_name, attempt);
        } else {
            self.trail.record(target, old_name, attempt);
        }
    }

    /// Hand the pass's results on: the renamed symbols (for the render),
    /// the apply log, the trail and the counters.
    pub fn finish(self) -> RenameOutcome {
        let mut symbol_names: Vec<(SymbolId, String)> = self
            .names
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let symbol = self.view.binding(BindingId(i as u32)).symbol?;
                n.as_ref().map(|n| (symbol, n.clone()))
            })
            .collect();
        symbol_names.sort_by_key(|(s, _)| s.index());
        let exhausted_names = self.exhausted_names();
        let mut trail = self.trail;
        trail.claims = self.claims;
        if !self.init_held.is_empty() {
            let mut hold = InitNameHold::clone(&trail.prior_names.inits);
            hold.by_decl.clear();
            hold.by_name.clear();
            for (&binding, &module) in &self.init_held {
                let name = match &self.names[binding.0 as usize] {
                    Some(name) => name.clone(),
                    None => self.view.binding(binding).name.clone(),
                };
                hold.by_name.entry(name).or_insert(module);
            }
            trail.prior_names.inits = std::sync::Arc::new(hold);
        }
        RenameOutcome {
            symbol_names,
            applied: self.applied,
            trail,
            claims: self.claims,
            opt_outs: self.opt_outs,
            exhausted_names,
        }
    }
}

/// A list of spans, asked whether one of them holds a stretch whole.
struct Coverage {
    /// By start, the furthest end of the spans that start up to there.
    furthest: Vec<(u32, u32)>,
}

impl Coverage {
    fn of(spans: &[(u32, u32)]) -> Coverage {
        let mut furthest = spans.to_vec();
        furthest.sort_unstable();
        let mut reached = 0;
        for (_, end) in &mut furthest {
            reached = reached.max(*end);
            *end = reached;
        }
        Coverage { furthest }
    }

    fn holds(&self, start: u32, end: u32) -> bool {
        let started = self.furthest.partition_point(|&(s, _)| s <= start);
        started > 0 && end <= self.furthest[started - 1].1
    }
}

#[cfg(test)]
mod validated_test;
