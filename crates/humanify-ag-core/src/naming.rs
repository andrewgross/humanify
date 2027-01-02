//! The LLM naming stage (`naming::{prompts,waves,reconcile,passes,
//! driver}`). Its leaves — everything that turns frozen wave context into
//! the bytes the model sees, and the name-legality tables:
//!
//! - [`prompts`] — the prompt builders and the provider's render
//!   selection. Prompts are an external contract with the disk cache,
//!   byte-exact.
//! - [`code_window`] — the code shown for an oversized function.
//! - [`context`] — the per-function naming context (callee signatures,
//!   used identifiers, parent-scope context vars), over a read-only view
//!   of the scope state at wave time.
//! - [`validation`] — reserved words, global builtins, identifier syntax,
//!   the decoration ladder (the DECORATION_WORDS owner).
//! - [`reask`] — what happens to a rejected rename suggestion: the ONE
//!   retry policy the wave barrier and the coverage sweep share
//!   (the collision classes get one disclosed re-ask, the
//!   unrecoverable classes stay loud).
//! - [`js_record`] — the one owner of "what does `record[key]` read" for a
//!   JS `Record<string, string>` (the OWN value; an absent key reads as
//!   absent, not as an inherited `Object.prototype` member).
//! - [`ask_trace`] — the ask record's reason taxonomy ("why was this
//!   identifier asked", `--dump-asks`): recording only, no decision reads
//!   it; the re-ask causes reuse `reask`'s classes verbatim.
//! - [`shown`] — the one owner of "does this prompt show what it asks
//!   about": an asked identifier absent from the code shown is never
//!   asked and its answer not applied.
//! - [`plumbing`] — the names the pipeline chooses for the bundler's own
//!   runtime plumbing (the lazy-init helper), not asked of the model.
//! - [`module_names`] — the module step: one name per recorded module, from
//!   its contents, for both its lazy-init wrapper and its file
//!   (docs/design/module-naming.md).

pub mod answer_keys;
pub mod ask_trace;
pub mod code_window;
pub mod context;
pub mod driver;
pub mod js_record;
pub mod module_names;
pub mod passes;
pub mod plumbing;
pub mod private_members;
pub mod prompts;
pub mod published_names;
pub mod reask;
pub mod reconcile;
pub mod report;
pub mod restore;
#[cfg(test)]
mod restore_test;
pub mod shown;
pub mod snap;
pub mod validation;
pub mod vendor_bodies;
pub mod waves;
