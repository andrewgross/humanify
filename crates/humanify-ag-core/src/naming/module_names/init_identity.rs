//! An init's name follows its module: before the module step
//! plans which wrappers to ask, every recorded module that is the same
//! module as one of the prior release's app modules BY CONTENT takes that
//! module's init name.
//!
//! Why: the prior-version transfer names a lazy-init wrapper from the
//! function matcher's pairing of the wrapper's own arrow body, and that
//! body is the module's setup code — init calls and assignments, with
//! every name masked. Neighbouring modules' setup bodies often share one
//! shape, so the transfer can hand a wrapper its NEIGHBOUR's prior name
//! (three unchanged modules rotated their names on one measured hop), and
//! an edited setup body matches nothing, so the module step asks the model
//! for a new name although the module kept its file. Either way every
//! caller's `(0, alias.initX)()` line and the export registration change.
//!
//! The evidence here is the module's whole statement set, the same
//! rename-blind hashes the split's fossil matcher reads
//! ([`crate::place::assign::fossil_match`]): a fresh module and a prior
//! module pair only when each is the other's strictly best match by
//! multiset Jaccard and that score is at least [`CONTENT_PAIR_FLOOR`]. A
//! tie is no pairing (the content cannot tell twins apart). The name
//! always comes from the prior ledger (the prior's own spelling of the
//! wrapper); it is never invented, and nothing but the wrapper's name
//! changes.
//!
//! Precision over recall: a correction whose target name another binding
//! holds is refused, unless that holder is itself being corrected away
//! (the rotation case; a cycle is broken through the wrapper's own
//! minified name). A prior module under `vendor/` never lends its name.
//!
//! The other half is what a wrapper may NOT carry. Before the transfer
//! runs, [`init_name_hold`] lists for every recorded module the prior init
//! names its own statements vouch for
//! ([`crate::twins::init_pair::init_evidence`], the rule the split files a
//! module by). The validated rename refuses a wrapper every other prior
//! init name, whichever tier offers it, so a module that departed does not
//! leave its name to a look-alike: the refused wrapper is asked about by
//! the module step like any new module's. [`census`] counts the wrappers
//! that wear a prior init name by what vouches for them.
//!
//! A module of statements many modules share has no such evidence on any
//! release, so refusing it would ask about it again every time. Two
//! carries name those before the module step plans ([`carry_look_alikes`]):
//! by the modules a barrel starts, and by the place a module stands in
//! ([`by_place`]). A module whose own statements changed is named first by
//! the functions that start it ([`by_callers`]).

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use crate::graph::UnifiedGraph;
use crate::place::ledger::StableSplitLedger;
use crate::rename::prior_names::InitNameHold;
use crate::rename::transfer::lifecycle::Lifecycle;
use crate::rename::validated::scopes::BindingId;
use crate::rename::validated::{RenameRequest, RenameState, TrailSpec};
use crate::trail::Tier;
use crate::twins::fossil::FossilModule;
use crate::twins::init_pair::{InitClaim, InitEvidence, init_evidence};

pub mod by_callers;
pub mod by_place;
pub mod export_tables;
#[cfg(test)]
mod init_identity_test;

/// The lowest multiset Jaccard at which two modules are the same module:
/// the init rule's own floor.
pub const CONTENT_PAIR_FLOOR: f64 = crate::twins::init_pair::SAME_MODULE_FLOOR;

/// A hash held by more modules than this on one side does not nominate
/// candidates (it still counts in every score): a shape that common says
/// nothing about which module is which, and listing its holders for every
/// module is quadratic.
const COMMON_HASH_CAP: usize = 512;

/// The lifecycle reason of a wrapper this step named.
pub const BY_MODULE_IDENTITY: &str = "module-identity";

/// One prior module as this step reads it: its sorted statement hashes,
/// its sorted code ([`FossilModule::code`]), its init's name, and whether
/// it is app code (not under `vendor/`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PriorModuleInit {
    pub hashes: Vec<String>,
    pub code: Vec<String>,
    pub init_name: String,
    pub app: bool,
    /// The file the prior split wrote the module to.
    pub file: String,
    /// The names the module's other statements declared.
    pub declared: Vec<String>,
    /// The init names of the modules its setup body starts, sorted.
    pub loads: Vec<String>,
}

/// What the step did, for the run's record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InitIdentityReport {
    /// Fresh modules paired with a prior app module by content.
    pub paired: usize,
    /// Pairs whose wrapper already wore the prior module's init name.
    pub agreed: usize,
    /// `(wrapper before, wrapper after)` per wrapper this step renamed.
    pub carried: Vec<(String, String)>,
    /// `(wrapper, prior init name, why)` per correction refused.
    pub refused: Vec<(String, String, String)>,
    /// `(wrapper, prior init name)` per unnamed wrapper whose init is the
    /// prior's statement by its unique hash.
    pub by_init_hash: Vec<(String, String)>,
    /// `(wrapper, prior init name)` per unnamed wrapper named after the
    /// prior module its module's statements belonged to by their carried
    /// names.
    pub by_statement_names: Vec<(String, String)>,
    /// `(wrapper, prior init name)` per unnamed wrapper of a module that
    /// declares nothing, named after the prior module that started the
    /// same modules.
    pub by_loads: Vec<(String, String)>,
    /// `(wrapper, prior init name)` per unnamed wrapper named after the
    /// prior module that stood at its module's place.
    pub by_place: Vec<(String, String)>,
    /// `(wrapper, prior init name)` per unnamed wrapper named after the
    /// prior module its matched callers started.
    pub by_callers: Vec<(String, String)>,
    /// `(name before, prior name)` per namespace or wrapper named after
    /// the prior module that had its module's export table.
    pub by_exports: Vec<(String, String)>,
}

