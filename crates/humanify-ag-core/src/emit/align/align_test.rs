//! `align_file_statements` / `align_emission_order` semantics (the
//! emission-order cases, in miniature).

use super::{
    AlignSwitches, FileAssigns, align_emission_order, align_file_statements, alignment_key,
};
use crate::emit::load_order::LoadOrderFacts;
use crate::hash::forms::STATEMENT;
use crate::place::ledger::StableSplitLedger;
use humanify_ag_testkit::strings;

fn pure(n: usize) -> Vec<LoadOrderFacts> {
    vec![LoadOrderFacts::default(); n]
}

#[test]
fn alignment_key_joins_hash_and_name_with_nul() {
    assert_eq!(alignment_key("h", Some("a,b")), "h\u{0}a,b");
    assert_eq!(alignment_key("h", None), "h");
}

#[test]
fn unambiguous_statements_take_their_prior_order() {
    let keys = strings(&["a", "b", "c"]);
    let prior = strings(&["c", "a", "b"]);
    assert_eq!(
        align_file_statements(
            &[0, 1, 2],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(3)
        ),
        vec![2, 0, 1]
    );
}

#[test]
fn a_novel_statement_follows_its_predecessor() {
    let keys = strings(&["a", "new", "b"]);
    let prior = strings(&["b", "a"]);
    // `new` anchors after `a` (its predecessor), wherever `a` goes.
    assert_eq!(
        align_file_statements(
            &[0, 1, 2],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(3)
        ),
        vec![2, 0, 1]
    );
}

#[test]
fn a_novel_statement_does_not_follow_a_statement_that_moved() {
    // The bundle moved `m` from the top to between `b` and `c`; `new`
    // comes right after it. `m` keeps its prior place; `new` stays with
    // the statements that did not move.
    let keys = strings(&["a", "b", "m", "new", "c"]);
    let prior = strings(&["m", "a", "b", "c"]);
    assert_eq!(
        align_file_statements(
            &[0, 1, 2, 3, 4],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(5)
        ),
        vec![2, 0, 1, 3, 4]
    );
}

/// The bundle moved `p` and `q` together and has new statements between
/// them: the previous file has `p` and `q` next to each other, so the new
/// statements stand between them wherever the pair is written.
#[test]
fn novel_statements_between_two_moved_neighbours_go_with_them() {
    let keys = strings(&["p", "new1", "new2", "q", "a", "b", "c"]);
    let prior = strings(&["a", "b", "c", "p", "q"]);
    assert_eq!(
        align_file_statements(
            &[0, 1, 2, 3, 4, 5, 6],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(7)
        ),
        vec![4, 5, 6, 0, 1, 2, 3]
    );
}

/// A function split in two inside a block the bundle moved: the outer
/// half keeps the name (and through it the place), the inner half is a
/// new statement right after it and stays beside it.
#[test]
fn the_new_half_of_a_split_function_stays_beside_the_half_that_kept_the_name() {
    let key = |h: &str, n: &str| alignment_key(h, Some(n));
    let prior = vec![
        key("ha", "alpha"),
        key("hb", "beta"),
        key("hc", "gamma"),
        key("old", "sync,options"),
        key("hd", "delta"),
    ];
    let keys = vec![
        key("outer", "sync,options"),
        key("inner", "syncInner,options"),
        key("hd", "delta"),
        key("ha", "alpha"),
        key("hb", "beta"),
        key("hc", "gamma"),
    ];
    assert_eq!(
        align_file_statements(
            &[0, 1, 2, 3, 4, 5],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(6)
        ),
        vec![3, 4, 5, 0, 1, 2]
    );
}

/// A new statement between two moved statements the previous file has
/// apart (another kept statement stands between them there) has no one
/// place between them: it stays with the statements that did not move.
#[test]
fn a_novel_statement_between_moved_statements_that_stood_apart_stays() {
    let keys = strings(&["a", "p", "new", "q", "b", "c", "d"]);
    let prior = strings(&["p", "a", "b", "q", "c", "d"]);
    assert_eq!(
        align_file_statements(
            &[0, 1, 2, 3, 4, 5, 6],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(7)
        ),
        vec![1, 0, 2, 4, 3, 5, 6]
    );
}

