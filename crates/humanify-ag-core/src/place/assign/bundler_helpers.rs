//! Which statements are the bundler's own helpers.
//!
//! Nearly every file of a tree requires the helper that wraps a module's
//! init, and no app code belongs beside it: the helpers have a file of
//! their own, which says what they are and which no change of app code
//! touches.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::Value;

use super::fossil::identifier_names;
use crate::ingest::node_type;
use crate::place::declared::{declared_names, outer_declared_names};
use crate::twins::fossil::{export_registrar, lazy_init_helper_names};

/// The helpers' file.
pub(super) const BUNDLER_HELPERS_FILE: &str = "src/bundler-helpers.js";

/// The init helper and the export registrar, known by shape and by use;
/// what they refer to; and other helpers built from the same parts: the
/// statements that refer to those, and beside them only to statements that
/// refer to nothing.
pub(super) fn bundler_helpers(body: &[Value]) -> BTreeSet<usize> {
    let mut declared: HashMap<String, usize> = HashMap::new();
    for (s, stmt) in body.iter().enumerate() {
        for name in outer_declared_names(stmt) {
            declared.entry(name).or_insert(s);
        }
    }
    let mut known = lazy_init_helper_names(body);
    known.extend(body.iter().filter_map(export_registrar).map(str::to_string));
    let named: BTreeSet<usize> = (known.iter())
        .filter_map(|n| declared.get(n).copied())
        .collect();
    let refers_to = |s: usize| -> BTreeSet<usize> {
        (free_names(&body[s]).into_iter())
            .filter_map(|n| declared.get(n).copied())
            .filter(|&d| d != s)
            .collect()
    };
    let mut helpers = BTreeSet::new();
    let mut open: Vec<usize> = named.iter().copied().collect();
    while let Some(s) = open.pop() {
        if helpers.insert(s) {
            open.extend(refers_to(s));
        }
    }
    let parts: BTreeSet<usize> = helpers.difference(&named).copied().collect();
    let mut others = BTreeSet::new();
    for s in (0..body.len()).filter(|s| !parts.is_empty() && !helpers.contains(s)) {
        let refers = refers_to(s);
        let mut outside = refers.difference(&helpers).peekable();
        if !refers.is_disjoint(&parts) && outside.clone().all(|&d| refers_to(d).is_empty()) {
            others.insert(s);
            others.extend(outside.by_ref());
        }
    }
    helpers.extend(others);
    helpers
}

/// The names `stmt` mentions that nothing inside it declares.
fn free_names(stmt: &Value) -> HashSet<&str> {
    let mut mentioned = Vec::new();
    identifier_names(stmt, &mut mentioned);
    let mut own = HashSet::new();
    inner_names(stmt, &mut own);
    (mentioned.into_iter())
        .filter(|&n| !own.contains(n))
        .collect()
}

/// Every parameter, variable, function and class declared in `v`.
fn inner_names(v: &Value, out: &mut HashSet<String>) {
    match v {
        Value::Array(items) => items.iter().for_each(|i| inner_names(i, out)),
        Value::Object(o) => {
            if matches!(
                node_type(v),
                "FunctionDeclaration"
                    | "FunctionExpression"
                    | "ArrowFunctionExpression"
                    | "ClassDeclaration"
                    | "ClassExpression"
                    | "VariableDeclaration"
                    | "CatchClause"
            ) {
                out.extend(declared_names(v));
            }
            o.values().for_each(|c| inner_names(c, out));
        }
        _ => {}
    }
}