/// The prior ledger's modules for this step. Empty for a ledger of
/// another hash era (its hashes are not this run's) or one without
/// modules. A module whose declared names are missing has no init name
/// to lend and is left out.
pub fn prior_module_inits(ledger: &StableSplitLedger) -> Vec<PriorModuleInit> {
    if !ledger.hashes_current() {
        return Vec::new();
    }
    let modules = ledger.fossil_modules.as_deref().unwrap_or(&[]);
    modules
        .iter()
        .filter_map(|m| {
            // The init statement closes the segment, so its name is the
            // last one the module declares.
            let init_name = m.declared.last()?.clone();
            let mut hashes = m.hashes.clone();
            hashes.sort();
            let mut loads: Vec<String> = (m.imports.iter())
                .filter_map(|&k| modules.get(k)?.declared.last().cloned())
                .collect();
            loads.sort();
            Some(PriorModuleInit {
                hashes,
                code: m.code.clone(),
                init_name,
                app: !m.file.starts_with("vendor/"),
                file: m.file.clone(),
                declared: m.declared[..m.declared.len() - 1].to_vec(),
                loads,
            })
        })
        .collect()
}

/// Statement hash to the one file the prior split wrote it to (`None`:
/// several files), as the split reads its prior
/// (`place::assign::fossil::prior_hash_files`). Empty for a ledger of
/// another hash era.
pub fn prior_statement_files(ledger: &StableSplitLedger) -> HashMap<String, Option<String>> {
    if !ledger.hashes_current() {
        return HashMap::new();
    }
    let modules = ledger.fossil_modules.as_deref().unwrap_or(&[]);
    crate::place::assign::fossil::prior_hash_files(Some(ledger), modules)
        .into_iter()
        .map(|(hash, file)| (hash.to_string(), file.map(str::to_string)))
        .collect()
}

/// hash -> the modules holding it, in module order (lookup only).
fn holders<'a>(side: &[&'a [String]]) -> HashMap<&'a str, Vec<usize>> {
    let mut map: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, hashes) in side.iter().enumerate() {
        for h in hashes.iter() {
            let list = map.entry(h.as_str()).or_default();
            if list.last() != Some(&k) {
                list.push(k);
            }
        }
    }
    map
}

/// The strictly best module of `other` for `hashes`, at or above the
/// floor; `None` on a tie or below it.
fn strict_best(
    hashes: &[String],
    other: &[&[String]],
    index: &HashMap<&str, Vec<usize>>,
) -> Option<usize> {
    let mut candidates: Vec<usize> = hashes
        .iter()
        .filter_map(|h| index.get(h.as_str()))
        .filter(|list| list.len() <= COMMON_HASH_CAP)
        .flatten()
        .copied()
        .collect();
    candidates.sort_unstable();
    candidates.dedup();
    let (mut best, mut best_score, mut second) = (None, 0.0f64, 0.0f64);
    for c in candidates {
        let score = crate::similarity::sorted_jaccard(hashes, other[c]);
        if score > best_score {
            second = best_score;
            best = Some(c);
            best_score = score;
        } else if score > second {
            second = score;
        }
    }
    (best_score >= CONTENT_PAIR_FLOOR && best_score > second)
        .then_some(best)
        .flatten()
}

/// Mutual strict-best pairs `(fresh, prior)` by content, fresh order.
/// Each side's lists must be SORTED.
pub fn pair_modules_by_content(fresh: &[&[String]], prior: &[&[String]]) -> Vec<(usize, usize)> {
    let prior_index = holders(prior);
    let fresh_index = holders(fresh);
    (0..fresh.len())
        .filter_map(|f| {
            let p = strict_best(fresh[f], prior, &prior_index)?;
            (strict_best(prior[p], fresh, &fresh_index) == Some(f)).then_some((f, p))
        })
        .collect()
}

/// The prior side of [`init_name_hold`].
pub struct PriorInits<'a> {
    pub modules: &'a [PriorModuleInit],
    /// [`prior_statement_files`].
    pub statement_files: &'a HashMap<String, Option<String>>,
}

