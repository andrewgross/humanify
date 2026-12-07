//! Unit tests of the code-window selection, one fixture per rule.

use super::*;

fn make_lines(n: usize) -> String {
    (1..=n)
        .map(|i| format!("  line({i});"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn sel(code: &str) -> FunctionCodeSelection<'_> {
    FunctionCodeSelection {
        code,
        fn_start_line: None,
        fn_end_line: None,
        anchor_start_lines: None,
        identifier_names: None,
        max_lines: MAX_CODE_LINES,
    }
}

fn line_count(s: &str) -> usize {
    s.split('\n').count()
}

#[test]
fn returns_code_unchanged_at_or_under_the_cap() {
    let code = make_lines(MAX_CODE_LINES);
    assert_eq!(select_function_code(&sel(&code)), code);
}

#[test]
fn falls_back_to_flat_truncation_when_locs_are_missing() {
    let code = make_lines(600);
    let r = select_function_code(&sel(&code));
    assert_eq!(line_count(&r), MAX_CODE_LINES + 2);
    assert!(r.contains("[truncated]"));
    assert!(r.contains("line(500);"));
    assert!(!r.contains("line(501);"));
}

#[test]
fn falls_back_when_loc_span_disagrees_with_line_count() {
    let code = make_lines(600);
    let anchors = [Some(630)];
    let r = select_function_code(&FunctionCodeSelection {
        fn_start_line: Some(100),
        fn_end_line: Some(650),
        anchor_start_lines: Some(&anchors),
        ..sel(&code)
    });
    assert!(r.contains("[truncated]"));
    assert!(!r.contains("line(531);"));
}

#[test]
fn windows_around_a_past_cap_anchor() {
    let code = make_lines(1000);
    let anchors = [Some(2800)];
    let r = select_function_code(&FunctionCodeSelection {
        fn_start_line: Some(2000),
        fn_end_line: Some(2999),
        anchor_start_lines: Some(&anchors),
        ..sel(&code)
    });
    assert!(r.contains("line(801);"));
    assert!(r.contains("line(1);"));
    assert!(r.contains("line(1000);"));
    assert!(r.contains("omitted"));
    assert!(line_count(&r) <= MAX_CODE_LINES + 4);
    assert!(!r.contains("line(400);"));
}

#[test]
fn merges_overlapping_anchor_windows() {
    let code = make_lines(1000);
    let anchors = [Some(700), Some(710), Some(715)];
    let r = select_function_code(&FunctionCodeSelection {
        fn_start_line: Some(1),
        fn_end_line: Some(1000),
        anchor_start_lines: Some(&anchors),
        ..sel(&code)
    });
    assert_eq!(r.split('\n').filter(|l| l.contains("omitted")).count(), 2);
    assert!(r.contains("line(700);"));
    assert!(r.contains("line(715);"));
}

#[test]
fn anchors_outside_the_range_add_no_window() {
    let code = make_lines(800);
    let anchors = [Some(50), None];
    let r = select_function_code(&FunctionCodeSelection {
        fn_start_line: Some(100),
        fn_end_line: Some(899),
        anchor_start_lines: Some(&anchors),
        ..sel(&code)
    });
    assert!(r.contains("line(1);"));
    assert!(r.contains("line(800);"));
    assert!(line_count(&r) < 100);
}

#[test]
fn caps_prior_version_context() {
    let code = make_lines(3000);
    let capped = cap_context_code(&code, MAX_CODE_LINES);
    assert!(line_count(&capped) <= MAX_CODE_LINES + 2);
    assert!(capped.contains("line(500);"));
    assert!(!capped.contains("line(501);"));
    let small = make_lines(100);
    assert_eq!(cap_context_code(&small, MAX_CODE_LINES), small);
}

#[test]
fn shrinks_padding_to_fit_many_spread_anchors() {
    let code = make_lines(3000);
    let anchors: Vec<Option<i64>> = (0..10).map(|i| Some(200 + i * 280)).collect();
    let r = select_function_code(&FunctionCodeSelection {
        fn_start_line: Some(1),
        fn_end_line: Some(3000),
        anchor_start_lines: Some(&anchors),
        ..sel(&code)
    });
    for a in anchors.iter().flatten() {
        assert!(r.contains(&format!("line({a});")), "anchor {a}");
    }
    assert!(line_count(&r) <= MAX_CODE_LINES + 12);
}

fn oversized(decl_line: usize, name: &str) -> String {
    let lines: Vec<String> = (1..=900)
        .map(|i| {
            if i == decl_line {
                format!("  let {name} = compute({});", i - 1)
            } else {
                format!("  line({i});")
            }
        })
        .collect();
    format!("function big() {{\n{}\n}}", lines.join("\n"))
}

#[test]
fn shows_an_identifier_whose_declaration_loc_is_unknown() {
    let code = oversized(700, "cr_2");
    let anchors = [None];
    let names = ["cr_2".to_string()];
    let r = select_function_code(&FunctionCodeSelection {
        fn_start_line: Some(1),
        fn_end_line: Some(902),
        anchor_start_lines: Some(&anchors),
        identifier_names: Some(&names),
        ..sel(&code)
    });
    assert!(r.contains("cr_2"));
}

#[test]
fn shows_an_identifier_whose_declaration_loc_is_outside_the_range() {
    let code = oversized(800, "qt");
    let anchors = [Some(5000)];
    let names = ["qt".to_string()];
    let r = select_function_code(&FunctionCodeSelection {
        fn_start_line: Some(1),
        fn_end_line: Some(902),
        anchor_start_lines: Some(&anchors),
        identifier_names: Some(&names),
        ..sel(&code)
    });
    assert!(r.contains("qt"));
}

/// The prompt guard's audit: when the loc mapping cannot be
/// trusted the selection USED to fall back to the flat first-500 cut, so a
/// requested identifier declared past line 500 was asked blind. With the
/// requested names known, every one is located in the generated code and
/// windowed — the flat cut is left only for a selection that names no
/// identifier.
#[test]
fn an_untrusted_mapping_still_windows_every_requested_identifier() {
    let code = make_lines(600).replace("  line(550);", "  var Qz = line(550);");
    let anchors = [Some(630)];
    let names = ["Qz".to_string()];
    let r = select_function_code(&FunctionCodeSelection {
        fn_start_line: Some(100),
        fn_end_line: Some(650),
        anchor_start_lines: Some(&anchors),
        identifier_names: Some(&names),
        ..sel(&code)
    });
    assert!(r.contains("var Qz = line(550);"), "{r}");
    assert!(line_count(&r) <= MAX_CODE_LINES);
    assert!(crate::naming::shown::unshown(&r, &names).is_empty());
}

/// The window size is the selection's own (config key
/// `naming.code_window_lines`, config sweep step 8): a smaller budget cuts,
/// windows and caps at IT, not at the compiled-in default.
#[test]
fn the_code_window_size_is_the_selections_own() {
    let code = make_lines(300);
    let r = select_function_code(&FunctionCodeSelection {
        max_lines: 100,
        ..sel(&code)
    });
    assert_eq!(line_count(&r), 102);
    assert!(r.contains("line(100);") && !r.contains("line(101);"));
    assert_eq!(line_count(&cap_context_code(&code, 100)), 102);
    assert_eq!(cap_context_code(&code, 300), code);
    let anchors = [Some(150)];
    let windowed = select_function_code(&FunctionCodeSelection {
        fn_start_line: Some(1),
        fn_end_line: Some(300),
        anchor_start_lines: Some(&anchors),
        max_lines: 100,
        ..sel(&code)
    });
    assert!(line_count(&windowed) <= 100 + 4, "{windowed}");
    assert!(windowed.contains("line(150);"));
    assert!(fits_at_default_pads(&[50, 150, 250], 300, MAX_CODE_LINES));
    assert!(!fits_at_default_pads(&[50, 150, 250], 300, 100));
}

#[test]
fn a_text_with_no_over_long_line_is_shown_as_it_is() {
    let line = "x".repeat(MAX_PROMPT_LINE_CHARS);
    let text = format!("var a = 1;\n{line}\nvar b = 2;");
    let shown = clip_long_lines(&text, &[]);
    assert!(matches!(shown, std::borrow::Cow::Borrowed(_)));
    assert_eq!(shown, text);
}

#[test]
fn an_over_long_line_keeps_its_head_its_tail_and_says_what_it_left_out() {
    let line = format!("var r = \"{}\";", "x".repeat(MAX_PROMPT_LINE_CHARS));
    let text = format!("function f() {{\n{line}\n}}");
    let shown = clip_long_lines(&text, &[]).into_owned();
    let lines: Vec<&str> = shown.split('\n').collect();
    assert_eq!(lines.len(), 3);
    assert_eq!((lines[0], lines[2]), ("function f() {", "}"));
    assert!(lines[1].starts_with("var r = \"xxxx"));
    assert!(lines[1].ends_with("xxxx\";"));
    assert!(lines[1].contains(" … ["));
    assert!(lines[1].contains(" characters omitted] … "));
    assert!(
        lines[1].chars().count() < 4_000,
        "{}",
        lines[1].chars().count()
    );
}

#[test]
fn a_name_asked_about_stays_visible_in_the_middle_of_an_over_long_line() {
    let pad = "y".repeat(MAX_PROMPT_LINE_CHARS / 2);
    let line = format!("var s = `{pad}${{q1 + 1}}{pad}`;");
    let hidden = clip_long_lines(&line, &[]).into_owned();
    assert!(!crate::naming::shown::shows(&hidden, "q1"));
    let shown = clip_long_lines(&line, &["q1".to_string()]).into_owned();
    assert!(crate::naming::shown::shows(&shown, "q1"), "{shown}");
    assert!(shown.contains("${q1 + 1}"));
    assert_eq!(shown.matches("characters omitted").count(), 2);
}

#[test]
fn an_over_long_line_is_counted_in_characters_not_bytes() {
    let line = "é".repeat(MAX_PROMPT_LINE_CHARS);
    assert!(matches!(
        clip_long_lines(&line, &[]),
        std::borrow::Cow::Borrowed(_)
    ));
    let over = "é".repeat(MAX_PROMPT_LINE_CHARS + 1);
    assert!(clip_long_lines(&over, &[]).chars().count() < 4_000);
}
