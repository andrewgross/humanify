//! A saved state reads back as it was, only for the run it belongs to, and
//! the list of replayed modules is what the skipped code never names.
// io: test code reads this crate's sources and writes scratch files; it is not the pipeline
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeSet;

use super::*;
use crate::config_test::{refusals, with_file};
use humanify_ag_core::prior_tree::PriorFiles;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("replay-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn tree(root: &str) -> OutputTree {
    crate::output_tree::tree_for(Path::new(root))
}

fn prior(files: &[(&str, &str)]) -> PriorTree {
    let files = files
        .iter()
        .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()));
    PriorTree {
        code: "let a;".to_string(),
        files: PriorFiles::new(files.collect()),
        ..PriorTree::default()
    }
}

fn identity(toml: &str) -> Identity {
    let config = with_file(&["in.js"], toml);
    Identity::of(&config, "input", Some(&prior(&[("src/a.js", "1")])))
}

fn run(source: &str) -> NamedRun<'static> {
    NamedRun {
        code: "let named = 1;".into(),
        carry: Some(Cow::Owned(PriorCarry::default())),
        fresh: "let a = 1;".into(),
        source: PathBuf::from(source).into(),
        marks: Cow::Owned(FormatMarks {
            statements: vec![(0, 3)],
            depths: vec![1],
            functions: vec![(4, None), (9, Some(2))],
        }),
        origins: None,
        input_names: Some(Cow::Owned(InputNames::default())),
        vendor_record: Some(Cow::Owned(BunModulesManifest {
            adapter: "bun".into(),
            hash_version: 5,
            runtime_file: None,
            legal_comments: Vec::new(),
            factories: Vec::new(),
        })),
        library: vec![(3, "vendor/x/a.js".to_string())].into(),
        library_statements: Vec::new().into(),
        module_of: vec![0, 0, 1].into(),
        app_modules: vec!["q".to_string()].into(),
        prompt_window: 106,
    }
}

/// Saved from a tree in one folder, read into a tree in another.
#[test]
fn a_state_reads_back_as_it_was_saved_under_another_output_folder() {
    let at = scratch("round-trip").join("state.json");
    let mut from = tree("/out/one");
    from.put_rel("vendor/x/a.js", "let ü;\r\n");
    from.put_rel("deobfuscated.js", "");
    from.remove(Path::new("/out/one/gone.js"));
    let me = identity("");
    save(&at, &me, run("/out/one/deobfuscated.js"), &from).unwrap();
    let mut to = tree("/out/two");
    let got = load(&at, &me, &mut to).unwrap();
    std::fs::remove_file(&at).unwrap();
    let mut want = run("/out/two/deobfuscated.js");
    assert_eq!(
        serde_json::to_value(&got).unwrap(),
        serde_json::to_value(&want).unwrap()
    );
    want.prompt_window = 1;
    assert_ne!(
        serde_json::to_value(&got).unwrap(),
        serde_json::to_value(&want).unwrap()
    );
    let files: Vec<_> = to.files().map(|(p, _)| p.to_path_buf()).collect();
    assert_eq!(
        files,
        ["/out/two/deobfuscated.js", "/out/two/vendor/x/a.js"].map(PathBuf::from)
    );
    let text = to.read_lossy(Path::new("/out/two/vendor/x/a.js")).unwrap();
    assert_eq!(text, "let ü;\r\n");
    let removed: Vec<_> = to.removed().collect();
    assert_eq!(removed, [Path::new("/out/two/gone.js")]);
}

/// Each thing a state belongs to, changed alone, refuses it and is named;
/// nothing is put in the tree.
#[test]
fn a_state_of_another_run_is_refused_with_the_reason() {
    let at = scratch("stale").join("state.json");
    let me = identity("");
    save(&at, &me, run("/out/a.js"), &tree("/out")).unwrap();
    let refused = |other: Identity| {
        let mut into = tree("/out");
        let error = load(&at, &other, &mut into).err().expect("refused");
        assert_eq!(into.files().count(), 0);
        match error {
            ReplayError::Stale { why, .. } => why.join("; "),
            other => panic!("{other}"),
        }
    };
    let config = with_file(&["in.js"], "");
    let changed = Identity {
        sources: "0".to_string(),
        ..me.clone()
    };
    assert!(refused(changed).contains("code before the split"));
    let of = |input: &str, prior: Option<&PriorTree>| Identity::of(&config, input, prior);
    let same = prior(&[("src/a.js", "1")]);
    assert_eq!(of("input", Some(&same)), me);
    assert!(refused(of("inpux", Some(&same))).contains("another input"));
    for other in [
        prior(&[("src/a.js", "2")]),
        prior(&[("src/b.js", "1")]),
        prior(&[("src/a.js", "1"), ("src/b.js", "")]),
    ] {
        assert!(refused(of("input", Some(&other))).contains("previous tree"));
    }
    assert!(refused(of("input", None)).contains("previous tree"));
    let library_off = identity("[library]\nmatching = \"off\"\n");
    assert_eq!(
        refused(library_off),
        "it was saved with other settings: library"
    );
    std::fs::remove_file(&at).unwrap();
}

