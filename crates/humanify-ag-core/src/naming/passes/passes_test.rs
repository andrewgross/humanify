//! Tests for the naming passes' re-ask policy, end to end through the
//! sweep. The reconcile/permutation units keep their own module tests.

use humanify_ag_testkit::fake::{ShuffledFake, names, reply};
use oxc_allocator::Allocator;

use super::sweep::{DecidedNames, collect_sweep_targets, run_deferred_sweep, sweep_minted_names};
use crate::ingest::Ingest;
use crate::modules::soundness::collect_eval_with_taint;
use crate::naming::waves::render::render_program;
use crate::rename::eligibility::Eligibility;
use crate::rename::validated::RenameState;
use crate::rename::validated::scopes::BScopeId;
use crate::trail::Anchor;

/// The scope a name is registered in (a helper for these tests' setup).
fn scope_holding(state: &RenameState, name: &str) -> BScopeId {
    (0..state.view().scopes.len())
        .map(|i| BScopeId(i as u32))
        .find(|s| state.binding_in(*s, name).is_some())
        .unwrap_or_else(|| panic!("no scope holds {name:?}"))
}

/// The coverage-sweep collision retry: a sweep suggestion
/// rejected for a name-collision class (`target-in-scope` here — the
/// sibling `used` holds the name) gets ONE re-ask that DISCLOSES the
/// previous suggestion, and the re-asked suggestion applies through the
/// same validation. Without the re-ask this shape of sweep records the
/// drop and `Kq_` keeps its minted name forever.
#[test]
fn a_sweep_collision_gets_one_disclosed_reask() {
    let text = "function f() {\n  var used = one();\n  var Kq_ = two();\n  return used + Kq_;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let params = humanify_ag_model::llm::CacheKeyParams::default();

    // First ask: decline `f`, suggest the sibling's name for `Kq_` (the
    // collision). Re-ask: a fresh name — and the re-ask's prompt must
    // disclose the collision.
    let asks = std::rc::Rc::new(std::cell::Cell::new(0usize));
    let counter = asks.clone();
    let provider = ShuffledFake::answering(1, move |c| {
        let n = counter.replace(counter.get() + 1);
        if n > 0 {
            assert_eq!(
                c.request.identifiers,
                ["Kq_"],
                "only the rejected id re-asks"
            );
            assert!(
                c.user_prompt.contains(
                    "\"Kq_\" was suggested as \"used\" but that name is already used by another variable in the same scope"
                ),
                "the re-ask discloses the collision: {}",
                c.user_prompt
            );
            assert!(
                c.user_prompt.contains("DO NOT suggest these names: used"),
                "the re-ask blocklists the rejected name: {}",
                c.user_prompt
            );
        }
        let suggestion = if n == 0 { "used" } else { "usedRunner" };
        reply([("Kq_", Some(suggestion.to_string()))])
    });

    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());
    let r = sweep_minted_names(
        semantic,
        &mut state,
        &eligible,
        &taint,
        &provider,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &crate::naming::waves::batch::WaveTunables::default(),
        None,
        &crate::rename::floor::MinifiedStems::of_program(
            crate::rename::name_profile::NameProfile::Bun,
            semantic,
        ),
    );
    assert_eq!(asks.get(), 2, "exactly one re-ask (it applied)");
    assert_eq!(r.reasked, 1, "the retry is recorded");
    assert_eq!(r.named, 1, "the re-asked suggestion applied");
    // Provenance targeting: the unasked descriptive `used`
    // is a target too (the sweep does not gate on the name's shape), and
    // the provider declines it — so `f` and `used` both stay skipped.
    assert_eq!(r.skipped, 2);
    // The ask trace (`--dump-asks`): the first round carries no cause; the
    // re-ask records the reask class and the applier's rejection code.
    assert_eq!(r.dispatches.len(), 2, "both asks recorded");
    assert_eq!(
        r.dispatches[0].ask.cause, None,
        "the first round is causeless"
    );
    assert_eq!(
        r.dispatches[1].ask.cause,
        Some(crate::naming::ask_trace::RetryCause::NameTaken)
    );
    assert_eq!(
        r.dispatches[1].ask.detail.as_deref(),
        Some("target-in-scope"),
        "the seeding rejection's code is recorded"
    );
    assert_eq!(r.dispatches[1].request.is_retry, Some(true));
    let code = render_program(semantic, &state);
    assert!(
        code.contains("var usedRunner = two();"),
        "the retried name landed: {code}"
    );
}

