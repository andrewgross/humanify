use oxc_allocator::Allocator;

use super::published_names;

fn found(text: &str) -> Vec<(String, String)> {
    let allocator = Allocator::default();
    let ingest = crate::prior::parse_side(&allocator, text, "input.js").expect("parses");
    let semantic = ingest.semantic();
    published_names(semantic)
        .into_iter()
        .map(|(s, name)| (semantic.scoping().symbol_name(s).to_string(), name))
        .collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    (expected.iter())
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

const TWO: &str = "function a() {}\nclass b {}\n";

#[test]
fn an_export_table_names_its_functions() {
    let want = pairs(&[("a", "parseConfig"), ("b", "ConfigStore")]);
    for table in [
        "r(ns, { parseConfig: () => a, ConfigStore: () => b });",
        "r(ns, { parseConfig: function () { return a; }, \"ConfigStore\": () => { return b; } });",
    ] {
        assert_eq!(found(&format!("{TWO}{table}")), want, "{table}");
    }
}

#[test]
fn exports_members_name_their_functions() {
    for publish in [
        "exports.parseConfig = a;",
        "module.exports.parseConfig = a;",
        "Object.defineProperty(ns, \"parseConfig\", { enumerable: true, get: function () { return a; } });",
    ] {
        let text = format!("{TWO}{publish}");
        assert_eq!(found(&text), pairs(&[("a", "parseConfig")]), "{publish}");
    }
}

#[test]
fn a_module_factory_s_parameter_stands_for_its_exports() {
    let body = "{ function a() {} t.parseConfig = a; }";
    for text in [
        format!("var m = wrap((t, e) => {body});"),
        format!("var m = {{ 12: (e, t, n) => {body} }};"),
        format!("(function (t, e) {body});"),
    ] {
        assert_eq!(found(&text), pairs(&[("a", "parseConfig")]), "{text}");
    }
}

#[test]
fn a_member_of_any_other_object_names_nothing() {
    for text in [
        "function a() {} function f(t) { t.parseConfig = a; }",
        "function a() {} list.forEach((t) => { t.parseConfig = a; });",
        "function a() {} var t = {}; t.parseConfig = a;",
        "function a() {} use({ parseConfig: a });",
        "function a() {} use({ parseConfig: () => a, size: 3 });",
    ] {
        assert_eq!(found(text), pairs(&[]), "{text}");
    }
}

#[test]
fn a_name_that_would_not_tell_is_left() {
    for text in [
        "function a() {} exports.main = a;",
        "function a() {} exports.Ab = a;",
        "function a() {} exports.parseConfig = a; exports.readConfig = a;",
        "function a() {} function b() {} r(x, { parseConfig: () => a }); r(y, { parseConfig: () => b });",
        "var a = 3; exports.parseConfig = a;",
    ] {
        assert_eq!(found(text), pairs(&[]), "{text}");
    }
}

#[test]
fn a_function_that_wears_its_published_name_is_held() {
    use crate::rename::name_profile::NameProfile;
    use crate::rename::validated::RenameState;
    let text = "function parseConfig() {} function guess() {} exports.parseConfig = parseConfig; exports.readConfig = guess;";
    let allocator = Allocator::default();
    let ingest = crate::prior::parse_side(&allocator, text, "input.js").expect("parses");
    let semantic = ingest.semantic();
    let mut state = RenameState::new(semantic, crate::trail::Anchor::Fresh, NameProfile::Bun);
    super::hold_published(semantic, &mut state);
    let held: Vec<&str> = (semantic.scoping().symbol_ids())
        .filter_map(|s| state.view().binding_of_symbol(s))
        .filter(|&b| state.is_library_held(b))
        .map(|b| state.name_of(b))
        .collect();
    assert_eq!(held, ["parseConfig"]);
}
