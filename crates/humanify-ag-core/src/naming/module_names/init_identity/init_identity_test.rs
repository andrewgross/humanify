//! The init-identity carry's pure halves: which modules pair by content,
//! and what the prior ledger lends.

use super::{
    PriorInits, PriorModuleInit, init_name_hold, pair_modules_by_content, prior_module_inits,
    top_vote,
};
use crate::place::ledger::{FossilLedgerModule, StableSplitLedger};
use crate::twins::fossil::FossilModule;
use crate::twins::init_pair::InitEvidence;
use std::collections::BTreeMap;
use std::collections::HashMap;

fn hs(list: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = list.iter().map(|s| s.to_string()).collect();
    v.sort();
    v
}

fn pairs(fresh: &[Vec<String>], prior: &[Vec<String>]) -> Vec<(usize, usize)> {
    let f: Vec<&[String]> = fresh.iter().map(Vec::as_slice).collect();
    let p: Vec<&[String]> = prior.iter().map(Vec::as_slice).collect();
    pair_modules_by_content(&f, &p)
}

#[test]
fn modules_pair_with_their_own_content_whatever_the_order() {
    let prior = vec![
        hs(&["a", "b", "i"]),
        hs(&["c", "d", "i"]),
        hs(&["e", "f", "i"]),
    ];
    let fresh = vec![hs(&["e", "f", "i"]), hs(&["n", "i"]), hs(&["a", "b", "x"])];
    assert_eq!(
        pairs(&fresh, &prior),
        vec![(0, 2), (2, 0)],
        "the shared setup shape `i` alone pairs nothing; an edited module \
         (2/4 = 0.5) still pairs"
    );
}

#[test]
fn twins_by_content_pair_with_nothing() {
    let prior = vec![hs(&["a", "b"]), hs(&["a", "b"])];
    let fresh = vec![hs(&["a", "b"])];
    assert!(
        pairs(&fresh, &prior).is_empty(),
        "two prior modules with the same statements: the content cannot say which"
    );
}

#[test]
fn a_pair_must_be_the_best_both_ways() {
    // fresh 0 likes prior 0 best (2/3), but prior 0 likes fresh 1 more
    // (3/3): only (1, 0) pairs.
    let prior = vec![hs(&["a", "b", "c"])];
    let fresh = vec![hs(&["a", "b"]), hs(&["a", "b", "c"])];
    assert_eq!(pairs(&fresh, &prior), vec![(1, 0)]);
}

#[test]
fn below_the_floor_nothing_pairs() {
    let prior = vec![hs(&["a", "b", "c"])];
    let fresh = vec![hs(&["a", "x", "y"])];
    assert!(
        pairs(&fresh, &prior).is_empty(),
        "1/5 is not the same module"
    );
}

fn ledger_module(file: &str, hashes: &[&str], declared: &[&str]) -> FossilLedgerModule {
    FossilLedgerModule {
        file: file.to_string(),
        hashes: hashes.iter().map(|h| h.to_string()).collect(),
        code: hashes.iter().map(|h| h.to_string()).collect(),
        declared: declared.iter().map(|d| d.to_string()).collect(),
        ..Default::default()
    }
}

#[test]
fn the_ledger_lends_each_modules_last_declared_name_as_its_init() {
    let ledger = StableSplitLedger {
        hash_version: crate::hash::forms::STATEMENT.version,
        fossil_modules: Some(vec![
            ledger_module("src/color.js", &["h2", "h1"], &["round", "initColorUtils"]),
            ledger_module("vendor/ms/index.js", &["h3"], &["parse", "initMs"]),
            FossilLedgerModule {
                file: "src/old.js".to_string(),
                hashes: vec!["h4".to_string()],
                ..Default::default()
            },
        ]),
        ..Default::default()
    };
    assert_eq!(
        prior_module_inits(&ledger),
        vec![
            PriorModuleInit {
                code: vec!["h2".to_string(), "h1".to_string()],
                init_code: String::new(),
                init_name: "initColorUtils".to_string(),
                app: true,
                file: "src/color.js".to_string(),
                declared: vec!["round".to_string()],
                loads: Vec::new(),
            },
            PriorModuleInit {
                code: hs(&["h3"]),
                init_code: String::new(),
                init_name: "initMs".to_string(),
                app: false,
                file: "vendor/ms/index.js".to_string(),
                declared: vec!["parse".to_string()],
                loads: Vec::new(),
            },
        ],
        "a module recorded without its declared names lends nothing"
    );
}

