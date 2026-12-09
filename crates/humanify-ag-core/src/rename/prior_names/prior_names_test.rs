use super::*;
use crate::rename::validated::test_support::with_semantic;
use crate::rename::validated::{RejectionReason, RenameRequest, RenameState, TrailSpec};
use crate::trail::{Anchor, Tier};
use crate::twins::init_pair::InitEvidence;
use std::collections::BTreeMap;

const BUN: NameProfile = NameProfile::Bun;

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_recorded_leftover_is_refused_until_it_is_kept() {
    let rule = PriorNameRule::recorded(&names(&["Ql4", "x86"]), &names(&["x86"]));
    assert!(rule.refuses("Ql4"));
    assert!(!rule.refuses("x86"), "kept once, carried after");
    assert!(!rule.refuses("h5r"), "not on the record");
    assert_eq!(rule.kept().collect::<Vec<_>>(), vec!["x86"]);
}

#[test]
fn without_a_previous_tree_nothing_is_refused() {
    assert!(!PriorNameRule::NoPrior.refuses("Ql4"));
}

#[test]
fn a_tree_with_no_record_is_judged_by_shape() {
    let rule = PriorNameRule::Shape(BUN);
    for leftover in ["Ql4", "h5r", "BUe", "cAs", "zH", "K1", "x_1d"] {
        assert!(rule.refuses(leftover), "{leftover}");
    }
    // A real short name of such a shape is refused once too: it costs
    // one question.
    assert!(rule.refuses("x86"));
    let carried = [
        "i",
        "e",
        "_",
        "$",
        "id",
        "fs",
        "err",
        "el",
        "ms",
        "def",
        "iss",
        "buf",
        "URL",
        "Map",
        "options",
        "fsPromises",
        "sha256",
    ];
    for name in carried {
        assert!(!rule.refuses(name), "{name}");
    }
}

#[test]
fn a_binding_whose_input_name_is_the_prior_name_is_left_alone() {
    // Library code the minifier did not rename: `def` is its input name
    // and its prior name. Nothing is carried, so nothing is refused.
    with_semantic("var def = one();", true, |semantic| {
        let mut state = RenameState::new(semantic, Anchor::Fresh, BUN);
        state.set_prior_name_rule(std::sync::Arc::new(PriorNameRule::recorded(
            &names(&["def"]),
            &[],
        )));
        let attempt = state.attempt_validated_rename(
            request(&state, "def", "def"),
            TrailSpec::settling(Tier::ExactMatch),
        );
        assert_ne!(attempt.reason, Some(RejectionReason::PriorLeftover));
        assert_eq!(state.finish().trail.prior_names.refused.refusals, 0);
    });
}

#[test]
fn the_record_lists_short_input_names_but_no_single_letter() {
    for listed in ["Ql4", "BUe", "zH"] {
        assert!(is_recorded_leftover(BUN, listed), "{listed}");
    }
    for unlisted in ["e", "_", "$", "id", "outputOptions"] {
        assert!(!is_recorded_leftover(BUN, unlisted), "{unlisted}");
    }
    assert!(!is_recorded_leftover(NameProfile::NotMinified, "Ql4"));
}

fn request<'n>(state: &RenameState, old_name: &'n str, new_name: &'n str) -> RenameRequest<'n> {
    RenameRequest {
        scope: state.view().program_scope(),
        old_name,
        new_name,
        expected: None,
    }
}

#[test]
fn a_transfer_of_a_leftover_is_refused_and_the_model_s_own_answer_is_not() {
    with_semantic("var Zk9 = one(); var Ab1 = two();", true, |semantic| {
        let mut state = RenameState::new(semantic, Anchor::Fresh, BUN);
        state.set_prior_name_rule(std::sync::Arc::new(PriorNameRule::recorded(
            &names(&["Ql4"]),
            &[],
        )));
        let transfer = state.attempt_validated_rename(
            request(&state, "Zk9", "Ql4"),
            TrailSpec::settling(Tier::ExactMatch),
        );
        assert!(!transfer.applied);
        assert_eq!(transfer.reason, Some(RejectionReason::PriorLeftover));
        let p = state.view().program_scope();
        assert!(state.binding_in(p, "Zk9").is_some(), "still its input name");
        // A name that is on no list transfers.
        let other = state.attempt_validated_rename(
            request(&state, "Ab1", "tileCount"),
            TrailSpec::settling(Tier::ExactMatch),
        );
        assert!(other.applied);
        // The model may still answer with that very name.
        let llm = state.attempt_validated_rename(
            request(&state, "Zk9", "Ql4"),
            TrailSpec::settling(Tier::Llm),
        );
        assert!(llm.applied);
        let refused = &state.finish().trail.prior_names.refused;
        assert_eq!(refused.refusals, 1);
        assert!(refused.prior_names.contains("Ql4"));
        assert!(refused.input_names.contains("Zk9"));
    });
}

