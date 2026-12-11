//! Reading the prior text's export tables.

use super::{PriorTable, prior_tables};

fn body(source: &str) -> Vec<serde_json::Value> {
    let allocator = oxc_allocator::Allocator::default();
    let ingest = crate::ingest::Ingest::parse(&allocator, source, "test.js");
    let json = crate::ingest::program_estree_json(ingest.program);
    crate::cut::container_statement_values(&json, None)
        .expect("a program body")
        .clone()
}

#[test]
fn a_table_is_its_namespace_and_its_sorted_keys() {
    let tables = prior_tables(&body(
        "var ns = {};\nreg(ns, {\n  zeta: () => a,\n  \"alpha-one\": () => b\n});\n",
    ));
    assert_eq!(
        tables,
        vec![PriorTable {
            namespace: "ns".to_string(),
            keys: vec!["alpha-one".to_string(), "zeta".to_string()],
            next_declares: None,
        }]
    );
}

#[test]
fn a_call_that_registers_no_getters_is_no_table() {
    let tables = prior_tables(&body(
        "reg(ns, { a: 1 });\nreg(ns, { a: (x) => x });\nreg(ns);\nobj.reg(ns, { a: () => b });\n",
    ));
    assert!(tables.is_empty(), "{tables:?}");
}

#[test]
fn a_table_knows_the_one_name_the_next_statement_declares() {
    let next = |source: &str| prior_tables(&body(source))[0].next_declares.clone();
    let table = "var ns = {};\nreg(ns, { a: () => b });\n";
    let init = format!("{table}var init = W(() => {{}});\n");
    assert_eq!(next(&init), Some("init".to_string()));
    assert_eq!(next(&format!("{table}var p, q;\n")), None);
    assert_eq!(next(&format!("{table}p();\n")), None);
}
