//! Which names of the previous tree may be carried into this one.
//!
//! A name the previous run left as the minifier wrote it is no name: the
//! transfer would apply it over this build's re-drawn minified name as if
//! a model had chosen it, and every later version would carry it. The
//! previous run records which of its names are such leftovers
//! ([`crate::layout_record::InputNames`]); this module is the one answer
//! to "may this prior name be applied", read by the validated rename for
//! every tier that applies a prior name
//! ([`crate::trail::Tier::carries_prior_name`])
//! and by the vendor file inherit.
//!
//! Two lists, by name:
//!
//! - `leftover` — names a binding of the previous named texts still wore
//!   from its input, short enough to be the renamer's
//!   ([`is_recorded_leftover`]), and that no binding of those texts was
//!   given (a model's `ref` beside a `ref` the input declares);
//! - `kept` — names that were refused once and that the run then arrived
//!   at by itself ([`RefusedPriorNames`]): the model gave the name again,
//!   or the binding was left under its own input name after the passes
//!   that ask the model had run.
//!
//! A prior name is refused when it is on `leftover` and not on `kept`,
//! and only where it would replace another name: a binding whose input
//! name is that very name (code the minifier did not rename, or a draw it
//! did not change) is left as it was.
//! The lists hold names, not bindings: the transfer's evidence is a pair
//! of names. So a name is listed only when every binding that wore it wore
//! it from the input; a short name that is some bindings' input name and
//! other bindings' given name is carried for all of them. A listed name
//! that is real after all is refused once, asked of the model again, and
//! lands on `kept` when the model gives it again.
//!
//! A previous tree with no record (one written before the record existed)
//! is judged by shape ([`is_leftover_shaped`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::rename::floor::{
    is_below_floor_name, is_constant_case, is_convention_carveout, is_short_renamer_name,
    is_single_letter, js_len,
};
use crate::rename::name_profile::NameProfile;
use crate::twins::init_pair::InitEvidence;

#[cfg(test)]
mod prior_names_test;

/// The rule for one run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PriorNameRule {
    /// No previous tree: nothing is carried, nothing is refused.
    #[default]
    NoPrior,
    /// The previous tree's own record.
    Recorded {
        leftover: BTreeSet<String>,
        kept: BTreeSet<String>,
    },
    /// The previous tree has no record: its names are judged by shape.
    Shape(NameProfile),
}

impl PriorNameRule {
    /// The rule a previous tree's record gives.
    pub fn recorded(leftover: &[String], kept: &[String]) -> PriorNameRule {
        PriorNameRule::Recorded {
            leftover: leftover.iter().cloned().collect(),
            kept: kept.iter().cloned().collect(),
        }
    }

    /// The rule for a run that has a previous tree: that tree's record
    /// when its layout file holds one, else the shape rule.
    pub fn of_previous_tree(layout: Option<&str>, profile: NameProfile) -> PriorNameRule {
        match layout.and_then(crate::layout_record::input_names_of) {
            Some(names) => PriorNameRule::recorded(&names.leftover, &names.kept),
            None => PriorNameRule::Shape(profile),
        }
    }

    /// Whether the prior name `name` is refused.
    pub fn refuses(&self, name: &str) -> bool {
        match self {
            PriorNameRule::NoPrior => false,
            PriorNameRule::Recorded { leftover, kept } => {
                leftover.contains(name) && !kept.contains(name)
            }
            PriorNameRule::Shape(profile) => is_leftover_shaped(*profile, name),
        }
    }

    /// The names the previous record holds as kept: they stay kept.
    pub fn kept(&self) -> impl Iterator<Item = &String> {
        let kept = match self {
            PriorNameRule::Recorded { kept, .. } => Some(kept),
            _ => None,
        };
        kept.into_iter().flatten()
    }

    /// The rule's name in the stats file.
    pub fn label(&self) -> &'static str {
        match self {
            PriorNameRule::NoPrior => "no-prior",
            PriorNameRule::Recorded { .. } => "recorded",
            PriorNameRule::Shape(_) => "shape",
        }
    }
}

/// A name still worn from the input that goes on the record's `leftover`
/// list: at most three units of the renamer's alphabet and no real short
/// word, a single letter and the placeholders (`_`, `$`) left out. A
/// single letter is the one such shape a model chooses on purpose (`i`,
/// `e`, `x`), and by name it cannot be told from a leftover.
pub fn is_recorded_leftover(profile: NameProfile, name: &str) -> bool {
    is_short_renamer_name(profile, name) && !is_single_letter(name) && !is_convention_carveout(name)
}

