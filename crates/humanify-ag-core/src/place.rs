//! Placement: which FILE every wrapper-body statement of the
//! shipped bundle lands in, with the grouping/assignment strategies under
//! [`assign`].
//!
//! Three regimes, chosen from what the bundle CONTAINS by [`method`]
//! (not from which bundler wrote it):
//!
//! - FOSSIL (the toolchain offers module markers AND they cover ≥99% of the
//!   app code — Claude Code's shape): the bundle's own `__esm` module
//!   segments are the files ([`assign::fossil`]);
//! - PRIOR-CARRIED (a prior ledger, otherwise): the evidence ladder
//!   `PLACEMENT_TIERS` ([`tiers`]);
//! - FRESH (neither): the seam-clustered grouping ([`assign::cluster`]),
//!   sized to the app, keeping any lazy module's end as a file boundary.
//!
//! Substrate: the statements' ESTree JSON (the inventory's retained values)
//! plus their spans into the shipped text — the same subtrees the statement
//! hashes were computed from. Decision code is sequential; every
//! collection whose order a read can observe is a `Vec` in insertion order.

pub mod anchor;
pub mod assign;
pub mod babel_walk;
pub mod declared;
pub mod input;
pub mod layout;
pub mod ledger;
pub(crate) mod library_imports;
pub mod library_layout;
pub mod method;
pub mod placement_dump;
pub mod prior_moves;
pub(crate) mod prior_statements;
pub mod stems;
pub mod tiers;
pub mod trail;

#[cfg(test)]
mod library_layout_test;
#[cfg(test)]
mod split_calls_test;