/// Bounded: answer the SAME colliding name on every ask and the sweep
/// gives up after the TWO re-asks of the default budget — never a loop,
/// and the give-up is recorded.
#[test]
fn a_stubborn_sweep_gives_up_after_the_default_two_reasks() {
    let text = "function f() {\n  var used = one();\n  var Kq_ = two();\n  return used + Kq_;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    let stubborn = ShuffledFake::answering(1, |_| reply([("Kq_", Some("used".to_string()))]));
    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());
    let r = sweep_minted_names(
        semantic,
        &mut state,
        &eligible,
        &taint,
        &stubborn,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &crate::naming::waves::batch::WaveTunables::default(),
        None,
        &crate::rename::floor::MinifiedStems::of_program(
            crate::rename::name_profile::NameProfile::Bun,
            semantic,
        ),
    );
    assert_eq!(
        stubborn.calls().len(),
        3,
        "the initial ask plus the two re-asks of the default budget"
    );
    assert_eq!(r.reasked, 2, "one re-ask target per round, two rounds");
    assert_eq!(r.named, 0);
    assert_eq!(r.reask_dropped, 1, "the give-up is recorded");
    assert_eq!(render_program(semantic, &state), text, "nothing applied");
}

/// The accumulation pin: a sweep target whose re-ask ALSO collides gets
/// the second re-ask of the default budget, and that re-ask's prompt
/// discloses EVERY prior suggestion with its rejection reason — both
/// failed names, both conflict lines, both in the do-not-suggest block.
#[test]
fn the_second_sweep_reask_discloses_every_prior_suggestion_and_is_bounded() {
    let text = "function f() {\n  var used = one();\n  var Kq_ = two();\n  return used + Kq_;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    // First ask: the sibling's name (a target-in-scope collision). Re-ask
    // 1: `console` — a global builtin, rejected as invalid-target (a
    // DIFFERENT reaskable class, so the second re-ask's disclosure must
    // carry both reasons). Re-ask 2: the sibling's name again; the budget
    // is spent and the target gives up.
    let provider = ShuffledFake::answering(1, {
        let asks = std::cell::Cell::new(0usize);
        move |c| {
            asks.set(asks.get() + 1);
            let n = asks.get();
            let suggestion = match n {
                1 => "used",
                2 => "console",
                _ => "used",
            };
            if n >= 2 {
                assert_eq!(c.request.identifiers, ["Kq_"]);
            }
            if n == 3 {
                // The second re-ask carries the whole history —
                // both suggestions, each with its own reason.
                assert!(
                c.user_prompt.contains(
                    "\"Kq_\" was suggested as \"used\" but that name is already used by another variable in the same scope"
                ),
                "the collision disclosed: {}",
                c.user_prompt
            );
                assert!(
                c.user_prompt.contains(
                    "\"Kq_\" was suggested as \"console\" which is not allowed (reserved word, global built-in, or invalid syntax)"
                ),
                "the invalid target disclosed: {}",
                c.user_prompt
            );
                assert!(
                    c.user_prompt
                        .contains("DO NOT suggest these names: used, console"),
                    "the accumulated blocklist: {}",
                    c.user_prompt
                );
            }
            reply([("Kq_", Some(suggestion.to_string()))])
        }
    });
    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());
    let r = sweep_minted_names(
        semantic,
        &mut state,
        &eligible,
        &taint,
        &provider,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &crate::naming::waves::batch::WaveTunables::default(),
        None,
        &crate::rename::floor::MinifiedStems::of_program(
            crate::rename::name_profile::NameProfile::Bun,
            semantic,
        ),
    );
    assert_eq!(provider.calls().len(), 3, "bounded: no third re-ask");
    assert_eq!(r.reasked, 2, "one re-ask round each");
    assert_eq!(r.reask_dropped, 1, "the give-up is recorded");
    assert_eq!(r.named, 0);
    assert_eq!(render_program(semantic, &state), text, "nothing applied");
}

