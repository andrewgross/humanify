//! The init rule's three points.

use super::{InitClaim, InitEvidence, init_evidence, same_module};

fn hs(list: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = list.iter().map(|s| s.to_string()).collect();
    v.sort();
    v
}

#[test]
fn half_the_statements_is_the_same_module() {
    assert!(same_module(&hs(&["a", "b", "i"]), &hs(&["a", "b", "x"])));
    assert!(!same_module(&hs(&["a", "i"]), &hs(&["b", "i"])));
}

#[test]
fn a_unique_init_hash_needs_nothing_else() {
    let claim = InitClaim {
        init_is_prior_statement: true,
        module: &hs(&["n", "i"]),
        prior_module: Some(&hs(&["a", "b", "c", "i"])),
    };
    assert_eq!(
        init_evidence(&claim, || false),
        Some(InitEvidence::UniqueHash)
    );
}

#[test]
fn a_shared_shape_alone_is_no_evidence() {
    let (module, prior) = (hs(&["n", "i"]), hs(&["a", "b", "i"]));
    let claim = InitClaim {
        init_is_prior_statement: false,
        module: &module,
        prior_module: Some(&prior),
    };
    assert_eq!(init_evidence(&claim, || false), None);
    assert_eq!(
        init_evidence(&claim, || true),
        Some(InitEvidence::OwnStatement),
        "a statement of the module lived in the prior module's file"
    );
}

#[test]
fn an_edited_setup_body_keeps_the_module() {
    let (module, prior) = (hs(&["a", "b", "new"]), hs(&["a", "b", "old"]));
    let claim = InitClaim {
        init_is_prior_statement: false,
        module: &module,
        prior_module: Some(&prior),
    };
    assert_eq!(
        init_evidence(&claim, || false),
        Some(InitEvidence::SameModule)
    );
    assert!(InitEvidence::SameModule.names_the_module());
    assert!(!InitEvidence::OwnStatement.names_the_module());
}
