//! What a statement holds, one key per binding instead of one per
//! statement. Two builds of one module write a binding in different
//! statements: `x = class x extends E { … }` inside an init, `class x
//! extends E { … }` outside it; `var a, b;` with the values assigned later,
//! `var a = 1, b = 2;` with them in place. What the binding holds is the
//! same code either way, so the key is the class, the value or the
//! function, and never the form around it. A name declared without a
//! value holds nothing.

use serde_json::Value;

use super::statement_hash::statement_hash;
use crate::ingest::{node_type, unparen_json};

/// The keys of what `stmt` holds, in order (see the module doc).
pub fn binding_code(stmt: &Value) -> Vec<String> {
    match node_type(stmt) {
        "VariableDeclaration" => (stmt.get("declarations").and_then(Value::as_array))
            .into_iter()
            .flatten()
            .filter_map(|d| {
                let init = d.get("init").filter(|v| !v.is_null())?;
                Some(held(d.get("id"), init, d))
            })
            .collect(),
        "ClassDeclaration" => vec![class_key(stmt)],
        "ExpressionStatement" => match stmt.get("expression").map(unparen_json) {
            Some(e) if node_type(e) == "SequenceExpression" => {
                (e.get("expressions").and_then(Value::as_array))
                    .into_iter()
                    .flatten()
                    .map(unparen_json)
                    .filter(|e| !is_start_up_call(e))
                    .map(expression_key)
                    .collect()
            }
            Some(e) if is_start_up_call(e) => Vec::new(),
            Some(e) => vec![expression_key(e)],
            None => Vec::new(),
        },
        _ => vec![statement_hash(stmt)],
    }
}

/// `x()` with `x` a plain name: how a build starts another module.
pub fn is_start_up_call(e: &Value) -> bool {
    let e = unparen_json(e);
    node_type(e) == "CallExpression"
        && (e.get("arguments").and_then(Value::as_array)).is_some_and(Vec::is_empty)
        && (e.get("callee").map(unparen_json)).is_some_and(|c| node_type(c) == "Identifier")
}

/// `x = value` holds the value; any other expression is itself.
fn expression_key(e: &Value) -> String {
    let assigned = (node_type(e) == "AssignmentExpression"
        && e.get("operator").and_then(Value::as_str) == Some("="))
    .then(|| e.get("right"))
    .flatten();
    match assigned {
        Some(value) => held(e.get("left"), value, e),
        None => statement_hash(e),
    }
}

/// What a plain name given `value` holds; with any other target (a
/// pattern, a member) the target is part of the code, and `whole` is the
/// key.
fn held(target: Option<&Value>, value: &Value, whole: &Value) -> String {
    let value = unparen_json(value);
    if target.is_none_or(|t| node_type(t) != "Identifier") {
        return statement_hash(whole);
    }
    if node_type(value) == "ClassExpression" {
        return class_key(value);
    }
    statement_hash(value)
}

/// A class by what it extends and its body: a declaration and a class
/// value, named or not, are the same class.
fn class_key(class: &Value) -> String {
    let part = |field: &str| {
        (class.get(field))
            .filter(|v| !v.is_null())
            .map_or(String::new(), |v| statement_hash(unparen_json(v)))
    };
    format!("{}{}", part("superClass"), part("body"))
}

#[cfg(test)]
mod binding_code_test;
