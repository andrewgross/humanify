//! The LLM naming waves: the wave loop and its scheduler, batching,
//! per-node and wave retries, the straggler pass, free retries, conflict
//! resolution, applying LLM renames through validated rename, the `llm`
//! trail tier and coverage.
//!
//! - [`generate`] — `@babel/generator` output for a node of the
//!   beautified text (pretty and compact), under an edit list;
//! - [`nodes`] — each function row's babel node handles (body, params);
//! - [`graph_ext`] — the naming graph: node order, dependencies, callee
//!   insertion order, which call sites and module-binding code a prompt shows;
//! - [`render`] — the printer under the CURRENT names (the rename
//!   overlay's edits);
//! - [`prompt_text`] — what text a prompt shows: the graph's chosen spans
//!   printed at ask time under the current names, excerpted around what
//!   they are about;

pub mod batch;
pub mod generate;
pub mod graph_ext;
pub mod jsset;
pub mod nodes;
pub mod processor;
pub mod prompt_text;
pub mod render;
pub mod taken;
pub mod used_set;