#[test]
fn a_fingerprint_found_once_on_each_side_keeps_its_place_under_a_new_name() {
    let key = |hash: &str, name: &str| alignment_key(hash, Some(name));
    let keys = vec![key("h1", "renamed"), key("h2", "b"), key("h3", "c")];
    let prior = vec![key("h3", "c"), key("h1", "old"), key("h2", "b")];
    assert_eq!(
        align_file_statements(
            &[0, 1, 2],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(3)
        ),
        vec![2, 0, 1]
    );
}

#[test]
fn a_repeated_fingerprint_claims_nothing_by_itself() {
    let key = |hash: &str, name: &str| alignment_key(hash, Some(name));
    let keys = vec![
        key("h1", "x"),
        key("h2", "b"),
        key("h3", "c"),
        key("h1", "y"),
    ];
    let prior = vec![key("h3", "c"), key("h1", "old"), key("h2", "b")];
    assert_eq!(
        align_file_statements(
            &[0, 1, 2, 3],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(4)
        ),
        vec![0, 2, 1, 3]
    );
}

#[test]
fn ambiguous_keys_do_not_claim_and_fewer_than_two_claims_is_identity() {
    let keys = strings(&["x", "x", "y"]);
    let prior = strings(&["y", "x", "x"]);
    assert_eq!(
        align_file_statements(
            &[0, 1, 2],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(3)
        ),
        vec![0, 1, 2]
    );
    assert_eq!(
        align_file_statements(
            &[0, 1],
            &strings(&["a", "b"]),
            None,
            &FileAssigns::NONE,
            &pure(2)
        ),
        vec![0, 1]
    );
}

#[test]
fn emission_order_is_identity_without_a_usable_prior() {
    let assignment = strings(&["f", "f"]);
    let hashes = strings(&["a", "b"]);
    let prior = StableSplitLedger {
        version: 1,
        order: strings(&["f", "f"]),
        emit_hashes: Some(strings(&["b", "a"])),
        hash_version: 99,
        ..StableSplitLedger::default()
    };
    let perm = align_emission_order(
        &assignment,
        &hashes,
        &pure(2),
        Some(&prior),
        None,
        &[],
        AlignSwitches::default(),
    );
    assert_eq!(perm, vec![0, 1]);
    // A ledger of another hash version (hashVersion 1) is not a usable
    // prior for the current hashes.
    let ts_era = StableSplitLedger {
        hash_version: 1,
        ..prior.clone()
    };
    let perm = align_emission_order(
        &assignment,
        &hashes,
        &pure(2),
        Some(&ts_era),
        None,
        &[],
        AlignSwitches::default(),
    );
    assert_eq!(perm, vec![0, 1], "a v1 ledger must not align the emission");
    let good = StableSplitLedger {
        hash_version: STATEMENT.version,
        ..prior
    };
    let perm = align_emission_order(
        &assignment,
        &hashes,
        &pure(2),
        Some(&good),
        None,
        &[],
        AlignSwitches::default(),
    );
    assert_eq!(perm, vec![1, 0]);
}

/// An EDITED statement (its hash changed) keeps its prior place
/// through a name only it binds, on both sides — it used to follow its
/// bundle predecessor, and moved whenever the prior order and bundle
/// order disagreed around it.
#[test]
fn an_edited_statement_keeps_its_prior_place_by_a_name_only_it_binds() {
    let key = |h: &str, n: &str| alignment_key(h, Some(n));
    // prior: a, edited (old hash), b, c. Bundle: a, b, c, edited (new hash).
    let prior = vec![
        key("ha", "alpha,props"),
        key("old", "Dialog,props"),
        key("hb", "beta,props"),
        key("hc", "gamma"),
    ];
    let keys = vec![
        key("ha", "alpha,props"),
        key("hb", "beta,props"),
        key("hc", "gamma"),
        key("new", "Dialog,props"),
    ];
    assert_eq!(
        align_file_statements(
            &[0, 1, 2, 3],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(4)
        ),
        vec![0, 3, 1, 2]
    );
}

