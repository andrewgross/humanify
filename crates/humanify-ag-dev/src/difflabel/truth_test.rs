use super::{Standing, Truth};
use crate::difflabel::InputFile;

fn truth(from: &str, to: &str) -> Truth {
    Truth::compare(
        vec![InputFile::parse("a.js", from)],
        vec![InputFile::parse("a.js", to)],
    )
}

fn at(truth: &Truth, text: &str, needle: &str, to_side: bool) -> Standing {
    let side = if to_side { &truth.to } else { &truth.from };
    side.at("a.js", text.find(needle).unwrap() as u32)
}

#[test]
fn a_renamed_unit_is_unchanged_and_an_edited_one_is_not() {
    let from = "function a(x){return x+1}function b(y){return y*2}var t=a(1);";
    let to = "function q(x){return x+1}function r(y){return y*3}var u=q(1);function n(){}";
    let t = truth(from, to);
    let Standing::Unchanged(pair) = at(&t, from, "x+1", false) else {
        panic!("a is unchanged");
    };
    assert_eq!(at(&t, to, "x+1", true), Standing::Unchanged(pair));
    assert_eq!(at(&t, from, "y*2", false), Standing::Changed);
    assert_eq!(at(&t, to, "y*3", true), Standing::Changed);
    assert_eq!(at(&t, to, "function n", true), Standing::Changed);
    assert!(matches!(at(&t, to, "var u", true), Standing::Unchanged(p) if p != pair));
}

#[test]
fn a_text_that_occurs_twice_cannot_be_paired() {
    let from = "function a(x){return x+1}function b(x){return x+1}";
    let t = truth(from, from);
    assert_eq!(at(&t, from, "x+1", false), Standing::Duplicate);
}

#[test]
fn a_unit_that_now_reads_a_different_outside_name_is_not_unchanged() {
    let from = "function f(){return g()}function g(){return 1}function h(){return 2}";
    let to = "function f(){return h()}function g(){return 1}function h(){return 2}";
    let t = truth(from, to);
    assert_eq!(at(&t, to, "return h()", true), Standing::Duplicate);
    assert!(matches!(
        at(&t, to, "return 2", true),
        Standing::Unchanged(_)
    ));
}

#[test]
fn a_changed_unit_inside_an_unchanged_one_reads_as_the_outer_one() {
    let from = "function f(){return()=>1}";
    let t = truth(from, from);
    let outer = at(&t, from, "function", false);
    assert!(matches!(outer, Standing::Unchanged(_)));
    assert_eq!(at(&t, from, "()=>1", false), outer);
}

#[test]
fn a_byte_outside_every_unit_or_in_an_unknown_file_says_so() {
    let from = "export{};var q=1;";
    let t = truth(from, from);
    assert_eq!(t.from.at("a.js", 2), Standing::OutsideUnits);
    assert_eq!(t.from.at("b.js", 2), Standing::UnknownFile);
}

#[test]
fn an_input_file_is_paired_with_the_file_holding_most_of_its_unchanged_units() {
    let t = Truth::compare(
        vec![
            InputFile::parse(
                "chunk-a.js",
                "function a(x){return x+1}function b(y){return y*2}",
            ),
            InputFile::parse("chunk-b.js", "function c(z){return z-7}"),
        ],
        vec![
            InputFile::parse(
                "chunk-q.js",
                "function a(x){return x+1}function b(y){return y*2}",
            ),
            InputFile::parse("chunk-r.js", "function n(w){return w/9}"),
        ],
    );
    assert_eq!(t.paired_file(false, "chunk-a.js"), Some("chunk-q.js"));
    assert_eq!(t.paired_file(true, "chunk-q.js"), Some("chunk-a.js"));
    assert_eq!(t.paired_file(false, "chunk-b.js"), None);
    assert_eq!(t.paired_file(true, "chunk-r.js"), None);
    assert_eq!(t.paired_files(), [("chunk-a.js", "chunk-q.js")]);
}

#[test]
fn files_with_only_duplicated_units_pair_by_the_texts_they_share() {
    let twin = "function a(x){return x+1}";
    let t = Truth::compare(
        vec![
            InputFile::parse("chunk-a.js", &format!("{twin}function b(y){{return y*2}}")),
            InputFile::parse("chunk-b.js", twin),
        ],
        vec![
            InputFile::parse("chunk-q.js", twin),
            InputFile::parse("chunk-r.js", &format!("{twin}function b(y){{return y*2}}")),
        ],
    );
    assert_eq!(t.paired_file(false, "chunk-a.js"), Some("chunk-r.js"));
    assert_eq!(t.paired_file(false, "chunk-b.js"), Some("chunk-q.js"));
}

#[test]
fn files_that_only_re_export_pair_by_their_export_names() {
    let t = Truth::compare(
        vec![
            InputFile::parse(
                "chunk-a.js",
                "import{x,y}from\"./k.js\";export{x as ONE,y as TWO};",
            ),
            InputFile::parse("chunk-b.js", "import{z}from\"./k.js\";export{z as THREE};"),
        ],
        vec![
            InputFile::parse("chunk-q.js", "import{p}from\"./m.js\";export{p as THREE};"),
            InputFile::parse(
                "chunk-r.js",
                "import{q,r}from\"./m.js\";export{q as ONE,r as TWO};",
            ),
        ],
    );
    assert_eq!(t.paired_file(false, "chunk-a.js"), Some("chunk-r.js"));
    assert_eq!(t.paired_file(false, "chunk-b.js"), Some("chunk-q.js"));
}

const TWICE: &str =
    "var s=1;function a(x){return x+1}var m=s+2;function b(x){return x+1}var e=m*3;";