#[test]
fn a_stale_era_ledger_lends_nothing() {
    let ledger = StableSplitLedger {
        hash_version: 1,
        fossil_modules: Some(vec![ledger_module("src/a.js", &["h1"], &["initA"])]),
        ..Default::default()
    };
    assert!(prior_module_inits(&ledger).is_empty());
}

/// The code of a module of these statements, the last one its init.
fn code_of(hashes: &[&str]) -> Vec<String> {
    match hashes {
        [own @ .., _init] if !own.is_empty() => hs(own),
        _ => hs(hashes),
    }
}

/// What the init of a module of these statements runs. `i` is an init
/// that only starts other modules.
fn init_code_of(hashes: &[&str]) -> String {
    hashes
        .last()
        .filter(|h| **h != "i")
        .map_or(String::new(), |h| h.to_string())
}

/// A fresh module over the statements `at`, the last one its init.
fn fresh_module(at: &[usize], body: &[String]) -> FossilModule {
    let mut hashes: Vec<String> = at.iter().map(|&s| body[s].clone()).collect();
    hashes.sort();
    FossilModule {
        init_index: *at.last().expect("an init"),
        init_name: "Gq".to_string(),
        statements: at.to_vec(),
        own_statements: at.to_vec(),
        hashes,
        code: code_of(&at.iter().map(|&s| body[s].as_str()).collect::<Vec<_>>()),
        init_code: init_code_of(&at.iter().map(|&s| body[s].as_str()).collect::<Vec<_>>()),
        init_runs: Vec::new(),
        imports: Vec::new(),
        declared: Vec::new(),
        source_path: None,
    }
}

fn prior_module(name: &str, hashes: &[&str]) -> PriorModuleInit {
    PriorModuleInit {
        code: code_of(hashes),
        init_code: init_code_of(hashes),
        init_name: name.to_string(),
        app: true,
        file: format!("src/{name}.js"),
        declared: Vec::new(),
        loads: Vec::new(),
    }
}

/// Every prior statement hash in its module's file; a hash two files held
/// is in none.
fn statement_files(prior: &[PriorModuleInit]) -> HashMap<String, Option<String>> {
    let mut out: HashMap<String, Option<String>> = HashMap::new();
    for m in prior {
        for h in m.code.iter().chain([&m.init_code]) {
            out.entry(h.clone())
                .and_modify(|held| *held = held.take().filter(|f| *f == m.file))
                .or_insert(Some(m.file.clone()));
        }
    }
    out
}

/// The names each module of `modules` may carry, with their evidence.
fn allowed(
    body: &[&str],
    modules: &[&[usize]],
    prior: &[PriorModuleInit],
) -> Vec<Vec<(String, InitEvidence)>> {
    let body: Vec<String> = body.iter().map(|h| h.to_string()).collect();
    let modules: Vec<FossilModule> = modules.iter().map(|at| fresh_module(at, &body)).collect();
    let hold = init_name_hold(
        &modules,
        &body,
        &vec![None; modules.len()],
        &PriorInits {
            modules: prior,
            statement_files: &statement_files(prior),
        },
    );
    hold.allowed
        .into_iter()
        .map(|names| names.into_iter().collect())
        .collect()
}

#[test]
fn a_look_alike_of_a_departed_module_may_carry_no_prior_init_name() {
    // Both prior modules end in the empty setup body `i`; the theme
    // module is gone and a new module of that shape arrived.
    let prior = [
        prior_module("initColor", &["a", "b", "i"]),
        prior_module("initTheme", &["c", "i"]),
    ];
    let got = allowed(&["a", "b", "i", "n", "i"], &[&[0, 1, 2], &[3, 4]], &prior);
    assert_eq!(
        got,
        vec![
            vec![("initColor".to_string(), InitEvidence::SameModule)],
            vec![],
        ],
        "the shared init shape vouches for nothing"
    );
}

#[test]
fn a_changed_setup_body_is_the_modules_init_while_the_module_agrees() {
    let prior = [prior_module("initColor", &["a", "b", "old"])];
    let got = allowed(&["a", "b", "new"], &[&[0, 1, 2]], &prior);
    assert_eq!(
        got,
        vec![vec![("initColor".to_string(), InitEvidence::SameModule)]]
    );
}

#[test]
fn an_init_whose_hash_stands_once_on_both_sides_is_the_priors() {
    // Every other statement of the module changed.
    let prior = [prior_module("initColor", &["a", "b", "c", "setup"])];
    let got = allowed(&["x", "y", "z", "setup"], &[&[0, 1, 2, 3]], &prior);
    assert_eq!(
        got,
        vec![vec![("initColor".to_string(), InitEvidence::UniqueHash)]]
    );
}

