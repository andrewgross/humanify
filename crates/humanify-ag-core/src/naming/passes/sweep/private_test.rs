//! The model ask for class-private members: a member with no previous
//! name and no name its class implies is asked about with its
//! declaration, its assignments and its uses, and falls back to a number
//! when the model gives nothing usable.

use humanify_ag_model::llm::LlmCall;
use humanify_ag_testkit::fake::{ShuffledFake, reply};
use oxc_allocator::Allocator;

use super::{SweepResult, run_deferred_sweep, sweep_minted_names};
use crate::modules::soundness::collect_eval_with_taint;
use crate::naming::private_members::{
    PrivateNameCounts, name_known_private_members, number_unnamed_private_members,
};
use crate::naming::waves::batch::WaveTunables;
use crate::rename::eligibility::{Eligibility, NeverRename};
use crate::rename::floor::MinifiedStems;
use crate::rename::name_profile::NameProfile;
use crate::rename::validated::RenameState;
use crate::trail::Anchor;

const QUEUE: &str = "class Q {\n  #a;\n  #b = new Map();\n  constructor(x) {\n    this.#a = x;\n  }\n  run() {\n    return compute(this.#a);\n  }\n}\n";

/// The text after the private members were named, the one sweep asking
/// `provider` about what no rule named.
fn named(text: &str, provider: &ShuffledFake) -> (String, PrivateNameCounts, SweepResult) {
    let allocator = Allocator::default();
    let ingest = crate::prior::parse_side(&allocator, text, "input.js").expect("parses");
    let semantic = ingest.semantic();
    let mut state = RenameState::new(semantic, Anchor::Fresh, NameProfile::Bun);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());
    let stems = MinifiedStems::of_program(NameProfile::Bun, semantic);
    let mut counts = name_known_private_members(semantic, &mut state, &[], &[]);
    let asked = sweep_minted_names(
        semantic,
        &mut state,
        &Eligibility::new(NeverRename::UNIVERSAL),
        &collect_eval_with_taint(semantic),
        provider,
        &mut log,
        Anchor::Fresh,
        &params,
        usize::MAX,
        &WaveTunables::default(),
        None,
        &stems,
    );
    counts.asked = asked.private_named;
    let (numbered, refused) = number_unnamed_private_members(semantic, &mut state);
    counts.numbered = numbered;
    assert_eq!(counts.refused + refused, 0, "a decided name was refused");
    let out = crate::naming::waves::render::render_program_with(semantic, &state, &[]);
    (out, counts, asked)
}

/// A model that answers the private-member asks with `answer` and
/// declines every other ask.
fn answering(
    answer: impl Fn(&LlmCall) -> Vec<(&'static str, &'static str)> + 'static,
) -> ShuffledFake {
    ShuffledFake::answering(1, move |call| {
        let private = call.request.identifiers.iter().all(|i| i.starts_with('#'));
        let names = if private { answer(call) } else { Vec::new() };
        reply(names.into_iter().map(|(k, v)| (k, Some(v.to_string()))))
    })
}

/// The identifiers of each private-member ask `provider` was sent.
fn member_asks(provider: &ShuffledFake) -> Vec<Vec<String>> {
    provider
        .calls()
        .into_iter()
        .map(|c| c.request.identifiers)
        .filter(|ids| ids.iter().all(|i| i.starts_with('#')))
        .collect()
}

#[test]
fn one_sweep_asks_about_variables_and_private_members() {
    let provider = ShuffledFake::answering(1, |call| {
        reply(call.request.identifiers.iter().map(|id| {
            let name = match id.as_str() {
                "#a" => Some("#source"),
                "x" => Some("input"),
                _ => None,
            };
            (id.clone(), name.map(str::to_string))
        }))
    });
    let text = "class Queue {\n  #a;\n  constructor(x) {\n    this.#a = x;\n  }\n}\n";
    let (out, counts, asked) = named(text, &provider);
    assert!(out.contains("this.#source = input;"), "{out}");
    assert_eq!(
        (asked.named, asked.private_named, asked.private_groups),
        (2, 1, 1)
    );
    assert_eq!((counts.asked, counts.numbered), (1, 0));
}