/// A name more than one statement binds (a parameter name, say) claims
/// nothing.
#[test]
fn a_shared_name_claims_no_prior_place() {
    let key = |h: &str, n: &str| alignment_key(h, Some(n));
    let prior = vec![
        key("ha", "alpha"),
        key("old", "props,x"),
        key("hb", "beta"),
        key("hd", "props,y"),
    ];
    let keys = vec![
        key("ha", "alpha"),
        key("hb", "beta"),
        key("new", "props,z"),
        key("he", "props,w"),
    ];
    assert_eq!(
        align_file_statements(
            &[0, 1, 2, 3],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(4)
        ),
        vec![0, 1, 2, 3]
    );
}

/// A module init that upstream split in two: the half that kept the
/// prior init's name keeps its place by the name; the other half, under a
/// new name and with a new body, keeps the same place by the module
/// bindings it assigns, which the prior init assigned.
#[test]
fn a_split_init_keeps_its_place_by_the_bindings_it_assigns() {
    let key = |h: &str, n: &str| alignment_key(h, Some(n));
    let prior = vec![key("hi", "initOld"), key("h1", "f1"), key("h2", "f2")];
    let prior_assigns = vec![Some("a,b".to_string()), None, None];
    let keys = vec![
        key("h1", "f1"),
        key("hA", "initNew"),
        key("h2", "f2"),
        key("hB", "initOld"),
    ];
    let fresh_assigns = vec![None, Some("a".to_string()), None, Some("b".to_string())];
    let assigns = FileAssigns {
        fresh: &fresh_assigns,
        prior: &prior_assigns,
    };
    assert_eq!(
        align_file_statements(&[0, 1, 2, 3], &keys, Some(&prior), &assigns, &pure(4)),
        vec![1, 3, 0, 2]
    );
}

/// Bindings that point at two prior statements claim no place.
#[test]
fn bindings_assigned_by_two_prior_inits_claim_nothing() {
    let key = |h: &str, n: &str| alignment_key(h, Some(n));
    let prior = vec![
        key("hi", "initA"),
        key("h1", "f1"),
        key("hj", "initB"),
        key("h2", "f2"),
    ];
    let prior_assigns = vec![Some("a".to_string()), None, Some("b".to_string()), None];
    let keys = vec![key("h1", "f1"), key("h2", "f2"), key("hN", "initNew")];
    let fresh_assigns = vec![None, None, Some("a,b".to_string())];
    let assigns = FileAssigns {
        fresh: &fresh_assigns,
        prior: &prior_assigns,
    };
    assert_eq!(
        align_file_statements(&[0, 1, 2], &keys, Some(&prior), &assigns, &pure(3)),
        vec![0, 1, 2]
    );
}

/// Every statement but one was edited, so one exact key is left; the
/// names still say where each of them stood.
#[test]
fn edited_statements_keep_their_places_by_name_in_a_short_file() {
    let key = |h: &str, n: &str| alignment_key(h, Some(n));
    let prior = vec![
        key("decl", "schema"),
        key("old1", "initFormatter"),
        key("old2", "initManager"),
        key("old3", "initTool"),
    ];
    let keys = vec![
        key("new2", "initManager"),
        key("decl", "schema"),
        key("new3", "initTool"),
        key("new1", "initFormatter"),
    ];
    assert_eq!(
        align_file_statements(
            &[0, 1, 2, 3],
            &keys,
            Some(&prior),
            &FileAssigns::NONE,
            &pure(4)
        ),
        vec![1, 3, 0, 2]
    );
}