/// There is no single-letter exemption. An unasked `i` is a sweep
/// TARGET, so it gets asked and can be named. Under provenance targeting
/// the letter needs no shape argument at all: no record, no rename —
/// target.
#[test]
fn a_never_asked_single_letter_is_a_sweep_target_and_gets_asked() {
    let text = "function f() {\n  var i = 0;\n  return i + 1;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    let provider = ShuffledFake::answering(1, |c| {
        names(c, |id| {
            match id {
                "i" => "index",
                "f" => "handler",
                _ => panic!("unexpected sweep target {id:?}"),
            }
            .to_string()
        })
    });
    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());

    let r = sweep_minted_names(
        semantic,
        &mut state,
        &eligible,
        &taint,
        &provider,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &crate::naming::waves::batch::WaveTunables::default(),
        None,
        &crate::rename::floor::MinifiedStems::of_program(
            crate::rename::name_profile::NameProfile::Bun,
            semantic,
        ),
    );
    let asked: Vec<String> = provider
        .calls()
        .into_iter()
        .flat_map(|c| c.request.identifiers)
        .collect();
    assert!(
        asked.iter().any(|id| id == "i"),
        "the loop counter `i` is asked: {asked:?}"
    );
    assert_eq!(r.named, 2, "both targets named");
    let code = render_program(semantic, &state);
    assert!(
        code.contains("var index = 0;"),
        "the letter's answer landed: {code}"
    );
    assert!(code.contains("function handler("), "{code}");
}

/// The other half of the decision: a single letter is an acceptable
/// ANSWER. The model answering `i` for a mint target lands (a loop
/// counter may keep its letter), and the carried rule covers
/// the APPLIED letter — `is_below_floor_name("i")` is true — so
/// `validated` marks it carried and the sweep
/// cannot re-roll it later in the run.
#[test]
fn a_single_letter_answer_lands_and_is_marked_carried() {
    let text = "function f() {\n  var Kq_ = two();\n  return Kq_;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    let letter_answer = ShuffledFake::answering(1, |c| {
        names(c, |id| {
            match id {
                "Kq_" => "i",
                "f" => "handler",
                _ => panic!("unexpected sweep target {id:?}"),
            }
            .to_string()
        })
    });
    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());

    let r = sweep_minted_names(
        semantic,
        &mut state,
        &eligible,
        &taint,
        &letter_answer,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &crate::naming::waves::batch::WaveTunables::default(),
        None,
        &crate::rename::floor::MinifiedStems::of_program(
            crate::rename::name_profile::NameProfile::Bun,
            semantic,
        ),
    );
    assert_eq!(r.named, 2, "the letter answer applied");
    let code = render_program(semantic, &state);
    assert!(
        code.contains("var i = two();"),
        "the single-letter answer landed: {code}"
    );
    assert_eq!(
        state.carried_count(),
        1,
        "the deliberately applied `i` is carried — the sweep must not re-roll it"
    );
    // And the carried protection is real: a fresh target collection over
    // the SAME state (what a later sweep round in the run would see) must
    // not include the applied letter, and a second sweep dispatch asks
    // nothing at all.
    let again = collect_sweep_targets(semantic, &state, &eligible, &taint, None);
    assert!(
        again.iter().all(|t| t.name != "i"),
        "the carried `i` is not a target again: {:?}",
        again.iter().map(|t| t.name.clone()).collect::<Vec<_>>()
    );
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());

    let r2 = sweep_minted_names(
        semantic,
        &mut state,
        &eligible,
        &taint,
        &letter_answer,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &crate::naming::waves::batch::WaveTunables::default(),
        None,
        &crate::rename::floor::MinifiedStems::of_program(
            crate::rename::name_profile::NameProfile::Bun,
            semantic,
        ),
    );
    assert_eq!(
        (r2.named, r2.dispatches.len()),
        (0, 0),
        "the applied letter is never re-asked within the run"
    );
}

