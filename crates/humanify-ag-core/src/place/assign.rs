//! The grouping/assignment strategies: fossil-guided
//! ([`fossil`], with its cross-release matcher [`fossil_match`]), the
//! seam-clustered fresh grouping ([`cluster`]), and the LLM namer both use
//! for NEW names ([`namer`]).

mod bundler_helpers;
pub mod cluster;
mod cold_files;
pub mod folders;
pub mod fossil;
pub mod fossil_match;
pub mod namer;
pub mod tokens;
