//! `cargo dev diff label`: every changed line between two output trees
//! gets one label, from what the two inputs and each tree's layout
//! record say about it.
//!
//! The inputs are compared unit by unit (every function and top-level
//! statement) to find code that is certainly unchanged ([`truth`]). The
//! layout record (`.humanify/layout.json`, held to its tree by `cargo dev
//! layout check` and by e2e) says which input bytes each output line came
//! from ([`tree`]). The run fails unless the labels add up to the diff's
//! count ([`report`]). The rules change between labeller versions, so two
//! cards compare only when the same labeller wrote them.

mod kept;
mod label;
mod linediff;
mod order;
mod report;
mod tree;
mod truth;
mod units;
mod users;

pub use label::{Label, Labeller};
pub use report::{GROUPS, NOT_ADDING_UP, Scope, label_trees, read_input, run, run_scope};
#[cfg(test)]
pub use tree::layout_of_rows;
pub use tree::{Origin, Tree};
pub use truth::{Side, Standing, Truth};
pub use units::InputFile;
