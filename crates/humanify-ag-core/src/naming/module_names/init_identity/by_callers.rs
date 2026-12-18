//! An unnamed init keeps its prior name by the functions that start it.
//!
//! A module whose own statements changed, and whose other statements many
//! modules share, has no evidence of its own: a namespace module is
//! `var ns = {}`, an export table and a setup body, and when the table
//! gains an entry only the two common statements are left. The functions
//! that start it still know which module it is. A function the matcher
//! paired with a prior function votes, for every binding it reads, the
//! name that binding had at the same place in the prior text. The callers
//! vouch for a name that two exactly matched functions and three votes in
//! four give ([`voted_name`]).
//!
//! The votes name one prior module, so the module is then held against
//! that module alone, as the split holds it: the two share at least half
//! their statements. Votes without that say only that a module is started
//! where another was, which is also true of a module that replaced it.
//!
//! What this cannot see: upstream replaces a module by another that shares
//! half its statements with it and every function that started the old one
//! starts the new one. The new module wears the old name.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::{Correction, InitIdentityReport, OwnStatements, PriorModuleInit};
use crate::graph::UnifiedGraph;
use crate::rename::prior_names::{CallerVotes, InitNameHold};
use crate::rename::transfer::lifecycle::Lifecycle;
use crate::rename::validated::RenameState;
use crate::twins::init_pair::{InitEvidence, same_module};

#[cfg(test)]
mod by_callers_test;

/// The fewest exactly matched functions whose votes name a module. One
/// function alone can be a look-alike the matcher paired.
pub const MIN_EXACT_CALLERS: u32 = 2;

/// Of the votes cast for a wrapper, the share one name needs: three in
/// four. A function that starts two modules can be matched one call off,
/// so one stray vote among many does not undo the rest.
const SHARE: (u32, u32) = (3, 4);

/// The one name the callers vouch for: at least [`MIN_EXACT_CALLERS`]
/// exactly matched functions voted it, and it has at least three in four
/// of all the votes.
pub fn voted_name(votes: &BTreeMap<String, CallerVotes>) -> Option<&str> {
    let all = |v: &CallerVotes| v.exact + v.other;
    let total: u32 = votes.values().map(all).sum();
    let (name, top) = votes.iter().max_by_key(|(_, v)| all(v))?;
    (top.exact >= MIN_EXACT_CALLERS && all(top) * SHARE.1 >= total * SHARE.0)
        .then_some(name.as_str())
}

/// Whether the callers vouch for one name and it is not `name`.
pub fn callers_vouch_for_another(
    votes: Option<&BTreeMap<String, CallerVotes>>,
    name: &str,
) -> bool {
    votes
        .and_then(voted_name)
        .is_some_and(|voted| voted != name)
}

/// The votes for names the wrapper could wear. A vote for any other name
/// is the callers' memory of another module (one this module was chained
/// behind, say) and speaks against nothing.
pub fn credible_votes(
    votes: Option<&BTreeMap<String, CallerVotes>>,
    credible: impl Fn(&str) -> bool,
) -> Option<BTreeMap<String, CallerVotes>> {
    votes.map(|votes| {
        (votes.iter())
            .filter(|(name, _)| credible(name))
            .map(|(name, v)| (name.clone(), *v))
            .collect()
    })
}

/// The votes for `module`'s wrapper that name what it could wear: a prior
/// init name the init-name hold allows it, or that of a prior app module
/// it shares half its statements with ([`carry_by_callers`]'s own test).
pub fn module_votes(
    votes: &BTreeMap<usize, BTreeMap<String, CallerVotes>>,
    hold: &InitNameHold,
    module: usize,
    hashes: &[String],
    prior: &[PriorModuleInit],
) -> Option<BTreeMap<String, CallerVotes>> {
    credible_votes(votes.get(&module), |name| {
        hold.evidence(module, name).is_some()
            || (prior.iter())
                .any(|p| p.init_name == name && p.app && same_module(hashes, &p.hashes))
    })
}

/// Whether the callers of a wrapper speak against `name`: they voted and
/// none of them for it, or they vouch for another name.
pub fn callers_say_otherwise(votes: Option<&BTreeMap<String, CallerVotes>>, name: &str) -> bool {
    votes.is_some_and(|votes| !votes.is_empty() && !votes.contains_key(name))
        || callers_vouch_for_another(votes, name)
}

/// Name the unnamed wrappers whose callers vouch for one prior init name
/// ([`voted_name`]) and whose module shares at least half its statements
/// with the prior module of that name. The prior module is app code, no
/// other prior module has its init name, and no second unnamed wrapper's
/// callers vouch for it. A module of this bundle that claims the name by
/// its init blocks it; one that claims it by its content blocks it unless
/// that module's own callers vouch for another name.
pub fn carry_by_callers(
    graph: &UnifiedGraph,
    state: &mut RenameState,
    binding_state: &mut [Lifecycle],
    input: &OwnStatements<'_>,
    report: &mut InitIdentityReport,
) {
    let carry = &state.trail().prior_names;
    let hold = carry.inits.clone();
    if hold.is_empty() || carry.init_votes.is_empty() {
        return;
    }
    let row_of = super::wrapper_rows(graph, state);
    let prior_of = super::prior_by_init_name(input.prior);
    // A claim by content does not stand against the claimant's own
    // callers: they vouch for another name, and the content pairing gives
    // way to them too (`carry_init_names`).
    let claimed: BTreeSet<&str> = (hold.allowed.iter().enumerate())
        .flat_map(|(m, names)| {
            names
                .iter()
                .map(move |(name, evidence)| (m, name, evidence))
        })
        .filter(|(m, name, evidence)| match evidence {
            InitEvidence::UniqueHash | InitEvidence::SameExports => true,
            InitEvidence::SameModule => {
                let hashes = &input.modules[*m].hashes;
                let votes = module_votes(&carry.init_votes, &hold, *m, hashes, input.prior);
                !callers_vouch_for_another(votes.as_ref(), name)
            }
            _ => false,
        })
        .map(|(_, name, _)| name.as_str())
        .collect();
    let mut claims: Vec<(usize, Correction)> = Vec::new();
    for (&module, votes) in &carry.init_votes {
        let Some(binding) = input.wrappers.get(module).copied().flatten() else {
            continue;
        };
        let Some(&row) = row_of.get(&binding) else {
            continue;
        };
        let target = voted_name(votes).filter(|name| !claimed.contains(name));
        let prior = target.and_then(|name| prior_of.get(name).copied().flatten());
        let Some(prior) = prior.map(|j| &input.prior[j]) else {
            continue;
        };
        if binding_state[row].is_pending()
            && prior.app
            && same_module(&input.modules[module].hashes, &prior.hashes)
        {
            let target = prior.init_name.clone();
            let correction = Correction {
                binding,
                row,
                target,
            };
            claims.push((module, correction));
        }
    }
    let mut voted: HashMap<String, usize> = HashMap::new();
    for (_, c) in &claims {
        *voted.entry(c.target.clone()).or_default() += 1;
    }
    claims.retain(|(_, c)| voted[&c.target] == 1);
    let named = super::carry_claims(
        state,
        binding_state,
        claims,
        InitEvidence::SameCallers,
        report,
    );
    report.by_callers.extend(named);
}