#[test]
fn a_repeated_text_between_the_same_unchanged_neighbours_is_paired() {
    let t = truth(TWICE, TWICE);
    let Standing::Unchanged(first) = at(&t, TWICE, "function a", false) else {
        panic!("a is unchanged");
    };
    assert_eq!(
        at(&t, TWICE, "function a", true),
        Standing::Unchanged(first)
    );
    assert!(matches!(
        at(&t, TWICE, "function b", true),
        Standing::Unchanged(second) if second != first
    ));
}

#[test]
fn a_copy_added_to_a_repeated_text_whose_copies_are_all_paired_is_changed() {
    let to = format!("{TWICE}var z=e-4;function c(x){{return x+1}}");
    let t = truth(TWICE, &to);
    assert!(matches!(
        at(&t, &to, "function b", true),
        Standing::Unchanged(_)
    ));
    assert_eq!(at(&t, &to, "function c", true), Standing::Changed);
}

#[test]
fn a_repeated_text_inside_a_changed_unit_reads_as_the_changed_unit() {
    let from = "function f(){a(()=>{return});return 1}function h(){b(()=>{return});return 2}";
    let to = "function f(){a(()=>{return});return 5}function h(){b(()=>{return});return 6}";
    let t = truth(from, to);
    assert_eq!(at(&t, to, "()=>{return}", true), Standing::Changed);
    assert_eq!(at(&t, from, "()=>{return}", false), Standing::Changed);
}

const READER: &str = "function f(){return g()+1}";
const READ: &str = "function g(){return 7}function k(y){return y*2}";

/// The reader's standing on both sides when the to version has it in a
/// chunk of its own, importing `imported` from the chunk it was in.
fn moved_reader(imported: &str) -> (Standing, Standing) {
    let from = format!("{READER}{READ}");
    let to_a = format!("{READ}export{{g as G,k as K}};");
    let to_b = format!(
        "import{{{imported} as h}}from\"/$bunfs/root/chunk-a.js\";function f(){{return h()+1}}"
    );
    let t = Truth::compare(
        vec![InputFile::parse("chunk-a.js", &from)],
        vec![
            InputFile::parse("chunk-a.js", &to_a),
            InputFile::parse("chunk-b.js", &to_b),
        ],
    );
    let was = t.from.at("chunk-a.js", 0);
    (
        was,
        t.to.at("chunk-b.js", to_b.find("function f").unwrap() as u32),
    )
}

#[test]
fn a_unit_moved_to_another_file_that_imports_the_name_it_read_is_unchanged() {
    let (was, is) = moved_reader("G");
    assert!(matches!(was, Standing::Unchanged(_)), "{was:?}");
    assert_eq!(was, is);
}

#[test]
fn a_unit_moved_to_another_file_that_imports_another_name_is_not_unchanged() {
    assert_eq!(
        moved_reader("K"),
        (Standing::Duplicate, Standing::Duplicate)
    );
}

#[test]
fn a_unit_whose_import_now_names_other_code_is_not_unchanged() {
    let exporter = format!("{READ}export{{g as G,k as K}};");
    let reader = |imported: &str| {
        format!("import{{{imported} as h}}from\"./chunk-a.js\";function f(){{return h()+1}}")
    };
    let files = |imported: &str| {
        vec![
            InputFile::parse("chunk-a.js", &exporter),
            InputFile::parse("chunk-b.js", &reader(imported)),
        ]
    };
    let at = reader("G").find("function f").unwrap() as u32;
    let same = Truth::compare(files("G"), files("G"));
    assert!(matches!(
        same.to.at("chunk-b.js", at),
        Standing::Unchanged(_)
    ));
    let other = Truth::compare(files("G"), files("K"));
    assert_eq!(other.to.at("chunk-b.js", at), Standing::Duplicate);
}

#[test]
fn an_import_from_a_file_that_is_not_an_input_stays_a_name_of_its_own_file() {
    let text = "import{x}from\"node:fs\";function f(){return x()+1}";
    let t = truth(text, text);
    assert!(matches!(
        at(&t, text, "function f", true),
        Standing::Unchanged(_)
    ));
}

/// Three units, each `function fN(x){return x+N}`.
fn file_of(name: &str, units: &[u32]) -> InputFile {
    let unit = |n: &u32| format!("function f{n}(x){{return x+{n}}}");
    InputFile::parse(name, &units.iter().map(unit).collect::<String>())
}

fn pair_at(truth: &Truth, file: &str, byte: u32) -> u32 {
    match truth.from.at(file, byte) {
        Standing::Unchanged(pair) => pair,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_unit_whose_file_is_paired_with_another_file_than_it_is_now_in_changed_chunk() {
    let t = Truth::compare(
        vec![
            file_of("chunk-a.js", &[1, 2, 3]),
            file_of("chunk-b.js", &[4, 5]),
        ],
        vec![
            file_of("chunk-a.js", &[1, 2]),
            file_of("chunk-b.js", &[4, 5, 3]),
        ],
    );
    let third = "function f1(x){return x+1}function f2(x){return x+2}".len() as u32;
    assert!(t.changed_chunk(pair_at(&t, "chunk-a.js", third)));
    assert!(!t.changed_chunk(pair_at(&t, "chunk-a.js", 0)));
    assert!(!t.changed_chunk(pair_at(&t, "chunk-b.js", 0)));
}

#[test]
fn a_unit_whose_files_are_both_unpaired_is_not_known_to_have_changed_chunk() {
    let t = Truth::compare(
        vec![file_of("chunk-a.js", &[1, 2])],
        vec![file_of("chunk-q.js", &[1]), file_of("chunk-r.js", &[2])],
    );
    assert_eq!(t.paired_files(), []);
    assert!(!t.changed_chunk(pair_at(&t, "chunk-a.js", 0)));
}
