use super::*;
use crate::census::rust_fns::Source;

fn src(rel: &str, text: &str) -> Source {
    Source {
        rel: rel.to_string(),
        text: text.to_string(),
    }
}

/// A tree holding `files`, with `rust` scanned for fn names, whose
/// history once tracked `gone` and whose verb table is [`VERBS`].
fn ctx_with_history(files: &[&str], gone: &[&str], rust: &[Source]) -> Context {
    Context::new(
        files.iter().map(|s| s.to_string()),
        rust,
        vec![
            "README.md".into(),
            "docs/**/*.md".into(),
            "**/README.md".into(),
        ],
    )
    .with_history(gone.iter().map(|s| s.to_string()))
    .with_verbs(VERBS)
}

fn ctx(files: &[&str], rust: &[Source]) -> Context {
    ctx_with_history(files, &[], rust)
}

const VERBS: &[&[&str]] = &[&["check"], &["eval", "score"], &["census", "comments"]];

fn rules(found: &[Finding]) -> Vec<(&'static str, usize)> {
    found.iter().map(|f| (f.rule.id(), f.line)).collect()
}

#[test]
fn comments_are_read_and_strings_are_not() {
    let text = "// one\nlet s = \"// not a comment\";\nlet c = '\"'; /* two\nthree */\n/// four\nfn f<'a>() {} // five\n";
    let got = crate::census::concurrency::scan::comments(text);
    let lines: Vec<(usize, &str)> = got.iter().map(|(l, t)| (*l, t.as_str())).collect();
    assert_eq!(
        lines,
        [
            (1, "// one"),
            (3, "/* two\nthree */"),
            (5, "/// four"),
            (6, "// five"),
        ]
    );
}

#[test]
fn provenance_flags_experiment_ids_findings_and_dates() {
    let rust = [src(
        "crates/a/src/x.rs",
        "// plain words\n// from exp123\n// finding #45 said so\n// on 2026-10-03\n// expected 3 items, exp12 is too short\nlet s = \"exp999\";\n",
    )];
    let c = ctx(&["crates/a/src/x.rs"], &rust);
    let found = rust_findings(&rust[0], &c);
    assert_eq!(rules(&found), [("C1", 2), ("C1", 3), ("C1", 4)]);
}

#[test]
fn a_reference_to_a_file_that_is_gone_is_flagged() {
    let rust = [src(
        "crates/a/src/x.rs",
        "// see docs/kept.md and docs/gone.md\n// sibling y.rs, missing z.rs\n// host /work/data/run.json and https://example.com/a/b.md\n// history: `git show abc123:docs/gone.md`\n// writes out.json and .humanify/meta.json\n// reads docs/gone.json\n",
    )];
    let c = ctx_with_history(
        &["crates/a/src/x.rs", "crates/a/src/y.rs", "docs/kept.md"],
        &["docs/gone.md", "crates/a/src/z.rs", "docs/gone.json"],
        &rust,
    );
    let found = rust_findings(&rust[0], &c);
    assert_eq!(rules(&found), [("C2", 1), ("C2", 2), ("C2", 6)]);
    assert!(found[0].text.contains("docs/gone.md"), "{:?}", found[0]);
    assert!(found[1].text.contains("z.rs"), "{:?}", found[1]);
}

/// A name the repository has not tracked is some other program's file
/// (an upstream source, a path of the output tree, a pattern), so only a
/// path that history knows is a deleted file. A path wrapped across two
/// comment lines is read whole.
#[test]
fn only_a_path_that_was_once_tracked_is_a_deleted_file() {
    let rust = [src(
        "crates/a/src/x.rs",
        "// babel's printer.ts writes src/index.js; tests are *_test.rs\n// the old src/unpack/gone.ts and score.py\n// read by src/unpack/manifest-\n// order.ts before the cut\n// see docs/config-\n// kept.md for the keys\n",
    )];
    let c = ctx_with_history(
        &["crates/a/src/x.rs", "docs/config-kept.md"],
        &[
            "src/unpack/gone.ts",
            "experiments/1-a/score.py",
            "src/unpack/manifest-order.ts",
        ],
        &rust,
    );
    let found = rust_findings(&rust[0], &c);
    assert_eq!(rules(&found), [("C2", 2), ("C2", 3)]);
}

