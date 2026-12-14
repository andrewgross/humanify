use std::collections::BTreeMap;

use super::refine;
use crate::difflabel::kept::ChangedLine;
use crate::difflabel::{Label, Tree};

const USER: &str = "const dep = require(\"./d.js\");\nfunction f() {\n  return (0, dep.go)();\n}\n";
const HOME: &str = "Object.defineProperty(module.exports, \"go\", { get: () => go, enumerable: true, configurable: true });\nfunction go() {}\n";
const LIST: &str =
    "module.exports = {\n  beforeA() {\n    require(\"../src/d.js\").go();\n  },\n};\n";

fn tree() -> Tree {
    let files: BTreeMap<String, Vec<u8>> = [
        ("src/a.js", USER),
        ("src/d.js", HOME),
        (".humanify/load-order.js", LIST),
    ]
    .iter()
    .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()))
    .collect();
    Tree::from_parts(files, None).unwrap()
}

fn line<'a>(tree: &'a Tree, path: &'a str, line: u32, label: Label) -> ChangedLine<'a> {
    ChangedLine {
        hunk: 0,
        to_side: true,
        path,
        line,
        text: tree.line(path, line).unwrap(),
        label,
    }
}

/// The labels of the require line and the export line when the line
/// that uses both, and the load-order line, have the given labels.
fn wiring_labels(user: Option<Label>, list: Option<Label>) -> (Label, Label) {
    let (from, to) = (tree(), tree());
    let mut lines = vec![
        line(&to, "src/a.js", 1, Label::RequireEdge),
        line(&to, "src/d.js", 1, Label::Export),
    ];
    lines.extend(user.map(|l| line(&to, "src/a.js", 3, l)));
    lines.extend(list.map(|l| line(&to, ".humanify/load-order.js", 3, l)));
    refine(&from, &to, &mut lines);
    (lines[0].label, lines[1].label)
}

#[test]
fn a_require_and_an_export_used_by_changed_code_are_there_for_the_change() {
    assert_eq!(
        wiring_labels(Some(Label::InputChanged), None),
        (Label::RequireForChange, Label::ExportForChange)
    );
    assert_eq!(
        wiring_labels(Some(Label::KeptRenamed), None),
        (Label::RequireForKept, Label::ExportForKept)
    );
}

#[test]
fn a_require_and_an_export_used_only_by_noise_follow_the_noise() {
    assert_eq!(
        wiring_labels(Some(Label::Renamed), None),
        (Label::RequireFollowsNoise, Label::ExportFollowsNoise)
    );
}

#[test]
fn a_require_and_an_export_used_by_code_the_input_moved_are_there_for_the_move() {
    assert_eq!(
        wiring_labels(Some(Label::InputReordered), None),
        (Label::RequireForInputMove, Label::ExportForInputMove)
    );
    assert_eq!(
        wiring_labels(Some(Label::InputReordered), Some(Label::KeptMoved)).1,
        Label::ExportForKept
    );
}

#[test]
fn a_user_that_is_not_in_the_diff_says_nothing() {
    assert_eq!(
        wiring_labels(None, None),
        (Label::RequireEdge, Label::Export)
    );
    assert_eq!(
        wiring_labels(Some(Label::Displaced), None),
        (Label::RequireEdge, Label::Export)
    );
    assert_eq!(
        wiring_labels(Some(Label::InputPassed), None),
        (Label::RequireEdge, Label::Export)
    );
}

#[test]
fn a_user_with_no_known_cause_outweighs_noise() {
    assert_eq!(
        wiring_labels(Some(Label::Renamed), Some(Label::LoadOrder)),
        (Label::RequireFollowsNoise, Label::Export)
    );
    assert_eq!(
        wiring_labels(Some(Label::InputDuplicate), None),
        (Label::RequireEdge, Label::Export)
    );
}