/// The shape of a prior name that may be a leftover, for a previous tree
/// with no record. Two to four units of the renamer's alphabet, and one
/// of: a minifier token of three or four units (`Ql4`, `h5r`, `x_1d`);
/// two units that are not both lower-case letters (`zH`, `K1`); three
/// letters with a capital after the first (`BUe`, `cAs`). Left out, so
/// that the first run on such a tree does not ask about them all again:
/// a single letter, a constant (`URL`), and the lower-case short names a
/// model chooses or a library declares (`el`, `def`, `buf`). A leftover
/// of those shapes is carried until a run records it.
pub fn is_leftover_shaped(profile: NameProfile, name: &str) -> bool {
    let units = js_len(name);
    if is_single_letter(name) || is_convention_carveout(name) || is_constant_case(name) {
        return false;
    }
    let bytes = name.as_bytes();
    match units {
        2 => is_below_floor_name(profile, name) && !bytes.iter().all(u8::is_ascii_lowercase),
        3 | 4 => {
            is_below_floor_name(profile, name)
                || (units == 3
                    && is_short_renamer_name(profile, name)
                    && bytes.iter().all(u8::is_ascii_alphabetic)
                    && bytes[1..].iter().any(u8::is_ascii_uppercase))
        }
        _ => false,
    }
}

/// The prior names refused during a run. It travels with the strategy
/// trail from one rename state to the next, so the run's end can tell
/// which names the run then arrived at by itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefusedPriorNames {
    /// How many times a rename was refused.
    pub refusals: u64,
    /// The prior names refused.
    pub prior_names: BTreeSet<String>,
    /// The names the refused bindings wore when they were refused: their
    /// input names, for a refusal made before any pass named them.
    pub input_names: BTreeSet<String>,
}

impl RefusedPriorNames {
    pub fn note(&mut self, worn: &str, prior_name: &str) {
        self.refusals += 1;
        self.prior_names.insert(prior_name.to_string());
        self.input_names.insert(worn.to_string());
    }
}

/// Which prior init names each lazy-init wrapper of this bundle may carry.
///
/// A prior init name is evidence of nothing by itself: the transfer pairs
/// a wrapper by its setup body, and look-alike modules share one. The
/// naming stage lists, per recorded module, the prior init names the
/// module's own statements vouch for
/// ([`crate::naming::module_names::init_identity::init_name_hold`], by
/// [`crate::twins::init_pair::init_evidence`]); the validated rename
/// refuses a wrapper any other prior init name, for every tier that
/// applies a prior name. The refused wrapper stays unnamed, so the module
/// step asks about it like a new module's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InitNameHold {
    /// Every init name of the previous tree.
    pub prior_inits: BTreeSet<String>,
    /// Per recorded module: the prior init names it may carry, each with
    /// its evidence.
    pub allowed: Vec<BTreeMap<String, InitEvidence>>,
    /// Wrapper identifier start (in the text the era parsed) to module.
    pub by_decl: BTreeMap<u32, usize>,
    /// Wrapper name (in the text a later pass parses) to module.
    pub by_name: BTreeMap<String, usize>,
}

impl InitNameHold {
    pub fn is_empty(&self) -> bool {
        self.prior_inits.is_empty() || self.allowed.is_empty()
    }

    /// What vouches for `module`'s wrapper carrying `name`.
    pub fn evidence(&self, module: usize, name: &str) -> Option<InitEvidence> {
        self.allowed.get(module)?.get(name).copied()
    }

    /// Whether `module`'s wrapper is refused the prior name `name`: a
    /// prior init name nothing of the module vouches for. A name that was
    /// no init's is not this rule's question.
    pub fn refuses(&self, module: usize, name: &str) -> bool {
        self.prior_inits.contains(name) && self.evidence(module, name).is_none()
    }
}

/// What the matched functions that start one lazy-init wrapper say about
/// one prior name for it: a matched function started the binding of that
/// name at the same place in its prior text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CallerVotes {
    /// Votes of functions matched exactly.
    pub exact: u32,
    /// Votes of every other matched function.
    pub other: u32,
}

/// The rules and what they refused, as the strategy trail carries them.
#[derive(Clone, Debug, Default)]
pub struct PriorNameCarry {
    pub rule: std::sync::Arc<PriorNameRule>,
    pub refused: RefusedPriorNames,
    pub inits: std::sync::Arc<InitNameHold>,
    /// Renames `(from, to)` refused whatever the name: the named text
    /// did not take them (`finish::reconcile::Denied`).
    pub denied: std::sync::Arc<BTreeSet<(String, String)>>,
    /// `(the wrapper's name then, the prior init name)` per refusal of
    /// [`InitNameHold`].
    pub init_refused: BTreeSet<(String, String)>,
    /// Per recorded module: the prior names its wrapper's callers voted
    /// for (`naming::module_names::init_identity::by_callers` reads them).
    pub init_votes: BTreeMap<usize, BTreeMap<String, CallerVotes>>,
}

impl PriorNameCarry {
    /// Count one caller's vote that `module`'s wrapper is `name`.
    pub fn note_init_vote(&mut self, module: usize, name: &str, exact: bool) {
        let votes = self.init_votes.entry(module).or_default();
        let votes = votes.entry(name.to_string()).or_default();
        if exact {
            votes.exact += 1;
        } else {
            votes.other += 1;
        }
    }
}
