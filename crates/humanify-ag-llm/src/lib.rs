//! The LLM client: an OpenAI-compatible HTTP client, the
//! rate limiter, the metrics tracker, the debug wrapper and the disk
//! response cache — async inside (tokio + reqwest), SYNCHRONOUS outside
//! (`humanify_ag_model::llm::NameProvider`, implemented by [`LlmClient`]).
//!
//! The provider stack:
//! the answer memo OUTERMOST on every run (one key, one answer; the disk
//! cache, when set, is its backing store; hits bypass the limiter and the
//! debug wrapper), then the rate limiter (concurrency + requests/minute +
//! retries), the debug wrapper, and the HTTP client.
//!
//! This crate never reads the process environment (the CLI resolves every
//! setting into `LlmConfig`/`RateLimitConfig`).

pub mod cache;
pub mod client;
pub mod debug;
pub mod metrics;
pub mod provider;
pub mod rate;

pub use provider::{AsyncProvider, LlmClient};

#[cfg(test)]
mod cache_test;
#[cfg(test)]
mod client_test;
#[cfg(test)]
mod ledger_test;
#[cfg(test)]
mod metrics_test;
#[cfg(test)]
mod provider_test;
#[cfg(test)]
mod rate_test;