/// The answer filter keeps its PURPOSE — refusing re-minted junk — now
/// that single letters pass: `a1b`-shaped mint heads and `_`-tails are
/// still refused as still-below-floor, never applied.
#[test]
fn sweep_junk_answers_are_still_refused() {
    let text = "function f() {\n  var Kq_ = two();\n  return Kq_;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    let junk = ShuffledFake::answering(1, |c| {
        names(c, |id| {
            match id {
                "Kq_" => "a1b",
                "f" => "x_",
                _ => panic!("unexpected sweep target {id:?}"),
            }
            .to_string()
        })
    });
    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());

    let r = sweep_minted_names(
        semantic,
        &mut state,
        &eligible,
        &taint,
        &junk,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &crate::naming::waves::batch::WaveTunables::default(),
        None,
        &crate::rename::floor::MinifiedStems::of_program(
            crate::rename::name_profile::NameProfile::Bun,
            semantic,
        ),
    );
    assert_eq!(r.named, 0, "no junk answer applied");
    assert_eq!(r.skipped, 2);
    assert_eq!(render_program(semantic, &state), text, "nothing applied");
    let reasons: Vec<&str> = state
        .trail()
        .entries()
        .iter()
        .flat_map(|e| &e.attempts)
        .filter_map(|a| a.reason.as_deref())
        .collect();
    assert_eq!(
        reasons,
        ["still-below-floor", "still-below-floor"],
        "both junk answers are refused as still-below-floor"
    );
}

/// Fix A in the sweep: the sweep asks the SAME answer-quality
/// question as the main pass. `setMethodH6t` wears the program's minified
/// `H6t` as a word — its shape alone passes the sweep's junk filter (the
/// stem is at the END), so before the fix it applied. Refused, it gets a
/// disclosed re-ask naming the stem, and the descriptive re-ask lands.
#[test]
fn a_sweep_answer_borrowing_a_minified_stem_is_refused_and_reasked() {
    let text = "var H6t = {};\nfunction f() {\n  var Kq_ = two(H6t);\n  return Kq_;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    let provider = ShuffledFake::answering(1, |c| {
        let retry = c.request.prior_rejects.is_some();
        if retry {
            assert!(
                c.user_prompt.contains(
                    "- \"Kq_\" was suggested as \"setMethodH6t\" which reuses the minified name \"H6t\""
                ),
                "the re-ask names the borrowed stem: {}",
                c.user_prompt
            );
        }
        names(c, |id| {
            match id {
                "Kq_" if retry => "methodSetter",
                "Kq_" => "setMethodH6t",
                // Everything else DECLINES (an empty answer): echoing
                // `H6t` would now be a refused echo (round 2), not a
                // decline.
                _ => "",
            }
            .to_string()
        })
    });
    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());
    let r = sweep_minted_names(
        semantic,
        &mut state,
        &eligible,
        &taint,
        &provider,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &crate::naming::waves::batch::WaveTunables::default(),
        None,
        &crate::rename::floor::MinifiedStems::of_program(
            crate::rename::name_profile::NameProfile::Bun,
            semantic,
        ),
    );
    let code = render_program(semantic, &state);
    assert!(
        !code.contains("setMethodH6t"),
        "the junk never lands: {code}"
    );
    assert!(code.contains("var methodSetter = two(H6t);"), "{code}");
    assert_eq!(reasks(&provider), 1, "one disclosed re-ask");
    assert_eq!(r.reasked, 1);
}

