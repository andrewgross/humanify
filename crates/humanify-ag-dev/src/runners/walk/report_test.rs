use crate::json::js::JsValue;

use super::*;

#[test]
fn numbers_print_as_en_us_locale_strings() {
    assert_eq!(fmt(None), "-");
    assert_eq!(fmt(Some(0.0)), "0");
    assert_eq!(fmt(Some(1234567.0)), "1,234,567");
    assert_eq!(fmt(Some(-1500.0)), "-1,500");
    assert_eq!(fmt(Some(12.5)), "12.5");
}

fn row(from: &str, to: &str, noise: f64, turnover: (usize, usize)) -> Row {
    let card = JsValue::parse(&format!(
        "{{\"groups\":{{\"noise\":{{\"outsideMetadata\":{noise}}}}}}}"
    ))
    .unwrap();
    Row {
        from: Some(from.into()),
        to: to.into(),
        hop: JsValue::parse("{}").unwrap(),
        card: Some(card),
        card_error: None,
        lines: None,
        turnover: Some(turnover),
    }
}

#[test]
fn a_hop_far_above_the_median_is_flagged_with_the_rule_that_fired() {
    let rows = vec![
        row("1", "2", 1000.0, (0, 800)),
        row("2", "3", 1100.0, (2, 800)),
        row("3", "4", 60000.0, (182, 882)),
        row("4", "5", 900.0, (85, 833)),
        row("5", "6", 1200.0, (1, 800)),
    ];
    let out = hops_to_look_at("rust", &rows).join("\n");
    assert!(out.contains("**3→4** — noiseLines 60,000"), "{out}");
    assert!(
        out.contains("vendor hash turnover 182 of 882 files (20.6%)"),
        "{out}"
    );
    assert!(out.contains("**4→5** — vendor hash turnover 85"), "{out}");
    assert!(
        !out.contains("**1→2**") && !out.contains("**2→3**") && !out.contains("**5→6**"),
        "{out}"
    );
}

#[test]
fn hash_named_vendor_files_are_the_turnover_population() {
    assert!(super::is_hash_named("module-e972b138.js"));
    assert!(super::is_hash_named("lib_aec02bcd.js"));
    assert!(!super::is_hash_named("index.js"));
    assert!(!super::is_hash_named("module-E972B138.js"));
    assert!(!super::is_hash_named("module-e972b13.js"));
}

#[test]
fn a_hop_the_pipeline_marked_failed_is_flagged_whatever_its_noise() {
    let mut failed = row("2", "3", 100.0, (0, 10));
    failed.hop = JsValue::parse("{\"exitCode\":1}").unwrap();
    let rows = vec![
        row("1", "2", 100.0, (0, 10)),
        failed,
        row("3", "4", 100.0, (0, 10)),
    ];
    let out = hops_to_look_at("rust", &rows).join("\n");
    assert!(
        out.contains("**2→3** — the pipeline exited 1 (the run declared itself invalid)"),
        "{out}"
    );
    assert!(
        !out.contains("**1→2**") && !out.contains("**3→4**"),
        "{out}"
    );
}

#[test]
fn a_hop_with_a_file_counted_by_the_plain_diff_is_flagged() {
    let mut plain = row("2", "3", 100.0, (0, 10));
    plain.card = JsValue::parse(
        "{\"groups\":{\"noise\":{\"outsideMetadata\":100}},\
         \"lineDiff\":{\"plainFiles\":[\".humanify/humanified.js\"]}}",
    )
    .ok();
    let rows = vec![row("1", "2", 100.0, (0, 10)), plain];
    let out = hops_to_look_at("rust", &rows).join("\n");
    assert!(
        out.contains(
            "**2→3** — counted by the plain diff, not the minimal one: .humanify/humanified.js"
        ),
        "{out}"
    );
    assert!(!out.contains("**1→2**"), "{out}");
}

#[test]
fn a_scored_hop_leaves_its_card_and_every_line_with_its_label_beside_it() {
    let walk = humanify_ag_io::scratch::temp_dir("walk-score-hop").unwrap();
    let put = |path: &str, text: &str| {
        let at = walk.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    };
    let layout = crate::difflabel::layout_of_rows(&["index.js"], r#"{"src/m.js":[[1,0,0]]}"#);
    let base = walk.join("inputs");
    put(
        "manifest.json",
        &format!("{{\"inputsBase\":\"{}\"}}", base.display()),
    );
    for (version, input, output) in [
        (
            "1",
            "function a(x){return x+1}",
            "function alpha(x) {\n  return x + 1;\n}\n",
        ),
        (
            "2",
            "function a(x){return x+2}",
            "function alpha(x) {\n  return x + 2;\n}\n",
        ),
    ] {
        put(
            &format!("inputs/claude-code-{version}/binary-decompiled/index.js"),
            input,
        );
        put(&format!("trees/{version}/src/m.js"), output);
        put(&format!("trees/{version}/.humanify/layout.json"), &layout);
    }
    let mut ctx = Ctx::new(crate::paths::repo_root(), Default::default(), walk.clone());
    ctx.echo = false;
    let scored = score_hop(&ctx, &walk, "1", "2");
    let card = std::fs::read_to_string(walk.join("cards/1__2.labels.json"));
    let lines = std::fs::read_to_string(walk.join("cards/1__2.labels.lines.tsv"));
    std::fs::remove_dir_all(&walk).unwrap();
    scored.unwrap();
    assert!(card.unwrap().contains("\"changedLines\": 2"));
    assert_eq!(
        lines.unwrap(),
        "-\tsrc/m.js\t2\tinput-changed\n+\tsrc/m.js\t2\tinput-changed\n"
    );
}