#[test]
fn the_deferred_sweep_asks_about_private_members_and_numbers_the_rest() {
    let text = "class Queue {\n  #a;\n  #b;\n  fill(input, other) {\n    this.#a = input;\n    this.#b = other;\n  }\n}\n";
    let provider = answering(|_| vec![("#a", "#source")]);
    let params = humanify_ag_model::llm::CacheKeyParams::default();
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(params.clone());
    let out = run_deferred_sweep(
        text,
        Anchor::Generated,
        &Eligibility::new(NeverRename::UNIVERSAL),
        &provider,
        &mut log,
        &params,
        usize::MAX,
        crate::trail::StrategyTrail::enabled(),
        false,
        &WaveTunables::default(),
        &Default::default(),
        &MinifiedStems::empty(NameProfile::Bun),
        &[],
        super::SweepOrigin {
            input_names: None,
            library_named: Default::default(),
            layout: crate::toolchain::BundleLayout::SingleWrapperFunction,
        },
    )
    .expect("the sweep parses its text");
    let code = out.code.expect("names were applied");
    assert!(
        code.contains("this.#source = input;") && code.contains("this.#field2 = other;"),
        "{code}"
    );
    assert_eq!((out.sweep.private_named, out.private_numbered), (1, 1));
}

#[test]
fn a_member_no_rule_names_is_asked_about_with_its_declaration_assignments_and_uses() {
    let provider = answering(|call| {
        assert_eq!(call.request.identifiers, ["#a"], "only the unnamed member");
        let prompt = &call.user_prompt;
        for shown in [
            "Analyze these class-private members",
            "Identifier: #a\n",
            "  Declaration: #a;\n",
            "  Assignments:\n    this.#a = x;\n",
            "  Usage:\n    return compute(this.#a);\n",
            "Identifiers to rename: #a\n",
            "Names already in use (MUST avoid these): #map\n",
        ] {
            assert!(prompt.contains(shown), "missing {shown:?} in:\n{prompt}");
        }
        assert!(
            call.system_prompt.contains("class-private members"),
            "{}",
            call.system_prompt
        );
        vec![("#a", "#source")]
    });
    let (out, counts, asked) = named(QUEUE, &provider);
    assert!(
        out.contains("#source;") && out.contains("this.#source = x") && out.contains("#map = new"),
        "{out}"
    );
    assert_eq!(member_asks(&provider).len(), 1);
    assert_eq!((counts.asked, counts.numbered, counts.derived), (1, 0, 1));
    assert_eq!(asked.private_named, 1);
}

#[test]
fn an_answer_is_read_with_or_without_the_hash() {
    let provider = answering(|_| vec![("a", "source")]);
    let (out, counts, _) = named(QUEUE, &provider);
    assert!(out.contains("this.#source = x"), "{out}");
    assert_eq!(counts.asked, 1);
}

#[test]
fn a_member_the_model_does_not_name_gets_its_number() {
    let provider = answering(|_| vec![]);
    let (out, counts, _) = named(QUEUE, &provider);
    assert!(out.contains("this.#field1 = x"), "{out}");
    assert_eq!((counts.asked, counts.numbered), (0, 1));
}

#[test]
fn a_name_the_class_already_has_is_asked_again_with_the_reason() {
    let provider = answering(|call| {
        if call.request.is_retry == Some(true) {
            assert!(
                call.user_prompt
                    .contains("\"#a\" was suggested as \"#map\""),
                "the re-ask says what failed:\n{}",
                call.user_prompt
            );
            assert!(
                call.user_prompt.contains("Identifier: #a\n"),
                "the re-ask shows the member again:\n{}",
                call.user_prompt
            );
            vec![("#a", "#source")]
        } else {
            vec![("#a", "#map")]
        }
    });
    let (out, counts, asked) = named(QUEUE, &provider);
    assert!(
        out.contains("this.#source = x") && out.contains("#map = new"),
        "{out}"
    );
    assert_eq!(member_asks(&provider).len(), 2);
    assert_eq!((counts.asked, asked.reasked), (1, 1));
}

#[test]
fn members_of_one_class_are_asked_together_and_other_classes_apart() {
    let text = "class A {\n  #a;\n  #b;\n  m(x, y) {\n    this.#a = x;\n    this.#b = y;\n  }\n}\nclass B {\n  #a;\n  m(x) {\n    this.#a = x;\n  }\n}\n";
    let provider = answering(|call| {
        if call.request.identifiers.len() == 2 {
            vec![("#a", "#left"), ("#b", "#right")]
        } else {
            vec![("#a", "#only")]
        }
    });
    let (out, counts, _) = named(text, &provider);
    assert_eq!(member_asks(&provider), [vec!["#a", "#b"], vec!["#a"]]);
    assert!(
        out.contains("this.#left = x") && out.contains("this.#right = y"),
        "{out}"
    );
    assert!(out.contains("this.#only = x"), "{out}");
    assert_eq!(counts.asked, 3);
}

#[test]
fn nothing_is_asked_when_every_member_has_a_name() {
    let provider = answering(|_| panic!("nothing to ask"));
    let (out, counts, _) = named("class A {\n  #a = new Map();\n  #size = 0;\n}\n", &provider);
    assert!(out.contains("#map = new Map()"), "{out}");
    assert_eq!((counts.asked, counts.kept, counts.derived), (0, 1, 1));
}
