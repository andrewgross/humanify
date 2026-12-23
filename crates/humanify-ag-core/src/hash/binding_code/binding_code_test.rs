use super::binding_code;
use crate::twins::statement_inventory_with_values;

/// The keys of every statement of `code`, in order.
fn keys(code: &str) -> Vec<String> {
    let (_, values) = statement_inventory_with_values(
        code,
        "fresh",
        None,
        crate::toolchain::BundleLayout::SingleWrapperFunction,
    )
    .expect("inventory");
    values.iter().flat_map(binding_code).collect()
}

#[test]
fn a_class_is_the_same_class_declared_or_assigned() {
    let body = "extends Error { constructor(e) { super(e); this.name = \"AgentTypeError\"; } }";
    let declared = keys(&format!("class yw {body}"));
    assert_eq!(declared.len(), 1);
    assert_eq!(declared, keys(&format!("a0 = class a0 {body};")));
    assert_eq!(declared, keys(&format!("var a0 = class {body};")));
    assert_ne!(declared, keys("class yw extends Error {}"));
    assert_ne!(
        keys("class a extends Error {}"),
        keys("class a {}"),
        "what it extends is part of the class"
    );
}

#[test]
fn a_value_is_the_same_value_in_place_or_assigned_later() {
    let later =
        keys("var limit = 2000, schema, tool; schema = lazy(() => pe(\"a\")), tool = make(1);");
    let in_place = keys("var limit = 2000; var schema = lazy(() => pe(\"a\")), tool = make(1);");
    assert_eq!(later.len(), 3);
    assert_eq!(later, in_place);
}

#[test]
fn names_without_a_value_and_start_up_calls_hold_nothing() {
    assert!(keys("var a, b, c;").is_empty());
    assert!(keys("start();").is_empty());
    assert_eq!(keys("start(), a = 1;"), keys("var a = 1;"));
}

#[test]
fn a_target_that_is_no_plain_name_is_part_of_the_code() {
    assert_ne!(keys("exports.a = 1;"), keys("var a = 1;"));
    assert_ne!(keys("var { a } = load(1);"), keys("var a = load(1);"));
}
