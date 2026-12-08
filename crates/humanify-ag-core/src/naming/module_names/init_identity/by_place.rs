//! An unnamed init keeps its prior name by its module's place.
//!
//! Modules of one shape cannot be told apart by their statements: twenty
//! modules are each `var X = __esm(() => { start(); })` and start the same
//! module. What tells one from the next is where it stands. A stretch of
//! unnamed modules between two modules that are known prior modules pairs,
//! in order, with the prior modules that stood between those two, when
//! the stretch has the same length. Within the stretch a module pairs
//! only while every module from it back to one of the two neighbours
//! agrees with the prior module at its place.
//!
//! What this cannot see: upstream replaces a module by another of the
//! same statements at the same place, or swaps two such modules inside one
//! stretch. The newcomer then wears the old name.

use std::collections::{BTreeSet, HashMap};

use super::{Correction, InitIdentityReport, OwnStatements, PriorModuleInit, rename_wrapper};
use crate::graph::UnifiedGraph;
use crate::rename::transfer::lifecycle::Lifecycle;
use crate::rename::validated::RenameState;
use crate::rename::validated::scopes::BindingId;
use crate::twins::fossil::FossilModule;
use crate::twins::init_pair::InitEvidence;

#[cfg(test)]
mod by_place_test;

/// One module of this bundle, in bundle order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Its init wears the name of this prior module, with evidence.
    Anchor(usize),
    /// Its init has no name yet.
    Unnamed,
    /// Named, but not as a known prior module.
    Other,
}

/// The `(module, prior module)` pairs the modules' places give, in module
/// order. `agrees` says whether a module is, by its own content, what the
/// prior module at its place was.
pub fn pair_runs(
    standing: &[Standing],
    agrees: impl Fn(usize, usize) -> bool,
) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let mut start = 0;
    while start < standing.len() {
        if standing[start] != Standing::Unnamed {
            start += 1;
            continue;
        }
        let len = (standing[start..].iter())
            .take_while(|s| **s == Standing::Unnamed)
            .count();
        let before = start.checked_sub(1).map(|at| standing[at]);
        let after = standing.get(start + len).copied();
        if let (Some(Standing::Anchor(a)), Some(Standing::Anchor(b))) = (before, after)
            && a < b
            && b - a == len + 1
        {
            pairs.extend(pair_run(start, len, a + 1, &agrees));
        }
        start += len;
    }
    pairs
}

/// One stretch of `len` modules from `start`, set against the prior
/// modules from `prior`: the agreeing modules at its front, then those at
/// its back.
fn pair_run(
    start: usize,
    len: usize,
    prior: usize,
    agrees: &impl Fn(usize, usize) -> bool,
) -> Vec<(usize, usize)> {
    let pair = |k: usize| (start + k, prior + k);
    let ok = |k: &usize| agrees(start + k, prior + k);
    let front = (0..len).take_while(ok).count();
    let back = (front..len).rev().take_while(ok).count();
    (0..front).chain(len - back..len).map(pair).collect()
}

/// Whether `module` starts what `prior` started: as many modules, and
/// every one of them that has a name under a name `prior` started. One
/// that is still unnamed says nothing.
fn starts_agree(
    module: &FossilModule,
    prior: &PriorModuleInit,
    name_of: impl Fn(usize) -> Option<String>,
) -> bool {
    module.imports.len() == prior.loads.len()
        && (module.imports.iter())
            .filter_map(|&k| name_of(k))
            .all(|name| prior.loads.contains(&name))
}

/// Name the unnamed wrappers whose modules stand where a prior module of
/// the same statements stood ([`pair_runs`]). A module is known when its
/// wrapper wears, with evidence, an init name one prior module had. A
/// module agrees with the prior module at its place when the two have the
/// same statement hashes and start the same modules ([`starts_agree`]),
/// and the prior module is app code whose init name no other prior module
/// has and no module of this bundle claims by its init or its content.
pub fn carry_by_place(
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
    let row_of = super::wrapper_rows(graph, state);
    let unnamed = |b: BindingId| (row_of.get(&b)).is_some_and(|&r| binding_state[r].is_pending());
    let mut prior_of: HashMap<&str, Option<usize>> = HashMap::new();
    for (j, m) in input.prior.iter().enumerate() {
        (prior_of.entry(m.init_name.as_str()))
            .and_modify(|held| *held = None)
            .or_insert(Some(j));
    }
    let known = |module: usize, name: &str| {
        let prior = prior_of.get(name).copied().flatten()?;
        hold.evidence(module, name).map(|_| prior)
    };
    let standing: Vec<Standing> = (input.wrappers.iter().enumerate())
        .map(|(i, wrapper)| match *wrapper {
            Some(b) if unnamed(b) => Standing::Unnamed,
            Some(b) => known(i, state.name_of(b)).map_or(Standing::Other, Standing::Anchor),
            None => Standing::Other,
        })
        .collect();
    let claimed: BTreeSet<&str> = (hold.allowed.iter().flatten())
        .filter(|(_, evidence)| evidence.names_the_module())
        .map(|(name, _)| name.as_str())
        .collect();
    let name_of = |k: usize| {
        let b = input.wrappers[k].filter(|&b| !unnamed(b))?;
        Some(state.name_of(b).to_string())
    };
    let agrees = |fresh: usize, prior: usize| {
        let (module, p) = (&input.modules[fresh], &input.prior[prior]);
        let name = p.init_name.as_str();
        p.app
            && prior_of[name] == Some(prior)
            && !claimed.contains(name)
            && module.hashes == p.hashes
            && starts_agree(module, p, name_of)
    };
    let corrections: Vec<(usize, Correction)> = pair_runs(&standing, agrees)
        .into_iter()
        .filter_map(|(fresh, prior)| {
            let binding = input.wrappers[fresh]?;
            let correction = Correction {
                binding,
                row: *row_of.get(&binding)?,
                target: input.prior[prior].init_name.clone(),
            };
            Some((fresh, correction))
        })
        .collect();
    for (module, c) in corrections {
        let old = state.name_of(c.binding).to_string();
        let scope = state.scope_of_binding(c.binding);
        if state.binding_in(scope, &c.target).is_some() {
            (report.refused).push((old, c.target, "target-held".to_string()));
            continue;
        }
        state.allow_init_name(module, &c.target, InitEvidence::SamePlace);
        let carried = report.carried.len();
        rename_wrapper(state, binding_state, &c, &old, report);
        if report.carried.len() > carried {
            let row = report.carried.pop().expect("just pushed");
            report.by_place.push(row);
        }
    }
}
