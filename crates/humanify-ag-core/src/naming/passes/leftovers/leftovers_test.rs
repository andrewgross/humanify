use std::collections::BTreeSet;

use super::{Leftovers, leftovers_of_text};
use crate::rename::eligibility::{Eligibility, NeverRename};
use crate::rename::name_profile::NameProfile;

fn count(fresh: &str, shipped: &str) -> Leftovers {
    count_held(fresh, shipped, &[])
}

fn count_held(fresh: &str, shipped: &str, holds: &[BTreeSet<String>]) -> Leftovers {
    let eligible = Eligibility::new(NeverRename::UNIVERSAL);
    leftovers_of_text(fresh, shipped, &eligible, NameProfile::Bun, holds).expect("comparable")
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
    let holds = [
        BTreeSet::from(["i".to_string(), "e".to_string()]),
        BTreeSet::new(),
    ];
    let got = count_held(text, text, &holds);
    assert_eq!(got.not_renamed, 2, "{:?}", got.examples);
    assert_eq!(got.examples, ["t", "r"]);
}

#[test]
fn texts_that_are_not_one_program_under_two_namings_are_not_compared() {
    let eligible = Eligibility::new(NeverRename::UNIVERSAL);
    let got = leftovers_of_text(
        "var a = 1;\n",
        "var a = 1, b = 2;\n",
        &eligible,
        NameProfile::Bun,
        &[],
    );
    assert!(got.is_none());
}

#[test]
fn an_unminified_input_has_no_minifier_names() {
    let eligible = Eligibility::new(NeverRename::UNIVERSAL);
    let text = "var a = 1;\n";
    let got = leftovers_of_text(text, text, &eligible, NameProfile::NotMinified, &[]).unwrap();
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
    }
    .record();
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
