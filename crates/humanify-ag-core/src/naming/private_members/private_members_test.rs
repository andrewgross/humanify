//! The private-member namer: every minted `#name` gets a name derived from
//! what the class itself says about the member, so the same class names
//! its members the same way in every release however the minifier
//! re-lettered them.

use oxc_allocator::Allocator;

use super::{
    PriorSpelling, PrivateNameCounts, name_known_private_members, number_unnamed_private_members,
};
use crate::rename::name_profile::NameProfile;
use crate::rename::validated::RenameState;
use crate::twins::gates::PrivateRenameSet;

/// The text after the pass named its private members.
fn named(
    text: &str,
    twins: &[PrivateRenameSet],
    spellings: &[PriorSpelling],
    profile: NameProfile,
) -> (String, PrivateNameCounts) {
    let allocator = Allocator::default();
    let ingest = crate::prior::parse_side(&allocator, text, "input.js").expect("parses");
    let semantic = ingest.semantic();
    let mut state = RenameState::new(semantic, crate::trail::Anchor::Fresh, profile);
    let mut counts = name_known_private_members(semantic, &mut state, twins, spellings);
    let (numbered, refused) = number_unnamed_private_members(semantic, &mut state);
    counts.numbered = numbered;
    counts.refused += refused;
    assert_eq!(counts.refused, 0, "a decided name was refused");
    let out = crate::naming::waves::render::render_program_with(semantic, &state, &[]);
    (out, counts)
}

fn run_with(
    text: &str,
    twins: &[PrivateRenameSet],
    profile: NameProfile,
) -> (String, PrivateNameCounts) {
    named(text, twins, &[], profile)
}

fn run(text: &str) -> String {
    run_with(text, &[], NameProfile::Bun).0
}

#[test]
fn a_getter_names_the_field_it_returns() {
    let out = run("class A {\n  #a = 0;\n  get size() {\n    return this.#a;\n  }\n}\n");
    assert_eq!(
        out,
        "class A {\n  #size = 0;\n  get size() {\n    return this.#size;\n  }\n}\n"
    );
}

#[test]
fn a_setter_names_the_field_it_writes() {
    let out = run("class A {\n  #a;\n  set limit(v) {\n    this.#a = v;\n  }\n}\n");
    assert!(
        out.contains("#limit;") && out.contains("this.#limit = v"),
        "{out}"
    );
}

#[test]
fn an_object_key_names_the_member_it_reads() {
    let out = run("class A {\n  #b;\n  dump(c) {\n    return { keyMap: c.#b };\n  }\n}\n");
    assert!(
        out.contains("#keyMap;") && out.contains("keyMap: c.#keyMap"),
        "{out}"
    );
}

#[test]
fn an_options_read_names_the_field_it_fills() {
    let out = run("class A {\n  #c;\n  constructor(o) {\n    this.#c = o.timeout ?? 5;\n  }\n}\n");
    assert!(
        out.contains("#timeout;") && out.contains("this.#timeout = o.timeout"),
        "{out}"
    );
}

#[test]
fn a_global_constructor_names_the_field_it_builds() {
    let out = run("class A {\n  #d = new Map();\n  #e = new AbortController();\n}\n");
    assert!(out.contains("#map = new Map()"), "{out}");
    assert!(
        out.contains("#abortController = new AbortController()"),
        "{out}"
    );
}

#[test]
fn a_local_constructor_is_not_a_name_source() {
    // A local class's name is the model's answer (it can change between
    // releases); only a global's spelling is fixed.
    let out = run("class Box {}\nclass A {\n  #d = new Box();\n}\n");
    assert!(out.contains("#field1 = new Box()"), "{out}");
}

#[test]
fn members_without_a_source_are_numbered_by_kind_in_declaration_order() {
    let out = run(
        "class A {\n  #a;\n  #b;\n  #c() {\n    return this.#a + this.#b;\n  }\n  get #d() {\n    return 1;\n  }\n}\n",
    );
    assert!(out.contains("#field1;\n  #field2;"), "{out}");
    assert!(out.contains("#method1()"), "{out}");
    assert!(out.contains("this.#field1 + this.#field2"), "{out}");
    assert!(out.contains("get #accessor1()"), "{out}");
}

#[test]
fn the_same_class_re_lettered_gets_the_same_names() {
    // Two builds of one class: the minifier swapped every letter.
    let one = "class A {\n  #a = new Set();\n  #b;\n  #c;\n  get size() {\n    return this.#b;\n  }\n  #d() {\n    this.#c = this.#a;\n  }\n}\n";
    let two = "class A {\n  #t = new Set();\n  #e;\n  #a;\n  get size() {\n    return this.#e;\n  }\n  #n() {\n    this.#a = this.#t;\n  }\n}\n";
    assert_eq!(run(one), run(two));
}

