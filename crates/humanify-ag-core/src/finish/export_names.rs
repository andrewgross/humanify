//! A file's export key follows its binding: when the post-split
//! reconcile gives a top-level binding its prior name, the key the file
//! exports it under and every other file's use of that key take the
//! name too.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::Expression;

use humanify_ag_model::js::cmp_utf16;

use crate::emit::cjs::{LOAD_ORDER_FILE, list_key};
use crate::emit::import_alias::{parse_require_aliases, resolve_relative};
use crate::place::layout::METADATA_DIR;

use super::reconcile::PostSplitRename;
use super::relink::parse_or_err;

fn accessor_prefix(key: &str) -> String {
    format!("Object.defineProperty(module.exports, \"{key}\", {{")
}

/// The key an accessor line exports.
fn accessor_key(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("Object.defineProperty(module.exports, \"")?;
    rest.split('"').next()
}

/// `text` with its accessor lines in the emit's order, by key
/// (`emit::cjs`), each in a place an accessor line had. A key that took
/// a binding's name stands where the next run's emit writes it, so the
/// line is in one place in both trees.
fn accessors_in_key_order(text: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let keyed = |line: &&str| accessor_key(line).is_some();
    let mut accessors: Vec<&str> = lines.iter().copied().filter(keyed).collect();
    accessors.sort_by(|a, b| {
        cmp_utf16(
            accessor_key(a).unwrap_or_default(),
            accessor_key(b).unwrap_or_default(),
        )
    });
    let mut sorted = accessors.into_iter();
    let mut place = |line: &'_ &str| -> String {
        let next = if keyed(line) { sorted.next() } else { None };
        next.unwrap_or(line).to_string()
    };
    lines.iter().map(&mut place).collect()
}

/// `text` with the accessor line of each key in `keys` moved to its new
/// key and to that key's place; a key is left out of the result when
/// the file does not export it for the renamed binding, or already
/// exports the new key.
fn rekeyed<'r>(text: &str, keys: &[(&'r str, &'r str)]) -> (String, HashMap<&'r str, &'r str>) {
    let mut moved = HashMap::new();
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let hit = keys.iter().find(|(from, to)| {
            line.starts_with(&accessor_prefix(from))
                && line.contains(&format!("get: () => {to},"))
                && !text.lines().any(|l| l.starts_with(&accessor_prefix(to)))
        });
        match hit {
            Some((from, to)) => {
                out.push_str(&accessor_prefix(to));
                out.push_str(&line[accessor_prefix(from).len()..]);
                moved.insert(*from, *to);
            }
            None => out.push_str(line),
        }
    }
    if !moved.is_empty() {
        out = accessors_in_key_order(&out);
    }
    (out, moved)
}

/// `text` with every `<alias>.<from>` read of a moved key renamed, or
/// None when the text needs a rename and does not parse.
fn reads_renamed(
    text: &str,
    by_alias: &HashMap<&str, &HashMap<&str, &str>>,
) -> Option<Option<String>> {
    let mentioned = by_alias
        .iter()
        .any(|(alias, keys)| keys.keys().any(|k| text.contains(&format!("{alias}.{k}"))));
    if !mentioned {
        return Some(None);
    }
    let allocator = Allocator::default();
    let Ok(ingest) = parse_or_err(&allocator, text) else {
        return None;
    };
    let scoping = ingest.semantic().scoping();
    let mut edits: Vec<(usize, usize, &str)> = Vec::new();
    for node in ingest.semantic().nodes().iter() {
        let AstKind::StaticMemberExpression(m) = node.kind() else {
            continue;
        };
        let Expression::Identifier(object) = &m.object else {
            continue;
        };
        let Some(to) = by_alias
            .get(object.name.as_str())
            .and_then(|keys| keys.get(m.property.name.as_str()))
        else {
            continue;
        };
        let top_level = scoping
            .get_reference(object.reference_id())
            .symbol_id()
            .is_some_and(|s| scoping.symbol_scope_id(s) == scoping.root_scope_id());
        if top_level {
            let span = m.property.span;
            edits.push((span.start as usize, span.end as usize, to));
        }
    }
    if edits.is_empty() {
        return Some(None);
    }
    edits.sort_unstable();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end, to) in edits {
        out.push_str(&text[at..start]);
        out.push_str(to);
        at = end;
    }
    out.push_str(&text[at..]);
    Some(Some(out))
}

/// Whether `text` still exports the binding now called `to` under the
/// key `from`: the key did not follow the rename.
pub fn exports_under_old_key(text: &str, from: &str, to: &str) -> bool {
    let (prefix, getter) = (accessor_prefix(from), format!("get: () => {to},"));
    text.lines()
        .any(|line| line.starts_with(&prefix) && line.contains(&getter))
}

type Moved<'r> = HashMap<&'r str, HashMap<&'r str, &'r str>>;

/// One line of the load-order file with the moved key it calls renamed.
fn call_renamed(path: &str, line: &str, moved: &Moved<'_>) -> Option<String> {
    let (rel, call) = line
        .trim_start()
        .strip_prefix("require(\"")?
        .split_once("\").")?;
    let to = moved
        .get(resolve_relative(path, rel)?.as_str())?
        .get(call.strip_suffix("();")?)?;
    let indent = &line[..line.len() - line.trim_start().len()];
    Some(format!("{indent}require(\"{rel}\").{to}();"))
}

