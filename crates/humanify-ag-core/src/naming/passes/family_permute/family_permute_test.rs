use super::run_family_permute;
use crate::rename::eligibility::{Eligibility, NeverRename};
use crate::rename::name_profile::NameProfile;
use crate::rename::prior_names::InitNameHold;
use crate::toolchain::BundleLayout;

/// The moves over `code` against `prior`, as `(from, to)`.
fn moves(code: &str, prior: &str) -> Vec<(String, String)> {
    let outcome = run_family_permute(
        code,
        prior,
        &Eligibility::new(NeverRename::default()),
        NameProfile::Bun,
        BundleLayout::SingleWrapperFunction,
        &InitNameHold::default(),
    )
    .unwrap();
    (outcome.moves.into_iter().map(|m| (m.from, m.to))).collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// An enum as TypeScript writes one, its variable declared elsewhere.
fn enum_body(name: &str, members: &[&str]) -> String {
    let lines: String = (members.iter())
        .map(|m| format!("  e.{m} = \"{m}\";\n"))
        .collect();
    format!("(function (e) {{\n{lines}}})({name} || ({name} = {{}}));\n")
}

#[test]
fn members_that_wear_each_others_names_swap_back() {
    let prior = "var alphaStore;\nvar betaStore;\nalphaStore.open();\nbetaStore.close();\n";
    let code = "var betaStore;\nvar alphaStore;\nbetaStore.open();\nalphaStore.close();\n";
    assert_eq!(
        moves(code, prior),
        pairs(&[("betaStore", "alphaStore"), ("alphaStore", "betaStore")])
    );
}

#[test]
fn a_name_the_prior_declared_in_another_form_is_kept_when_its_uses_agree() {
    // The prior declared `insertionMode` beside others; this build
    // declares it alone, in the shape of every other lone declaration.
    let modes = enum_body("insertionMode", &["INITIAL", "IN_BODY"]);
    let uses = "start(insertionMode.INITIAL);\nstart(insertionMode.IN_BODY);\n";
    let others = [
        enum_body("fieldRole", &["HEADER"]),
        enum_body("urlScheme", &["HTTP"]),
    ]
    .concat();
    let prior = format!(
        "var hiddenTags, insertionMode;\nvar fieldRole;\nvar urlScheme;\n{modes}{uses}{others}"
    );
    let code = format!("var insertionMode;\n{modes}{uses}");
    assert_eq!(moves(&code, &prior), []);
}

#[test]
fn a_name_the_prior_gave_other_code_in_another_form_still_makes_way() {
    let prior = "var hiddenTags, sessionStore;\nvar tokenStore;\nvar otherStore;\n\
                 sessionStore.expire();\ntokenStore.refresh();\notherStore.clear();\n";
    let code = "var sessionStore;\nsessionStore.refresh();\n";
    assert_eq!(moves(code, prior), pairs(&[("sessionStore", "tokenStore")]));
}