#[test]
fn descriptive_names_are_kept_and_never_reused() {
    let out =
        run("class A {\n  #size = 0;\n  #a = 1;\n  get size() {\n    return this.#a;\n  }\n}\n");
    assert!(out.contains("#size = 0;\n  #size2 = 1;"), "{out}");
    assert!(out.contains("return this.#size2;"), "{out}");
}

#[test]
fn two_members_deriving_one_word_are_told_apart() {
    let out = run("class A {\n  #a = new Map();\n  #b = new Map();\n}\n");
    assert!(
        out.contains("#map = new Map();\n  #map2 = new Map();"),
        "{out}"
    );
}

#[test]
fn a_getter_setter_pair_shares_its_name() {
    let out = run(
        "class A {\n  get #a() {\n    return 1;\n  }\n  set #a(v) {}\n  go() {\n    this.#a = this.#a;\n  }\n}\n",
    );
    assert!(
        out.contains("get #accessor1()") && out.contains("set #accessor1(v)"),
        "{out}"
    );
    assert!(out.contains("this.#accessor1 = this.#accessor1"), "{out}");
}

#[test]
fn private_in_checks_are_renamed() {
    let out = run("class A {\n  #a;\n  static is(o) {\n    return #a in o;\n  }\n}\n");
    assert!(out.contains("return #field1 in o;"), "{out}");
}

#[test]
fn constructor_is_never_a_private_name() {
    let out = run("class A {\n  #a;\n  d() {\n    return { constructor: this.#a };\n  }\n}\n");
    assert!(out.contains("#field1;"), "{out}");
}

#[test]
fn a_minted_word_is_not_a_name_source() {
    let out = run("class A {\n  #a;\n  d() {\n    return { q: this.#a };\n  }\n}\n");
    assert!(out.contains("#field1;"), "{out}");
}

#[test]
fn an_inner_class_never_captures_an_outer_member() {
    // The inner class reads the OUTER `#a` and declares its own `#b`; the
    // inner member must not take the name the outer one got.
    let text = "class Outer {\n  #a = new Map();\n  make() {\n    const self = this;\n    return class Inner {\n      #b = new Map();\n      get() {\n        return self.#a;\n      }\n    };\n  }\n}\n";
    let out = run(text);
    assert!(out.contains("#map = new Map();\n  make()"), "{out}");
    assert!(out.contains("#map2 = new Map();"), "{out}");
    assert!(out.contains("return self.#map;"), "{out}");
}

#[test]
fn an_outer_member_never_takes_a_kept_inner_name() {
    let text = "class Outer {\n  #a = new Map();\n  make() {\n    const self = this;\n    return class Inner {\n      #map = 1;\n      get() {\n        return self.#a;\n      }\n    };\n  }\n}\n";
    let out = run(text);
    assert!(out.contains("#map2 = new Map();"), "{out}");
    assert!(out.contains("return self.#map2;"), "{out}");
    assert!(out.contains("#map = 1;"), "{out}");
}

#[test]
fn a_twin_carried_name_is_kept() {
    let text = "class A {\n  #a = new Map();\n  #b;\n}\n";
    let allocator = Allocator::default();
    let ingest = crate::prior::parse_side(&allocator, text, "input.js").expect("parses");
    let start = text.find("#b").unwrap() as u32;
    let twins = vec![PrivateRenameSet {
        old_name: "b".into(),
        new_name: "registryCache".into(),
        node_spans: vec![oxc_span::Span::new(start, start + 2)],
    }];
    drop(ingest);
    let (out, counts) = named(text, &twins, &[], NameProfile::Bun);
    assert!(
        out.contains("#map = new Map();\n  #registryCache;"),
        "{out}"
    );
    assert_eq!(counts.derived + counts.numbered, 1);
}

#[test]
fn a_declared_unminified_input_keeps_every_name() {
    let text = "class A {\n  #a = new Map();\n}\n";
    let (out, counts) = run_with(text, &[], NameProfile::NotMinified);
    assert_eq!(out, text);
    assert_eq!((counts.members, counts.kept), (1, 1));
}

#[test]
fn counts_say_how_each_member_was_named() {
    let text = "class A {\n  #a = new Map();\n  #b;\n  #size;\n}\n";
    let (_, counts) = run_with(text, &[], NameProfile::Bun);
    assert_eq!(
        counts,
        PrivateNameCounts {
            members: 3,
            kept: 1,
            derived: 1,
            numbered: 1,
            asked: 0,
            carried: 0,
            refused: 0,
        }
    );
}

