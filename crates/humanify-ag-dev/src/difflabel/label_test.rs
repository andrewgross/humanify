use std::collections::{BTreeMap, BTreeSet};

use super::{Label, Labeller};
use crate::difflabel::{InputFile, Tree, Truth};

const FROM_INPUT: &str = "function a(x){return x+1}function b(y){return y*2}";
const TO_INPUT: &str = "function q(x){return x+1}function r(y){return y*3}";

fn tree(files: &[(&str, &str)], rows: &str) -> Tree {
    let files: BTreeMap<String, Vec<u8>> = files
        .iter()
        .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()))
        .collect();
    Tree::from_parts(
        files,
        Some(&crate::difflabel::layout_of_rows(&["a.js"], rows)),
    )
    .unwrap()
}

fn truth() -> Truth {
    Truth::compare(
        vec![InputFile::parse("a.js", FROM_INPUT)],
        vec![InputFile::parse("a.js", TO_INPUT)],
    )
}

fn from_tree() -> Tree {
    tree(
        &[(
            "src/m.js",
            "const dep = require(\"./d.js\");\nfunction alpha(x) {\n  return x + 1;\n}\nfunction beta(y) {\n  return y * 2;\n}\nexports.alpha = alpha;\n",
        )],
        r#"{"src/m.js":[[1],[2,0,0],[5,0,25],[8]]}"#,
    )
}

#[test]
fn a_line_of_unchanged_input_is_labelled_by_how_its_text_differs() {
    let to = tree(
        &[
            ("src/m.js", "function beta(y) {\n  return y * 3;\n}\n"),
            (
                "src/n.js",
                "const dep2 = require(\"./d.js\");\nfunction alpha(value) {\n  return 1 + value;\n}\n",
            ),
            ("README.md", "hello\n"),
        ],
        r#"{"src/m.js":[[1,0,25]],"src/n.js":[[1],[2,0,0]]}"#,
    );
    let (truth, from) = (truth(), from_tree());
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/n.js", 1), Label::RequireEdge);
    assert_eq!(labeller.label(true, "src/n.js", 2), Label::Renamed);
    assert_eq!(labeller.label(true, "src/n.js", 3), Label::Reshaped);
    assert_eq!(labeller.label(true, "src/n.js", 4), Label::MovedFile);
    assert_eq!(labeller.label(true, "src/m.js", 2), Label::InputChanged);
    assert_eq!(labeller.label(true, "README.md", 1), Label::NoOrigin);
    assert_eq!(labeller.label(false, "src/m.js", 2), Label::Renamed);
    assert_eq!(labeller.label(false, "src/m.js", 6), Label::InputChanged);
    assert_eq!(labeller.label(false, "src/m.js", 8), Label::Export);
}

#[test]
fn unchanged_code_that_kept_its_order_among_the_unchanged_code_is_displaced() {
    // The changed function is printed above the unchanged one, no
    // longer below it; the unchanged one is the file's only unchanged
    // code, so it changed order with none.
    let to = tree(
        &[(
            "src/m.js",
            "function beta(y) {\n  return y * 3;\n}\nfunction alpha(x) {\n  return x + 1;\n}\n",
        )],
        r#"{"src/m.js":[[1,0,25],[4,0,0]]}"#,
    );
    let (truth, from) = (truth(), from_tree());
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/m.js", 5), Label::Displaced);
    assert_eq!(labeller.label(false, "src/m.js", 3), Label::Displaced);
}

#[test]
fn a_unit_printed_on_another_number_of_lines_is_compared_as_a_set() {
    let to = tree(
        &[(
            "src/m.js",
            "function alpha(value) {\n  // kept\n  return value + 1;\n}\n",
        )],
        r#"{"src/m.js":[[1,0,0]]}"#,
    );
    let (truth, from) = (truth(), from_tree());
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/m.js", 1), Label::Renamed);
    assert_eq!(labeller.label(true, "src/m.js", 2), Label::Reshaped);
    // The closing line is the unit's last line in both trees, and the
    // unit changed order with no other unchanged code.
    assert_eq!(labeller.label(true, "src/m.js", 4), Label::Displaced);
}

#[test]
fn an_unchanged_unit_the_other_tree_has_no_lines_for_says_so() {
    let to = tree(&[("src/m.js", "x\n")], r#"{"src/m.js":[[1]]}"#);
    let (truth, from) = (truth(), from_tree());
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(false, "src/m.js", 3), Label::NotInOtherTree);
    assert_eq!(labeller.label(true, "src/m.js", 1), Label::PipelineWritten);
}

