use super::{Evidence, Short, name_unbound};
use crate::rename::name_profile::NameProfile;

fn run(text: &str) -> (String, super::UnboundReport) {
    name_unbound(text, NameProfile::Bun)
}

#[test]
fn the_free_module_idiom_gets_a_fixed_name() {
    let a = "var init = () => {\n  mod = root && typeof R4_ == \"object\" && R4_ && !R4_.nodeType && R4_;\n};\nvar mod, root;\n";
    let b = a.replace("R4_", "tun");
    let (out_a, report) = run(a);
    let (out_b, _) = run(&b);
    assert!(
        out_a.contains(
            "typeof unbound1 == \"object\" && unbound1 && !unbound1.nodeType && unbound1;"
        )
    );
    assert_eq!(out_a, out_b);
    assert_eq!(report.renamed.len(), 1);
    let r = &report.renamed[0];
    assert_eq!(
        (r.from.as_str(), r.to.as_str(), r.references),
        ("R4_", "unbound1", 4)
    );
    assert_eq!(r.evidence, Evidence::FreeModuleIdiom);
    assert!(report.left.is_empty());
}

#[test]
fn the_idiom_is_enough_for_a_name_that_is_also_a_library_global() {
    let (out, report) = run("x = typeof _ == \"object\" && _ && !_.nodeType && _;\nvar x;\n");
    assert!(out.contains("typeof unbound1 =="));
    assert_eq!(report.renamed[0].evidence, Evidence::FreeModuleIdiom);
}

#[test]
fn unreachable_code_is_kept_and_renamed_writes_included() {
    let text = "function f(a) {\n  return a;\n  function g(b) {\n    if (O && O.n > 0) {\n      K.push(b);\n    }\n    O = null;\n  }\n}\n";
    let (out, report) = run(text);
    assert_eq!(
        out,
        "function f(a) {\n  return a;\n  function g(b) {\n    if (unbound1 && unbound1.n > 0) {\n      unbound2.push(b);\n    }\n    unbound1 = null;\n  }\n}\n"
    );
    assert_eq!(report.renamed.len(), 2);
    assert!(
        report
            .renamed
            .iter()
            .all(|r| r.evidence == Evidence::Unreachable)
    );
}

#[test]
fn a_function_declared_after_a_return_and_called_before_it_is_live() {
    let text = "function f(a) {\n  g(a);\n  return a;\n  function g(b) {\n    K.push(b);\n  }\n}\n";
    let (out, report) = run(text);
    assert_eq!(out, text);
    assert_eq!(report.left.len(), 1);
    assert_eq!(
        (report.left[0].name.as_str(), report.left[0].why),
        ("K", Short::UnguardedUse)
    );
}

#[test]
fn numbers_restart_in_each_function_and_two_names_stay_two() {
    let text = "function f() {\n  return typeof Aa1 == \"object\" && Aa1;\n}\nfunction g() {\n  return typeof Bb2 == \"object\" && Bb2 ? typeof Cc3 == \"object\" && Cc3 : null;\n}\n";
    let (out, report) = run(text);
    assert!(out.contains("typeof unbound1 == \"object\" && unbound1;\n}\nfunction g"));
    assert!(out.contains("typeof unbound1 == \"object\" && unbound1 ? typeof unbound2 == \"object\" && unbound2 : null"));
    assert!(
        report
            .renamed
            .iter()
            .all(|r| r.evidence == Evidence::TypeofGuarded)
    );
}

#[test]
fn a_name_used_in_a_nested_function_never_shares_a_number_with_an_outer_one() {
    let text = "function f() {\n  var h = () => typeof Bb2 == \"object\" && Bb2;\n  return typeof Aa1 == \"object\" && (() => typeof Aa1);\n}\n";
    let (out, _) = run(text);
    assert!(
        out.contains("typeof unbound1 == \"object\" && unbound1;"),
        "{out}"
    );
    assert!(
        out.contains("typeof unbound2 == \"object\" && (() => typeof unbound2)"),
        "{out}"
    );
}

#[test]
fn a_chosen_name_avoids_every_name_the_program_already_has() {
    let text = "var unbound1;\nx = typeof Q1_ == \"object\" && Q1_ && unbound2;\nvar x;\n";
    let (out, report) = run(text);
    assert!(out.contains("typeof unbound3 == \"object\" && unbound3 && unbound2"));
    assert_eq!(report.renamed[0].to, "unbound3");
}

#[test]
fn real_globals_and_long_names_are_not_touched_or_counted() {
    let text = "x = typeof URL == \"function\" && URL;\ny = typeof jQuery == \"function\" && jQuery;\nz = typeof Bun == \"object\" && Bun;\nvar x, y, z;\n";
    let (out, report) = run(text);
    assert_eq!(out, text);
    assert!(report.renamed.is_empty() && report.left.is_empty());
}

