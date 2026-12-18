//! Which prior init name a wrapper's callers vouch for.

use std::collections::BTreeMap;

use super::{callers_say_otherwise, callers_vouch_for_another, credible_votes, voted_name};
use crate::rename::prior_names::CallerVotes;

fn votes(list: &[(&str, u32, u32)]) -> BTreeMap<String, CallerVotes> {
    list.iter()
        .map(|&(name, exact, other)| (name.to_string(), CallerVotes { exact, other }))
        .collect()
}

#[test]
fn two_exact_callers_and_no_other_name_vouch_for_the_name() {
    assert_eq!(voted_name(&votes(&[("initA", 2, 0)])), Some("initA"));
    assert_eq!(voted_name(&votes(&[("initA", 13, 4)])), Some("initA"));
}

#[test]
fn one_exact_caller_vouches_for_nothing() {
    assert_eq!(voted_name(&votes(&[("initA", 1, 0)])), None);
    assert_eq!(voted_name(&votes(&[("initA", 1, 5)])), None);
    assert_eq!(voted_name(&votes(&[("initA", 0, 9)])), None);
}

#[test]
fn three_votes_in_four_vouch_for_the_name_and_fewer_do_not() {
    assert_eq!(
        voted_name(&votes(&[("initA", 7, 3), ("initB", 1, 0)])),
        Some("initA")
    );
    assert_eq!(
        voted_name(&votes(&[("initB", 0, 1), ("initC", 3, 0)])),
        Some("initC")
    );
    assert_eq!(
        voted_name(&votes(&[("initA", 2, 0), ("initB", 1, 0)])),
        None
    );
    assert_eq!(
        voted_name(&votes(&[("initA", 3, 0), ("initB", 1, 0), ("initC", 0, 1)])),
        None
    );
    // The share is of all votes, the floor of exact ones.
    assert_eq!(
        voted_name(&votes(&[("initA", 1, 8), ("initB", 1, 0)])),
        None
    );
    assert_eq!(voted_name(&votes(&[])), None);
}

#[test]
fn callers_that_all_vote_other_names_say_otherwise() {
    let split = votes(&[("initA", 2, 0), ("initB", 1, 0)]);
    assert!(callers_say_otherwise(Some(&split), "initC"));
    assert!(!callers_say_otherwise(Some(&split), "initB"));
    assert!(!callers_say_otherwise(Some(&votes(&[])), "initC"));
    assert!(!callers_say_otherwise(None, "initC"));
}

#[test]
fn callers_that_vouch_for_one_name_say_otherwise_of_a_name_few_voted() {
    let most = votes(&[("initA", 7, 3), ("initB", 1, 0)]);
    assert!(callers_say_otherwise(Some(&most), "initB"));
    assert!(!callers_say_otherwise(Some(&most), "initA"));
}

#[test]
fn only_callers_that_vouch_for_one_name_vouch_for_another() {
    let one = votes(&[("initA", 3, 1)]);
    assert!(callers_vouch_for_another(Some(&one), "initB"));
    assert!(!callers_vouch_for_another(Some(&one), "initA"));
    let split = votes(&[("initA", 2, 0), ("initC", 1, 0)]);
    assert!(!callers_vouch_for_another(Some(&split), "initB"));
    assert!(!callers_vouch_for_another(None, "initB"));
}

#[test]
fn votes_for_a_name_the_wrapper_cannot_wear_speak_against_nothing() {
    // The callers remember the module this one was chained behind; the
    // init-name hold refuses that name to this module.
    let stray = votes(&[("initUrlReader", 5, 0)]);
    let credible = credible_votes(Some(&stray), |name| name == "initCliHostConfig");
    assert!(!callers_vouch_for_another(
        credible.as_ref(),
        "initCliHostConfig"
    ));
    assert!(!callers_say_otherwise(
        credible.as_ref(),
        "initCliHostConfig"
    ));
    // A vote for a name the wrapper could wear still speaks.
    let rival = votes(&[("initUrlReader", 5, 0)]);
    let credible = credible_votes(Some(&rival), |_| true);
    assert!(callers_vouch_for_another(
        credible.as_ref(),
        "initCliHostConfig"
    ));
    assert!(credible_votes(None, |_| true).is_none());
}