/// The prior modules one fresh module is held against: every holder of
/// its init's hash, every module sharing a hash that is not too common,
/// and every module of a file one of its own statements lived in.
fn hold_candidates(
    module: &FossilModule,
    lived_in: &[&str],
    hash_holders: &HashMap<&str, Vec<usize>>,
    code_holders: &HashMap<&str, Vec<usize>>,
    file_modules: &HashMap<&str, Vec<usize>>,
    init_hash: &str,
) -> Vec<usize> {
    let shared = (module.code.iter())
        .filter_map(|h| code_holders.get(h.as_str()))
        .filter(|list| list.len() <= COMMON_HASH_CAP);
    let mut out: Vec<usize> = (hash_holders.get(init_hash).into_iter())
        .chain(shared)
        .chain(lived_in.iter().filter_map(|f| file_modules.get(f)))
        .flatten()
        .copied()
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Which prior init names each recorded module's wrapper may carry: the
/// names of the prior modules it is, by
/// [`crate::twins::init_pair::init_evidence`]. `body_hashes` are the
/// bundle's statement hashes and `decl_starts` each module's wrapper
/// identifier start.
///
/// The split asks the rule about ONE prior module, the one whose init
/// name the wrapper already wears. Here no name is given yet, so point 2
/// (half the statements) is read more narrowly: it counts only for the
/// pair [`pair_modules_by_content`] makes, each module the other's
/// strictly best match. Modules of one shape (`var x;` and an empty setup
/// body) share every statement with each other, and a module of three
/// statements shares two of them with hundreds.
pub fn init_name_hold(
    modules: &[FossilModule],
    body_hashes: &[String],
    decl_starts: &[Option<u32>],
    prior: &PriorInits<'_>,
) -> InitNameHold {
    let mut hold = InitNameHold {
        prior_inits: prior.modules.iter().map(|m| m.init_name.clone()).collect(),
        ..InitNameHold::default()
    };
    if prior.modules.is_empty() {
        return hold;
    }
    let mut fresh_count: HashMap<&str, usize> = HashMap::new();
    for h in body_hashes {
        *fresh_count.entry(h.as_str()).or_default() += 1;
    }
    let mut name_count: HashMap<&str, usize> = HashMap::new();
    let mut file_modules: HashMap<&str, Vec<usize>> = HashMap::new();
    for (j, m) in prior.modules.iter().enumerate() {
        *name_count.entry(m.init_name.as_str()).or_default() += 1;
        file_modules.entry(m.file.as_str()).or_default().push(j);
    }
    let prior_side: Vec<&[String]> = prior.modules.iter().map(|m| m.code.as_slice()).collect();
    let code_holders = holders(&prior_side);
    let statement_side: Vec<&[String]> =
        prior.modules.iter().map(|m| m.hashes.as_slice()).collect();
    let hash_holders = holders(&statement_side);
    // Half the statements say which module this is only when no other
    // module says the same: modules of one shape share every statement.
    let fresh_side: Vec<&[String]> = modules.iter().map(|m| m.code.as_slice()).collect();
    let paired: HashMap<usize, usize> = pair_modules_by_content(&fresh_side, &prior_side)
        .into_iter()
        .collect();
    let mut claims: Vec<Claims> = Vec::with_capacity(modules.len());
    // The prior file of a statement this bundle holds once.
    let home_of = |t: usize| -> Option<&str> {
        let h = body_hashes[t].as_str();
        (fresh_count[h] == 1)
            .then(|| prior.statement_files.get(h)?.as_deref())
            .flatten()
    };
    for (i, module) in modules.iter().enumerate() {
        let s = module.init_index;
        let init_hash = body_hashes[s].as_str();
        let lived_in: Vec<&str> = (module.statements.iter())
            .filter(|&&t| t != s)
            .filter_map(|&t| home_of(t))
            .collect();
        let mut allowed = Claims::new();
        let pair = paired.get(&i).copied();
        for j in hold_candidates(
            module,
            &lived_in,
            &hash_holders,
            &code_holders,
            &file_modules,
            init_hash,
        ) {
            let p = &prior.modules[j];
            // Two prior modules of one init name: the name does not say
            // which module is meant, so their statements are not compared.
            let named_once = name_count[p.init_name.as_str()] == 1;
            let holds_init = |k: &usize| prior.modules[*k].hashes.iter().any(|h| h == init_hash);
            let claim = InitClaim {
                init_is_prior_statement: home_of(s) == Some(p.file.as_str())
                    && (file_modules[p.file.as_str()].iter())
                        .filter(|k| holds_init(k))
                        .count()
                        == 1
                    && holds_init(&j),
                module: &module.code,
                prior_module: (named_once && pair == Some(j)).then_some(p.code.as_slice()),
            };
            if let Some(evidence) = init_evidence(&claim, || lived_in.contains(&p.file.as_str())) {
                allowed.insert(p.init_name.clone(), evidence);
            }
        }
        claims.push(allowed);
        if let Some(start) = decl_starts[i] {
            hold.by_decl.insert(start, i);
        }
    }
    hold.allowed = strongest_claims(claims);
    hold
}

/// One module's claims: prior init name to its evidence.
type Claims = BTreeMap<String, InitEvidence>;

/// Several modules can claim one prior init name, and the transfer would
/// hand it to whichever it reaches first. A claim by a statement of the
/// file stands only when no module claims the name by its init or as the
/// prior module's one match by content.
fn strongest_claims(mut claims: Vec<Claims>) -> Vec<Claims> {
    let named: std::collections::BTreeSet<String> = (claims.iter().flatten())
        .filter(|(_, evidence)| evidence.names_the_module())
        .map(|(name, _)| name.clone())
        .collect();
    for names in &mut claims {
        names.retain(|name, evidence| evidence.names_the_module() || !named.contains(name));
    }
    claims
}

/// The wrappers that wear a prior init name, by what vouches for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InitNameCensus {
    /// The init's hash stands once on both sides.
    pub unique_hash: usize,
    /// The module shares half its statements with the prior module.
    pub same_module: usize,
    /// A statement of the module lived in the prior module's file.
    pub own_statement: usize,
    /// The module declares nothing and starts the modules the prior
    /// module started.
    pub same_loads: usize,
    /// The module stands where the prior module stood, between the same
    /// two modules.
    pub same_place: usize,
    /// The functions that start it started the prior module, and the two
    /// modules share half their statements.
    pub same_callers: usize,
    /// Its module's export table has the keys the prior module's had.
    pub same_exports: usize,
    /// Nothing but the name: `(the wrapper as the input wrote it, the
    /// prior init name, the tier that applied it)`.
    pub name_only: Vec<(String, String, String)>,
}

impl InitNameCensus {
    /// The wrappers whose module's own statements vouch for the name.
    pub fn module_agrees(&self) -> usize {
        self.same_module
            + self.own_statement
            + self.same_loads
            + self.same_place
            + self.same_callers
            + self.same_exports
    }

