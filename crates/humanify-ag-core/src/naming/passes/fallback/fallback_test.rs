use oxc_allocator::Allocator;

use super::name_unnamed_bindings;
use crate::ingest::Ingest;
use crate::modules::soundness::collect_eval_with_taint;
use crate::naming::waves::render::render_program;
use crate::rename::eligibility::{Eligibility, NeverRename};
use crate::rename::name_profile::NameProfile;
use crate::rename::validated::RenameState;
use crate::trail::Anchor;

/// `text` with every unnamed binding given its fallback name, and what
/// the pass counted. `asked`: the sweep before got every request
/// answered.
fn named_when(text: &str, asked: bool) -> (String, super::FallbackNames) {
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    assert!(ingest.errors.is_empty(), "{:?}", ingest.errors);
    let semantic = ingest.semantic();
    let taint = collect_eval_with_taint(semantic);
    let eligible = Eligibility::new(NeverRename::UNIVERSAL);
    let mut state = RenameState::new(semantic, Anchor::Fresh, NameProfile::Bun);
    let layout = crate::toolchain::BundleLayout::SingleWrapperFunction;
    let counts = name_unnamed_bindings(semantic, &mut state, &eligible, &taint, layout, asked);
    (render_program(semantic, &state), counts)
}

fn named(text: &str) -> (String, super::FallbackNames) {
    named_when(text, true)
}

fn text_of(text: &str) -> String {
    named(text).0
}

#[test]
fn a_parameter_takes_its_place_and_a_rest_parameter_and_a_catch_parameter_their_kind() {
    let got = text_of(
        "function compute(Kq1, total, Zz2, ...Ab3) {\n  try {\n    return Kq1 + total + Zz2 + Ab3.length;\n  } catch (Qe9) {\n    return Qe9;\n  }\n}\n",
    );
    assert_eq!(
        got,
        "function compute(arg1, total, arg3, ...rest) {\n  try {\n    return arg1 + total + arg3 + rest.length;\n  } catch (error) {\n    return error;\n  }\n}\n"
    );
}

#[test]
fn a_destructured_binding_takes_its_property_key() {
    let got = text_of(
        "function open({ timeout: Kq1, retries: Zz2 = 3 }, [Ab3]) {\n  var { signal: Qe9 } = Ab3;\n  return [Kq1, Zz2, Qe9];\n}\n",
    );
    assert_eq!(
        got,
        "function open({ timeout: timeout, retries = 3 }, [arg2]) {\n  var { signal: signal } = arg2;\n  return [timeout, retries, signal];\n}\n"
    );
}

#[test]
fn a_variable_takes_its_initializers_shape() {
    let got = text_of(
        "function load(options, reader) {\n  var Kq1 = reader.readFile(options.path);\n  var Zz2 = new Map();\n  var Ab3 = options.encoding || \"utf8\";\n  var Qe9 = options;\n  var Xw4 = await_(parseText(Kq1));\n  var Lm5 = \"text\", Np6 = 4, Rs7 = [], Tu8 = {}, Vw9 = () => 1, Yz1 = /a/, Bc2 = true;\n  return [Kq1, Zz2, Ab3, Qe9, Xw4, Lm5, Np6, Rs7, Tu8, Vw9, Yz1, Bc2];\n}\n",
    );
    assert_eq!(
        got,
        "function load(options, reader) {\n  var readFileResult = reader.readFile(options.path);\n  var mapInstance = new Map();\n  var encoding = options.encoding || \"utf8\";\n  var optionsAlias = options;\n  var await_Result = await_(parseText(readFileResult));\n  var text = \"text\", number = 4, list = [], record = {}, callback = () => 1, pattern = /a/, flag = true;\n  return [readFileResult, mapInstance, encoding, optionsAlias, await_Result, text, number, list, record, callback, pattern, flag];\n}\n"
    );
}

#[test]
fn a_loop_variable_a_function_and_a_class_take_their_kind() {
    let got = text_of(
        "function walk(table) {\n  function Kq1() {}\n  for (var Zz2 in table) use(Zz2);\n  for (var Ab3 of table) use(Ab3);\n  var Qe9;\n  class Xw4 {}\n  return [Qe9, Xw4];\n}\n",
    );
    assert_eq!(
        got,
        "function walk(table) {\n  function helperFunction() {}\n  for (var key in table) use(key);\n  for (var item of table) use(item);\n  var value;\n  class LocalClass {}\n  return [value, LocalClass];\n}\n"
    );
}