/// A switch of the replayed stages may differ, one of the skipped stages
/// may not; where the run writes and what it reports do not matter.
#[test]
fn only_settings_of_the_skipped_stages_belong_to_a_state() {
    let me = identity("");
    for free in [
        "[switches]\ndisable = [\"emit-align\", \"post-split-reconcile\"]\n",
        "[io]\noutput_dir = \"elsewhere\"\n",
        "[llm]\nendpoint = \"http://other/v1\"\n",
        "[diagnostics]\nverbosity = 2\n",
        "[split]\npure = true\n",
    ] {
        assert_eq!(identity(free), me, "{free}");
    }
    for bound in [
        "[switches]\ndisable = [\"family-permute\"]\n",
        "[switches]\ndisable = [\"fossil-split\"]\n",
        "[naming]\nbatch_size = 3\n",
        "[llm]\nmodel = \"other\"\n",
        "[unpack]\nbundler = \"bun\"\n",
    ] {
        assert_ne!(identity(bound), me, "{bound}");
    }
    let hop = |toml| settings(&with_file(&["in.js", "--prior-version", "p.js"], toml));
    let one_pass = "[matching]\nreconcile_prior_diff = false\n";
    assert_ne!(hop(one_pass), hop(""));
}

#[test]
fn a_file_that_is_no_state_is_refused() {
    let at = scratch("broken").join("state.json");
    let me = identity("");
    let refusal = || load(&at, &me, &mut tree("/out")).err().unwrap().to_string();
    assert!(refusal().contains("cannot read the state"));
    std::fs::write(&at, "{}").unwrap();
    assert!(refusal().contains("is not a saved state"));
    save(&at, &me, run("/out/a.js"), &tree("/out")).unwrap();
    let whole = std::fs::read(&at).unwrap();
    std::fs::write(&at, &whole[..whole.len() - 9]).unwrap();
    assert!(refusal().contains("is not a saved state"));
    let next = String::from_utf8(whole)
        .unwrap()
        .replacen("\"format\":1", "\"format\":2", 1);
    std::fs::write(&at, next).unwrap();
    assert!(refusal().contains("format 2, not 1"));
    std::fs::remove_file(&at).unwrap();
}

#[test]
fn a_tree_with_a_file_that_is_no_text_is_not_saved() {
    let at = scratch("binary").join("state.json");
    let mut with_bytes = tree("/out");
    with_bytes.put_rel("a.wasm", vec![0xff, 0xfe]);
    let refused = save(&at, &identity(""), run("/out/a.js"), &with_bytes).unwrap_err();
    assert!(
        refused.to_string().contains("a.wasm is not text"),
        "{refused}"
    );
    assert!(!at.exists());
}

#[test]
fn a_replayed_run_is_asked_for_no_report_of_the_naming() {
    let toml =
        "[split]\nfrom_state = \"s\"\nsave_state = \"t\"\n[diagnostics]\nstats_json = \"x\"\n";
    let why = refusals(&["in.js"], toml);
    assert_eq!(why.len(), 2, "{why:?}");
    assert!(why[0].starts_with("split.save_state given with split.from_state"));
    assert!(why[1].starts_with("diagnostics.stats_json given with"));
    let off = "[split]\nenabled = false\nsave_state = \"t\"\n";
    assert_eq!(
        refusals(&["in.js"], off),
        ["split.save_state requires split.enabled"]
    );
}

#[test]
fn a_replayed_path_is_its_file_and_its_folder() {
    let core = "humanify-ag-core/src";
    assert!(is_replayed(&format!("{core}/emit/align.rs")));
    assert!(is_replayed(&format!("{core}/emit/cjs/startup.rs")));
    assert!(!is_replayed(&format!("{core}/emit/cjs/babel.rs")));
    assert!(!is_replayed(&format!("{core}/emit/aligned.rs")));
    assert!(!is_replayed(&format!("{core}/emit/load_order.rs")));
}

