use std::collections::BTreeSet;

use super::{Leftovers, leftovers_of_text};
use crate::rename::eligibility::{Eligibility, NeverRename};
use crate::rename::name_profile::NameProfile;
use crate::rename::prior_names::RefusedPriorNames;

fn count(fresh: &str, shipped: &str) -> Leftovers {
    count_held(fresh, shipped, &BTreeSet::new())
}

/// `held`: the places of the held bindings' symbols in the program.
fn count_held(fresh: &str, shipped: &str, held: &BTreeSet<u32>) -> Leftovers {
    let eligible = Eligibility::new(NeverRename::UNIVERSAL);
    leftovers_of_text(
        fresh,
        shipped,
        &eligible,
        NameProfile::Bun,
        held,
        &RefusedPriorNames::default(),
    )
    .expect("comparable")
}

fn refused(pairs: &[(&str, &str)]) -> RefusedPriorNames {
    let mut out = RefusedPriorNames::default();
    for (worn, prior) in pairs {
        out.note(worn, prior);
    }
    out
}

fn count_refused(fresh: &str, shipped: &str, refused: &RefusedPriorNames) -> Leftovers {
    let eligible = Eligibility::new(NeverRename::UNIVERSAL);
    let held = BTreeSet::new();
    leftovers_of_text(fresh, shipped, &eligible, NameProfile::Bun, &held, refused)
        .expect("comparable")
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|n| n.to_string()).collect()
}

#[test]
fn the_names_for_the_next_run_s_record_are_the_short_input_names_but_no_single_letter() {
    let fresh = "function f(a, b) {\n  var Kq1 = a, BUe = b;\n  return Kq1 + BUe;\n}\n";
    let shipped =
        "function compute(a, total) {\n  var Kq1 = a, BUe = total;\n  return Kq1 + BUe;\n}\n";
    let got = count(fresh, shipped);
    assert_eq!(got.recorded, set(&["BUe", "Kq1"]));
    assert!(got.kept.is_empty());
}

#[test]
fn a_refused_name_the_run_gave_again_by_itself_is_kept() {
    // `Zk9` was refused the prior's `x86` and the model answered `x86`;
    // `Ab1` was refused `Ql4` and the model named it.
    let got = count_refused(
        "var Zk9 = 1, Ab1 = 2;\n",
        "var x86 = 1, avifOptions = 2;\n",
        &refused(&[("Zk9", "x86"), ("Ab1", "Ql4")]),
    );
    assert_eq!(got.kept, set(&["x86"]));
    assert!(got.recorded.is_empty());
    assert_eq!((got.prior_refusals, got.prior_refused_names), (2, 2));
}

#[test]
fn a_refused_binding_left_under_its_input_name_is_kept_under_that_name() {
    // `Zk9` was refused the prior's `Ql4`, and no pass of the run gave it
    // another name: next time `Zk9` is carried.
    let got = count_refused(
        "var Zk9 = 1, Ab1 = 2;\n",
        "var Zk9 = 1, Ab1 = 2;\n",
        &refused(&[("Zk9", "Ql4")]),
    );
    assert_eq!(got.kept, set(&["Zk9"]));
    assert_eq!(got.recorded, set(&["Ab1", "Zk9"]));
}

#[test]
fn a_binding_that_still_wears_its_short_input_name_is_counted() {
    let fresh = "function f(a, b) {\n  var Kq1 = a, BUe = b;\n  return Kq1 + BUe;\n}\n";
    let shipped =
        "function compute(a, total) {\n  var Kq1 = a, BUe = total;\n  return Kq1 + BUe;\n}\n";
    let got = count(fresh, shipped);
    assert_eq!(got.not_renamed, 3);
    assert_eq!(got.kept_input_names(), 3);
    assert_eq!(got.examples, ["a", "Kq1", "BUe"]);
    assert_eq!(got.token_shaped_new_names, 0);
}

#[test]
fn a_name_the_run_changed_is_not_a_kept_one_even_when_it_is_short() {
    // `x9` is not the input's name: a prior's carried leftover or the
    // model's own short answer, counted apart.
    let got = count("var Kq1 = 1, Zz2 = 2;\n", "var x9 = 1, total = 2;\n");
    assert_eq!(got.kept_input_names(), 0);
    assert_eq!(got.token_shaped_new_names, 1);
}

#[test]
fn real_short_words_and_long_names_are_not_counted() {
    let text =
        "function setup(id, key) {\n  var fs = id, counter = key;\n  return fs + counter;\n}\n";
    let got = count(text, text);
    assert_eq!(got, Leftovers::default());
}

#[test]
fn a_name_frozen_by_a_direct_eval_is_counted_under_its_reason() {
    let text = "function f(a) {\n  return eval(\"a\");\n}\n";
    let got = count(text, text);
    assert_eq!((got.eval_frozen, got.not_renamed), (2, 0));
    assert!(got.examples.is_empty());
}

#[test]
fn a_name_the_library_index_restored_is_the_librarys_own() {
    let text = "(function (e, t) {\n  var i = e;\n  t.exports = i;\n});\n(function (r) {\n  return r;\n});\n";
    // The first function's `e` and `i`, by their symbols' places.
    let got = count_held(text, text, &BTreeSet::from([0, 2]));
    assert_eq!(got.not_renamed, 2, "{:?}", got.examples);
    assert_eq!(got.examples, ["t", "r"]);
    assert_eq!(got.library_held, 2);
}