    fn count(&mut self, evidence: InitEvidence) {
        *match evidence {
            InitEvidence::UniqueHash => &mut self.unique_hash,
            InitEvidence::SameModule => &mut self.same_module,
            InitEvidence::OwnStatement => &mut self.own_statement,
            InitEvidence::SameLoads => &mut self.same_loads,
            InitEvidence::SamePlace => &mut self.same_place,
            InitEvidence::SameCallers => &mut self.same_callers,
            InitEvidence::SameExports => &mut self.same_exports,
        } += 1;
    }
}

/// Count the wrappers of `state` that wear a prior init name.
pub fn census(state: &RenameState, wrappers: &[Option<BindingId>]) -> InitNameCensus {
    let hold = &state.trail().prior_names.inits;
    let mut out = InitNameCensus::default();
    for (module, binding) in wrappers.iter().enumerate() {
        let Some(binding) = *binding else {
            continue;
        };
        let name = state.name_of(binding);
        if !hold.prior_inits.contains(name) {
            continue;
        }
        match hold.evidence(module, name) {
            Some(evidence) => out.count(evidence),
            None => {
                let entry = state.trail().entry(state.trail_target(binding));
                let tier = entry
                    .and_then(|e| e.terminal_by)
                    .map_or("none", |t| t.as_str());
                let input = state.view().binding(binding).name.clone();
                out.name_only
                    .push((input, name.to_string(), tier.to_string()));
            }
        }
    }
    out
}

/// Count the wrappers of the shipped text that wear a prior init name.
/// `hold` knows them by the names the last pass that continued the trail
/// left them (the prior-diff reconcile, the sweep); `moves` are the family
/// permute's, which ran after it. A name-only row is `(the name before
/// those passes ran or "", the prior init name, the pass)`.
pub fn census_of_names(
    hold: &InitNameHold,
    moves: &[crate::naming::passes::family_permute::AppliedMove],
) -> InitNameCensus {
    let mut out = InitNameCensus::default();
    for (name, &module) in &hold.by_name {
        let moved = moves.iter().find(|m| m.from == *name);
        let shipped = moved.map_or(name.as_str(), |m| m.to.as_str());
        if !hold.prior_inits.contains(shipped) {
            continue;
        }
        match hold.evidence(module, shipped) {
            Some(evidence) => out.count(evidence),
            None => {
                let (before, pass) = match moved {
                    Some(m) => (m.from.clone(), "family-permute"),
                    None => (String::new(), "before-the-permute"),
                };
                out.name_only
                    .push((before, shipped.to_string(), pass.to_string()));
            }
        }
    }
    out
}

/// Each top-level binding of the text to its row in the graph.
pub(super) fn wrapper_rows(graph: &UnifiedGraph, state: &RenameState) -> HashMap<BindingId, usize> {
    (graph.module_bindings.iter().enumerate())
        .filter_map(|(row, b)| Some((state.view().binding_of_symbol(b.symbol)?, row)))
        .collect()
}

/// Each prior init name to the one prior module that has it (`None`: two
/// modules have it, and the name does not say which is meant).
fn prior_by_init_name(prior: &[PriorModuleInit]) -> HashMap<&str, Option<usize>> {
    let mut by_name: HashMap<&str, Option<usize>> = HashMap::new();
    for (j, m) in prior.iter().enumerate() {
        (by_name.entry(m.init_name.as_str()))
            .and_modify(|held| *held = None)
            .or_insert(Some(j));
    }
    by_name
}

/// Give each unnamed wrapper of `claims` (module, wrapper) its prior init
/// name on `evidence`, unless another binding holds the name. Returns the
/// `(wrapper before, prior init name)` rows of the ones named.
fn carry_claims(
    state: &mut RenameState,
    binding_state: &mut [Lifecycle],
    claims: Vec<(usize, Correction)>,
    evidence: InitEvidence,
    report: &mut InitIdentityReport,
) -> Vec<(String, String)> {
    let mut named = Vec::new();
    for (module, c) in claims {
        let old = state.name_of(c.binding).to_string();
        let scope = state.scope_of_binding(c.binding);
        if state.binding_in(scope, &c.target).is_some() {
            (report.refused).push((old, c.target, "target-held".to_string()));
            continue;
        }
        state.allow_init_name(module, &c.target, evidence);
        let carried = report.carried.len();
        rename_wrapper(state, binding_state, &c, &old, report);
        if report.carried.len() > carried {
            named.extend(report.carried.pop());
        }
    }
    named
}

/// One wrapper to rename: its binding, graph row and the prior's name.
pub(super) struct Correction {
    pub(super) binding: BindingId,
    pub(super) row: usize,
    pub(super) target: String,
}