/// Every path a `use` tree or an inline path names, `{…}` spread out.
fn named_paths(text: &str) -> BTreeSet<String> {
    let code: String = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .flat_map(|l| l.chars().chain(['\n']))
        .collect();
    let mut out = BTreeSet::new();
    let mut open: Vec<String> = Vec::new();
    let mut path = String::new();
    for c in code.chars() {
        match c {
            c if c.is_alphanumeric() || c == '_' || c == ':' => path.push(c),
            '{' if path.ends_with("::") => {
                let outer = open.last().cloned().unwrap_or_default();
                open.push(format!("{outer}{path}"));
                path.clear();
            }
            _ => {
                let outer = open.last().cloned().unwrap_or_default();
                if !path.is_empty() {
                    out.insert(format!("{outer}{path}"));
                    path.clear();
                }
                match c {
                    '}' => {
                        open.pop();
                    }
                    ';' => open.clear(),
                    _ => {}
                }
            }
        }
    }
    out
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The files that name a replayed module without feeding the stages before
/// the split: the module declarations, the driver, which calls the split,
/// and the reports written after it.
const MAY_NAME: &[&str] = &[
    "humanify-ag-cli/src/lib.rs",
    "humanify-ag-cli/src/replay.rs",
    "humanify-ag-cli/src/unified.rs",
    "humanify-ag-cli/src/writers.rs",
    "humanify-ag-core/src/artifact_dump.rs",
];

/// A saved state holds as long as no code before the split has changed, so
/// that code may not use a module the list calls replayed.
#[test]
fn no_code_before_the_split_names_a_replayed_module() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let module = |path: &str| -> Option<String> {
        let (_, inside) = path.split_once("/src/")?;
        Some(inside.replace('/', "::"))
    };
    let replayed: Vec<String> = REPLAYED.iter().filter_map(|p| module(p)).collect();
    let kept: Vec<String> = NOT_REPLAYED.iter().filter_map(|p| module(p)).collect();
    let mut files = Vec::new();
    for name in ["humanify-ag-cli", "humanify-ag-core", "humanify-ag-index"] {
        sources(&crates.join(name).join("src"), &mut files);
    }
    for path in REPLAYED.iter().chain(NOT_REPLAYED) {
        assert!(crates.join(format!("{path}.rs")).is_file(), "{path}.rs");
    }
    let mut bad = Vec::new();
    let mut seen = 0;
    for file in files {
        let rel = file.strip_prefix(crates).unwrap().to_str().unwrap();
        if rel.ends_with("_test.rs") || is_replayed(rel) {
            continue;
        }
        let here = module(rel.trim_end_matches(".rs")).unwrap();
        for path in named_paths(&std::fs::read_to_string(&file).unwrap()) {
            let Some(path) = from_crate_root(&path, &here) else {
                continue;
            };
            let under = |m: &&String| path == **m || path.starts_with(&format!("{m}::"));
            if replayed.iter().any(|m| under(&m)) && !kept.iter().any(|m| under(&m)) {
                seen += 1;
                if !MAY_NAME.contains(&rel) {
                    bad.push(format!("{rel}: {path}"));
                }
            }
        }
    }
    assert!(seen > 0, "the scan finds the driver's own uses");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The path from its crate's root, `here` being the module that names it.
fn from_crate_root(path: &str, here: &str) -> Option<String> {
    for root in ["crate::", "humanify_ag_core::", "humanify_ag_cli::"] {
        if let Some(rest) = path.strip_prefix(root) {
            return Some(rest.to_string());
        }
    }
    let (mut at, mut rest) = (here, path);
    while let Some(up) = rest.strip_prefix("super::") {
        at = at.rsplit_once("::").map_or("", |(outer, _)| outer);
        rest = up;
    }
    if rest == path {
        return None;
    }
    Some(if at.is_empty() {
        rest.to_string()
    } else {
        format!("{at}::{rest}")
    })
}

#[test]
fn a_nested_use_names_every_path_in_it() {
    let text = "use crate::emit::{align, cjs::{babel::x, startup}};\n// crate::a::b\nlet y = super::z::f(1);";
    let got = named_paths(text);
    for path in [
        "crate::emit::align",
        "crate::emit::cjs::babel::x",
        "crate::emit::cjs::startup",
        "super::z::f",
    ] {
        assert!(got.contains(path), "{path}: {got:?}");
    }
    assert!(!got.contains("crate::a::b"));
    let root = |path| from_crate_root(path, "emit::load_order");
    assert_eq!(root("super::align::x"), Some("emit::align::x".to_string()));
    assert_eq!(root("std::fs"), None);
}