#[test]
fn a_held_binding_is_the_librarys_own_and_its_namesake_beside_it_is_not() {
    // One statement declares `buf` twice: the index restored the first
    // function's, the second function's is the minifier's draw.
    let text = "var handlers = {\n  read: function (buf) {\n    return buf;\n  },\n  write: function (buf) {\n    return buf;\n  }\n};\n";
    let got = count_held(text, text, &BTreeSet::from([1]));
    assert_eq!(got.not_renamed, 1, "{:?}", got.examples);
    assert_eq!(got.library_held, 1);
    assert_eq!(got.recorded, set(&["buf"]));
}

#[test]
fn texts_that_are_not_one_program_under_two_namings_are_not_compared() {
    let eligible = Eligibility::new(NeverRename::UNIVERSAL);
    let got = leftovers_of_text(
        "var a = 1;\n",
        "var a = 1, b = 2;\n",
        &eligible,
        NameProfile::Bun,
        &BTreeSet::new(),
        &RefusedPriorNames::default(),
    );
    assert!(got.is_none());
}

#[test]
fn an_unminified_input_has_no_minifier_names() {
    let eligible = Eligibility::new(NeverRename::UNIVERSAL);
    let text = "var a = 1;\n";
    let got = leftovers_of_text(
        text,
        text,
        &eligible,
        NameProfile::NotMinified,
        &BTreeSet::new(),
        &RefusedPriorNames::default(),
    )
    .unwrap();
    assert_eq!(got, Leftovers::default());
}

#[test]
fn the_runs_block_adds_every_reason_into_the_total() {
    let app = Leftovers {
        eval_frozen: 2,
        not_renamed: 1,
        examples: vec!["Kq1".into()],
        ..Leftovers::default()
    };
    let vendor = Leftovers {
        placeholder: 1,
        not_renamed: 3,
        token_shaped_new_names: 5,
        examples: vec!["a".into(), "b".into(), "c".into()],
        ..Leftovers::default()
    };
    let block = super::RunLeftovers {
        app: Some(&app),
        vendor_bodies: Some(&vendor),
        unbound_left: 4,
        unformatted_bodies: 1,
        prior_rule: "recorded",
    }
    .record();
    assert_eq!(block["priorNames"]["rule"], "recorded");
    assert_eq!(block["total"], 12);
    assert_eq!(block["reasons"]["notRenamed"], 4);
    assert_eq!(block["reasons"]["evalFrozen"], 2);
    assert_eq!(block["reasons"]["placeholder"], 1);
    assert_eq!(block["reasons"]["unboundEvidenceShort"], 4);
    assert_eq!(block["reasons"]["vendorBodyUnformatted"], 1);
    assert_eq!(block["tokenShapedNewNames"], 5);
    assert_eq!(block["examples"].as_array().unwrap().len(), 4);
    assert_eq!(block["compared"]["app"], true);
    let none = super::RunLeftovers::default().record();
    assert_eq!(none["total"], 0);
    assert_eq!(none["compared"]["vendorBodies"], false);
}

#[test]
fn the_record_for_the_next_run_lists_no_kept_name_as_a_leftover_and_keeps_what_was_kept() {
    use crate::rename::prior_names::PriorNameRule;
    let app = Leftovers {
        recorded: set(&["BUe", "Zk9"]),
        kept: set(&["Zk9"]),
        ..Leftovers::default()
    };
    let vendor = Leftovers {
        recorded: set(&["cAs"]),
        kept: set(&["x86"]),
        ..Leftovers::default()
    };
    let rule = PriorNameRule::recorded(&[], &["p2s".to_string()]);
    let names = super::input_names(&app, Some(&vendor), &rule);
    assert_eq!(names.leftover, ["BUe", "cAs"]);
    assert_eq!(names.kept, ["Zk9", "p2s", "x86"]);
    let again = PriorNameRule::recorded(&names.leftover, &names.kept);
    assert!(again.refuses("BUe") && !again.refuses("Zk9") && !again.refuses("p2s"));
}

#[test]
fn a_short_name_a_binding_was_given_is_noted_and_a_token_shaped_one_is_not() {
    // `ref` is one parameter's input name and another's given name;
    // `fd` was given too, and no model chooses a name of that shape.
    let fresh = "function f(e) {\n  return e;\n}\nfunction g(ref) {\n  return ref;\n}\nvar Kq1 = 1, Zz2 = 2;\n";
    let shipped = "function read(ref) {\n  return ref;\n}\nfunction g(ref) {\n  return ref;\n}\nvar Kq1 = 1, fd = 2;\n";
    let got = count(fresh, shipped);
    assert_eq!(got.recorded, set(&["Kq1", "ref"]));
    assert_eq!(got.given, set(&["ref"]));
}

#[test]
fn a_name_some_binding_was_given_is_no_leftover_for_the_next_run() {
    use crate::rename::prior_names::PriorNameRule;
    let app = Leftovers {
        recorded: set(&["Kq1", "ref", "uri"]),
        given: set(&["ref"]),
        ..Leftovers::default()
    };
    let vendor = Leftovers {
        recorded: set(&["doc"]),
        given: set(&["uri"]),
        ..Leftovers::default()
    };
    let names = super::input_names(&app, Some(&vendor), &PriorNameRule::NoPrior);
    assert_eq!(names.leftover, ["Kq1", "doc"]);
    assert!(names.kept.is_empty());
}

#[test]
fn a_short_input_name_under_the_linkers_suffix_is_counted() {
    let fresh = "var __e$1 = 100;\nfunction f(a) {\n  return a + __e$1;\n}\n";
    let shipped = "var __e$1 = 100;\nfunction add(value) {\n  return value + __e$1;\n}\n";
    let got = count(fresh, shipped);
    assert_eq!(got.not_renamed, 1);
    assert_eq!(got.never_rename_list, 0);
    assert_eq!(got.examples, ["__e$1"]);
}