/// Round 2's IDENTITY ECHO in the sweep — the same answer-quality rule as
/// the wave barrier: a multi-letter minified target answered with itself
/// (`yl` → `yl`) is refused (a disclosed re-ask saying it IS the minified
/// name), and a model that keeps echoing leaves it EXHAUSTED — still a
/// target — never a decided keep. A single letter's echo stays a keep.
#[test]
fn a_sweep_echo_of_a_minified_name_is_refused_and_reasked() {
    let text = "function f() {\n  var yl = two();\n  var i = one();\n  return yl + i;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    for relent in [true, false] {
        let provider = ShuffledFake::answering(1, move |c| {
            let retry = c.request.prior_rejects.is_some();
            if retry {
                assert!(
                    c.user_prompt
                        .contains("- \"yl\" is the minified name; suggest a descriptive name"),
                    "the re-ask says the echo IS the minified name: {}",
                    c.user_prompt
                );
            }
            names(c, |id| match id {
                "yl" if retry && relent => "itemTotal".to_string(),
                other => other.to_string(),
            })
        });
        let mut state = RenameState::new(
            semantic,
            Anchor::Fresh,
            crate::rename::name_profile::NameProfile::Bun,
        );
        let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());
        let r = sweep_minted_names(
            semantic,
            &mut state,
            &eligible,
            &taint,
            &provider,
            &mut log,
            Anchor::Fresh,
            &params,
            usize::MAX,
            &crate::naming::waves::batch::WaveTunables::default(),
            None,
            &crate::rename::floor::MinifiedStems::of_program(
                crate::rename::name_profile::NameProfile::Bun,
                semantic,
            ),
        );
        let code = render_program(semantic, &state);
        if relent {
            assert!(code.contains("var itemTotal = two();"), "{code}");
            assert_eq!(reasks(&provider), 1, "one disclosed re-ask");
        } else {
            assert!(code.contains("var yl = two();"), "{code}");
            assert_eq!(reasks(&provider), 2, "the budget");
            assert_eq!(r.exhausted_names, ["yl"], "still a target; `i` is a keep");
        }
        assert!(code.contains("var i = one();"), "{code}");
    }
}

/// The unasked class under provenance targeting: the sweep targets
/// bindings that were not asked
/// ANYWHERE, whatever their name looks like. The real-tree exemplar is
/// `Ye` in `[Ye, setSelectedIndex]` (is-item-or-disabled-header.js, 2.1.213
/// walk trees) — a MULTI-LETTER destructure value slot no ask window ever
/// covered. `setSelected` here stands for the half that WAS decided: the
/// pass records a wave rename for it before the sweep runs, so the LEDGER
/// (not the shape) is what keeps it out.
#[test]
fn a_never_asked_destructure_value_slot_is_a_sweep_target_even_when_descriptive() {
    let text = "function f() {\n  const [valueSlot, setValueSlot] = use();\n  return valueSlot + setValueSlot;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    // The setter half was decided by a wave: the model renamed it.
    let scope = scope_holding(&state, "valueSlot");
    let setter = state.get_binding(scope, "setValueSlot").expect("setter");
    let applied = state.attempt_validated_rename(
        crate::rename::validated::RenameRequest {
            scope,
            old_name: "setValueSlot",
            new_name: "setSelected",
            expected: None,
        },
        crate::rename::validated::TrailSpec::CallerRecords {
            tier: crate::trail::Tier::Llm,
        },
    );
    assert!(applied.applied, "the wave rename landed");
    state.record(
        setter,
        "setValueSlot",
        crate::trail::Attempt::new(crate::trail::Tier::Llm, crate::trail::Outcome::Applied)
            .proposed("setSelected"),
        false,
    );
    let targets = collect_sweep_targets(semantic, &state, &eligible, &taint, None);
    let names: Vec<&str> = targets.iter().map(|t| t.name.as_str()).collect();
    assert!(
        names.contains(&"valueSlot"),
        "the never-asked value slot reaches the sweep whatever its name looks like: {names:?}"
    );
    assert!(
        !names.contains(&"setSelected") && !names.contains(&"setValueSlot"),
        "the renamed half is out by the LEDGER, not by shape: {names:?}"
    );
}