#[test]
fn linker_text_is_matched_against_the_paired_chunks_linker_text() {
    let from = tree(
        &[(
            "src/m.js",
            "var a, b;\n(0, one.initOne)();\n(0, two.initTwo)();\nfunction alpha(x) {\n}\n",
        )],
        r#"{"src/m.js":[[1,0,null],[4,0,0]]}"#,
    );
    let to = tree(
        &[(
            "src/m.js",
            "(0, uno.initUno)();\n(0, two.initTwo)();\n(0, three.initThree)();\nvar a, b;\nfunction alpha(x) {\n}\n",
        )],
        r#"{"src/m.js":[[1,0,null],[5,0,0]]}"#,
    );
    let truth = truth();
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(false, "src/m.js", 1), Label::LinkerMoved);
    assert_eq!(labeller.label(false, "src/m.js", 2), Label::LinkerRenamed);
    assert_eq!(labeller.label(true, "src/m.js", 1), Label::LinkerRenamed);
    assert_eq!(labeller.label(true, "src/m.js", 2), Label::ImportsReordered);
    assert_eq!(
        labeller.label(false, "src/m.js", 3),
        Label::ImportsReordered
    );
    assert_eq!(labeller.label(true, "src/m.js", 3), Label::LinkerChanged);
}

#[test]
fn a_require_line_is_matched_against_the_same_files_require_lines() {
    let from = tree(
        &[(
            "src/m.js",
            "const one = require(\"./one.js\");\nconst two = require(\"./two.js\");\nconst gone = require(\"./gone.js\");\n",
        )],
        r#"{"src/m.js":[[1]]}"#,
    );
    let to = tree(
        &[(
            "src/m.js",
            "const two = require(\"./two.js\");\nconst uno = require(\"./one.js\");\nconst fresh = require(\"./fresh.js\");\n",
        )],
        r#"{"src/m.js":[[1]]}"#,
    );
    let truth = truth();
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(false, "src/m.js", 1), Label::RequireRenamed);
    assert_eq!(labeller.label(false, "src/m.js", 2), Label::RequireMoved);
    assert_eq!(labeller.label(false, "src/m.js", 3), Label::RequireEdge);
    assert_eq!(labeller.label(true, "src/m.js", 2), Label::RequireRenamed);
    assert_eq!(labeller.label(true, "src/m.js", 3), Label::RequireEdge);
}

/// A tree with one file of `calls` the linker wrote for input file 0,
/// and one file per `(path, init name, input file)`.
fn tree_of_inits(inputs: &[&str], calls: &str, inits: &[(&str, &str, u32)]) -> Tree {
    use serde_json::json;
    let mut files = BTreeMap::from([("src/m.js".to_string(), calls.as_bytes().to_vec())]);
    let mut layout = BTreeMap::from([(
        "src/m.js".to_string(),
        json!({"units": [{"at": [0, null], "linker": "init", "line": 1, "names": ["initM"]}]}),
    )]);
    for (path, name, input) in inits {
        files.insert(path.to_string(), format!("var {name};\n").into_bytes());
        let unit = json!({"at": [input, null], "linker": "init", "line": 1, "names": [name]});
        layout.insert(path.to_string(), json!({"units": [unit]}));
    }
    let layout = json!({
        "format": 1, "inputs": inputs, "priorLayout": null, "namedText": "",
        "files": layout, "priorAmbiguous": [],
    });
    Tree::from_parts(files, Some(&layout.to_string())).unwrap()
}

#[test]
fn an_init_call_is_matched_by_the_chunk_it_calls() {
    let chunk =
        |n: u32| format!("function f{n}(x){{return x+{n}}}function g{n}(y){{return y*{n}}}");
    let input = |names: [&str; 3], bodies: [u32; 3]| -> Vec<InputFile> {
        let files = names.iter().zip(bodies);
        files.map(|(n, b)| InputFile::parse(n, &chunk(b))).collect()
    };
    let truth = Truth::compare(
        input(["m.js", "one.js", "gone.js"], [1, 2, 3]),
        input(["m.js", "uno.js", "fresh.js"], [1, 2, 4]),
    );
    let from = tree_of_inits(
        &["m.js", "one.js", "gone.js"],
        "(0, one.initOne)();\n(0, gone.initGone)();\n",
        &[("src/one.js", "initOne", 1), ("src/gone.js", "initGone", 2)],
    );
    let to = tree_of_inits(
        &["m.js", "uno.js", "fresh.js"],
        "(0, fresh.initFresh)();\n(0, uno.initUno)();\n",
        &[
            ("src/uno.js", "initUno", 1),
            ("src/fresh.js", "initFresh", 2),
        ],
    );
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(false, "src/m.js", 1), Label::LinkerRenamed);
    assert_eq!(labeller.label(true, "src/m.js", 2), Label::LinkerRenamed);
    assert_eq!(labeller.label(false, "src/m.js", 2), Label::InitCallChanged);
    assert_eq!(labeller.label(true, "src/m.js", 1), Label::InitCallChanged);
}

#[test]
fn unchanged_input_at_another_indentation_was_nested_differently() {
    let to = tree(
        &[(
            "src/m.js",
            "function alpha(x) {\n    return x + 1;\n}\nfunction beta(y) {\n  return y * 3;\n}\n",
        )],
        r#"{"src/m.js":[[1,0,0],[4,0,25]]}"#,
    );
    let (truth, from) = (truth(), from_tree());
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/m.js", 2), Label::InputReindented);
    assert_eq!(labeller.label(false, "src/m.js", 3), Label::InputReindented);
}