#[test]
fn labels_of_plans_findings_and_source_lines_are_provenance() {
    let rust = [src(
        "crates/a/src/x.rs",
        "// the close tier (WP2.2 part 1)\n// Finding #55: every binding\n// order is input (02 §7)\n// docs/kept.md §3 says why\n// TS `foo` :319 and (:81-90)\n// prior-version.ts:284 does it\n// lane L3 owns the folder\n// a ratio 3:10, a key:value, wp31-names.json, an L3 cache\n",
    )];
    let c = ctx(&["crates/a/src/x.rs", "docs/kept.md"], &rust);
    let found: Vec<_> = rust_findings(&rust[0], &c)
        .into_iter()
        .filter(|f| f.rule == Rule::Provenance)
        .collect();
    assert_eq!(
        rules(&found),
        [
            ("C1", 1),
            ("C1", 2),
            ("C1", 3),
            ("C1", 5),
            ("C1", 6),
            ("C1", 7)
        ]
    );
}

/// A section sign may sit on the line after the path of the document it
/// points into, and a versioned format stamp is data, not an experiment.
#[test]
fn a_wrapped_section_reference_and_a_format_stamp_are_not_provenance() {
    let rust = [src(
        "crates/a/src/x.rs",
        "// the regions (docs/kept.md\n// §4), from the spans\n// schema `exp129-copies/2` and scorer `exp096-score/16`\n// from exp129-copies\n\n// §5 of nothing\n",
    )];
    let c = ctx(&["crates/a/src/x.rs", "docs/kept.md"], &rust);
    let found = rust_findings(&rust[0], &c);
    assert_eq!(rules(&found), [("C1", 4), ("C1", 6)]);
}

#[test]
fn a_cargo_dev_verb_named_in_a_comment_or_a_doc_is_in_the_verb_table() {
    let text = "// run `cargo dev census comments --all`\n// `cargo dev library tokens14` checks it\n// the `cargo dev eval` verbs, `cargo dev <verb>`, cargo dev check runs all\n// cargo dev ask-trace prints it\n// `cargo dev eval rescore` rescored\n";
    let rust = [src("crates/a/src/x.rs", text)];
    let c = ctx(&["crates/a/src/x.rs"], &rust);
    let found = rust_findings(&rust[0], &c);
    assert_eq!(rules(&found), [("C6", 2), ("C6", 4), ("C6", 5)]);
    let md = src("docs/a.md", &text.replace("// ", ""));
    let found = markdown_findings(&md, &c);
    assert_eq!(rules(&found), [("C6", 2), ("C6", 4), ("C6", 5)]);
}

/// A rule the tree is clean for is pass/fail over the whole tree: one
/// finding of it fails, old or new. The other rules ask for a review of
/// new findings only.
#[test]
fn a_finding_of_an_enforced_rule_fails_whether_new_or_old() {
    let rust = [src("crates/a/src/x.rs", "// `cargo dev nope` runs\n")];
    let c = ctx(&["crates/a/src/x.rs"], &rust);
    let all = rust_findings(&rust[0], &c);
    assert!(ENFORCED.contains(&Rule::Verb));
    let (code, text) = report(&all, &all, "abc", false);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("COMMENT CENSUS: FAIL"), "{text}");
    assert!(text.contains("crates/a/src/x.rs:1 [C6]"), "{text}");
}