/// Name every recorded module's wrapper after the prior module it is by
/// content. `modules` are the era's recorded modules (hashes filled),
/// `wrappers` their wrapper bindings (as [`super::plan_module_naming`]
/// resolves them).
pub fn carry_init_names(
    graph: &UnifiedGraph,
    state: &mut RenameState,
    binding_state: &mut [Lifecycle],
    modules: &[FossilModule],
    wrappers: &[Option<BindingId>],
    prior: &[PriorModuleInit],
) -> InitIdentityReport {
    let mut report = InitIdentityReport::default();
    if prior.is_empty() || modules.is_empty() {
        return report;
    }
    let fresh_side: Vec<&[String]> = modules.iter().map(|m| m.code.as_slice()).collect();
    let prior_side: Vec<&[String]> = prior.iter().map(|m| m.code.as_slice()).collect();
    let row_of = wrapper_rows(graph, state);
    let mut corrections: Vec<Correction> = Vec::new();
    for (f, p) in pair_modules_by_content(&fresh_side, &prior_side) {
        let (Some(binding), true) = (wrappers[f], prior[p].app) else {
            continue;
        };
        let Some(&row) = row_of.get(&binding) else {
            continue;
        };
        report.paired += 1;
        if state.name_of(binding) == prior[p].init_name {
            report.agreed += 1;
            continue;
        }
        // An init that is the prior's statement by its unique hash keeps
        // that statement's name whatever its module became: the split
        // files it there.
        let worn = state.name_of(binding);
        let carry = &state.trail().prior_names;
        // So does an init named by its module's export table: the table
        // tells two modules of one shape apart where half the statements
        // cannot.
        let settled = [InitEvidence::UniqueHash, InitEvidence::SameExports];
        if (carry.inits.evidence(f, worn)).is_some_and(|e| settled.contains(&e)) {
            continue;
        }
        // Two functions matched exactly that start the wrapper under
        // another name outweigh the pairing: small modules pair with a
        // look-alike, and a record can name a module's init otherwise
        // than the text does.
        let votes =
            by_callers::module_votes(&carry.init_votes, &carry.inits, f, &modules[f].code, prior);
        if by_callers::callers_vouch_for_another(votes.as_ref(), &prior[p].init_name) {
            continue;
        }
        corrections.push(Correction {
            binding,
            row,
            target: prior[p].init_name.clone(),
        });
    }
    refuse_taken_targets(state, &mut corrections, &mut report);
    apply_corrections(graph, state, binding_state, corrections, &mut report);
    report
}

/// Drop every correction whose target another binding holds, unless that
/// holder is itself corrected away.
pub(super) fn refuse_taken_targets(
    state: &RenameState,
    corrections: &mut Vec<Correction>,
    report: &mut InitIdentityReport,
) {
    loop {
        let moving: Vec<BindingId> = corrections.iter().map(|c| c.binding).collect();
        let before = corrections.len();
        corrections.retain(|c| {
            let scope = state.scope_of_binding(c.binding);
            let holder = state.binding_in(scope, &c.target);
            let ok = holder.is_none_or(|h| moving.contains(&h));
            if !ok {
                report.refused.push((
                    state.name_of(c.binding).to_string(),
                    c.target.clone(),
                    "target-held".to_string(),
                ));
            }
            ok
        });
        // A refused holder stays where it is, so whoever needed its name
        // is refused on the next round.
        if corrections.len() == before {
            return;
        }
    }
}

/// Apply the corrections: each one whose target is free, repeatedly; a
/// cycle (every remaining target held by another remaining wrapper) is
/// broken by moving one wrapper to its own minified name first.
pub(super) fn apply_corrections(
    graph: &UnifiedGraph,
    state: &mut RenameState,
    binding_state: &mut [Lifecycle],
    mut pending: Vec<Correction>,
    report: &mut InitIdentityReport,
) {
    let mut before_names: HashMap<BindingId, String> = pending
        .iter()
        .map(|c| (c.binding, state.name_of(c.binding).to_string()))
        .collect();
    while !pending.is_empty() {
        let mut progressed = false;
        let mut k = 0;
        while k < pending.len() {
            let c = &pending[k];
            let scope = state.scope_of_binding(c.binding);
            if state.binding_in(scope, &c.target).is_some() {
                k += 1;
                continue;
            }
            let c = pending.remove(k);
            progressed = true;
            let old = before_names
                .remove(&c.binding)
                .unwrap_or_else(|| state.name_of(c.binding).to_string());
            rename_wrapper(state, binding_state, &c, &old, report);
        }
        if !progressed {
            break_one_cycle(graph, state, &mut pending, &mut before_names, report);
        }
    }
}

/// Nothing applied this round: every remaining target is held. When the
/// first remaining wrapper's target is held by another remaining wrapper
/// (a cycle), move it to the minified name it was born with so the chain
/// can run; otherwise (its holder was refused) refuse it, back under the
/// name it had if it was moved.
fn break_one_cycle(
    graph: &UnifiedGraph,
    state: &mut RenameState,
    pending: &mut Vec<Correction>,
    before_names: &mut HashMap<BindingId, String>,
    report: &mut InitIdentityReport,
) {
    let Some(c) = pending.first() else {
        return;
    };
    let scope = state.scope_of_binding(c.binding);
    let holder = state.binding_in(scope, &c.target);
    let current = state.name_of(c.binding).to_string();
    let minified = graph.module_bindings[c.row].name.clone();
    let in_cycle = holder.is_some_and(|h| pending.iter().any(|o| o.binding == h));
    let untrailed = TrailSpec::Untrailed {
        why: "module-identity-cycle",
    };
    if in_cycle && current != minified {
        let request = RenameRequest {
            scope,
            old_name: &current,
            new_name: &minified,
            expected: Some(c.binding),
        };
        if state.attempt_validated_rename(request, untrailed).applied {
            return;
        }
    }
    let c = pending.remove(0);
    let before = before_names.remove(&c.binding).unwrap_or(current.clone());
    if before != current {
        let request = RenameRequest {
            scope,
            old_name: &current,
            new_name: &before,
            expected: Some(c.binding),
        };
        let _restored = state.attempt_validated_rename(request, untrailed);
    }
    report
        .refused
        .push((before, c.target, "target-held".to_string()));
}

/// Rename one wrapper to its prior name and settle its row.
fn rename_wrapper(
    state: &mut RenameState,
    binding_state: &mut [Lifecycle],
    c: &Correction,
    shown_old: &str,
    report: &mut InitIdentityReport,
) {
    let current = state.name_of(c.binding).to_string();
    let pending = binding_state[c.row].is_pending();
    let spec = if pending {
        TrailSpec::settling(Tier::ModuleIdentity)
    } else {
        TrailSpec::post_pass(Tier::ModuleIdentity)
    };
    let request = RenameRequest {
        scope: state.scope_of_binding(c.binding),
        old_name: &current,
        new_name: &c.target,
        expected: Some(c.binding),
    };
    let attempt = state.attempt_validated_rename(request, spec);
    if !attempt.applied {
        let why = attempt.reason.map_or("unknown", |r| r.as_str());
        report
            .refused
            .push((current, c.target.clone(), why.to_string()));
        return;
    }
    if pending {
        binding_state[c.row].mark_skipped(BY_MODULE_IDENTITY, &c.target);
    }
    report
        .carried
        .push((shown_old.to_string(), c.target.clone()));
}

