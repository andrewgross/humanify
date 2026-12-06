//! The ONE module that reads the process environment.
//!
//! [`get`] reads one variable of the process environment, which is the
//! only source: no `.env` file is read. Every other module in the workspace
//! receives environment-derived values as CONFIG; a `std::env` read outside
//! this module is a gate failure (the kill-switch guard test walks the
//! sources for it, and clippy's `disallowed_methods` is the static layer).
//!
//! History carried over verbatim: generation 1 of the kill switches WERE
//! env vars read inline at 14 sites with three incompatible predicates;
//! generation 2 deleted the env vars entirely. The env module
//! exists for exactly one read today — the API key, `HUMANIFY_API_KEY`,
//! asked for once by the configuration owner (`crate::config`; there
//! is no `OPENAI_API_KEY` fallback and no `--api-key` flag) — and
//! it is the only module allowed to grow another. `tests/env_guard.rs`
//! fails a read anywhere else, and a call into this module from anywhere
//! but the parse point.

/// Read one environment variable, with an optional fallback.
/// The allow is the point: this module is the ONE reader the lint forbids
/// everywhere else (the guard test is the dynamic layer, this is static).
// env: the one environment reader; see the doc comment above.
#[allow(clippy::disallowed_methods)]
pub fn get(name: &str, fallback: Option<&str>) -> Option<String> {
    match std::env::var(name) {
        Ok(v) => Some(v),
        Err(_) => fallback.map(|f| f.to_string()),
    }
}

/// The user's argv (no program name). Not an environment variable, but it
/// is process input, and this module is the one place process inputs are
/// read (the env guard test enforces `std::env` nowhere else).
pub fn user_args() -> Vec<String> {
    std::env::args().skip(1).collect()
}

/// The working directory, read once at the parse point: relative paths
/// resolve against it (`humanify_ag_model::js::node_path_resolve`).
pub fn working_dir() -> std::io::Result<std::path::PathBuf> {
    std::env::current_dir()
}
