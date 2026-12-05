//! The hash forms whose keys are stored on disk, held to readable rows.
//! A vendor manifest stores the match key, a split ledger the statement
//! hash and a library index the vendor content key, so a key that changes
//! here no longer matches the stored files: the form's version moves with
//! it. The library unit prints have their own rows in `libindex::units`.

use std::collections::HashSet;

use oxc_allocator::Allocator;

use crate::hash::forms::{MATCH_KEY, VENDOR_CONTENT};
use crate::hash::serialize::{SymbolTables, canonical_serialize};
use crate::hash::statement_hash::statement_hash;
use crate::ingest::Ingest;
use crate::modules::vendor_content::vendor_content_key;

/// One row: a snippet (a single function), then its match key, statement
/// hash and vendor content key.
type Row = (&'static str, &'static str, &'static str, &'static str);

const ROWS: &[Row] = &[
    (
        "function add(a, b) { return a + b; }",
        "251a8514a4241aec",
        "163f8bc4811d2c78",
        "56ed5edd4552b6b8",
    ),
    (
        "function greet(name) { const text = `hello ${name}`; console.log(text, 42, \"x\"); return text.length > 3 ? name : null; }",
        "d51bebd064a4a301",
        "54b7e259b61306f0",
        "6fed966405f33279",
    ),
    (
        "function pick(list, key) { return list.map((item) => item[key]).filter(Boolean); }",
        "0d4a9181f686a8c3",
        "3c69c29a11416d22",
        "9ce0d8720e3ecdb6",
    ),
    (
        "function load(exports, module) { var path = require(\"node:path\"); class Box { #n = 0; bump() { return ++this.#n; } } module.exports = { Box, sep: path.sep }; }",
        "fdecc41df977898e",
        "36434509b5b109db",
        "861e76be12f7f9de",
    ),
    (
        "function retry(task, times) { for (let i = 0; i < times; i++) { try { return task(i); } catch (error) { if (i === times - 1) throw error; } } }",
        "72077c28c7efd692",
        "d7c7d2635ee89c2c",
        "fe5cbe417c4d442d",
    ),
];

fn keys(snippet: &str) -> (String, String, String) {
    let alloc = Allocator::default();
    let ingest = Ingest::parse(&alloc, snippet, "input.js");
    let tables = SymbolTables::build(ingest.semantic());
    let json = crate::ingest::program_estree_json(ingest.program);
    let function = &json["body"][0];
    (
        canonical_serialize(function, &tables, &MATCH_KEY).hash,
        statement_hash(function),
        vendor_content_key(snippet, &HashSet::new(), &VENDOR_CONTENT)
            .expect("a function has a content key"),
    )
}

#[test]
fn each_snippet_keeps_its_stored_keys() {
    let got: Vec<(String, String, String)> = ROWS.iter().map(|row| keys(row.0)).collect();
    let want: Vec<(String, String, String)> = ROWS
        .iter()
        .map(|row| (row.1.to_string(), row.2.to_string(), row.3.to_string()))
        .collect();
    assert_eq!(got, want, "(match key, statement hash, vendor content key)");
}