#[test]
fn a_method_that_only_returns_a_field_names_it() {
    let out =
        run("class A {\n  #a = 0;\n  #b = 1;\n  toolsMachine() {\n    return this.#b;\n  }\n}\n");
    assert!(
        out.contains("#field1 = 0;") && out.contains("#toolsMachine = 1;"),
        "{out}"
    );
    assert!(out.contains("return this.#toolsMachine;"), "{out}");
}

#[test]
fn a_method_with_a_parameter_names_no_field() {
    let out = run("class A {\n  #a = 0;\n  pick(key) {\n    return this.#a;\n  }\n}\n");
    assert!(out.contains("#field1 = 0;"), "{out}");
}

#[test]
fn an_accessor_wins_over_a_method() {
    let text = "class A {\n  #a = 0;\n  peek() {\n    return this.#a;\n  }\n  get size() {\n    return this.#a;\n  }\n}\n";
    assert!(run(text).contains("#size = 0;"), "{}", run(text));
}

/// The text named with previous spellings at the nth occurrence of each
/// given `#name`.
fn run_carrying(text: &str, said: &[(&str, usize, &str)]) -> (String, PrivateNameCounts) {
    let allocator = Allocator::default();
    let ingest = crate::prior::parse_side(&allocator, text, "input.js").expect("parses");
    let spellings: Vec<PriorSpelling> = said
        .iter()
        .map(|(token, nth, name)| {
            let start = text.match_indices(token).nth(*nth).expect("occurs").0 as u32;
            PriorSpelling {
                span: oxc_span::Span::new(start, start + token.len() as u32),
                name: (*name).to_string(),
            }
        })
        .collect();
    drop(ingest);
    named(text, &[], &spellings, NameProfile::Bun)
}

const SHIFTED: &str = "class A {\n  #a = 0;\n  #b = null;\n  #c = null;\n  clear() {\n    this.#c = null;\n  }\n  drop() {\n    this.#c = null;\n  }\n}\n";

#[test]
fn a_numbered_member_keeps_its_previous_number_when_a_field_is_added_above_it() {
    let (out, counts) = run_carrying(SHIFTED, &[("#c", 1, "field2"), ("#c", 2, "field2")]);
    assert!(
        out.contains("#field1 = 0;\n  #field3 = null;\n  #field2 = null;"),
        "{out}"
    );
    assert!(!out.contains("#c"), "{out}");
    assert_eq!(counts.carried, 1);
}

#[test]
fn a_member_whose_uses_had_two_previous_spellings_is_named_as_before() {
    let (out, counts) = run_carrying(SHIFTED, &[("#c", 1, "field2"), ("#c", 2, "field9")]);
    assert!(out.contains("#field3 = null;\n  clear"), "{out}");
    assert_eq!(counts.carried, 0);
}

#[test]
fn two_members_with_one_previous_spelling_are_named_as_before() {
    let text =
        "class A {\n  #a = 0;\n  #b = 1;\n  x() {\n    this.#a = 2;\n    this.#b = 3;\n  }\n}\n";
    let (out, counts) = run_carrying(text, &[("#a", 1, "field7"), ("#b", 1, "field7")]);
    assert!(out.contains("#field1 = 0;\n  #field2 = 1;"), "{out}");
    assert_eq!(counts.carried, 0);
}

#[test]
fn a_previous_spelling_an_enclosing_class_uses_is_not_taken() {
    let text = "class A {\n  #size = 0;\n  make() {\n    return class {\n      #a = 1;\n      x() {\n        this.#a = 2;\n      }\n    };\n  }\n}\n";
    let (out, counts) = run_carrying(text, &[("#a", 1, "size")]);
    assert!(out.contains("#field1 = 1;"), "{out}");
    assert_eq!(counts.carried, 0);
}

#[test]
fn a_previous_name_that_is_also_a_global_is_carried() {
    let text = "class A {\n  #a = make();\n  x() {\n    return this.#a.encode();\n  }\n}\n";
    let (out, counts) = run_carrying(text, &[("#a", 1, "crypto")]);
    assert!(out.contains("#crypto = make();"), "{out}");
    assert_eq!(counts.carried, 1);
}

#[test]
fn a_word_that_is_also_a_global_names_the_member_it_reads() {
    let out = run("class A {\n  #a;\n  d() {\n    return { crypto: this.#a };\n  }\n}\n");
    assert!(out.contains("#crypto;"), "{out}");
}
