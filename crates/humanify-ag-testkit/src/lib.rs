//! Test support for every crate in the workspace (docs/dev-harness.md §6).
//! The product crates take it as a dev-dependency only; the harness
//! (`humanify-ag-dev`, not a product) links it for `stub-llm serve` and e2e:
//!
//! - [`stub_server`]: the ONE OpenAI-compatible stub LLM server — an
//!   in-process HTTP/1.1 keep-alive server on 127.0.0.1 that records every
//!   request and the peak number in flight, and answers from a handler;
//! - [`answers`]: the deterministic answer policies (`<id>Renamed` for
//!   every asked identifier, module-file names, the collision-forcing
//!   policy), derived from the request bytes alone;
//! - [`fake`]: the seeded-shuffled fake name provider, whose
//!   `run_pipelined` completes calls in a seeded random order the way the
//!   real provider completes them out of order;
//! - [`helpers`]: the small helpers every test file wrote its own copy of
//!   (an owned string list, a scratch directory removed on drop).
//!
//! Lane L4 ported the product crates' seven hand-written stub servers and
//! their in-order fake providers onto this crate. It depends on
//! humanify-ag-model alone, never on core, so core can dev-depend on it
//! without a second copy of core's types.

pub mod answers;
pub mod fake;
pub mod helpers;
pub mod stub_server;

pub use helpers::{ScratchDir, strings};

#[cfg(test)]
mod helpers_test;
