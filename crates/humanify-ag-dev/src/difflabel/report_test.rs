use super::{hunks, surface};

#[test]
fn a_normal_diff_gives_each_hunk_its_lines() {
    let diff =
        "2c2\n< b\n---\n> B\n4a5,6\n> x\n> y\n8,9d9\n< p\n< q\n12,13c13\n< m\n< n\n---\n> o\n";
    let got = hunks(diff).unwrap();
    let want = [
        (vec![2], vec![2]),
        (vec![], vec![5, 6]),
        (vec![8, 9], vec![]),
        (vec![12, 13], vec![13]),
    ];
    assert_eq!(got, want);
}

#[test]
fn a_diff_header_that_is_not_one_is_an_error() {
    assert!(hunks("2x2\n").is_err());
}

#[test]
fn a_path_reads_as_its_surface() {
    assert_eq!(surface("src/a.js"), "src");
    assert_eq!(surface("vendor/x/index.js"), "vendor");
    assert_eq!(surface(".humanify/humanified.js"), "metadata");
    assert_eq!(surface("package.json"), "other");
}

fn write(root: &std::path::Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
}

#[test]
fn a_run_labels_every_changed_line_and_adds_up_to_the_diff() {
    let root = humanify_ag_io::scratch::temp_dir("difflabel-test").unwrap();
    let rows = |files: &str| crate::difflabel::layout_of_rows(&["index.js"], files);
    write(
        &root.join("in-a"),
        &[(
            "index.js",
            "function a(x){return x+1}function b(y){return y*2}",
        )],
    );
    write(
        &root.join("in-b"),
        &[(
            "index.js",
            "function q(x){return x+1}function r(y){return y*3}",
        )],
    );
    write(
        &root.join("a"),
        &[
            (
                "src/m.js",
                "function alpha(x) {\n  return x + 1;\n}\nfunction beta(y) {\n  return y * 2;\n}\n",
            ),
            (
                ".humanify/layout.json",
                &rows(r#"{"src/m.js":[[1,0,0],[4,0,25]]}"#),
            ),
        ],
    );
    write(
        &root.join("b"),
        &[
            (
                "src/m.js",
                "function alpha(value) {\n  return value + 1;\n}\nfunction beta(y) {\n  return y * 3;\n}\n",
            ),
            ("src/new.txt", "one\ntwo\n"),
            (
                ".humanify/layout.json",
                &format!("{}\n", rows(r#"{"src/m.js":[[1,0,0],[4,0,25]]}"#)),
            ),
        ],
    );
    let out = root.join("labels.json");
    let report = super::run(
        (&root.join("a"), &root.join("b")),
        (&root.join("in-a"), &root.join("in-b")),
        Some(&out),
    )
    .unwrap();
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let lines = std::fs::read_to_string(root.join("labels.lines.tsv")).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(lines.lines().count(), 10, "{lines}");
    assert!(lines.contains("-\tsrc/m.js\t1\trenamed\n"), "{lines}");
    assert!(lines.contains("+\tsrc/m.js\t5\tinput-changed\n"), "{lines}");
    assert!(
        report.contains("changed lines: 10 (diff -rN counts 10)"),
        "{report}"
    );
    let lines = |label: &str| json["labels"][label]["lines"].as_u64();
    assert_eq!(lines("renamed"), Some(4));
    assert_eq!(lines("input-changed"), Some(2));
    // The layout record's own two lines count like any file's.
    assert_eq!(lines("no-origin"), Some(4));
    assert_eq!(
        json["pairedInputFiles"],
        serde_json::json!([["index.js", "index.js"]])
    );
}

#[test]
fn the_input_files_read_are_the_ones_the_layout_record_names() {
    let root = humanify_ag_io::scratch::temp_dir("difflabel-test").unwrap();
    write(
        &root,
        &[
            ("index.js", "function a(){}"),
            ("_7.js", "function b(){}"),
            ("chunk-notnamed.js", "function c(){}"),
        ],
    );
    let names = ["index.js".to_string(), "_7.js".to_string()];
    let read = super::read_input(&root, &names);
    let missing = super::read_input(&root, &["gone.js".to_string()]);
    std::fs::remove_dir_all(&root).unwrap();
    let read: Vec<String> = read.unwrap().into_iter().map(|f| f.name).collect();
    assert_eq!(read, ["_7.js", "index.js"]);
    assert!(missing.is_err_and(|e| e.contains("gone.js")));
}

#[test]
fn a_file_changed_beyond_the_limit_is_counted_by_the_plain_diff_and_named() {
    let root = humanify_ag_io::scratch::temp_dir("difflabel-test").unwrap();
    let layout = crate::difflabel::layout_of_rows(&[], "{}");
    let lines = |words: &[&str]| -> String { words.iter().map(|w| format!("{w}\n")).collect() };
    write(
        &root.join("a"),
        &[
            ("x/same-name.js", &lines(&["one", "two", "three"])),
            ("y/same-name.js", &lines(&["one", "two", "three", "four"])),
            (".humanify/layout.json", &layout),
        ],
    );
    write(
        &root.join("b"),
        &[
            ("x/same-name.js", &lines(&["one", "2", "three"])),
            ("y/same-name.js", &lines(&["1", "2", "3", "4", "5"])),
            (".humanify/layout.json", &layout),
        ],
    );
    let trees = (root.join("a"), root.join("b"));
    let labelled = super::label_scope(
        (&trees.0, &trees.1),
        (&root, &root),
        super::Scope {
            plain_above: 3,
            ..super::Scope::WHOLE
        },
    );
    std::fs::remove_dir_all(&root).unwrap();
    let labelled = labelled.unwrap();
    assert!(labelled.adds_up, "{}", labelled.report);
    assert_eq!(labelled.card["changedLines"], 11);
    assert_eq!(
        labelled.card["lineDiff"],
        serde_json::json!({
            "algorithm": "minimal",
            "plainAboveChangedLines": 3,
            "plainFiles": ["y/same-name.js"],
        })
    );
    assert!(
        labelled
            .report
            .contains("counted by the plain diff: y/same-name.js"),
        "{}",
        labelled.report
    );
}

/// Code only: `.humanify` is in neither count, whatever its files are
/// called, and the card and the report say so.
#[test]
fn a_code_only_card_leaves_the_metadata_out_of_both_counts() {
    let root = humanify_ag_io::scratch::temp_dir("difflabel-code-only").unwrap();
    write(&root, &[("index.js", "function a(){}")]);
    let layout = crate::difflabel::layout_of_rows(&["index.js"], "{}");
    for (tree, text) in [("a", "one\n"), ("b", "two\n")] {
        let files = [
            ("src/m.js", text),
            (".humanify/m.js", text),
            (".humanify/humanified.js", text),
            (".humanify/layout.json", layout.as_str()),
        ];
        write(&root.join(tree), &files);
    }
    let trees = (root.join("a"), root.join("b"));
    let label = |scope| {
        let labelled = super::label_scope((&trees.0, &trees.1), (&root, &root), scope).unwrap();
        assert!(labelled.adds_up, "{}", labelled.report);
        labelled
    };
    let (whole, code) = (label(super::Scope::WHOLE), label(super::Scope::CODE_ONLY));
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(whole.card["changedLines"], 6);
    assert!(whole.card.get("leftOut").is_none());
    assert_eq!(code.card["changedLines"], 2);
    assert_eq!(code.card["leftOut"], serde_json::json!([".humanify"]));
    assert!(code.report.contains("!! code only"), "{}", code.report);
}