/// Provenance targeting, the churn half: a binding the
/// model was already asked about is NOT re-targeted (the p2sBytes-class
/// re-roll ends), and neither is one renamed this run — while an identifier
/// whose retry budget EXHAUSTED still-unrenamed remains a target (it is
/// exactly the thing that is not properly renamed), and so does a
/// declined one that still wears the minifier's short name.
#[test]
fn decided_bindings_are_not_retargeted_but_exhausted_ones_are() {
    let text = "function f() {\n  var used = one();\n  var p2sBytes = two();\n  var Och_ = three();\n  var Zk9 = four();\n  return used + p2sBytes + Och_ + Zk9;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let f_scope = scope_holding(&state, "Zk9");
    // `used` was renamed this run.
    let used = state.get_binding(f_scope, "used").expect("used");
    let applied = state.attempt_validated_rename(
        crate::rename::validated::RenameRequest {
            scope: f_scope,
            old_name: "used",
            new_name: "usedValue",
            expected: None,
        },
        crate::rename::validated::TrailSpec::CallerRecords {
            tier: crate::trail::Tier::Llm,
        },
    );
    assert!(applied.applied);
    state.record(
        used,
        "used",
        crate::trail::Attempt::new(crate::trail::Tier::Llm, crate::trail::Outcome::Applied)
            .proposed("usedValue"),
        false,
    );
    // `p2sBytes` and `Zk9` were asked and the model declined — a
    // terminal keep for a name that is not the minifier's short one.
    for name in ["p2sBytes", "Zk9"] {
        let binding = state.get_binding(f_scope, name).expect(name);
        state.record(
            binding,
            name,
            crate::trail::Attempt::new(crate::trail::Tier::Llm, crate::trail::Outcome::Abstained)
                .reason("llm-declined"),
            false,
        );
    }
    // `Och_` was asked, every suggestion collided, the budget died.
    let och = state.get_binding(f_scope, "Och_").expect("Och_");
    state.record(
        och,
        "Och_",
        crate::trail::Attempt::new(crate::trail::Tier::Llm, crate::trail::Outcome::Rejected)
            .proposed("taken")
            .reason("target-in-scope"),
        false,
    );
    state.mark_exhausted(och);
    let targets = collect_sweep_targets(semantic, &state, &eligible, &taint, None);
    let names: Vec<&str> = targets.iter().map(|t| t.name.as_str()).collect();
    assert!(
        !names.contains(&"usedValue") && !names.contains(&"used"),
        "a rename applied this run is not re-asked: {names:?}"
    );
    assert!(
        !names.contains(&"p2sBytes"),
        "a model-kept name is not re-asked — the p2sBytes churn ends: {names:?}"
    );
    assert!(
        names.contains(&"Zk9"),
        "a declined name that is still the minifier's short one is asked again: {names:?}"
    );
    assert!(
        names.contains(&"Och_"),
        "a retry-exhausted identifier is STILL a target: {names:?}"
    );
}

/// The convention carve-outs stay carve-outs under provenance targeting:
/// all-underscore (`_`, `__`) and `$`-only names are deliberate
/// placeholders, never asked, never counted as missed.
#[test]
fn convention_carveouts_are_never_sweep_targets() {
    let text = "function f() {\n  var _ = one();\n  var __ = two();\n  var $ = three();\n  return _ + __ + $;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let targets = collect_sweep_targets(semantic, &state, &eligible, &taint, None);
    let names: Vec<&str> = targets.iter().map(|t| t.name.as_str()).collect();
    for out in ["_", "__", "$"] {
        assert!(
            !names.contains(&out),
            "the {out:?} carve-out is never a target: {names:?}"
        );
    }
}