/// The load-order file with each call of a moved key renamed, each list
/// in `keys` renamed, and the lists in key order.
fn load_order_followed(
    path: &str,
    text: &str,
    moved: &Moved<'_>,
    keys: &HashMap<String, String>,
) -> String {
    let (mut head, mut lists, mut tail) = (Vec::new(), Vec::new(), Vec::new());
    for line in text.lines() {
        let key = line.strip_prefix("  ").and_then(|l| l.strip_suffix("() {"));
        if let Some(key) = key {
            let key = keys.get(key).map_or(key, String::as_str);
            lists.push((key.to_string(), vec![format!("  {key}() {{")]));
        } else if line == "};" || !tail.is_empty() {
            tail.push(line.to_string());
        } else if let Some((_, list)) = lists.last_mut() {
            list.push(call_renamed(path, line, moved).unwrap_or_else(|| line.to_string()));
        } else {
            head.push(line.to_string());
        }
    }
    lists.sort_by(|a, b| cmp_utf16(&a.0, &b.0));
    let lines = lists.into_iter().flat_map(|l| l.1);
    let all: Vec<String> = head.into_iter().chain(lines).chain(tail).collect();
    format!("{}\n", all.join("\n"))
}

/// The lists to rename: the list of each renamed init, by its current
/// name, when the init's file calls it and the load-order file has no
/// list of the new name.
fn renamed_lists(
    text: &str,
    renames: &[PostSplitRename],
    files: &BTreeMap<String, String>,
) -> BTreeMap<String, (String, String)> {
    let has = |key: &str| text.contains(&format!("\n  {key}() {{\n"));
    let calls = |file: &str, key: &str| {
        files
            .get(file)
            .is_some_and(|t| t.contains(&format!(".{key})();")))
    };
    renames
        .iter()
        .filter(|r| r.top_level)
        .map(|r| (list_key(&r.from_name), list_key(&r.to_name), &r.file))
        .filter(|(from, to, file)| has(from) && !has(to) && calls(file, from))
        .map(|(from, to, file)| (from, (to, file.clone())))
        .collect()
}

/// What [`follow_export_renames`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Followed {
    /// The files whose text changed, in path order.
    pub changed: Vec<(String, String)>,
    /// The (file, old key) of every export key that moved.
    pub moved: BTreeSet<(String, String)>,
}

/// `files` is every JavaScript file of the tree by its path from the
/// tree root. Nothing changes when a file that reads a moved key does
/// not parse.
pub fn follow_export_renames(
    renames: &[PostSplitRename],
    files: &BTreeMap<String, String>,
) -> Followed {
    let mut wanted: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
    for r in renames.iter().filter(|r| r.top_level) {
        wanted
            .entry(r.file.as_str())
            .or_default()
            .push((r.from_name.as_str(), r.to_name.as_str()));
    }
    let mut changed: BTreeMap<&str, String> = BTreeMap::new();
    let mut moved: HashMap<&str, HashMap<&str, &str>> = HashMap::new();
    for (file, keys) in &wanted {
        let Some(text) = files.get(*file) else {
            continue;
        };
        let (text, keys) = rekeyed(text, keys);
        if !keys.is_empty() {
            changed.insert(file, text);
            moved.insert(file, keys);
        }
    }
    let load_order = format!("{METADATA_DIR}/{LOAD_ORDER_FILE}");
    let lists = files
        .get(&load_order)
        .map(|text| renamed_lists(text, renames, files))
        .unwrap_or_default();
    if moved.is_empty() && lists.is_empty() {
        return Followed::default();
    }
    for (file, text) in files {
        let aliases = parse_require_aliases(file, text);
        let by_alias: HashMap<&str, &HashMap<&str, &str>> = aliases
            .iter()
            .filter_map(|(module, alias)| Some((alias.as_str(), moved.get(module.as_str())?)))
            .collect();
        if by_alias.is_empty() {
            continue;
        }
        let current = changed
            .get(file.as_str())
            .map_or(text.as_str(), String::as_str);
        match reads_renamed(current, &by_alias) {
            None => return Followed::default(),
            Some(None) => {}
            Some(Some(text)) => {
                changed.insert(file, text);
            }
        }
    }
    for (from, (to, file)) in &lists {
        if let Some((file, text)) = files.get_key_value(file) {
            let current = changed.get(file.as_str()).unwrap_or(text);
            let text = current.replace(&format!(".{from})();"), &format!(".{to})();"));
            changed.insert(file, text);
        }
    }
    if let Some((path, text)) = files.get_key_value(&load_order) {
        let keys = lists.into_iter().map(|(from, to)| (from, to.0)).collect();
        let followed = load_order_followed(path, text, &moved, &keys);
        if followed != *text {
            changed.insert(path, followed);
        }
    }
    Followed {
        changed: changed
            .into_iter()
            .map(|(f, t)| (f.to_string(), t))
            .collect(),
        moved: moved
            .iter()
            .flat_map(|(f, keys)| keys.keys().map(|k| (f.to_string(), k.to_string())))
            .collect(),
    }
}

#[cfg(test)]
mod export_names_test;