#[test]
fn an_export_line_the_file_has_on_both_sides_only_moved() {
    let export = |name: &str| {
        format!("Object.defineProperty(module.exports, \"{name}\", {{ get: () => {name} }});\n")
    };
    let from_text = format!("{}{}", export("a"), export("b"));
    let to_text = format!("{}{}{}", export("b"), export("a"), export("c"));
    let from = tree(&[("src/m.js", &from_text)], r#"{"src/m.js":[[1]]}"#);
    let to = tree(&[("src/m.js", &to_text)], r#"{"src/m.js":[[1]]}"#);
    let truth = truth();
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/m.js", 1), Label::ExportMoved);
    assert_eq!(labeller.label(false, "src/m.js", 2), Label::ExportMoved);
    assert_eq!(labeller.label(true, "src/m.js", 3), Label::Export);
}

#[test]
fn linker_text_of_an_unpaired_file_is_new_only_when_none_of_its_code_is_paired() {
    let unit = |n: u32| format!("function f{n}(x){{return x+{n}}}");
    let file = |name: &str, units: &[u32]| {
        let text: String = units.iter().map(|n| unit(*n)).collect();
        InputFile::parse(name, &text)
    };
    let truth = Truth::compare(
        vec![file("one.js", &[1, 2, 3])],
        vec![
            file("uno.js", &[1, 2]),
            file("split.js", &[3]),
            file("fresh.js", &[4]),
        ],
    );
    let linker = |inputs: &[&str], file: u32| {
        let rows = format!(r#"{{"src/m.js":[[1,{file},null]]}}"#);
        let files = BTreeMap::from([("src/m.js".to_string(), b"var a;\n".to_vec())]);
        Tree::from_parts(
            files,
            Some(&crate::difflabel::layout_of_rows(inputs, &rows)),
        )
        .unwrap()
    };
    let inputs = ["uno.js", "split.js", "fresh.js"];
    let from = linker(&["one.js"], 0);
    let label = |file: u32| {
        let to = linker(&inputs, file);
        Labeller::new(&truth, &from, &to).label(true, "src/m.js", 1)
    };
    assert_eq!(label(1), Label::LinkerUnpaired);
    assert_eq!(label(2), Label::LinkerNewFile);
}

#[test]
fn a_line_of_the_load_order_file_is_labelled_as_load_order() {
    let to = tree(
        &[(".humanify/load-order.js", "module.exports = {};\n")],
        "{}",
    );
    let (truth, from) = (truth(), from_tree());
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(
        labeller.label(true, ".humanify/load-order.js", 1),
        Label::LoadOrder
    );
}

#[test]
fn an_entry_require_is_labelled_by_whether_the_other_tree_has_the_file() {
    let entry = |order: [&str; 2]| {
        format!(
            "// Entry\nrequire(\"./src/{}.js\");\nrequire(\"./src/{}.js\");\n",
            order[0], order[1]
        )
    };
    let (from_entry, to_entry) = (entry(["m", "old"]), entry(["new", "m"]));
    let from = tree(&[("index.js", &from_entry), ("src/m.js", "x\n")], "{}");
    let to = tree(
        &[
            ("index.js", &to_entry),
            ("src/m.js", "x\n"),
            ("src/new.js", "y\n"),
            ("vendor/_bun-modules.json", "{}\n"),
        ],
        "{}",
    );
    let truth = truth();
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "index.js", 2), Label::EntryNewFile);
    assert_eq!(labeller.label(true, "index.js", 3), Label::EntryMoved);
    assert_eq!(labeller.label(false, "index.js", 3), Label::EntryNewFile);
    assert_eq!(labeller.label(true, "index.js", 1), Label::NoOrigin);
    assert_eq!(
        labeller.label(true, "vendor/_bun-modules.json", 1),
        Label::ModuleRecord
    );
}

#[test]
fn an_unchanged_functions_closing_line_shared_with_changed_code_is_real() {
    let truth = Truth::compare(
        vec![InputFile::parse(
            "a.js",
            "function p(){q(()=>{return 1},[a]);}",
        )],
        vec![InputFile::parse(
            "a.js",
            "function p(){q(()=>{return 1},[a,b]);}",
        )],
    );
    let text = |deps: &str| {
        format!("function p() {{\n  q(() => {{\n    return 1;\n  }}, [{deps}]);\n}}\n")
    };
    let rows = r#"{"src/m.js":[[1,0,0],[2,0,15]]}"#;
    let from = tree(&[("src/m.js", &text("a"))], rows);
    let to = tree(&[("src/m.js", &text("a, b"))], rows);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/m.js", 4), Label::SharedLine);
    assert_eq!(labeller.label(false, "src/m.js", 4), Label::SharedLine);
}

#[test]
fn an_export_table_entry_is_matched_by_its_key() {
    let table =
        |entries: &str| format!("__export(ns, {{\n{entries}}});\nfunction alpha(x) {{\n}}\n");
    let rows = r#"{"src/m.js":[[1,0,null],[5,0,0]]}"#;
    let from = tree(
        &[(
            "src/m.js",
            &table("  KEPT: () => one,\n  GONE: () => gone,\n"),
        )],
        rows,
    );
    let to = tree(
        &[(
            "src/m.js",
            &table("  FRESH: () => fresh,\n  KEPT: () => uno,\n"),
        )],
        rows,
    );
    let truth = truth();
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/m.js", 2), Label::LinkerChanged);
    assert_eq!(labeller.label(true, "src/m.js", 3), Label::LinkerRenamed);
    assert_eq!(labeller.label(false, "src/m.js", 3), Label::LinkerChanged);
}

/// A tree of one file whose statements the layout names: each is
/// (input offset, first line, name).
fn named_units(text: &str, statements: &[(u32, u32, &str)]) -> Tree {
    use serde_json::json;
    let unit =
        |(at, line, name): &(u32, u32, &str)| json!({"at": [0, at], "line": line, "names": [name]});
    let units: Vec<_> = statements.iter().map(unit).collect();
    let layout = json!({
        "format": 1, "inputs": ["a.js"], "priorLayout": null, "namedText": "",
        "files": {"src/m.js": {"units": units}}, "priorAmbiguous": [],
    });
    let files = BTreeMap::from([("src/m.js".to_string(), text.as_bytes().to_vec())]);
    Tree::from_parts(files, Some(&layout.to_string())).unwrap()
}

fn named_tree(text: &str, names: [&str; 2], second_at: u32) -> Tree {
    named_units(text, &[(0, 1, names[0]), (second_at, 4, names[1])])
}

#[test]
fn a_caller_that_now_calls_a_new_function_while_the_old_one_stays_is_repointed() {
    let old = "function a(x){return x+1}function c(){return a(1)}";
    let new =
        "function a(x,y){return x+y}function w(x){return a(x,1)+a(x,2)}function c(){return w(1)}";
    let truth = Truth::compare(
        vec![InputFile::parse("a.js", old)],
        vec![InputFile::parse("a.js", new)],
    );
    let twice = "function addTwice(x) {\n  return add(x, 1) + add(x, 2);\n}\n";
    let caller = |name: &str| format!("function c() {{\n  return {name}(1);\n}}\n");
    let at = |text: &str, what: &str| text.find(what).unwrap() as u32;
    let from = named_units(
        &format!("function add(x) {{\n  return x + 1;\n}}\n{}", caller("add")),
        &[(0, 1, "add"), (at(old, "function c"), 4, "c")],
    );
    let to = named_units(
        &format!(
            "function add(x, y) {{\n  return x + y;\n}}\n{twice}{}",
            caller("addTwice")
        ),
        &[
            (0, 1, "add"),
            (at(new, "function w"), 4, "addTwice"),
            (at(new, "function c"), 7, "c"),
        ],
    );
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(false, "src/m.js", 5), Label::Repointed);
    assert_eq!(labeller.label(true, "src/m.js", 8), Label::Repointed);
}