/// What the prior declared at its top level: a name one statement
/// declared, in one file, to that file and the statement's hash. Read
/// from the prior ledger as the split reads it
/// (`place::assign::fossil`: `nameToFiles`, `emitNames` + `emitHashes`).
pub type PriorDeclared = HashMap<String, (String, String)>;

/// [`PriorDeclared`] of a ledger; empty for one of another hash era.
pub fn prior_declared_names(ledger: &StableSplitLedger) -> PriorDeclared {
    if !ledger.hashes_current() {
        return PriorDeclared::new();
    }
    crate::place::assign::fossil::prior_name_hashes(Some(ledger))
        .into_iter()
        .filter_map(|(name, hash)| {
            let [file] = ledger.name_to_files.get(name)?.as_slice() else {
                return None;
            };
            Some((name.to_string(), (file.clone(), hash?.to_string())))
        })
        .collect()
}

/// What [`carry_by_own_statements`] reads.
pub struct OwnStatements<'a> {
    pub modules: &'a [FossilModule],
    pub wrappers: &'a [Option<BindingId>],
    /// The bundle's statements and their hashes.
    pub body: &'a [Value],
    pub hashes: &'a [String],
    pub occ: &'a crate::naming::waves::render::Occurrences,
    pub prior: &'a [PriorModuleInit],
    pub declared: &'a PriorDeclared,
}

/// The bindings each statement declares, and how many statements declare
/// each name as the transfer left it.
struct Declared {
    by_statement: Vec<Vec<BindingId>>,
    count: HashMap<String, usize>,
}

impl Declared {
    fn of(input: &OwnStatements<'_>, state: &RenameState) -> Declared {
        let by_statement: Vec<Vec<BindingId>> = (input.body.iter())
            .map(|stmt| {
                crate::twins::fossil::declared_idents(stmt)
                    .into_iter()
                    .filter_map(|id| input.occ.binding_at(crate::ingest::node_span(id)?.0))
                    .collect()
            })
            .collect();
        let mut count: HashMap<String, usize> = HashMap::new();
        for &b in by_statement.iter().flatten() {
            *count.entry(state.name_of(b).to_string()).or_default() += 1;
        }
        Declared {
            by_statement,
            count,
        }
    }
}

/// The prior module statement `t` belonged to by the names it declares. A
/// name counts when the transfer carried it, this bundle declares it once
/// and one prior statement declared it, in one prior module; not when
/// that prior statement is still in this bundle as another statement (the
/// name then sits on new code). The names that count agree on the module,
/// or the statement belonged to none. The split reads a statement's names
/// the same way for its FILE, and asks every declared name to count; a
/// module is asked for here because the split may have written a module's
/// statements to several files, and a `var a, b, c;` that gained a
/// variable still belonged where `a` was declared.
fn module_by_names(
    t: usize,
    input: &OwnStatements<'_>,
    state: &RenameState,
    declared: &Declared,
    facts: &PriorFacts<'_>,
) -> Option<usize> {
    let mut home: Option<usize> = None;
    for &b in &declared.by_statement[t] {
        let name = state.name_of(b);
        let (Some(&Some(module)), Some((_, prior_hash))) =
            (facts.module_of_name.get(name), input.declared.get(name))
        else {
            continue;
        };
        if declared.count[name] != 1 || !state.is_renamed(b) {
            continue;
        }
        if *prior_hash != input.hashes[t] && facts.fresh_hashes.contains(prior_hash.as_str()) {
            continue;
        }
        if home.is_some_and(|h| h != module) {
            return None;
        }
        home = Some(module);
    }
    home
}

/// What the name evidence reads of the prior and of this bundle.
struct PriorFacts<'a> {
    /// A declared name to the one prior module that declared it (`None`:
    /// several did).
    module_of_name: HashMap<&'a str, Option<usize>>,
    /// How many prior modules have each init name.
    init_count: HashMap<&'a str, usize>,
    /// Every statement hash of this bundle.
    fresh_hashes: std::collections::HashSet<&'a str>,
}

