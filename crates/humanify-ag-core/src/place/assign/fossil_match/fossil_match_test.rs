//! The fossil matcher's exact outputs (test/parity/wp51-fossil-match.json):
//! the spec's hand-written cases plus
//! an 800-case seeded sweep — matches in RECORD order, tier counts in
//! first-recorded order, and every pair's tier.

use super::{FossilSignature, SharedNames, match_fossil_modules};
use serde_json::Value;
use std::collections::BTreeSet;

const VECTORS: &str = include_str!("../../../../../../test/parity/wp51-fossil-match.json");

fn strings(v: Option<&Value>) -> Option<Vec<String>> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().map(|s| s.as_str().unwrap().to_string()).collect())
}

fn side(v: &Value) -> Vec<FossilSignature> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|m| FossilSignature {
            hashes: strings(m.get("hashes")).unwrap(),
            imports: m["imports"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_u64().unwrap() as usize)
                .collect(),
            // The capture leaves a field out where the module has none.
            stem: m
                .get("stem")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            tokens: strings(m.get("tokens")).unwrap_or_default(),
            declared: strings(m.get("declared")).unwrap_or_default(),
        })
        .collect()
}

#[test]
fn every_ts_case_matches_in_the_same_order_with_the_same_tiers() {
    let rows: Vec<Value> = serde_json::from_str(VECTORS).expect("vectors");
    assert!(rows.len() > 800);
    let mut failures = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        let out = match_fossil_modules(&side(&row["prior"]), &side(&row["fresh"]), &[]);
        let matches: Vec<(usize, usize)> = row["matches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p[0].as_u64().unwrap() as usize,
                    p[1].as_u64().unwrap() as usize,
                )
            })
            .collect();
        let tiers: Vec<(String, usize)> = row["tiers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p[0].as_str().unwrap().to_string(),
                    p[1].as_u64().unwrap() as usize,
                )
            })
            .collect();
        let pair_ok = row["pairTiers"].as_array().unwrap().iter().all(|p| {
            out.pair_tiers
                .get(&(p[0].as_u64().unwrap() as usize))
                .copied()
                == p[1].as_str()
        });
        if out.matches != matches || out.tiers != tiers || !pair_ok {
            failures.push(format!(
                "case {k}: ts {matches:?} {tiers:?}\n  rust {:?} {:?}",
                out.matches, out.tiers
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn sig(hashes: &[&str], declared: &[&str]) -> FossilSignature {
    let mut hashes: Vec<String> = hashes.iter().map(|h| h.to_string()).collect();
    hashes.sort();
    FossilSignature {
        hashes,
        imports: Vec::new(),
        stem: String::new(),
        tokens: Vec::new(),
        declared: declared.iter().map(|d| d.to_string()).collect(),
    }
}

/// A fresh module whose code AND names are a prior module's is
/// never handed to another prior module that shares most of its shape
/// but none of its names. Two prior modules carry the fresh one's exact
/// signature (so the unique-signature tier cannot pair it), and a third
/// prior module, earlier in the bundle, holds that signature plus one
/// statement; the overlap tier used to give the fresh module to the
/// first prior module it scanned.
#[test]
fn a_fresh_module_is_not_paired_against_a_prior_module_its_names_disown() {
    let shape = ["h1", "h2", "h3", "h4", "h5"];
    let prior = vec![
        sig(
            &["h1", "h2", "h3", "h4", "h5", "x9"],
            &["checkerA", "checkerB", "initChecker"],
        ),
        sig(
            &shape,
            &["provA", "provB", "provC", "provD", "initProvider"],
        ),
        sig(&shape, &["otherA", "initOther"]),
    ];
    let fresh = vec![
        sig(
            &shape,
            &["provA", "provB", "provC", "provD", "initProviderX"],
        ),
        sig(
            &["h6", "h7", "h8"],
            &["checkerA", "newB", "newC", "newD", "initChecker"],
        ),
    ];
    let out = match_fossil_modules(&prior, &fresh, &[]);
    let prior_of = |fi: usize| out.matches.iter().find(|m| m.0 == fi).map(|m| m.1);
    assert_eq!(
        prior_of(0),
        Some(1),
        "{:?} {:?}",
        out.matches,
        out.pair_tiers
    );
}

#[test]
fn a_seeded_pair_is_recorded_first_and_takes_its_prior_module_out_of_the_pool() {
    // Two prior twins by content. Unseeded, neither fresh module can be
    // told apart; seeded with one init pair, the other fresh module is the
    // one prior module left.
    let prior = vec![sig(&["a", "b", "i1"], &[]), sig(&["a", "b", "i2"], &[])];
    let fresh = vec![sig(&["a", "b", "x"], &[]), sig(&["a", "b", "i2"], &[])];
    let unseeded = match_fossil_modules(&prior, &fresh, &[]);
    assert_eq!(unseeded.matches, vec![(1, 1)]);
    // The init pair says fresh 1 is prior 0 (its init statement lived
    // there), against the content: the seed is taken as given.
    let seeded = match_fossil_modules(&prior, &fresh, &[(1, 0)]);
    assert_eq!(seeded.matches[0], (1, 0));
    assert_eq!(seeded.pair_tiers[&1], "kept-by-init");
    assert!(!seeded.matches.contains(&(1, 1)));
}

#[test]
fn a_seed_for_a_taken_or_missing_module_is_skipped() {
    let prior = vec![sig(&["a"], &[])];
    let fresh = vec![sig(&["a"], &[]), sig(&["b"], &[])];
    let out = match_fossil_modules(&prior, &fresh, &[(0, 0), (1, 0), (1, 7)]);
    assert_eq!(out.matches, vec![(0, 0)]);
}

/// The index holds, for every pair of modules, what comparing the two name
/// lists gives: names given twice count once, and modules that share
/// nothing or declare nothing are no pair.
#[test]
fn the_shared_name_index_is_the_pair_by_pair_count() {
    let lists: [&[&str]; 7] = [
        &[],
        &["a"],
        &["a", "a", "b"],
        &["b", "a"],
        &["c", "d", "e", "a"],
        &["x", "y"],
        &["x", "y", "x"],
    ];
    let side: Vec<FossilSignature> = lists.iter().map(|l| sig(&[], l)).collect();
    let reversed: Vec<FossilSignature> = lists.iter().rev().map(|l| sig(&[], l)).collect();
    let index = SharedNames::of(&side, &reversed);
    let names = |m: &FossilSignature| m.declared.iter().cloned().collect::<BTreeSet<String>>();
    let mut of_fresh = vec![Vec::new(); reversed.len()];
    for (pi, p) in side.iter().enumerate() {
        let mut of_prior = Vec::new();
        for (fi, f) in reversed.iter().enumerate() {
            let shared = names(p).intersection(&names(f)).count();
            if shared > 0 {
                of_prior.push((fi, shared));
                of_fresh[fi].push((pi, shared));
            }
        }
        assert_eq!(index.of_prior[pi], of_prior, "prior {pi}");
        assert_eq!(index.p_count[pi], names(p).len());
    }
    assert_eq!(index.of_fresh, of_fresh);
}

/// Two modules that share the same names equally well: the first one in the
/// bundle is the best, from either side.
#[test]
fn of_two_equally_good_modules_the_first_is_the_best() {
    let twins = vec![sig(&["p1"], &["a", "b"]), sig(&["p2"], &["b", "a"])];
    let one = vec![sig(&["f"], &["a", "b"])];
    let first = |prior: &[FossilSignature], fresh: &[FossilSignature]| {
        match_fossil_modules(prior, fresh, &[])
            .matches
            .first()
            .copied()
    };
    assert_eq!(first(&twins, &one), Some((0, 0)));
    assert_eq!(first(&one, &twins), Some((0, 0)));
}
