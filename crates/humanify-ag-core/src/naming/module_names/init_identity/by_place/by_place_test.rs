//! Which unnamed modules pair with a prior module by their place.

use super::{Standing, pair_runs};

use Standing::{Anchor, Other, Unnamed};

/// Every offered pair agrees.
fn all(_: usize, _: usize) -> bool {
    true
}

#[test]
fn a_run_between_the_same_two_neighbours_pairs_in_order() {
    let standing = [Anchor(4), Unnamed, Unnamed, Anchor(7), Unnamed, Anchor(9)];
    assert_eq!(pair_runs(&standing, all), vec![(1, 5), (2, 6), (4, 8)]);
}

#[test]
fn a_run_of_another_length_pairs_nothing() {
    // One module more than the prior held between the two neighbours, and
    // one less.
    assert!(pair_runs(&[Anchor(4), Unnamed, Unnamed, Anchor(6)], all).is_empty());
    assert!(pair_runs(&[Anchor(4), Unnamed, Anchor(7)], all).is_empty());
}

#[test]
fn a_run_needs_a_known_neighbour_on_both_sides() {
    assert!(pair_runs(&[Unnamed, Anchor(1)], all).is_empty());
    assert!(pair_runs(&[Anchor(0), Unnamed], all).is_empty());
    assert!(pair_runs(&[Anchor(0), Unnamed, Other, Anchor(3)], all).is_empty());
    assert!(pair_runs(&[Other, Unnamed, Anchor(2)], all).is_empty());
}

#[test]
fn neighbours_that_changed_order_pair_nothing() {
    assert!(pair_runs(&[Anchor(7), Unnamed, Anchor(5)], all).is_empty());
}

#[test]
fn a_module_pairs_only_through_agreeing_modules_back_to_a_neighbour() {
    // Prior 11..=15 between the neighbours 10 and 16. The module at 3
    // (prior 13) does not agree: the two before it pair from the front,
    // the two after it from the back.
    let standing = [
        Anchor(10),
        Unnamed,
        Unnamed,
        Unnamed,
        Unnamed,
        Unnamed,
        Anchor(16),
    ];
    let agrees = |fresh: usize, _: usize| fresh != 3;
    assert_eq!(
        pair_runs(&standing, agrees),
        vec![(1, 11), (2, 12), (4, 14), (5, 15)]
    );
    // With two disagreeing modules, the ones between them stay unpaired.
    let agrees = |fresh: usize, _: usize| fresh != 2 && fresh != 4;
    assert_eq!(pair_runs(&standing, agrees), vec![(1, 11), (5, 15)]);
}