#[test]
fn an_unchanged_line_whose_other_name_is_declared_in_changed_code_is_renamed_by_the_change() {
    let input = |n: u32| format!("function a(x){{return x+{n}}}function c(){{return a(1)}}");
    let truth = Truth::compare(
        vec![InputFile::parse("a.js", &input(1))],
        vec![InputFile::parse("a.js", &input(2))],
    );
    let text = |name: &str, n: u32, local: &str| {
        format!(
            "function {name}(x) {{\n  return x + {n};\n}}\nfunction c() {{\n  var {local} = 1;\n  return {name}(1);\n}}\n"
        )
    };
    let at = input(1).find("function c").unwrap() as u32;
    let from = named_tree(&text("add", 1, "one"), ["add", "c"], at);
    let to = named_tree(&text("addTwo", 2, "uno"), ["addTwo", "c"], at);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/m.js", 6), Label::RenamedByChange);
    assert_eq!(labeller.label(false, "src/m.js", 6), Label::RenamedByChange);
    assert_eq!(labeller.label(true, "src/m.js", 5), Label::Renamed);
}

const THREE: &str = "function a(x){return x+1}function b(y){return y*2}function c(z){return z-3}";
const THREE_SWAPPED: &str =
    "function b(y){return y*2}function a(x){return x+1}function c(z){return z-3}";
const ALPHA_BETA_GAMMA: &str = "function alpha(x) {\n  return x + 1;\n}\nfunction beta(y) {\n  return y * 2;\n}\nfunction gamma(z) {\n  return z - 3;\n}\n";
const BETA_ALPHA_GAMMA: &str = "function beta(y) {\n  return y * 2;\n}\nfunction alpha(x) {\n  return x + 1;\n}\nfunction gamma(z) {\n  return z - 3;\n}\n";

fn truth_of(from: &str, to: &str) -> Truth {
    Truth::compare(
        vec![InputFile::parse("a.js", from)],
        vec![InputFile::parse("a.js", to)],
    )
}

const FOUR_SWAPPED: &str = "function b(y){return y*2}function a(x){return x+1}function c(z){return z-3}function d(w){return w/4}";
const DELTA: &str = "function delta(w) {\n  return w / 4;\n}\n";