/// The deferred sweep parses a NEW text (reconciled-or-generated), so
/// per-binding identity from the naming era does not reach it. Its ledger
/// join is BY NAME — the one identity that survives the text boundary —
/// and it must respect the same rule: decided names are skipped, exhausted
/// and never-asked names are asked.
#[test]
fn the_deferred_sweep_skips_decided_names_and_keeps_exhausted_ones() {
    let text = "var Kq_ = one();\nvar kept_ = two();\nvar Och_ = three();\nvar renamed = four();\nfunction f() { return Kq_ + kept_ + Och_ + renamed; }";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    let provider = ShuffledFake::answering(1, |_| reply::<String>([]));
    let decided = DecidedNames {
        renamed_to: ["renamed".to_string()].into_iter().collect(),
        asked: ["kept_".to_string()].into_iter().collect(),
        exhausted: ["Och_".to_string()].into_iter().collect(),
    };
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());
    let out = run_deferred_sweep(
        text,
        Anchor::Generated,
        &eligible,
        &provider,
        &mut log,
        &params,
        usize::MAX,
        crate::trail::StrategyTrail::enabled(),
        false,
        &crate::naming::waves::batch::WaveTunables::default(),
        &decided,
        &crate::rename::floor::MinifiedStems::empty(crate::rename::name_profile::NameProfile::Bun),
        &[],
        crate::naming::passes::sweep::SweepOrigin {
            input_names: None,
            library_named: Default::default(),
            layout: crate::toolchain::BundleLayout::SingleWrapperFunction,
        },
    )
    .expect("the sweep parses its text");
    let asked: Vec<String> = provider
        .calls()
        .into_iter()
        .flat_map(|c| c.request.identifiers)
        .collect();
    assert!(
        asked.iter().any(|n| n == "Kq_"),
        "the never-asked name is asked: {asked:?}"
    );
    assert!(
        asked.iter().any(|n| n == "Och_"),
        "the retry-exhausted name is still a target: {asked:?}"
    );
    assert!(
        !asked.iter().any(|n| n == "kept_"),
        "the decided-kept name is skipped: {asked:?}"
    );
    assert!(
        !asked.iter().any(|n| n == "renamed"),
        "the renamed-by-era name is skipped: {asked:?}"
    );
    // The deferred sweep's classification declares the by-name join.
    let provenance = out.sweep.provenance.as_ref().expect("the classification");
    assert!(provenance.joined);
    assert_eq!(
        provenance.total, 5,
        "Kq_, kept_, Och_, renamed and f (the callees are free refs)"
    );
    assert_eq!(provenance.renamed, 1, "`renamed`, by name");
    // `kept_` joins as decided by name; `Kq_`, `Och_` and `f` were RE-ASKED
    // by this sweep's own dispatches and the decline terminal-keeps them —
    // the newest record this run wins over the join's class.
    assert_eq!(provenance.asked_kept, 4);
    assert_eq!(provenance.exhausted, 0);
    assert_eq!(
        provenance.never_asked, 0,
        "this sweep asked every target it had"
    );
}

/// `--rename-retries 1` gives the single-reask bound
/// for the sweep too; `--rename-retries 0` never re-asks.
#[test]
fn the_sweep_reask_budget_is_configurable() {
    let text = "function f() {\n  var used = one();\n  var Kq_ = two();\n  return used + Kq_;\n}";
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    let counting = || ShuffledFake::answering(1, |_| reply([("Kq_", Some("used".to_string()))]));
    let one = counting();
    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());
    let r = sweep_minted_names(
        semantic,
        &mut state,
        &eligible,
        &taint,
        &one,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &crate::naming::waves::batch::WaveTunables {
            reask_limit: 1,
            ..Default::default()
        },
        None,
        &crate::rename::floor::MinifiedStems::of_program(
            crate::rename::name_profile::NameProfile::Bun,
            semantic,
        ),
    );
    assert_eq!(
        one.calls().len(),
        2,
        "a single-reask budget is the old bound"
    );
    assert_eq!(r.reasked, 1);
    assert_eq!(r.reask_dropped, 1, "the give-up is still recorded");

    let zero = counting();
    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());
    let r = sweep_minted_names(
        semantic,
        &mut state,
        &eligible,
        &taint,
        &zero,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &crate::naming::waves::batch::WaveTunables {
            reask_limit: 0,
            ..Default::default()
        },
        None,
        &crate::rename::floor::MinifiedStems::of_program(
            crate::rename::name_profile::NameProfile::Bun,
            semantic,
        ),
    );
    assert_eq!(zero.calls().len(), 1, "a zero budget never re-asks");
    assert_eq!(r.reasked, 0);
    assert_eq!(r.reask_dropped, 0);
    assert_eq!(
        r.skipped, 3,
        "the declined `f` and `used` plus the rejected `Kq_` stay skipped-but-counted"
    );
}

/// How many re-asks (calls carrying prior rejections) `fake` answered.
fn reasks(fake: &ShuffledFake) -> usize {
    fake.calls()
        .iter()
        .filter(|c| c.request.prior_rejects.is_some())
        .count()
}

/// A big wrapper (the Claude Code shape): `filler` lines of calls, then
/// the targets, deep past line 500.
fn big_wrapper(filler: usize, tail: &str) -> String {
    let mut text = String::from("function wrap() {\n");
    for i in 0..filler {
        text += &format!("  one({i});\n");
    }
    text += tail;
    text += "}\n";
    text
}

