//! What a require or export line is there for: the labels of the
//! changed lines that use it.

use std::collections::BTreeMap;

use humanify_ag_core::emit::import_alias::parse_require_aliases;

use super::kept::{ChangedLine, word_char};
use super::{Label, Tree};

const EXPORT_PREFIX: &str = "Object.defineProperty(module.exports, \"";

/// Each word of a line: `(start, word)`.
fn words(line: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut rest = line.char_indices().peekable();
    std::iter::from_fn(move || {
        let (start, _) = rest.find(|(_, c)| word_char(*c))?;
        let mut end = line.len();
        while let Some((at, c)) = rest.peek().copied() {
            if !word_char(c) {
                end = at;
                break;
            }
            rest.next();
        }
        Some((start, &line[start..end]))
    })
}

/// The module a load-order line calls into, and the name it calls.
fn list_call<'t>(path: &str, line: &'t str) -> Option<(String, &'t str)> {
    let (rel, call) = line
        .trim_start()
        .strip_prefix("require(\"")?
        .split_once("\").")?;
    let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in rel.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some((parts.join("/"), call.strip_suffix("();")?))
}

/// Where one tree uses what its files require and export.
#[derive(Default)]
struct Uses<'a> {
    /// Per `(file, local name of a required module)`, the lines using it.
    of_alias: BTreeMap<(&'a str, &'a str), Vec<u32>>,
    /// Per `(module, exported name)`, the lines reading it.
    of_export: BTreeMap<(String, &'a str), Vec<(&'a str, u32)>>,
}

impl<'a> Uses<'a> {
    fn of(tree: &'a Tree) -> Uses<'a> {
        let mut uses = Uses::default();
        for path in tree.paths().filter(|p| p.ends_with(".js")) {
            if let Some(text) = tree.text(path) {
                uses.add_file(path, text);
            }
        }
        uses
    }

    fn add_file(&mut self, path: &'a str, text: &'a str) {
        let aliases: BTreeMap<String, String> = parse_require_aliases(path, text)
            .into_iter()
            .map(|(module, alias)| (alias, module))
            .collect();
        for (n, line) in text.lines().enumerate() {
            let at = n as u32 + 1;
            if let Some((module, name)) = list_call(path, line) {
                let readers = self.of_export.entry((module, name)).or_default();
                readers.push((path, at));
            }
            if aliases.is_empty() || line.contains("= require(\"") {
                continue;
            }
            let mut before: Option<(usize, &str)> = None;
            for (start, word) in words(line) {
                let after_dot = line[..start].ends_with('.');
                if let (true, Some((alias_end, alias))) = (after_dot, before)
                    && alias_end + 1 == start
                    && let Some(module) = aliases.get(alias)
                {
                    let readers = self.of_export.entry((module.clone(), word)).or_default();
                    readers.push((path, at));
                }
                before = None;
                if !after_dot && aliases.contains_key(word) {
                    self.of_alias.entry((path, word)).or_default().push(at);
                    before = Some((start + word.len(), word));
                }
            }
        }
    }
}

/// The local name a require line binds.
fn required_alias(text: &str) -> Option<&str> {
    let (alias, _) = text.strip_prefix("const ")?.split_once(" = ")?;
    Some(alias)
}

fn exported_name(text: &str) -> Option<&str> {
    let (name, _) = text.strip_prefix(EXPORT_PREFIX)?.split_once('"')?;
    Some(name)
}

/// The label of a require or export line whose users have these labels:
/// changed code first, then kept, then code the input moved, then
/// anything not known, then noise.
fn by_users(own: Label, users: &[Label]) -> Label {
    let has = |group: &str| users.iter().any(|l| l.describe().1 == group);
    let [for_change, for_kept, for_input_move, follows_noise] = match own {
        Label::RequireEdge => [
            Label::RequireForChange,
            Label::RequireForKept,
            Label::RequireForInputMove,
            Label::RequireFollowsNoise,
        ],
        _ => [
            Label::ExportForChange,
            Label::ExportForKept,
            Label::ExportForInputMove,
            Label::ExportFollowsNoise,
        ],
    };
    if has("real") {
        for_change
    } else if has("kept") {
        for_kept
    } else if has("input-moved") {
        for_input_move
    } else if users.is_empty() || has("unknown") || has("wiring") {
        own
    } else {
        follows_noise
    }
}

/// Relabel each require and export line by the changed lines that use
/// it. A user that is not in the diff says nothing, and neither does a
/// displaced one or one the input moved code past: it used the same
/// things where it stood before.
pub fn refine(from: &Tree, to: &Tree, lines: &mut [ChangedLine<'_>]) {
    let uses = [Uses::of(from), Uses::of(to)];
    let label_at: BTreeMap<(bool, &str, u32), Label> = lines
        .iter()
        .map(|l| ((l.to_side, l.path, l.line), l.label))
        .collect();
    let mut relabelled = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let side = &uses[usize::from(line.to_side)];
        let users: Vec<(&str, u32)> = match line.label {
            Label::RequireEdge => required_alias(line.text)
                .and_then(|alias| side.of_alias.get(&(line.path, alias)))
                .map(|at| at.iter().map(|n| (line.path, *n)).collect()),
            Label::Export => exported_name(line.text)
                .and_then(|name| side.of_export.get(&(line.path.to_string(), name)))
                .cloned(),
            _ => continue,
        }
        .unwrap_or_default();
        let labels: Vec<Label> = users
            .iter()
            .filter_map(|(path, n)| label_at.get(&(line.to_side, *path, *n)).copied())
            .filter(|label| !matches!(label, Label::Displaced | Label::InputPassed))
            .collect();
        relabelled.push((index, by_users(line.label, &labels)));
    }
    for (index, label) in relabelled {
        lines[index].label = label;
    }
}

#[cfg(test)]
#[path = "users_test.rs"]
mod users_test;
