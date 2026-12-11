use std::collections::BTreeMap;

use super::{Between, name_agreement};
use crate::layout_record::{FORMAT, FileEntry, Layout, Unit};

const NAMED: &str = ".humanify/humanified.js";

fn unit(line: u32, n: Option<u32>, names: &[&str]) -> Unit {
    Unit {
        at: Some((0, Some(line))),
        line,
        n,
        hash: n.map(|_| "h".to_string()),
        names: names.iter().map(|n| n.to_string()).collect(),
        ..Unit::default()
    }
}

/// A named text of one wrapper around three statements, and one split
/// file that holds them under two header lines.
fn layout(file_units: Vec<Unit>) -> Layout {
    let wrapper = Unit {
        line: 1,
        body: vec![unit(2, None, &[]), unit(3, None, &[]), unit(6, None, &[])],
        ..Unit::default()
    };
    let mut files = BTreeMap::new();
    files.insert(
        NAMED.to_string(),
        FileEntry {
            units: vec![wrapper],
        },
    );
    files.insert("src/a.js".to_string(), FileEntry { units: file_units });
    Layout {
        format: FORMAT,
        inputs: vec!["index.js".into()],
        prior_layout: None,
        named_text: NAMED.to_string(),
        files,
        prior_ambiguous: Vec::new(),
        hash_version: Some(3),
        modules: None,
        input_names: None,
    }
}

const BUNDLE: &str = "(function () {\n  var pathModule7 = require(\"path\");\n  function getId(obj) {\n    return obj.id;\n  }\n  var limit = 200;\n})();\n";

fn file_units(param_record: &str) -> Vec<Unit> {
    vec![
        unit(3, Some(0), &["pathModule7"]),
        unit(4, Some(1), &["getId", param_record]),
        unit(7, Some(2), &["limit"]),
    ]
}

fn file(param: &str, constant: &str) -> String {
    format!(
        "\"use strict\";\nconst other = require(\"./other.js\");\nconst path = require(\"path\");\nfunction getId({param}) {{\n  return {param}.id;\n}}\nvar {constant} = 200;\n"
    )
}

fn agreement(layout: &Layout, file: &str) -> super::Agreement {
    name_agreement(layout, &|path| match path {
        NAMED => Some(BUNDLE.to_string()),
        "src/a.js" => Some(file.to_string()),
        _ => None,
    })
}

#[test]
fn a_tree_whose_three_texts_agree_has_no_disagreement_and_a_library_import_is_left_out() {
    let got = agreement(&layout(file_units("obj")), &file("obj", "limit"));
    assert_eq!(got.statements, 3);
    assert!(got.disagreements.is_empty(), "{:?}", got.disagreements);
    assert!(got.unread.is_empty());
}

#[test]
fn a_parameter_the_file_names_otherwise_than_the_named_text_is_found() {
    let got = agreement(&layout(file_units("entity")), &file("entity", "limit"));
    assert_eq!(got.disagreements.len(), 2, "{:?}", got.disagreements);
    let d = &got.disagreements[0];
    assert_eq!((d.between, d.line), (Between::FileAndNamedText, 4));
    assert_eq!((d.in_file.as_str(), d.other.as_str()), ("entity", "obj"));
}

#[test]
fn a_recorded_name_the_named_texts_statement_does_not_declare_is_found() {
    let got = agreement(&layout(file_units("entity")), &file("obj", "limit"));
    assert_eq!(got.disagreements.len(), 1);
    let d = &got.disagreements[0];
    assert_eq!((d.between, d.line), (Between::RecordAndNamedText, 4));
    assert_eq!(d.other, "entity");
}

#[test]
fn what_the_using_rewrite_adds_to_a_file_is_no_disagreement() {
    let text = "\"use strict\";\nconst other = require(\"./other.js\");\nconst path = require(\"path\");\nfunction getId(obj) {try {var _usingCtx = _usingCtx2();\n  return obj.id;\n} catch (_) {_usingCtx.e = _;} finally {_usingCtx.d();}}\nvar limit = 200;\n";
    let got = agreement(&layout(file_units("obj")), text);
    assert!(got.disagreements.is_empty(), "{:?}", got.disagreements);
}

#[test]
fn a_file_that_is_missing_or_does_not_parse_is_listed() {
    let got = agreement(&layout(file_units("obj")), "function (");
    assert_eq!(got.unread, ["src/a.js"]);
    let none = name_agreement(&layout(file_units("obj")), &|_| None);
    assert_eq!(none.unread, [NAMED]);
}

