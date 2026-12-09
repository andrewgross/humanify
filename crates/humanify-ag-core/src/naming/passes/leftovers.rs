//! The origin-based count of names that are still the minifier's.
//!
//! The minted census ([`super::census`]) reads a name's SHAPE, so it
//! misses a digitless three-letter leftover (`BUe`) and counts a short
//! name the model chose (`fd`). This count reads the name's ORIGIN: the
//! shipped text is a pure rename of the formatted input, so the two parse
//! into the same symbols in the same order, and a binding whose name is
//! the same on both sides still wears what the minifier gave it. Such a
//! binding is counted when the name is short enough to be the renamer's
//! ([`is_short_renamer_name`]), under why it was kept:
//!
//! - `evalFrozen` — a direct `eval` or a `with` sees the binding, so no
//!   rename is sound;
//! - `neverRenameList` — the name is on the run's skip lists
//!   (`rename::eligibility`);
//! - `placeholder` — `_`, `$`: a convention the sweep does not ask about;
//! - `notRenamed` — everything else: asked and kept, retries exhausted, or
//!   not asked. `examples` holds the first of these.
//!
//! A name the library index restored inside a vendor body (`holds`) is
//! the library's own and is not counted.
//!
//! `tokenShapedNewNames` is the other side, by shape because the origin
//! is not in this run: a binding whose name CHANGED and is still
//! minifier-token-shaped — a leftover carried from the previous version,
//! or a short name the model chose.

use std::collections::BTreeSet;

use oxc_allocator::Allocator;
use oxc_span::{GetSpan, Span};

use crate::ingest::Ingest;
use crate::modules::soundness::collect_eval_with_taint;
use crate::rename::eligibility::Eligibility;
use crate::rename::floor::{is_below_floor_name, is_convention_carveout, is_short_renamer_name};
use crate::rename::name_profile::NameProfile;
use crate::rename::prior_names::{RefusedPriorNames, is_recorded_leftover};
use crate::rename::validated::RenameState;
use crate::trail::{Anchor, StrategyTrail};

/// How many kept names the record lists.
const EXAMPLES: usize = 40;

/// Bindings of the shipped text whose name is still the minifier's
/// (module doc).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Leftovers {
    pub eval_frozen: usize,
    pub never_rename_list: usize,
    pub placeholder: usize,
    pub not_renamed: usize,
    pub token_shaped_new_names: usize,
    /// The first `notRenamed` names, in text order.
    pub examples: Vec<String>,
    /// How many renames were refused a name the previous run left as the
    /// minifier wrote it (`rename::prior_names`).
    pub prior_refusals: u64,
    /// The distinct prior names refused.
    pub prior_refused_names: usize,
    /// The `notRenamed` names that go on the tree's record for the next
    /// run to refuse ([`is_recorded_leftover`]).
    #[serde(skip)]
    pub recorded: BTreeSet<String>,
    /// Names refused this run that the run then arrived at by itself: a
    /// binding ended the run wearing the refused name, or a refused
    /// binding ended it under its own input name. By name: the refusals
    /// and the shipped symbols are joined by what they are called.
    #[serde(skip)]
    pub kept: BTreeSet<String>,
    /// Short names a binding wears that are not its input name and that
    /// a model can choose ([`is_recorded_leftover`], no minifier token):
    /// such a name is no leftover wherever else it stands.
    #[serde(skip)]
    pub given: BTreeSet<String>,
}

impl Leftovers {
    /// Every binding that still wears its input name, whatever the reason.
    pub fn kept_input_names(&self) -> usize {
        self.eval_frozen + self.never_rename_list + self.placeholder + self.not_renamed
    }

    /// Both texts' counts as one.
    pub fn plus(mut self, other: &Leftovers) -> Leftovers {
        self.eval_frozen += other.eval_frozen;
        self.never_rename_list += other.never_rename_list;
        self.placeholder += other.placeholder;
        self.not_renamed += other.not_renamed;
        self.token_shaped_new_names += other.token_shaped_new_names;
        let room = EXAMPLES.saturating_sub(self.examples.len());
        self.examples
            .extend(other.examples.iter().take(room).cloned());
        self.prior_refusals += other.prior_refusals;
        self.prior_refused_names += other.prior_refused_names;
        self.recorded.extend(other.recorded.iter().cloned());
        self.kept.extend(other.kept.iter().cloned());
        self.given.extend(other.given.iter().cloned());
        self
    }
}

/// The tree's record for the next run (`layout_record::InputNames`): the
/// two named texts' short input names, and the names kept — the previous
/// record's, and the ones this run arrived at again after refusing them.
/// A kept name is not listed as a leftover, and neither is a name some
/// binding of either text was given: the list holds names, and a binding
/// that was given `ref` cannot be told from one that wears it from the
/// input.
pub fn input_names(
    app: &Leftovers,
    vendor_bodies: Option<&Leftovers>,
    rule: &crate::rename::prior_names::PriorNameRule,
) -> crate::layout_record::InputNames {
    let both = [Some(app), vendor_bodies];
    let kept: BTreeSet<&String> = both
        .iter()
        .flatten()
        .flat_map(|l| &l.kept)
        .chain(rule.kept())
        .collect();
    let given = |name: &String| both.iter().flatten().any(|l| l.given.contains(name));
    let leftover: BTreeSet<&String> = both
        .iter()
        .flatten()
        .flat_map(|l| &l.recorded)
        .filter(|n| !kept.contains(n) && !given(n))
        .collect();
    crate::layout_record::InputNames {
        leftover: leftover.into_iter().cloned().collect(),
        kept: kept.into_iter().cloned().collect(),
    }
}