#[test]
fn the_reconcile_restores_no_leftover_either() {
    with_semantic("var outputOptions = one();", true, |semantic| {
        let mut state = RenameState::new(semantic, Anchor::Fresh, BUN);
        state.set_prior_name_rule(std::sync::Arc::new(PriorNameRule::Shape(BUN)));
        let attempt = state.attempt_validated_rename(
            request(&state, "outputOptions", "Ql4"),
            TrailSpec::CallerRecords {
                tier: Tier::Reconcile,
            },
        );
        assert_eq!(attempt.reason, Some(RejectionReason::PriorLeftover));
    });
}

/// A hold over two wrappers: `Gq` (module 0) may carry `initColorUtils`,
/// `Jq` (module 1) nothing; the prior also had `initThemeNames`.
fn init_hold(by_decl: &[(u32, usize)]) -> InitNameHold {
    InitNameHold {
        prior_inits: names(&["initColorUtils", "initThemeNames"])
            .into_iter()
            .collect(),
        allowed: vec![
            [("initColorUtils".to_string(), InitEvidence::SameModule)]
                .into_iter()
                .collect(),
            BTreeMap::new(),
        ],
        by_decl: by_decl.iter().copied().collect(),
        by_name: BTreeMap::new(),
    }
}

const TWO_WRAPPERS: &str = "var Gq = W(() => {}); var Jq = W(() => {}); var other = 1;";

#[test]
fn a_wrapper_is_refused_a_prior_init_name_its_module_does_not_vouch_for() {
    with_semantic(TWO_WRAPPERS, true, |semantic| {
        let mut state = RenameState::new(semantic, Anchor::Fresh, BUN);
        let at = |name: &str| TWO_WRAPPERS.find(name).expect("declared") as u32;
        state.set_init_name_hold(std::sync::Arc::new(init_hold(&[
            (at("Gq"), 0),
            (at("Jq"), 1),
        ])));
        // The look-alike: a departed module's init name, by its shape.
        let taken = state.attempt_validated_rename(
            request(&state, "Jq", "initThemeNames"),
            TrailSpec::settling(Tier::StatementTwin),
        );
        assert_eq!(taken.reason, Some(RejectionReason::PriorInitName));
        let p = state.view().program_scope();
        assert!(
            state.binding_in(p, "Jq").is_some(),
            "left for the module step"
        );
        // The module that is the prior's keeps its name.
        let kept = state.attempt_validated_rename(
            request(&state, "Gq", "initColorUtils"),
            TrailSpec::settling(Tier::ExactMatch),
        );
        assert!(kept.applied);
        // A prior name that was no init's is not this rule's question,
        // and neither is a binding that is no wrapper.
        let plain = state.attempt_validated_rename(
            request(&state, "Jq", "setupTheme"),
            TrailSpec::settling(Tier::ExactMatch),
        );
        assert!(plain.applied);
        let no_wrapper = state.attempt_validated_rename(
            request(&state, "other", "initThemeNames"),
            TrailSpec::settling(Tier::ExactMatch),
        );
        assert!(no_wrapper.applied);
        let carry = state.finish().trail.prior_names;
        assert_eq!(
            carry.init_refused.into_iter().collect::<Vec<_>>(),
            vec![("Jq".to_string(), "initThemeNames".to_string())]
        );
    });
}

#[test]
fn the_model_may_give_a_wrapper_any_name() {
    with_semantic(TWO_WRAPPERS, true, |semantic| {
        let mut state = RenameState::new(semantic, Anchor::Fresh, BUN);
        let at = TWO_WRAPPERS.find("Jq").expect("declared") as u32;
        state.set_init_name_hold(std::sync::Arc::new(init_hold(&[(at, 1)])));
        let asked = state.attempt_validated_rename(
            request(&state, "Jq", "initThemeNames"),
            TrailSpec::settling(Tier::ModuleNaming),
        );
        assert!(asked.applied);
    });
}

#[test]
fn a_later_pass_holds_the_wrapper_under_the_name_the_run_gave_it() {
    let trail = with_semantic(TWO_WRAPPERS, true, |semantic| {
        let mut state = RenameState::new(semantic, Anchor::Fresh, BUN);
        let at = TWO_WRAPPERS.find("Jq").expect("declared") as u32;
        state.set_init_name_hold(std::sync::Arc::new(init_hold(&[(at, 1)])));
        let named = state.attempt_validated_rename(
            request(&state, "Jq", "initPluginState"),
            TrailSpec::settling(Tier::ModuleNaming),
        );
        assert!(named.applied);
        state.finish().trail
    });
    // The reconcile parses the generated text: the wrapper is found by
    // its new name, and the prior's diff may not rename it either.
    let generated = "var Gq = W(() => {}); var initPluginState = W(() => {});";
    with_semantic(generated, true, |semantic| {
        let mut state = RenameState::with_trail(semantic, Anchor::Generated, trail, BUN);
        let attempt = state.attempt_validated_rename(
            request(&state, "initPluginState", "initThemeNames"),
            TrailSpec::CallerRecords {
                tier: Tier::ReconcileLastResort,
            },
        );
        assert_eq!(attempt.reason, Some(RejectionReason::PriorInitName));
    });
}
