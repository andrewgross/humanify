//! Which names a module binds to a library import. The naming stage and the
//! marker split both ask.

use std::collections::HashSet;

use serde_json::Value;

use crate::ingest::{node_type, unparen_json};
use crate::twins::fossil::FossilModule;

/// The names the module's statements bind to a library import — a
/// declarator or plain `=` assignment whose value is `require("<package>")`
/// (`naming::plumbing::is_library_specifier`). Any such write counts: a
/// stem skip only needs "this name came from an import".
pub(crate) fn library_import_names(module: &FossilModule, body: &[Value]) -> HashSet<String> {
    let mut out = HashSet::new();
    for &i in &module.own_statements {
        collect_library_imports(&body[i], &mut out);
    }
    out
}

pub(crate) fn collect_library_imports(v: &Value, out: &mut HashSet<String>) {
    match v {
        Value::Array(items) => items.iter().for_each(|i| collect_library_imports(i, out)),
        Value::Object(o) => {
            let target = match node_type(v) {
                "VariableDeclarator" => o.get("id").zip(o.get("init")),
                "AssignmentExpression"
                    if o.get("operator").and_then(Value::as_str) == Some("=") =>
                {
                    o.get("left").zip(o.get("right"))
                }
                _ => None,
            };
            if let Some((id, value)) = target
                && node_type(id) == "Identifier"
                && is_library_require(value)
                && let Some(name) = id.get("name").and_then(Value::as_str)
            {
                out.insert(name.to_string());
            }
            o.values().for_each(|c| collect_library_imports(c, out));
        }
        _ => {}
    }
}

/// `require("<package>")` in the ESTree JSON.
fn is_library_require(v: &Value) -> bool {
    let v = unparen_json(v);
    let callee_is_require = v
        .get("callee")
        .map(unparen_json)
        .is_some_and(|c| node_type(c) == "Identifier" && c.get("name") == Some(&"require".into()));
    let spec = match v
        .get("arguments")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    {
        Some([arg]) if node_type(arg) == "Literal" => arg.get("value").and_then(Value::as_str),
        _ => None,
    };
    node_type(v) == "CallExpression"
        && callee_is_require
        && spec.is_some_and(crate::naming::plumbing::is_library_specifier)
}