/// The input swapped `a` and `b` and the output followed. The pipeline
/// also printed `d` first, which the input kept last. The diff charges
/// every line of `a` and of `d`: `d` is then in no order the diff kept,
/// so it is not why `a` is charged.
#[test]
fn a_unit_the_diff_charges_whole_does_not_make_a_reordered_unit_the_pipelines() {
    let rows = |order: [u32; 4]| {
        let [first, second, third, fourth] = order;
        format!(r#"{{"src/m.js":[[1,0,{first}],[4,0,{second}],[7,0,{third}],[10,0,{fourth}]]}}"#)
    };
    let from = tree(
        &[("src/m.js", &format!("{ALPHA_BETA_GAMMA}{DELTA}"))],
        &rows([0, 25, 50, 75]),
    );
    let to = tree(
        &[("src/m.js", &format!("{DELTA}{BETA_ALPHA_GAMMA}"))],
        &rows([75, 0, 25, 50]),
    );
    let truth = truth_of(FOUR, FOUR_SWAPPED);
    let plain = Labeller::new(&truth, &from, &to);
    assert_eq!(plain.label(false, "src/m.js", 2), Label::MovedInFile);
    let lines =
        |to_side: bool, first: u32| (first..first + 3).map(move |l| (to_side, "src/m.js", l));
    let charged = lines(false, 1)
        .chain(lines(false, 10))
        .chain(lines(true, 1))
        .chain(lines(true, 7));
    let labeller = Labeller::new(&truth, &from, &to).charging(charged);
    assert_eq!(labeller.label(false, "src/m.js", 2), Label::InputReordered);
    assert_eq!(labeller.label(true, "src/m.js", 8), Label::InputReordered);
    assert_eq!(labeller.label(false, "src/m.js", 11), Label::MovedInFile);
    assert_eq!(labeller.label(true, "src/m.js", 2), Label::MovedInFile);
}

/// As above, but the diff pairs the closing line of `d` in the from tree
/// with another closing line of the to tree. No line of `d` is kept as
/// the line it is on the other side, so `d` is still in no kept order.
#[test]
fn a_line_the_diff_pairs_with_another_line_keeps_no_order_of_its_unit() {
    let rows = |order: [u32; 4]| {
        let [first, second, third, fourth] = order;
        format!(r#"{{"src/m.js":[[1,0,{first}],[4,0,{second}],[7,0,{third}],[10,0,{fourth}]]}}"#)
    };
    let from = tree(
        &[("src/m.js", &format!("{ALPHA_BETA_GAMMA}{DELTA}"))],
        &rows([0, 25, 50, 75]),
    );
    let to = tree(
        &[("src/m.js", &format!("{DELTA}{BETA_ALPHA_GAMMA}"))],
        &rows([75, 0, 25, 50]),
    );
    let truth = truth_of(FOUR, FOUR_SWAPPED);
    let of = |to_side: bool, lines: &[u32]| -> Vec<(bool, &'static str, u32)> {
        lines.iter().map(|l| (to_side, "src/m.js", *l)).collect()
    };
    // From: all of `a` and the first two lines of `d`. To: all of `d`
    // and the first two lines of `a`.
    let charged = [of(false, &[1, 2, 3, 10, 11]), of(true, &[1, 2, 3, 7, 8])].concat();
    let labeller = Labeller::new(&truth, &from, &to).charging(charged.into_iter());
    assert_eq!(labeller.label(false, "src/m.js", 2), Label::InputReordered);
    assert_eq!(labeller.label(false, "src/m.js", 11), Label::MovedInFile);
}

#[test]
fn a_unit_the_input_reordered_and_the_output_followed_is_input_reordered() {
    let rows = r#"{"src/m.js":[[1,0,0],[4,0,25],[7,0,50]]}"#;
    let from = tree(&[("src/m.js", ALPHA_BETA_GAMMA)], rows);
    let to = tree(&[("src/m.js", BETA_ALPHA_GAMMA)], rows);
    let truth = truth_of(THREE, THREE_SWAPPED);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/m.js", 2), Label::InputReordered);
    assert_eq!(labeller.label(false, "src/m.js", 5), Label::InputReordered);
    assert_eq!(labeller.label(true, "src/m.js", 5), Label::InputReordered);
}

const BETA_LONG_ALPHA_GAMMA: &str = "function beta(y) {\n  return y * 2;\n}\nfunction alpha(x) {\n  // one more line\n  return x + 1;\n}\nfunction gamma(z) {\n  return z - 3;\n}\n";

/// The to tree prints `alpha` on four lines, not three.
#[test]
fn a_reordered_unit_printed_on_another_number_of_lines_is_judged_by_the_lines_both_trees_have() {
    let from = tree(
        &[("src/m.js", ALPHA_BETA_GAMMA)],
        r#"{"src/m.js":[[1,0,0],[4,0,25],[7,0,50]]}"#,
    );
    let to = tree(
        &[("src/m.js", BETA_LONG_ALPHA_GAMMA)],
        r#"{"src/m.js":[[1,0,0],[4,0,25],[8,0,50]]}"#,
    );
    let truth = truth_of(THREE, THREE_SWAPPED);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(false, "src/m.js", 1), Label::InputReordered);
    assert_eq!(labeller.label(true, "src/m.js", 4), Label::InputReordered);
    assert_eq!(labeller.label(true, "src/m.js", 6), Label::InputReordered);
    assert_eq!(labeller.label(true, "src/m.js", 7), Label::InputReordered);
    assert_eq!(labeller.label(true, "src/m.js", 5), Label::Reshaped);
}

/// As above, but the input kept its order: the output put `alpha` after
/// `beta`.
#[test]
fn a_unit_the_output_reordered_stays_moved_in_file_on_another_number_of_lines() {
    let from = tree(
        &[("src/m.js", ALPHA_BETA_GAMMA)],
        r#"{"src/m.js":[[1,0,0],[4,0,25],[7,0,50]]}"#,
    );
    let to = tree(
        &[("src/m.js", BETA_LONG_ALPHA_GAMMA)],
        r#"{"src/m.js":[[1,0,25],[4,0,0],[8,0,50]]}"#,
    );
    let truth = truth_of(THREE, THREE);
    let labeller = Labeller::new(&truth, &from, &to);
    for line in [4, 6, 7] {
        assert_eq!(labeller.label(true, "src/m.js", line), Label::MovedInFile);
    }
    for line in [1, 2, 3] {
        assert_eq!(labeller.label(false, "src/m.js", line), Label::MovedInFile);
    }
    // `beta` has the same lines in both trees and changed order with
    // `alpha`, which the lines both trees have of it now show.
    assert_eq!(labeller.label(true, "src/m.js", 2), Label::MovedInFile);
}

/// The lines both trees have of a unit are its first lines and its last
/// lines: a line between two lines that differ pairs with none.
#[test]
fn a_line_between_two_lines_that_differ_pairs_with_no_line() {
    let from = tree(
        &[(
            "src/m.js",
            "function alpha(x) {\n  a;\n  same;\n  b;\n}\nfunction beta(y) {\n}\n",
        )],
        r#"{"src/m.js":[[1,0,0],[6,0,25]]}"#,
    );
    let to = tree(
        &[(
            "src/m.js",
            "function beta(y) {\n}\nfunction alpha(x) {\n  c;\n  same;\n  d;\n  e;\n}\n",
        )],
        r#"{"src/m.js":[[1,0,0],[3,0,25]]}"#,
    );
    let truth = truth_of(THREE, THREE_SWAPPED);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/m.js", 3), Label::InputReordered);
    assert_eq!(labeller.label(true, "src/m.js", 5), Label::MovedInFile);
    assert_eq!(labeller.label(true, "src/m.js", 8), Label::InputReordered);
}

#[test]
fn a_unit_the_output_reordered_while_the_input_kept_its_order_moved_in_file() {
    let from = tree(
        &[("src/m.js", ALPHA_BETA_GAMMA)],
        r#"{"src/m.js":[[1,0,0],[4,0,25],[7,0,50]]}"#,
    );
    let to = tree(
        &[("src/m.js", BETA_ALPHA_GAMMA)],
        r#"{"src/m.js":[[1,0,25],[4,0,0],[7,0,50]]}"#,
    );
    let truth = truth_of(THREE, THREE);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/m.js", 2), Label::MovedInFile);
    assert_eq!(labeller.label(false, "src/m.js", 2), Label::MovedInFile);
}

const FOUR: &str = "function a(x){return x+1}function b(y){return y*2}function c(z){return z-3}function d(w){return w/4}";
const ALPHA_DELTA: &str =
    "function alpha(x) {\n  return x + 1;\n}\nfunction delta(w) {\n  return w / 4;\n}\n";
const BETA: &str = "function beta(y) {\n  return y * 2;\n}\n";
const GAMMA: &str = "function gamma(z) {\n  return z - 3;\n}\n";

/// A tree of two files whose layout names each statement and lists the
/// split's modules by the names they declare. A statement:
/// `(name, first line, input byte)`.
fn tree_with_modules(
    texts: [&str; 2],
    statements: [&[(&str, u32, u32)]; 2],
    modules: [&[&str]; 2],
) -> Tree {
    use serde_json::json;
    let paths = ["src/m.js", "src/n.js"];
    let units = |of_file: &[(&str, u32, u32)]| -> Vec<serde_json::Value> {
        let unit = |(name, line, byte): &(&str, u32, u32)| json!({"at": [0, byte], "line": line, "names": [name]});
        of_file.iter().map(unit).collect()
    };
    let module = |n: usize| {
        json!({"file": paths[n], "hashes": [], "code": [], "initCode": "", "imports": [], "declared": modules[n],
            "tokens": [], "mechanicalStem": "m"})
    };
    let layout = json!({
        "format": 1, "inputs": ["a.js"], "priorLayout": null, "namedText": "",
        "files": {
            paths[0]: {"units": units(statements[0])},
            paths[1]: {"units": units(statements[1])},
        },
        "priorAmbiguous": [], "modules": [module(0), module(1)],
    });
    let files: BTreeMap<String, Vec<u8>> = paths
        .iter()
        .zip(texts)
        .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()))
        .collect();
    Tree::from_parts(files, Some(&layout.to_string())).unwrap()
}

