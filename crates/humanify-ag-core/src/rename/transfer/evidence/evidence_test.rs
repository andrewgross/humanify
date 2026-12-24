//! The slot renames of a function pair.

use oxc_allocator::Allocator;

use super::{SlotRename, slot_renames};
use crate::hash::serialize::SymbolTables;
use crate::ingest::{Ingest, program_estree_json};

fn renames(prior: &str, fresh: &str) -> Result<Vec<SlotRename>, (usize, usize)> {
    let (a, b) = (Allocator::default(), Allocator::default());
    let (p, n) = (
        Ingest::parse_module(&a, prior),
        Ingest::parse_module(&b, fresh),
    );
    let tables = (
        SymbolTables::build(p.semantic()),
        SymbolTables::build(n.semantic()),
    );
    slot_renames(
        (&program_estree_json(p.program), &tables.0),
        (&program_estree_json(n.program), &tables.1),
    )
}

/// Two bindings under one minified name each take their own prior name,
/// told apart by their symbols; an unchanged name is no rename.
#[test]
fn a_repeated_minified_name_is_renamed_binding_by_binding() {
    let prior = "function run(input) { { let first = input; } { let second = input; } }";
    let fresh = "function run(e) { { let t = e; } { let t = e; } }";
    let found = renames(prior, fresh).unwrap();
    let names: Vec<_> = found
        .iter()
        .map(|(_, o, n)| (o.as_str(), n.as_str()))
        .collect();
    assert_eq!(names, [("e", "input"), ("t", "first"), ("t", "second")]);
    assert!(found.iter().all(|(symbol, _, _)| symbol.is_some()));
    assert_ne!(found[1].0, found[2].0);
}

#[test]
fn another_number_of_slots_is_refused_with_both_counts() {
    let refused = renames("let a = 1;", "let a = 1, b = a;").unwrap_err();
    assert_eq!(refused, (1, 2));
}

#[test]
fn a_text_without_names_renames_nothing() {
    assert_eq!(renames("1;", "1;"), Ok(Vec::new()));
}