#[test]
fn a_directive_needs_a_tag_naming_a_real_check() {
    let rust = [src(
        "crates/a/src/x.rs",
        "// this is never empty\n// it must hold (enforced: a_real_test)\n// do not call twice (enforced: rust:clippy)\n// never zero (enforced: clippy::needless_return)\n// must stay (enforced: no_such_check)\n// Do Not reorder\n// a description, nothing more\n#[test]\nfn a_real_test() {}\n",
    )];
    let c = ctx(&["crates/a/src/x.rs"], &rust);
    let found = rust_findings(&rust[0], &c);
    assert_eq!(rules(&found), [("C3", 1), ("C3", 5), ("C3", 6)]);
}

#[test]
fn markdown_links_and_doc_references_resolve() {
    let md = src(
        "docs/a.md",
        "[ok](b.md) [anchor](#x) [web](https://x.y/z.md) [gone](c.md#h)\nsee docs/b.md and docs/c.md; `git show abc:docs/c.md`\n",
    );
    let c = ctx(&["docs/a.md", "docs/b.md"], &[]);
    let found = markdown_findings(&md, &c);
    assert_eq!(rules(&found), [("C4", 1), ("C4", 2)]);
}

#[test]
fn only_the_allowlisted_markdown_files_may_exist() {
    let c = ctx(&[], &[]);
    let found = markdown_file_findings(
        &[
            "README.md".to_string(),
            "docs/x/y.md".to_string(),
            "test/e2e/fixtures/a/README.md".to_string(),
            "notes.md".to_string(),
            "experiments/1-a/RESULTS.md".to_string(),
        ],
        &c,
    );
    let files: Vec<&str> = found.iter().map(|f| f.file.as_str()).collect();
    assert_eq!(files, ["notes.md", "experiments/1-a/RESULTS.md"]);
    assert!(found.iter().all(|f| f.rule == Rule::Markdown));
}

#[test]
fn globs_match_whole_segments() {
    assert!(glob_match("docs/**/*.md", "docs/a.md"));
    assert!(glob_match("docs/**/*.md", "docs/x/y/a.md"));
    assert!(glob_match("**/README.md", "README.md"));
    assert!(glob_match("**/README.md", "a/b/README.md"));
    assert!(glob_match(
        "experiments/*/README.md",
        "experiments/1-a/README.md"
    ));
    assert!(!glob_match(
        "experiments/*/README.md",
        "experiments/1-a/b/README.md"
    ));
    assert!(!glob_match("docs/*.md", "docs/x/a.md"));
    assert!(!glob_match("*.md", "a/b.md"));
}

/// A finding is new when the merge-base had no finding of the same rule on
/// the same text in the same file; moving a line does not make it new.
#[test]
fn only_findings_absent_at_the_base_are_new() {
    let rust_now = [src(
        "crates/a/src/x.rs",
        "// added line\n// from exp100\n// from exp100\n// from exp200\n",
    )];
    let rust_base = [src("crates/a/src/x.rs", "// from exp200\n// from exp100\n")];
    let c = ctx(&["crates/a/src/x.rs"], &rust_now);
    let now = rust_findings(&rust_now[0], &c);
    let base = rust_findings(&rust_base[0], &c);
    let new = new_findings(&now, &base);
    assert_eq!(new.len(), 1, "{new:?}");
    assert_eq!(new[0].text, "// from exp100");
}

#[test]
fn the_report_counts_every_rule_and_asks_for_review_only_on_new_findings() {
    let rust = [src("crates/a/src/x.rs", "// exp100\n")];
    let c = ctx(&["crates/a/src/x.rs"], &rust);
    let all = rust_findings(&rust[0], &c);
    let (code, text) = report(&all, &all, "abc", false);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("  C1         1     0  provenance"), "{text}");
    assert!(text.contains("COMMENT CENSUS GREEN"), "{text}");
    let (code, text) = report(&all, &[], "abc", false);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("crates/a/src/x.rs:1 [C1]"), "{text}");
    assert!(text.contains("COMMENT CENSUS: REVIEW"), "{text}");
}