fn from_tree_with_modules() -> Tree {
    let all = format!("{ALPHA_DELTA}{BETA}");
    tree_with_modules(
        [&all, GAMMA],
        [
            &[("alpha", 1, 0), ("delta", 4, 75), ("beta", 7, 25)],
            &[("gamma", 1, 50)],
        ],
        [&["alpha", "beta", "delta"], &["gamma"]],
    )
}

#[test]
fn a_statement_the_input_has_in_another_module_is_input_regrouped() {
    let from = from_tree_with_modules();
    let to = tree_with_modules(
        [ALPHA_DELTA, &format!("{GAMMA}{BETA}")],
        [
            &[("alpha", 1, 0), ("delta", 4, 75)],
            &[("gamma", 1, 50), ("beta", 4, 25)],
        ],
        [&["alpha", "delta"], &["gamma", "beta"]],
    );
    let truth = truth_of(FOUR, FOUR);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/n.js", 5), Label::InputRegrouped);
    assert_eq!(labeller.label(false, "src/m.js", 8), Label::InputRegrouped);
}

#[test]
fn a_statement_in_another_file_while_the_input_kept_its_module_moved_file() {
    let from = from_tree_with_modules();
    let to = tree_with_modules(
        [ALPHA_DELTA, &format!("{GAMMA}{BETA}")],
        [
            &[("alpha", 1, 0), ("delta", 4, 75)],
            &[("gamma", 1, 50), ("beta", 4, 25)],
        ],
        [&["alpha", "beta", "delta"], &["gamma"]],
    );
    let truth = truth_of(FOUR, FOUR);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/n.js", 5), Label::MovedFile);
    assert_eq!(labeller.label(false, "src/m.js", 8), Label::MovedFile);
}