/// What the run's two named texts and its other steps left, for the
/// stats file's `minifiedLeftovers` block.
#[derive(Clone, Copy, Debug, Default)]
pub struct RunLeftovers<'a> {
    /// The app text's count; None when it could not be compared.
    pub app: Option<&'a Leftovers>,
    /// The vendor bodies' count; None when they were not named or could
    /// not be compared.
    pub vendor_bodies: Option<&'a Leftovers>,
    /// Unbound renamer names the evidence did not cover.
    pub unbound_left: usize,
    /// Vendor bodies the formatter refused: left as one raw line.
    pub unformatted_bodies: usize,
    /// How the previous tree's names were judged
    /// (`PriorNameRule::label`).
    pub prior_rule: &'a str,
}

impl RunLeftovers<'_> {
    /// The block: `total` is every reason's count added up; a reason is a
    /// declared one when it is not `notRenamed`.
    pub fn record(&self) -> serde_json::Value {
        let both = self
            .app
            .cloned()
            .unwrap_or_default()
            .plus(&self.vendor_bodies.cloned().unwrap_or_default());
        let total = both.kept_input_names() + self.unbound_left + self.unformatted_bodies;
        serde_json::json!({
            "total": total,
            "reasons": {
                "notRenamed": both.not_renamed,
                "evalFrozen": both.eval_frozen,
                "neverRenameList": both.never_rename_list,
                "placeholder": both.placeholder,
                "unboundEvidenceShort": self.unbound_left,
                "vendorBodyUnformatted": self.unformatted_bodies,
            },
            "tokenShapedNewNames": both.token_shaped_new_names,
            "priorNames": {
                "rule": self.prior_rule,
                "refusals": both.prior_refusals,
                "refusedNames": both.prior_refused_names,
                "keptNames": both.kept.len(),
                "recordedLeftovers": both.recorded.len(),
                "alsoGivenNames": both.recorded.intersection(&both.given).count(),
            },
            "examples": both.examples,
            "compared": {
                "app": self.app.is_some(),
                "vendorBodies": self.vendor_bodies.is_some(),
            },
        })
    }
}

/// Every symbol's name, in symbol order; None when the text does not parse.
fn symbol_names(text: &str) -> Option<Vec<String>> {
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    ingest.errors.is_empty().then(|| {
        ingest
            .semantic()
            .scoping()
            .symbol_names()
            .map(str::to_string)
            .collect()
    })
}

/// Which top-level statement holds an offset.
fn statement_at(statements: &[Span], offset: u32) -> Option<usize> {
    let after = statements.partition_point(|s| s.start <= offset);
    after.checked_sub(1).filter(|&i| offset < statements[i].end)
}

/// The count for one named text. `fresh` is the formatted input the naming
/// ran on, `shipped` its named text; `holds[i]` the names the library
/// index restored inside top-level statement `i`. None when either text
/// fails to parse or the two declare different numbers of symbols
/// (they are not one program under two namings).
pub fn leftovers_of_text(
    fresh: &str,
    shipped: &str,
    eligible: &Eligibility,
    profile: NameProfile,
    holds: &[BTreeSet<String>],
    refused: &RefusedPriorNames,
) -> Option<Leftovers> {
    if profile == NameProfile::NotMinified {
        return Some(Leftovers::default());
    }
    let input_names = symbol_names(fresh)?;
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, shipped);
    let semantic = ingest.semantic();
    let scoping = semantic.scoping();
    if !ingest.errors.is_empty() || scoping.symbols_len() != input_names.len() {
        return None;
    }
    let state =
        RenameState::with_trail(semantic, Anchor::Shipped, StrategyTrail::default(), profile);
    let taint = collect_eval_with_taint(semantic);
    let statements: Vec<Span> = ingest.program.body.iter().map(GetSpan::span).collect();
    let held = |symbol, name: &str| {
        statement_at(&statements, scoping.symbol_span(symbol).start)
            .and_then(|i| holds.get(i))
            .is_some_and(|names| names.contains(name))
    };
    let mut out = Leftovers {
        prior_refusals: refused.refusals,
        prior_refused_names: refused.prior_names.len(),
        ..Leftovers::default()
    };
    for (symbol, input) in scoping.symbol_ids().zip(&input_names) {
        let name = scoping.symbol_name(symbol);
        if name != input {
            if is_below_floor_name(profile, name) {
                out.token_shaped_new_names += 1;
            }
            // Every carrying tier was refused this name, so a binding
            // that wears it now was given it by this run.
            if refused.prior_names.contains(name) {
                out.kept.insert(name.to_string());
            }
            if is_recorded_leftover(profile, name) && !is_below_floor_name(profile, name) {
                out.given.insert(name.to_string());
            }
            continue;
        }
        if refused.input_names.contains(name) && is_recorded_leftover(profile, name) {
            out.kept.insert(name.to_string());
        }
        if !is_short_renamer_name(profile, name) || held(symbol, name) {
            continue;
        }
        let frozen = state
            .view()
            .binding_of_symbol(symbol)
            .is_some_and(|b| state.is_eval_taint_frozen(b, &taint));
        if frozen {
            out.eval_frozen += 1;
        } else if !eligible.is_eligible(name) {
            out.never_rename_list += 1;
        } else if is_convention_carveout(name) {
            out.placeholder += 1;
        } else {
            out.not_renamed += 1;
            if is_recorded_leftover(profile, name) {
                out.recorded.insert(name.to_string());
            }
            if out.examples.len() < EXAMPLES {
                out.examples.push(name.to_string());
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod leftovers_test;