/// A startup function written in two pieces with another statement
/// between them is one statement of the named text: the names of its
/// pieces, read in the order they run, are that statement's names. The
/// later piece's own name is the emit's and is not compared.
#[test]
fn a_startup_function_in_pieces_is_compared_as_the_one_statement_it_is() {
    let bundle = "(function () {\n  var initA = once(() => {\n    first = one => one;\n    second = two => two;\n  });\n  var limit = 200;\n})();\n";
    let file = |second: &str| {
        format!(
            "var initA = once(() => {{\n  first = one => one;\n  initAPart2();\n}});\nvar limit = 200;\nfunction initAPart2() {{\n  second = {second} => {second};\n}}\n"
        )
    };
    let part = Unit {
        at: Some((0, None)),
        linker: Some("initPart".to_string()),
        nth: Some(1),
        of: Some(0),
        line: 6,
        names: vec!["initAPart2".to_string()],
        ..Unit::default()
    };
    let wrapper = Unit {
        line: 1,
        body: vec![unit(2, None, &[]), unit(6, None, &[])],
        ..Unit::default()
    };
    let mut layout = layout(vec![
        unit(1, Some(0), &["initA"]),
        unit(5, Some(1), &["limit"]),
        part,
    ]);
    layout.files.get_mut(NAMED).unwrap().units = vec![wrapper];
    let agreement = |file: &str| {
        name_agreement(&layout, &|path| match path {
            NAMED => Some(bundle.to_string()),
            "src/a.js" => Some(file.to_string()),
            _ => None,
        })
    };
    let same = agreement(&file("two"));
    assert_eq!(same.statements, 2);
    assert!(same.disagreements.is_empty(), "{:?}", same.disagreements);
    let other = agreement(&file("deux"));
    assert_eq!(other.disagreements.len(), 1, "{:?}", other.disagreements);
    let d = &other.disagreements[0];
    assert_eq!((d.between, d.line), (Between::FileAndNamedText, 1));
    assert_eq!((d.in_file.as_str(), d.other.as_str()), ("deux", "two"));
}

/// A piece of a startup function may stand in another file than the
/// function. Its names are still names of the one statement, read in
/// the order the pieces run.
#[test]
fn a_piece_in_another_file_is_part_of_its_statement() {
    let bundle = "(function () {\n  var initA = once(() => {\n    first = one => one;\n    second = two => two;\n    third = three => three;\n  });\n  var limit = 200;\n})();\n";
    let a = "var initA = once(() => {\n  first = one => one;\n  (0, b.initAPart2)();\n});\nvar limit = 200;\nfunction initAPart3() {\n  third = three => three;\n}\n";
    let b = |second: &str| {
        format!(
            "function initAPart2() {{\n  second = {second} => {second};\n  (0, a.initAPart3)();\n}}\n"
        )
    };
    let part = |nth: u32, line: u32, name: &str| Unit {
        at: Some((0, None)),
        linker: Some("initPart".to_string()),
        nth: Some(nth),
        of: Some(0),
        line,
        names: vec![name.to_string()],
        ..Unit::default()
    };
    let wrapper = Unit {
        line: 1,
        body: vec![unit(2, None, &[]), unit(7, None, &[])],
        ..Unit::default()
    };
    let mut layout = layout(vec![
        unit(1, Some(0), &["initA"]),
        unit(5, Some(1), &["limit"]),
        part(2, 6, "initAPart3"),
    ]);
    layout.files.get_mut(NAMED).unwrap().units = vec![wrapper];
    let in_b = FileEntry {
        units: vec![part(1, 1, "initAPart2")],
    };
    layout.files.insert("src/b.js".to_string(), in_b);
    let agreement = |b: &str| {
        name_agreement(&layout, &|path| match path {
            NAMED => Some(bundle.to_string()),
            "src/a.js" => Some(a.to_string()),
            "src/b.js" => Some(b.to_string()),
            _ => None,
        })
    };
    let same = agreement(&b("two"));
    assert_eq!(same.statements, 2);
    assert!(same.disagreements.is_empty(), "{:?}", same.disagreements);
    assert!(same.unread.is_empty(), "{:?}", same.unread);
    let other = agreement(&b("deux"));
    assert_eq!(other.disagreements.len(), 1, "{:?}", other.disagreements);
    let d = &other.disagreements[0];
    assert_eq!((d.between, d.line), (Between::FileAndNamedText, 1));
    assert_eq!((d.in_file.as_str(), d.other.as_str()), ("deux", "two"));
}