const DELTA_EPSILON: &str =
    "function delta(w) {\n  return w / 4;\n}\nfunction epsilon(v) {\n  return v % 5;\n}\n";
const ALPHA_BETA: &str =
    "function alpha(x) {\n  return x + 1;\n}\nfunction beta(y) {\n  return y * 2;\n}\n";
const CHUNK_A: &str = "function a(x){return x+1}function b(y){return y*2}";
const CHUNK_B: &str = "function d(w){return w/4}function e(v){return v%5}";
const MOVER: &str = "function c(z){return z-3}";

/// Two trees with no module lists. Both print `gamma` in `src/m.js`
/// first and in `src/n.js` then; `to_chunk_b` says whether the to input
/// has its code in the second chunk, no longer in the first.
fn gamma_in_another_file(to_chunk_b: bool) -> (Truth, Tree, Tree) {
    let inputs = ["chunk-a.js", "chunk-b.js"];
    let tree_of = |m: &str, n: &str, rows: &str| {
        let files = BTreeMap::from([
            ("src/m.js".to_string(), m.as_bytes().to_vec()),
            ("src/n.js".to_string(), n.as_bytes().to_vec()),
        ]);
        Tree::from_parts(
            files,
            Some(&crate::difflabel::layout_of_rows(&inputs, rows)),
        )
        .unwrap()
    };
    let from = tree_of(
        &format!("{ALPHA_BETA}{GAMMA}"),
        DELTA_EPSILON,
        r#"{"src/m.js":[[1,0,0],[4,0,25],[7,0,50]],"src/n.js":[[1,1,0],[4,1,25]]}"#,
    );
    let gamma_row = if to_chunk_b { "[7,1,50]" } else { "[7,0,50]" };
    let to = tree_of(
        ALPHA_BETA,
        &format!("{DELTA_EPSILON}{GAMMA}"),
        &format!(r#"{{"src/m.js":[[1,0,0],[4,0,25]],"src/n.js":[[1,1,0],[4,1,25],{gamma_row}]}}"#),
    );
    let (to_a, to_b) = if to_chunk_b {
        (CHUNK_A.to_string(), format!("{CHUNK_B}{MOVER}"))
    } else {
        (format!("{CHUNK_A}{MOVER}"), CHUNK_B.to_string())
    };
    let truth = Truth::compare(
        vec![
            InputFile::parse("chunk-a.js", &format!("{CHUNK_A}{MOVER}")),
            InputFile::parse("chunk-b.js", CHUNK_B),
        ],
        vec![
            InputFile::parse("chunk-a.js", &to_a),
            InputFile::parse("chunk-b.js", &to_b),
        ],
    );
    (truth, from, to)
}

#[test]
fn a_statement_with_no_known_module_that_the_input_has_in_another_chunk_is_input_regrouped() {
    let (truth, from, to) = gamma_in_another_file(true);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/n.js", 8), Label::InputRegrouped);
    assert_eq!(labeller.label(false, "src/m.js", 8), Label::InputRegrouped);
}

#[test]
fn a_statement_with_no_known_module_that_the_input_kept_in_its_chunk_moved_file() {
    let (truth, from, to) = gamma_in_another_file(false);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/n.js", 8), Label::MovedFile);
    assert_eq!(labeller.label(false, "src/m.js", 8), Label::MovedFile);
}

const GAMMA_READS_BETA: &str = "function gamma(z) {\n  return beta(z) - 3;\n}\n";
const READER: &str = "function c(z){return b(z)-3}";

/// Two trees whose `gamma` reads `beta` of `src/m.js`. Both print it in
/// `src/m.js` first and in `src/n.js` then, where `as_printed` is its
/// text; `to_chunk_b` says whether the to input has its code in the
/// second chunk, with `b` imported.
fn reader_in_another_file(to_chunk_b: bool, as_printed: &str) -> (Truth, Tree, Tree) {
    let inputs = ["chunk-a.js", "chunk-b.js"];
    let tree_of = |m: &str, n: &str, rows: &str| {
        let files = BTreeMap::from([
            ("src/m.js".to_string(), m.as_bytes().to_vec()),
            ("src/n.js".to_string(), n.as_bytes().to_vec()),
        ]);
        Tree::from_parts(
            files,
            Some(&crate::difflabel::layout_of_rows(&inputs, rows)),
        )
        .unwrap()
    };
    let from = tree_of(
        &format!("{ALPHA_BETA}{GAMMA_READS_BETA}"),
        DELTA_EPSILON,
        r#"{"src/m.js":[[1,0,0],[4,0,25],[7,0,50]],"src/n.js":[[1,1,0],[4,1,25]]}"#,
    );
    let import = "import{b}from\"./chunk-a.js\";";
    let (to_a, to_b, row) = if to_chunk_b {
        let b = format!("{import}{CHUNK_B}{READER}");
        let at = import.len() + CHUNK_B.len();
        (format!("{CHUNK_A}export{{b}};"), b, format!("[8,1,{at}]"))
    } else {
        (
            format!("{CHUNK_A}{READER}"),
            CHUNK_B.to_string(),
            "[8,0,50]".to_string(),
        )
    };
    let shift = if to_chunk_b { import.len() } else { 0 };
    let to = tree_of(
        ALPHA_BETA,
        &format!("const m = require(\"./m.js\");\n{DELTA_EPSILON}{as_printed}"),
        &format!(
            r#"{{"src/m.js":[[1,0,0],[4,0,25]],"src/n.js":[[1],[2,1,{}],[5,1,{}],{row}]}}"#,
            shift,
            shift + 25
        ),
    );
    let truth = Truth::compare(
        vec![
            InputFile::parse("chunk-a.js", &format!("{CHUNK_A}{READER}")),
            InputFile::parse("chunk-b.js", CHUNK_B),
        ],
        vec![
            InputFile::parse("chunk-a.js", &to_a),
            InputFile::parse("chunk-b.js", &to_b),
        ],
    );
    (truth, from, to)
}

const GAMMA_THROUGH_M: &str = "function gamma(z) {\n  return (0, m.beta)(z) - 3;\n}\n";

#[test]
fn a_regrouped_statement_that_reads_its_old_file_through_an_import_name_is_input_regrouped() {
    let (truth, from, to) = reader_in_another_file(true, GAMMA_THROUGH_M);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/n.js", 8), Label::InputRegrouped);
    assert_eq!(labeller.label(true, "src/n.js", 9), Label::InputRegrouped);
    assert_eq!(labeller.label(false, "src/m.js", 8), Label::InputRegrouped);
}

#[test]
fn a_statement_the_pipeline_moved_stays_reshaped_where_it_reads_through_an_import_name() {
    let (truth, from, to) = reader_in_another_file(false, GAMMA_THROUGH_M);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/n.js", 8), Label::MovedFile);
    assert_eq!(labeller.label(true, "src/n.js", 9), Label::Reshaped);
    assert_eq!(labeller.label(false, "src/m.js", 8), Label::Reshaped);
}

#[test]
fn a_regrouped_line_with_another_name_or_other_code_stays_what_it_was() {
    let renamed = "function gamma(z) {\n  return (0, m.other)(z) - 3;\n}\n";
    let (truth, from, to) = reader_in_another_file(true, renamed);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/n.js", 9), Label::Reshaped);
    // A member of something that is no import name of the file.
    let member = "function gamma(z) {\n  return (0, q.beta)(z) - 3;\n}\n";
    let (truth, from, to) = reader_in_another_file(true, member);
    let labeller = Labeller::new(&truth, &from, &to);
    assert_eq!(labeller.label(true, "src/n.js", 9), Label::Reshaped);
}

#[test]
fn a_read_through_an_import_name_is_written_as_the_plain_name() {
    let names = BTreeSet::from(["m", "util"]);
    let plain = |text: &str| super::unqualified(text, &names);
    assert_eq!(
        plain("  return (0, m.beta)(z) - 3;"),
        "  return beta(z) - 3;"
    );
    assert_eq!(plain("  m.count = util.MAX * 2;"), "  count = MAX * 2;");
    assert_eq!(plain("  x = new m.Thing(m);"), "  x = new Thing(m);");
    // A member of something else, and a property that has an import's name.
    assert_eq!(plain("  q.m.beta(a.util.x);"), "  q.m.beta(a.util.x);");
    assert_eq!(plain("  (0, other.beta)(m);"), "  (0, other.beta)(m);");
}
