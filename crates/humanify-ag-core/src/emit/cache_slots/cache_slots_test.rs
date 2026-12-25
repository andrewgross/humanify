use super::*;

/// A component as the React compiler writes it: `before` more slots come
/// first, as when an edit upstream caches one more value.
fn dialog(before: usize) -> String {
    let extra = match before {
        0 => String::new(),
        _ => "  let title;\n  if (cache[0] !== props.title) {\n    title = props.title.trim();\n    cache[0] = props.title;\n    cache[1] = title;\n  } else {\n    title = cache[1];\n  }\n".to_string(),
    };
    let n = |i: usize| i + 2 * before;
    format!(
        "function Dialog(props) {{\n  let cache = (0, memo.useMemoCache)({});\n{extra}  let close;\n  if (cache[{}] !== onDone) {{\n    close = () => onDone();\n    cache[{}] = onDone;\n    cache[{}] = close;\n  }} else {{\n    close = cache[{}];\n  }}\n  let empty;\n  if (cache[{}] === sentinel) {{\n    empty = [];\n    cache[{}] = empty;\n  }} else {{\n    empty = cache[{}];\n  }}\n  return [close, empty];\n}}\n",
        n(3),
        n(0),
        n(0),
        n(1),
        n(1),
        n(2),
        n(2),
        n(2),
    )
}

#[test]
fn a_slot_is_printed_by_the_value_it_holds() {
    let named = name_slots(&dialog(0)).expect("a component");
    assert!(
        named.contains(
            "let slot = { close_onDone: 0, close: 1, empty: 2 }, cache = (0, memo.useMemoCache)(3);"
        ),
        "{named}"
    );
    assert!(
        named.contains("if (cache[slot.close_onDone] !== onDone)"),
        "{named}"
    );
    assert!(named.contains("cache[slot.close] = close;"), "{named}");
    assert!(named.contains("empty = cache[slot.empty];"), "{named}");
}

#[test]
fn one_more_slot_above_changes_no_line_below_the_table() {
    let old = name_slots(&dialog(0)).expect("a component");
    let new = name_slots(&dialog(1)).expect("a component");
    let kept: Vec<&str> = old.lines().filter(|l| !l.contains("slot = {")).collect();
    for line in kept {
        assert!(new.lines().any(|l| l == line), "{line}\n{new}");
    }
}

#[test]
fn the_numbers_come_back_exactly_and_no_line_moves() {
    for text in [dialog(0), dialog(1)] {
        let named = name_slots(&text).expect("a component");
        assert_eq!(named.lines().count(), text.lines().count());
        assert_eq!(number_slots(&named).as_deref(), Some(text.as_str()));
    }
}

#[test]
fn two_slots_of_one_name_get_a_number() {
    let text = "function A(p) {\n  let c = m(4);\n  let x;\n  if (c[0] !== p.a || c[1] !== p[\"a\"]) {\n    x = f(p);\n    c[0] = p.a;\n    c[1] = p[\"a\"];\n    c[2] = x;\n  } else {\n    x = c[2];\n  }\n  let y;\n  if (c[3] === s) {\n    x = 1;\n    c[3] = x;\n  } else {\n    x = c[3];\n  }\n}\n";
    let named = name_slots(text).expect("a component");
    assert!(
        named.contains("{ x_p_a: 0, x_p_a_2: 1, x: 2, x_2: 3 }"),
        "{named}"
    );
    assert_eq!(number_slots(&named).as_deref(), Some(text));
}

#[test]
fn a_name_the_function_uses_is_not_taken_for_the_table() {
    let text = dialog(0).replace("return [close", "return [slot, close");
    let named = name_slots(&text).expect("a component");
    assert!(named.contains("let cacheSlot = {"), "{named}");
    assert_eq!(number_slots(&named).as_deref(), Some(text.as_str()));
}

#[test]
fn other_arrays_stay_as_they_are() {
    // One read whole, one indexed by a variable, one with no test, one
    // outside any function, and a text that does not parse.
    for text in [
        dialog(0).replace("return [close", "return [cache, close"),
        dialog(0).replace("return [close", "return [cache[props.i], close"),
        "function f() {\n  let a = g(2);\n  a[0] = 1;\n  return a[0];\n}\n".to_string(),
        "let c = m(1);\nif (c[0] !== x) {\n  c[0] = x;\n}\n".to_string(),
        "function f( {\n  a[0]\n".to_string(),
    ] {
        assert_eq!(name_slots(&text), None, "{text}");
    }
}

#[test]
fn a_file_with_no_table_of_ours_keeps_its_text() {
    for text in [
        "function f() {\n  let slot = { a: 0 };\n  return slot.a;\n}\n",
        "function f() {\n  let slot = { a: 0 }, c = g(1);\n  return c[slot.a] + slot.b;\n}\n",
        "let x = 1;\n",
    ] {
        assert_eq!(number_slots(text), None, "{text}");
    }
}

#[test]
fn a_trees_program_files_are_named_and_its_own_records_are_not() {
    let root = std::path::Path::new("/nowhere/out");
    let mut tree = crate::output_tree::disk_test::tree_on_disk(root);
    for rel in ["src/a.js", ".humanify/humanified.js", "src/a.txt"] {
        tree.put_rel(rel, dialog(0));
    }
    assert_eq!(name_tree_slots(&mut tree), 1);
    let read = |rel: &str| tree.read_text(&root.join(rel)).unwrap();
    assert_eq!(Some(read("src/a.js")), name_slots(&dialog(0)));
    assert_eq!(read(".humanify/humanified.js"), dialog(0));
    assert_eq!(read("src/a.txt"), dialog(0));
}