/// The bug this pins: the sweep
/// showed the FIRST 500 lines of the group's code, so a target declared
/// past line 500 of a big wrapper was asked BLIND — 300 of 306 sweep asks
/// on the real builds. Now every asked identifier is in the code shown:
/// the sweep windows around each target's declaration and uses.
#[test]
fn a_sweep_target_past_line_500_is_shown_in_its_window() {
    let text = big_wrapper(700, "  var Kq_ = two();\n  one(Kq_);\n  return Kq_;\n");
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, &text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    // Declines everything; the fake records every sweep ask.
    let provider = ShuffledFake::answering(1, |_| reply::<String>([]));
    let mut state = RenameState::new(
        semantic,
        Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());
    let r = sweep_minted_names(
        semantic,
        &mut state,
        &eligible,
        &taint,
        &provider,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &crate::naming::waves::batch::WaveTunables::default(),
        None,
        &crate::rename::floor::MinifiedStems::empty(crate::rename::name_profile::NameProfile::Bun),
    );
    let asks: Vec<(Vec<String>, String)> = provider
        .calls()
        .into_iter()
        .map(|c| (c.request.identifiers, c.request.code))
        .collect();
    assert!(
        asks.iter().any(|(ids, _)| ids.iter().any(|n| n == "Kq_")),
        "the deep target is asked: {:?}",
        asks.iter().map(|(ids, _)| ids).collect::<Vec<_>>()
    );
    for (ids, code) in asks.iter() {
        assert!(
            code.split('\n').count() <= crate::naming::code_window::MAX_CODE_LINES + 1,
            "the window respects the code budget"
        );
        let missing = crate::naming::shown::unshown(code, ids);
        assert!(
            missing.is_empty(),
            "every asked identifier is in the code shown; missing {missing:?}"
        );
    }
    assert_eq!(r.not_shown, 0, "nothing needed refusing");
    assert_eq!(r.targets_asked, r.targets_shown);
}

/// The class-id floor over `text`, rendered.
fn floor_derived(text: &str, profile: crate::rename::name_profile::NameProfile) -> (String, usize) {
    let eligible = Eligibility::new(crate::rename::eligibility::NeverRename::UNIVERSAL);
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let mut state = RenameState::new(semantic, Anchor::Fresh, profile);
    let result =
        super::floor_passes::derive_expression_inner_names(semantic, &mut state, &eligible, &taint);
    (render_program(semantic, &state), result.derived)
}

#[test]
fn a_class_expression_with_a_three_letter_renamer_name_takes_its_owners_name() {
    use crate::rename::name_profile::NameProfile;
    // Digitless three-letter names are not minted by shape (they read like
    // words): the owner's descriptive name is what makes them candidates.
    let text = "var CliUserError, registry = {};\nCliUserError = class Fcn extends Error {};\nregistry.JwtInvalidError = class nJe extends Error {\n  static make() {\n    return new nJe();\n  }\n};\n";
    let (out, derived) = floor_derived(text, NameProfile::Bun);
    assert_eq!(derived, 2, "{out}");
    assert!(
        out.contains("CliUserError = class CliUserError extends Error"),
        "{out}"
    );
    assert!(
        out.contains("registry.JwtInvalidError = class JwtInvalidError extends Error"),
        "{out}"
    );
    assert!(out.contains("return new JwtInvalidError();"), "{out}");
}

#[test]
fn a_class_expression_named_with_a_word_or_in_unminified_code_keeps_its_name() {
    use crate::rename::name_profile::NameProfile;
    let words = "var registry = {}, module = {};\nregistry.KeyStore = class Map extends Object {};\nregistry.Parser = class Parser {};\nmodule.exports = class Doc {};\n";
    let (out, derived) = floor_derived(words, NameProfile::Bun);
    assert_eq!((out.as_str(), derived), (words, 0));
    let text = "var registry = {};\nregistry.JwtInvalidError = class nJe extends Error {};\n";
    let (out, derived) = floor_derived(text, NameProfile::NotMinified);
    assert_eq!((out.as_str(), derived), (text, 0));
}
