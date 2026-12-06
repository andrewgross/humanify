//! Finish: the passes that run AFTER the split tree is on disk.
//!
//! The order is a decision input: the Bun re-link
//! and the `using` desugar are the last passes to rewrite `src/`, so the
//! reconcile runs on the FINAL text, against a prior tree that went
//! through the same passes.
//!
//! - [`relink`] — re-bind extracted Bun factories into a runnable graph;
//! - [`vendor_inherit`] — reuse the prior release's vendor bytes when the
//!   file is the same program;
//! - [`using`] — compile `using` / `await using` away (the Babel plugin's
//!   output bytes: [`using::transform`] + the retained-lines printer);
//! - [`scaffold`] — `run.cjs`, `package.json`, `RUNNABLE.md`;
//! - [`reconcile`] — the post-split prior-diff reconcile (per file);
//! - [`carry`] — the reconcile's inner-local renames into the bundle;
//! - [`driver`] — the stage, in order, over a tree on disk.

pub mod alias_restore;
pub mod carry;
pub mod driver;
pub mod export_names;
pub mod library_names;
pub mod reconcile;
pub mod relink;
pub mod scaffold;
pub mod using;
pub mod vendor_inherit;