#[test]
fn a_name_the_scope_cannot_take_gets_the_first_free_number() {
    // Two variables of one shape, a name another binding wears, and an
    // inner parameter whose function reads the outer parameter.
    let (got, counts) = named(
        "function compute(Kq1, list) {\n  var Zz2 = [], Ab3 = [];\n  return list.map(function (Qe9) {\n    return Qe9 + Kq1 + Zz2 + Ab3;\n  });\n}\n",
    );
    assert_eq!(
        got,
        "function compute(arg1, list) {\n  var list2 = [], list3 = [];\n  return list.map(function (arg1_2) {\n    return arg1_2 + arg1 + list2 + list3;\n  });\n}\n"
    );
    assert_eq!((counts.named, counts.refused), (4, 0));
    assert_eq!(counts.by_rule["parameter"], 2);
    assert_eq!(counts.by_rule["literal"], 2);
    assert_eq!(counts.examples[0], "Kq1 -> arg1");
}

#[test]
fn a_variable_added_elsewhere_moves_no_fallback_name() {
    let before = text_of(
        "function first(Kq1) {\n  var Zz2 = Kq1.items;\n  return Zz2;\n}\nfunction second(Ab3) {\n  return Ab3;\n}\n",
    );
    let after = text_of(
        "function extra(Lm5) {\n  var Np6 = Lm5.items;\n  return Np6;\n}\nfunction first(Qe9) {\n  var Rs7 = Qe9.items;\n  return Rs7;\n}\nfunction second(Tu8) {\n  return Tu8;\n}\n",
    );
    let tail = "function first(arg1) {\n  var items = arg1.items;\n  return items;\n}\nfunction second(arg1) {\n  return arg1;\n}\n";
    assert_eq!(before, tail);
    assert!(after.ends_with(tail), "{after}");
}

/// The lines of `text` that hold `marker`.
fn lines_with<'t>(text: &'t str, marker: &str) -> Vec<&'t str> {
    text.lines().filter(|l| l.contains(marker)).collect()
}

#[test]
fn a_top_level_name_ends_in_its_declarations_mark_and_a_new_declaration_moves_none() {
    // The minifier draws other names in the second version, and two more
    // top-level declarations stand before the old ones.
    let before = text_of(
        "var Kq1 = {};\nvar Zz2 = new Map();\nvar Ab3;\nfunction setUp() {\n  Ab3 = loadConfig(Kq1, Zz2);\n}\n",
    );
    let after = text_of(
        "var Xw4 = {\n  kind: 1\n};\nvar Lm5;\nvar Np6 = {};\nvar Rs7 = new Map();\nvar Tu8;\nfunction setUp() {\n  Tu8 = loadConfig(Np6, Rs7);\n  Lm5 = other(Xw4);\n}\n",
    );
    let record = lines_with(&before, " = {};");
    let mark = record[0]
        .strip_prefix("var record_")
        .and_then(|rest| rest.strip_suffix(" = {};"))
        .expect(&before);
    assert!(
        mark.len() == 4 && mark.bytes().all(|b| b.is_ascii_hexdigit()),
        "{mark}"
    );
    assert_eq!(lines_with(&after, " = {};"), record);
    assert_eq!(
        lines_with(&after, "new Map()"),
        lines_with(&before, "new Map()")
    );
    assert_eq!(
        lines_with(&after, "loadConfig("),
        lines_with(&before, "loadConfig(")
    );
    assert!(
        lines_with(&before, "loadConfig(")[0].starts_with("  value_"),
        "{before}"
    );
}

#[test]
fn two_top_level_declarations_of_one_shape_are_numbered() {
    let got = text_of("var Kq1 = {};\nvar Zz2 = {};\nshare(Kq1, Zz2);\n");
    let lines: Vec<&str> = got.lines().collect();
    let first = lines[0].strip_suffix(" = {};").expect(&got);
    assert_eq!(lines[1], format!("{first}2 = {{}};"));
}

#[test]
fn a_named_binding_a_held_one_and_a_frozen_one_are_left() {
    let text = "function compute(total, id) {\n  return total + id;\n}\nfunction frozen(Kq1) {\n  return eval(\"Kq1\");\n}\n";
    let (got, counts) = named(text);
    assert_eq!(got, text);
    assert_eq!(counts, super::FallbackNames::default());
}

#[test]
fn a_minified_callee_or_property_gives_no_word() {
    // `Zz2` is declared nowhere in the text.
    let got = text_of(
        "function load(reader) {\n  var Kq1 = Zz2(reader), Ab3 = reader.x;\n  return Kq1 + Ab3;\n}\n",
    );
    assert_eq!(
        got,
        "function load(reader) {\n  var result = Zz2(reader), value = reader.x;\n  return result + value;\n}\n"
    );
}

#[test]
fn nothing_is_named_by_rule_when_the_sweep_was_not_answered() {
    // The next run would carry the rule's names and the model would not
    // be asked.
    let text = "function compute(Kq1, total) {\n  var Zz2 = Kq1.items;\n  return Zz2 + total;\n}\n";
    let (got, counts) = named_when(text, false);
    assert_eq!(got, text);
    assert_eq!((counts.named, counts.not_asked), (0, 2));
}