#[test]
fn a_module_cut_out_of_a_prior_file_may_carry_that_files_init_name() {
    // One statement of five lived in the prior module's file; the rest
    // is new, and the setup body is a shape two modules share.
    let prior = [
        prior_module("initBig", &["a", "b", "c", "d", "e", "f", "g", "i"]),
        prior_module("initOther", &["q", "i"]),
    ];
    let got = allowed(
        &["a", "n1", "n2", "n3", "i", "m", "i"],
        &[&[0, 1, 2, 3, 4], &[5, 6]],
        &prior,
    );
    assert_eq!(
        got,
        vec![
            vec![("initBig".to_string(), InitEvidence::OwnStatement)],
            vec![],
        ]
    );
}

#[test]
fn two_prior_modules_of_one_init_name_are_not_told_apart_by_their_statements() {
    let mut prior = [
        prior_module("initColor", &["a", "b", "i"]),
        prior_module("initColor", &["c", "d", "i"]),
    ];
    prior[1].file = "src/other.js".to_string();
    // The bundle holds `a` and `b` twice, so neither names a prior file.
    let got = allowed(
        &["a", "b", "i", "a", "b", "j"],
        &[&[0, 1, 2], &[3, 4, 5]],
        &prior,
    );
    assert_eq!(got, vec![vec![], vec![]]);
}

#[test]
fn a_statement_of_the_file_yields_to_the_module_that_is_the_prior_module() {
    // A new module arrived in front of the color module and took the
    // statement `lead` that used to open it. Both hold code of the color
    // module's file; only one of them is the color module.
    let prior = [prior_module("initColor", &["lead", "a", "b", "c", "i"])];
    let got = allowed(
        &["lead", "n", "i", "a", "b", "c", "i"],
        &[&[0, 1, 2], &[3, 4, 5, 6]],
        &prior,
    );
    assert_eq!(
        got,
        vec![
            vec![],
            vec![("initColor".to_string(), InitEvidence::SameModule)],
        ]
    );
}

#[test]
fn of_two_modules_sharing_half_with_one_prior_module_the_closer_one_carries_its_name() {
    // The new module shares the opening statement and the empty setup
    // body (2 of 4); the module itself shares 3 of 4.
    let prior = [prior_module("initColor", &["lead", "a", "i"])];
    let got = allowed(
        &["lead", "n", "i", "a", "i"],
        &[&[0, 1, 2], &[3, 4]],
        &prior,
    );
    assert_eq!(
        got,
        vec![
            vec![],
            vec![("initColor".to_string(), InitEvidence::SameModule)],
        ]
    );
}

#[test]
fn modules_of_one_shape_do_not_vouch_for_each_others_names() {
    // Every statement of these modules is a shape the others hold too
    // (`var x;`, an empty setup body). One prior module is gone and a new
    // module of the shape arrived: the statements cannot say which is
    // which, so they vouch for no name at all.
    let prior = [
        prior_module("initCacheA", &["v", "i"]),
        prior_module("initCacheB", &["v", "i"]),
    ];
    let got = allowed(&["v", "i", "v", "i"], &[&[0, 1], &[2, 3]], &prior);
    assert_eq!(got, vec![vec![], vec![]]);
    // With a third statement that changed, each still shares half with
    // every prior module of the shape: no evidence either.
    let prior = [
        prior_module("initCacheA", &["v", "i", "a"]),
        prior_module("initCacheB", &["v", "i", "b"]),
    ];
    let got = allowed(
        &["v", "i", "a2", "v", "i", "n"],
        &[&[0, 1, 2], &[3, 4, 5]],
        &prior,
    );
    assert_eq!(got, vec![vec![], vec![]]);
}

#[test]
fn a_prior_module_whose_init_name_another_module_holds_lends_nothing_by_votes() {
    // Most statements came from a prior module that continues under its
    // own name; the next prior module's name is free.
    let votes: BTreeMap<usize, usize> = [(0, 42), (1, 35), (2, 5)].into_iter().collect();
    let free = |p: usize| p == 2;
    assert_eq!(top_vote(&votes, free), Some((2, 5)));
    assert_eq!(top_vote(&votes, |_| true), Some((0, 42)));
    let tied: BTreeMap<usize, usize> = [(0, 5), (1, 5)].into_iter().collect();
    assert_eq!(top_vote(&tied, |_| true), None);
    assert_eq!(top_vote(&votes, |_| false), None);
}
