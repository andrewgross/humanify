//! A module's export table says which module it is.
//!
//! A module other code imports as a whole keeps a namespace object and
//! registers its exports into it: `var ns = {}; register(ns, { name: ()
//! => binding, … })`. The keys are the names the source exported. No
//! minifier writes them anew, so two releases' tables with the same keys
//! are one module's table whatever the bindings are called.
//!
//! Nothing else tells such modules apart when they are small. A module
//! that only re-exports another one is a namespace, a table and a setup
//! body that starts one module: every one of them has the same two
//! statement hashes beside its table, and when the table gains an entry
//! its hash changes too. The transfer then names the namespace by the
//! functions that read it, and those are look-alikes as well (`() =>
//! (init(), ns)`), so the names rotate between the modules and the split
//! files each table under another module's name.
//!
//! The rule: a table of this bundle and a table of the prior are the same
//! table when each is the other's strictly best match by the keys they
//! share ([`super::pair_modules_by_content`] over the sorted keys, so the
//! floor and the tie rule are the content pairing's). For such a pair
//!
//! - the namespace takes the name the prior's namespace had;
//! - when the statement after the table is the module's init, on both
//!   sides, the wrapper takes the name of the prior's wrapper there.
//!
//! The second point reads the text, not the recorded module: a module is
//! recorded as every statement up to its init, so statements of no
//! module that stand before a re-export module are counted to it, and
//! which re-export module they stand before changes when the bundler
//! reorders the chunks. The table and the init after it move together.
//!
//! Two tables with the same keys pair with nothing. A target name another
//! binding holds is refused unless that holder is renamed away by this
//! step too (a rotation).

use std::collections::HashMap;

use serde_json::Value;

use super::{Correction, InitIdentityReport, OwnStatements};
use crate::graph::UnifiedGraph;
use crate::ingest::node_span;
use crate::rename::transfer::lifecycle::Lifecycle;
use crate::rename::validated::RenameState;
use crate::rename::validated::scopes::BindingId;
use crate::twins::fossil::{declared_names, export_registration};
use crate::twins::init_pair::InitEvidence;

/// One export table of the prior text: its namespace's name, its keys,
/// sorted, and the one name the statement after it declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PriorTable {
    pub namespace: String,
    pub keys: Vec<String>,
    pub next_declares: Option<String>,
}

/// The export tables among the prior's top-level statements.
pub fn prior_tables(body: &[Value]) -> Vec<PriorTable> {
    let table = |(at, stmt)| {
        let (target, keys) = export_registration(stmt)?;
        let next = body.get(at + 1).map(declared_names).unwrap_or_default();
        let one = match next.as_slice() {
            [name] => Some(name.clone()),
            _ => None,
        };
        Some(PriorTable {
            namespace: target.get("name")?.as_str()?.to_string(),
            keys,
            next_declares: one,
        })
    };
    body.iter().enumerate().filter_map(table).collect()
}

/// One export table of this bundle.
struct FreshTable {
    namespace: BindingId,
    keys: Vec<String>,
    /// The recorded module whose init is the statement after the table.
    init_of: Option<usize>,
}

fn fresh_tables(input: &OwnStatements<'_>) -> Vec<FreshTable> {
    let inits: HashMap<usize, usize> = (input.modules.iter().enumerate())
        .map(|(m, module)| (module.init_index, m))
        .collect();
    let table = |(s, stmt)| {
        let (target, keys) = export_registration(stmt)?;
        let namespace = input.occ.binding_at(node_span(target)?.0)?;
        Some(FreshTable {
            namespace,
            keys,
            init_of: inits.get(&(s + 1)).copied(),
        })
    };
    input.body.iter().enumerate().filter_map(table).collect()
}

/// The wrapper's correction for a paired table that stands right before
/// its module's init, on both sides: the prior init's name, when one
/// prior app module has it.
fn wrapper_claim(
    table: &FreshTable,
    was: &PriorTable,
    input: &OwnStatements<'_>,
    rows: &HashMap<BindingId, usize>,
) -> Option<(usize, Correction)> {
    let module = table.init_of?;
    let binding = input.wrappers[module]?;
    let target = was.next_declares.as_deref()?;
    let prior_inits = super::prior_by_init_name(input.prior);
    let prior_module = prior_inits.get(target).copied().flatten()?;
    let correction = Correction {
        binding,
        row: *rows.get(&binding)?,
        target: target.to_string(),
    };
    input.prior[prior_module]
        .app
        .then_some((module, correction))
}

/// Name every namespace after the prior namespace that had its export
/// table, and the wrapper declared right after the table after the
/// prior wrapper declared there.
pub fn carry_by_export_tables(
    graph: &UnifiedGraph,
    state: &mut RenameState,
    binding_state: &mut [Lifecycle],
    input: &OwnStatements<'_>,
    prior: &[PriorTable],
    report: &mut InitIdentityReport,
) {
    let fresh = fresh_tables(input);
    if fresh.is_empty() || prior.is_empty() {
        return;
    }
    let fresh_keys: Vec<&[String]> = fresh.iter().map(|t| t.keys.as_slice()).collect();
    let prior_keys: Vec<&[String]> = prior.iter().map(|t| t.keys.as_slice()).collect();
    let rows = super::wrapper_rows(graph, state);
    let mut corrections: Vec<Correction> = Vec::new();
    for (f, p) in super::pair_modules_by_content(&fresh_keys, &prior_keys) {
        let (table, was) = (&fresh[f], &prior[p]);
        if let Some((module, wrapper)) = wrapper_claim(table, was, input, &rows) {
            state.allow_init_name(module, &wrapper.target, InitEvidence::SameExports);
            corrections.push(wrapper);
        }
        if let Some(&row) = rows.get(&table.namespace) {
            corrections.push(Correction {
                binding: table.namespace,
                row,
                target: was.namespace.clone(),
            });
        }
    }
    corrections.retain(|c| state.name_of(c.binding) != c.target);
    super::refuse_taken_targets(state, &mut corrections, report);
    let before = report.carried.len();
    super::apply_corrections(graph, state, binding_state, corrections, report);
    let named = report.carried.split_off(before);
    report.by_exports.extend(named);
}

#[cfg(test)]
mod export_tables_test;
