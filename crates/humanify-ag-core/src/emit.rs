//! Emit: the split's per-file EMISSION ORDER and the runnable
//! CommonJS tree.
//!
//! Every emitted file is SLICES of the one rendered text, cut by
//! statement span, with span-local edits for the runnable form
//! (cross-file references, redeclarations, the wrapper's module
//! context). Nothing is re-generated, so the slices carry
//! their formatting from the single canonical render.
//!
//! Decision code is sequential; every collection whose order a read can
//! observe is a `Vec` in insertion order.
//!
//! - [`load_order`] — what each top-level statement does while the module
//!   loads, and the constrained greedy topological order;
//! - [`align`] — each file's emission order aligned to the prior layout
//!   (the (hash, name) key);
//! - [`review`] — the byte-exact review tree + the fresh ledger's layout;
//! - [`cjs`] — the runnable live-binding CommonJS module graph;
//! - [`startup_place`] — where a file's startup statements are written
//!   (where the previous tree had them);
//! - [`cache_slots`] — the React compiler's cache slots, printed by name;
//! - [`import_alias`] — which alias each file binds a module it imports to;
//! - [`paths`] / [`substitutions`] — the relative-import and positional
//!   text-splice owners the post-split passes share.

pub mod align;
pub mod cache_slots;
pub mod cjs;
pub mod cycle_guard;
pub mod entry_order;
pub mod import_alias;
pub mod load_order;
pub mod paths;
pub mod review;
pub mod stable_split;
pub mod startup_place;
pub mod substitutions;