impl<'a> PriorFacts<'a> {
    fn of(input: &OwnStatements<'a>) -> PriorFacts<'a> {
        let mut module_of_name: HashMap<&str, Option<usize>> = HashMap::new();
        let mut init_count: HashMap<&str, usize> = HashMap::new();
        for (j, m) in input.prior.iter().enumerate() {
            *init_count.entry(m.init_name.as_str()).or_default() += 1;
            for name in &m.declared {
                (module_of_name.entry(name.as_str()))
                    .and_modify(|held| *held = held.filter(|&k| k == j))
                    .or_insert(Some(j));
            }
        }
        PriorFacts {
            module_of_name,
            init_count,
            fresh_hashes: input.hashes.iter().map(String::as_str).collect(),
        }
    }
}

/// The prior module most statements voted for, among those `usable`
/// accepts; a tie is none.
pub(super) fn top_vote(
    votes: &BTreeMap<usize, usize>,
    usable: impl Fn(usize) -> bool,
) -> Option<(usize, usize)> {
    let usable: Vec<(usize, usize)> = (votes.iter())
        .filter(|(p, _)| usable(**p))
        .map(|(&p, &n)| (p, n))
        .collect();
    let &(prior, n) = usable.iter().max_by_key(|(_, n)| *n)?;
    (usable.iter().filter(|(_, v)| *v == n).count() == 1).then_some((prior, n))
}

/// One unnamed wrapper's claim to a prior init name.
struct NameClaim {
    module: usize,
    target: String,
    evidence: InitEvidence,
    /// Statements of the module that belonged to the prior module.
    statements: usize,
}

/// The prior init name the statements of `module` vouch for by their
/// carried names: the init of the prior module most of them belonged to
/// (a tie is no claim), when they are two or more, or half the module's
/// statements that declare a name.
fn claim_by_names(
    module: usize,
    input: &OwnStatements<'_>,
    declared: &Declared,
    facts: &PriorFacts<'_>,
    module_of: impl Fn(usize) -> Option<usize>,
    usable: impl Fn(&str) -> bool,
) -> Option<NameClaim> {
    let m = &input.modules[module];
    let mut votes: BTreeMap<usize, usize> = BTreeMap::new();
    let mut declaring = 0;
    for &t in m.statements.iter().filter(|&&t| t != m.init_index) {
        declaring += usize::from(!declared.by_statement[t].is_empty());
        if let Some(prior) = module_of(t) {
            *votes.entry(prior).or_default() += 1;
        }
    }
    let (prior, statements) = top_vote(&votes, |p| usable(&input.prior[p].init_name))?;
    // One statement alone can be a look-alike the function matcher
    // paired: it vouches only for a module it is half of.
    if statements < 2 && statements * 2 < declaring {
        return None;
    }
    let target = &input.prior[prior].init_name;
    (facts.init_count[target.as_str()] == 1).then(|| NameClaim {
        module,
        target: target.clone(),
        evidence: InitEvidence::OwnStatement,
        statements,
    })
}

/// Name the wrappers the transfer and the content pairing left unnamed
/// and that the init rule still vouches for, before the module step asks
/// about them:
///
/// - an init whose hash stands once on both sides takes the prior
///   statement's name;
/// - a module whose other statements belonged to one prior module BY THE
///   NAMES they carried takes that module's init name. This is point 3 of
///   the rule ([`crate::twins::init_pair`]) read after the transfer: a
///   small module whose one function was edited shares no statement hash
///   with its prior self, but the function kept its name. A prior module
///   lends its init name this way only to the module with most statements
///   from it, only for two such statements or half the module's declaring
///   statements, and not when another module claims the name by its init
///   or as the prior module's one match by content, and not when matched
///   functions start the module and none of them votes that name
///   ([`by_callers::callers_say_otherwise`]).
pub fn carry_by_own_statements(
    graph: &UnifiedGraph,
    state: &mut RenameState,
    binding_state: &mut [Lifecycle],
    input: &OwnStatements<'_>,
    report: &mut InitIdentityReport,
) {
    let hold = state.trail().prior_names.inits.clone();
    if hold.is_empty() {
        return;
    }
    let row_of = wrapper_rows(graph, state);
    let declared = Declared::of(input, state);
    let facts = PriorFacts::of(input);
    let module_of = |t: usize| module_by_names(t, input, state, &declared, &facts);
    let named: std::collections::BTreeSet<&str> = (hold.allowed.iter().flatten())
        .filter(|(_, evidence)| evidence.names_the_module())
        .map(|(name, _)| name.as_str())
        .collect();
    let votes = state.trail().prior_names.init_votes.clone();
    let mut claims: Vec<NameClaim> = Vec::new();
    for module in 0..input.modules.len() {
        let pending = (input.wrappers[module])
            .and_then(|b| row_of.get(&b))
            .is_some_and(|&row| binding_state[row].is_pending());
        if !pending {
            continue;
        }
        let by_hash = (hold.allowed[module].iter())
            .find(|(_, evidence)| **evidence == InitEvidence::UniqueHash);
        let claim = match by_hash {
            Some((target, &evidence)) => Some(NameClaim {
                module,
                target: target.clone(),
                evidence,
                statements: 0,
            }),
            // A name the statements kept can be a look-alike's; the
            // functions that start the module are asked too.
            None => {
                let code = &input.modules[module].code;
                let votes = by_callers::module_votes(&votes, &hold, module, code, input.prior);
                // A prior module whose name another module holds or wears
                // continues there; the next one by votes may lend its own.
                let wrapper = input.wrappers[module];
                let usable = |name: &str| {
                    !named.contains(name)
                        && wrapper.is_none_or(|b| {
                            let holder = state.binding_in(state.scope_of_binding(b), name);
                            holder.is_none_or(|h| h == b)
                        })
                };
                claim_by_names(module, input, &declared, &facts, module_of, usable)
                    .filter(|c| !by_callers::callers_say_otherwise(votes.as_ref(), &c.target))
            }
        };
        claims.extend(claim);
    }
    // Two modules cut from one prior file: the one with more statements
    // from it carries the init name, a tie carries nothing.
    let best = |c: &NameClaim| {
        (claims.iter())
            .filter(|o| o.target == c.target && o.evidence == c.evidence)
            .all(|o| o.module == c.module || o.statements < c.statements)
    };
    let mut corrections: Vec<(Correction, InitEvidence)> = Vec::new();
    for c in claims.iter().filter(|c| best(c)) {
        let (Some(binding), Some(&row)) = (
            input.wrappers[c.module],
            input.wrappers[c.module].and_then(|b| row_of.get(&b)),
        ) else {
            continue;
        };
        let scope = state.scope_of_binding(binding);
        if state.binding_in(scope, &c.target).is_some() {
            let worn = state.name_of(binding).to_string();
            (report.refused).push((worn, c.target.clone(), "target-held".to_string()));
            continue;
        }
        state.allow_init_name(c.module, &c.target, c.evidence);
        let correction = Correction {
            binding,
            row,
            target: c.target.clone(),
        };
        corrections.push((correction, c.evidence));
    }
    for (c, evidence) in corrections {
        let old = state.name_of(c.binding).to_string();
        let before = report.carried.len();
        rename_wrapper(state, binding_state, &c, &old, report);
        if report.carried.len() > before {
            let row = report.carried.pop().expect("just pushed");
            match evidence {
                InitEvidence::UniqueHash => report.by_init_hash.push(row),
                _ => report.by_statement_names.push(row),
            }
        }
    }
}

/// The sorted init names of the modules `module`'s setup body starts, as
/// the run names them now; `None` when one of them is still unnamed.
fn loads_of(
    module: &FossilModule,
    input: &OwnStatements<'_>,
    state: &RenameState,
    settled: &dyn Fn(BindingId) -> bool,
) -> Option<Vec<String>> {
    let mut loads: Vec<String> = (module.imports.iter())
        .map(|&k| {
            let binding = input.wrappers[k].filter(|&b| settled(b))?;
            Some(state.name_of(binding).to_string())
        })
        .collect::<Option<_>>()?;
    loads.sort();
    Some(loads)
}

/// Name the unnamed wrappers of modules that declare nothing by what
/// they start. Such a module is one statement, `var X = __esm(() => {
/// a(); b(); })`, and every module that starts two others has that hash;
/// what tells it from the next is which modules it starts. It takes the
/// init name of the one prior module that declared nothing and started
/// modules of exactly those init names. A module that starts nothing, a
/// set two prior modules started, or one two modules of this bundle
/// start, vouches for nothing. Runs to a fixpoint: a module may start
/// another one of these.
pub fn carry_barrels_by_loads(
    graph: &UnifiedGraph,
    state: &mut RenameState,
    binding_state: &mut [Lifecycle],
    input: &OwnStatements<'_>,
    report: &mut InitIdentityReport,
) {
    if state.trail().prior_names.inits.is_empty() {
        return;
    }
    let row_of = wrapper_rows(graph, state);
    let mut init_count: HashMap<&str, usize> = HashMap::new();
    let mut by_loads: HashMap<&[String], Option<&str>> = HashMap::new();
    for m in input.prior {
        *init_count.entry(m.init_name.as_str()).or_default() += 1;
        if m.declared.is_empty() && !m.loads.is_empty() {
            (by_loads.entry(m.loads.as_slice()))
                .and_modify(|held| *held = None)
                .or_insert(Some(m.init_name.as_str()));
        }
    }
    let declares_nothing = |m: &FossilModule| m.declared.iter().all(|d| *d == m.init_name);
    loop {
        let pending = |b: BindingId| {
            row_of
                .get(&b)
                .is_some_and(|&r| binding_state[r].is_pending())
        };
        let settled = |b: BindingId| !pending(b);
        let mut claims: Vec<(usize, &str)> = Vec::new();
        for (i, module) in input.modules.iter().enumerate() {
            let unnamed = input.wrappers[i].is_some_and(pending);
            if !unnamed || !declares_nothing(module) || module.imports.is_empty() {
                continue;
            }
            let target = loads_of(module, input, state, &settled)
                .and_then(|loads| by_loads.get(loads.as_slice()).copied().flatten())
                .filter(|target| init_count[target] == 1);
            claims.extend(target.map(|t| (i, t)));
        }
        let once = |target: &str| claims.iter().filter(|(_, t)| *t == target).count() == 1;
        let mut corrections: Vec<Correction> = Vec::new();
        for &(module, target) in claims.iter().filter(|(_, t)| once(t)) {
            let Some(binding) = input.wrappers[module] else {
                continue;
            };
            let scope = state.scope_of_binding(binding);
            if state.binding_in(scope, target).is_none() {
                state.allow_init_name(module, target, InitEvidence::SameLoads);
                corrections.push(Correction {
                    binding,
                    row: row_of[&binding],
                    target: target.to_string(),
                });
            }
        }
        let before = report.by_loads.len();
        for c in corrections {
            let old = state.name_of(c.binding).to_string();
            let carried = report.carried.len();
            rename_wrapper(state, binding_state, &c, &old, report);
            if report.carried.len() > carried {
                let row = report.carried.pop().expect("just pushed");
                report.by_loads.push(row);
            }
        }
        if report.by_loads.len() == before {
            return;
        }
    }
}

/// Name the unnamed wrappers of modules whose statements many modules
/// share: by their place ([`by_place::carry_by_place`]) and by what they
/// start ([`carry_barrels_by_loads`]), in turn until neither names
/// another. A module one rule names is a known neighbour for the other
/// rule, and a module that is started under a name.
pub fn carry_look_alikes(
    graph: &UnifiedGraph,
    state: &mut RenameState,
    binding_state: &mut [Lifecycle],
    input: &OwnStatements<'_>,
    report: &mut InitIdentityReport,
) {
    loop {
        let before = report.by_place.len() + report.by_loads.len();
        by_place::carry_by_place(graph, state, binding_state, input, report);
        carry_barrels_by_loads(graph, state, binding_state, input, report);
        if report.by_place.len() + report.by_loads.len() == before {
            return;
        }
    }
}

/// The statement hashes of the era's body, for the recorded modules'
/// content (the same rename-blind form the split hashes with).
pub fn body_hashes(body: &[Value]) -> Vec<String> {
    crate::par::map_ordered(body, crate::hash::statement_hash::statement_hash)
}
