//! The neighbour-run rule over hand-written sequences: where a run starts
//! and ends, the small-gap rule and the floor.

use super::{RUN_MIN_CLAIMED, Run, Slot, neighbour_runs};

fn claimed(package: &'static str, n: usize) -> Vec<Slot<'static>> {
    (0..n).map(|_| Slot::Claimed(package)).collect()
}

fn run(package: &str, members: std::ops::Range<usize>, claimed: usize) -> Run {
    Run {
        package: package.to_string(),
        members: members.collect(),
        claimed,
    }
}

#[test]
fn five_neighbouring_claims_of_one_package_are_a_run() {
    assert_eq!(RUN_MIN_CLAIMED, 5);
    assert_eq!(
        neighbour_runs(&claimed("zod", 5)),
        vec![run("zod", 0..5, 5)]
    );
}

#[test]
fn four_claims_are_under_the_floor() {
    assert_eq!(neighbour_runs(&claimed("zod", 4)), Vec::new());
}

#[test]
fn an_unclaimed_statement_ends_the_run() {
    let mut sequence = claimed("zod", 5);
    sequence.push(Slot::Other);
    sequence.extend(claimed("zod", 4));
    assert_eq!(neighbour_runs(&sequence), vec![run("zod", 0..5, 5)]);
    // Three and three around it: neither side reaches the floor.
    let mut split = claimed("zod", 3);
    split.push(Slot::Other);
    split.extend(claimed("zod", 3));
    assert_eq!(neighbour_runs(&split), Vec::new());
}

#[test]
fn a_small_statement_between_two_claims_of_the_package_joins_the_run() {
    let mut sequence = claimed("zod", 3);
    sequence.push(Slot::Small);
    sequence.push(Slot::Small);
    sequence.extend(claimed("zod", 2));
    // Seven members, five of them claimed.
    assert_eq!(neighbour_runs(&sequence), vec![run("zod", 0..7, 5)]);
}

#[test]
fn small_statements_do_not_count_toward_the_floor() {
    let mut sequence = claimed("zod", 2);
    sequence.push(Slot::Small);
    sequence.extend(claimed("zod", 2));
    assert_eq!(neighbour_runs(&sequence), Vec::new());
}

#[test]
fn small_statements_at_either_end_stay_outside() {
    let mut sequence = vec![Slot::Small];
    sequence.extend(claimed("zod", 5));
    sequence.push(Slot::Small);
    sequence.push(Slot::Other);
    assert_eq!(neighbour_runs(&sequence), vec![run("zod", 1..6, 5)]);
}

#[test]
fn another_package_ends_the_run_and_starts_its_own() {
    let mut sequence = claimed("zod", 5);
    sequence.extend(claimed("jose", 6));
    assert_eq!(
        neighbour_runs(&sequence),
        vec![run("zod", 0..5, 5), run("jose", 5..11, 6)]
    );
}

#[test]
fn a_small_statement_between_two_packages_belongs_to_neither() {
    let mut sequence = claimed("zod", 5);
    sequence.push(Slot::Small);
    sequence.extend(claimed("jose", 5));
    assert_eq!(
        neighbour_runs(&sequence),
        vec![run("zod", 0..5, 5), run("jose", 6..11, 5)]
    );
}

#[test]
fn an_empty_sequence_has_no_run() {
    assert_eq!(neighbour_runs(&[]), Vec::new());
}