#[test]
fn a_short_name_with_a_bare_use_is_left_and_counted() {
    let text = "x = Kq1.y;\nvar x;\n";
    let (out, report) = run(text);
    assert_eq!(out, text);
    assert_eq!(report.left.len(), 1);
    assert_eq!(report.left[0].why, Short::UnguardedUse);
    assert_eq!(report.left[0].references, 1);
}

#[test]
fn a_reachable_write_is_left_even_under_a_typeof_guard() {
    let text = "typeof Kq1 == \"undefined\" && (Kq1 = 1);\n";
    let (out, report) = run(text);
    assert_eq!(out, text);
    assert_eq!(report.left[0].why, Short::LiveWrite);
}

#[test]
fn a_typeof_guard_alone_does_not_rename_a_library_global_name() {
    let text = "x = typeof $ != \"undefined\" && $.fn;\nvar x;\n";
    let (out, report) = run(text);
    assert_eq!(out, text);
    assert_eq!(report.left[0].why, Short::LibraryGlobalName);
}

#[test]
fn a_shorthand_property_keeps_its_key() {
    let text = "function f() {\n  return 1;\n  var o = {\n    Kq1\n  };\n}\n";
    let (out, _) = run(text);
    assert!(out.contains("Kq1: unbound1"), "{out}");
}

#[test]
fn a_bound_name_is_never_a_candidate() {
    let text = "function f(Kq1) {\n  return typeof Kq1 == \"object\" && Kq1;\n}\n";
    let (out, report) = run(text);
    assert_eq!(out, text);
    assert!(report.renamed.is_empty() && report.left.is_empty());
}

#[test]
fn an_unminified_input_is_left_alone() {
    let text = "x = typeof Kq1 == \"object\" && Kq1;\nvar x;\n";
    let (out, report) = name_unbound(text, NameProfile::NotMinified);
    assert_eq!(out, text);
    assert!(report.renamed.is_empty() && report.left.is_empty());
}

#[test]
fn the_report_serializes_every_rename_with_its_reason() {
    let (_, report) =
        run("x = typeof R4_ == \"object\" && R4_ && !R4_.nodeType && R4_;\ny = Kq1;\nvar x, y;\n");
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["renamed"][0]["from"], "R4_");
    assert_eq!(json["renamed"][0]["to"], "unbound1");
    assert_eq!(json["renamed"][0]["evidence"], "free-module-idiom");
    assert_eq!(json["left"][0]["why"], "unguarded-use");
}

#[test]
fn a_typeof_test_outside_a_closure_does_not_guard_a_use_inside_it() {
    let text = "x = typeof Kq1 == \"object\" && (() => Kq1);\nvar x;\n";
    let (out, report) = run(text);
    assert_eq!(out, text);
    assert_eq!(report.left[0].why, Short::UnguardedUse);
}

#[test]
fn statement_and_function_starts_move_with_the_text() {
    let code = "function f(){return 1;O=null;K()}function g(){}";
    let mut formatted =
        crate::format::format_file_with_origins(code, &Default::default(), &[]).unwrap();
    let before = formatted.clone();
    let report = super::name_unbound_in(&mut formatted, NameProfile::Bun);
    assert_eq!(report.renamed.len(), 2);
    assert!(formatted.text.contains("unbound1 = null;\n  unbound2();"));
    let starts = |f: &crate::format::Formatted| -> Vec<String> {
        f.statement_origins
            .iter()
            .map(|(start, _)| {
                f.text[*start as usize..]
                    .lines()
                    .next()
                    .unwrap_or("")
                    .replace("unbound1", "O")
                    .replace("unbound2", "K")
            })
            .collect()
    };
    assert_eq!(starts(&formatted), starts(&before));
    let g = formatted.function_origins.last().unwrap().0 as usize;
    assert!(formatted.text[g..].starts_with("function g()"));
}

#[test]
fn an_inner_function_is_numbered_before_the_code_around_it() {
    let text = "x = typeof Aa1 == \"object\" && Aa1;\nfunction f() {\n  return typeof Bb2 == \"object\" && Bb2;\n}\nvar x;\n";
    let (out, report) = run(text);
    assert!(
        out.starts_with("x = typeof unbound2 == \"object\" && unbound2;"),
        "{out}"
    );
    assert!(
        out.contains("return typeof unbound1 == \"object\" && unbound1;"),
        "{out}"
    );
    assert_eq!(report.renamed[0].from, "Aa1");
}
