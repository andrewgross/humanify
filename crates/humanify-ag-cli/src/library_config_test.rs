//! The ONE library decision (config sweep step 6;
//! docs/library-matching-config.md §2): `--library-matching off|report|
//! names` + `--library-index`, `[library] unnamed`, and the lookup's and
//! discovery's tunables as `[library]` keys. Every refusal before any work.

use crate::config::{API_KEY_VAR, Config, ConfigFile, LibraryMatching, Unnamed};
use crate::surface::{PipelineParse, parse_pipeline};

fn build(argv: &[&str], toml: &str) -> Result<Config, Vec<String>> {
    let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
    let PipelineParse::Run { input, opts } = parse_pipeline(&argv) else {
        panic!("{argv:?} did not parse");
    };
    let f = ConfigFile::check("cfg.toml", toml).expect("valid");
    Config::build(&input, &opts, Some(&f), |n| {
        (n == API_KEY_VAR).then(|| "k".to_string())
    })
}

fn refused(argv: &[&str], toml: &str, want: &str) {
    let errs = build(argv, toml).expect_err("must be refused");
    assert!(
        errs.iter().any(|e| e.contains(want)),
        "want {want:?}: {errs:?}"
    );
}

/// A scratch index directory with a manifest (stamps from `edit`).
struct Index(std::path::PathBuf);

impl Index {
    fn new(tag: &str, edit: impl Fn(&mut serde_json::Value)) -> Index {
        use humanify_ag_core::libindex::format::{INDEX_FORMAT, fingerprint_versions};
        let dir = std::env::temp_dir().join(format!("lib-cfg-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut m = serde_json::json!({
            "format": INDEX_FORMAT, "asOf": "2026-10-11",
            "fingerprints": fingerprint_versions(),
            "registry": {"earliestFetch": null, "latestFetch": null, "packuments": {}},
            "slices": [], "packages": [], "refused": [], "shards": {}, "tables": {}, "data": {}
        });
        edit(&mut m);
        std::fs::write(dir.join("manifest.json"), m.to_string()).unwrap();
        Index(dir)
    }
    fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A scratch library-index STORE: empty, or holding one id-named index.
struct Store(std::path::PathBuf);

impl Store {
    fn new(tag: &str, with_index: bool) -> Store {
        let dir = std::env::temp_dir().join(format!("lib-store-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        if with_index {
            let ix = dir.join("cd".repeat(32));
            std::fs::create_dir_all(&ix).unwrap();
            std::fs::write(ix.join("manifest.json"), "{}").unwrap();
        }
        Store(dir)
    }
    fn toml(&self) -> String {
        format!(
            "[library]\nindex_store_dir = {:?}\n",
            self.0.display().to_string()
        )
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_default_is_names_searching_the_working_directory_store_and_leave() {
    // Names mode is the default. With no index passed, the run searches its
    // store, which lives under the WORKING directory, and builds none
    // unless asked.
    let c = build(&["in.js"], "").unwrap();
    assert_eq!(c.library.matching, LibraryMatching::Names);
    assert!(!c.library.index_from_bundle, "the run-time build is opt-in");
    assert!(c.library.runs_index_machinery());
    assert_eq!(
        c.library.index_store_root(),
        std::env::current_dir()
            .unwrap()
            .join(".humanify/library-index")
    );
    assert_eq!(c.library.unnamed, Unnamed::Leave);
    assert!(c.library.skips_libraries());
}

#[test]
fn an_absolute_store_dir_is_used_as_given() {
    let c = build(&["in.js", "--library-index-store", "/abs/store"], "").unwrap();
    assert_eq!(
        c.library.index_store_root(),
        std::path::PathBuf::from("/abs/store")
    );
}

#[test]
fn names_with_an_empty_store_and_no_index_is_no_problem_before_work() {
    // Which index a run needs is a question of
    // the bundle's KIND, and the kind is detection's answer — so the empty
    // store is not refused at the parse point. The run decides after
    // detection: no index for its kind skips library name matching with one
    // line (or builds one, with --library-index-from-bundle).
    let empty = Store::new("empty", false);
    for argv in [
        &["in.js"][..],
        &["in.js", "--library-matching", "report"][..],
    ] {
        let c = build(argv, &empty.toml()).unwrap();
        assert_eq!(c.library_index_problem(), None, "{argv:?}");
    }
}

#[test]
fn a_store_holding_an_index_is_no_problem() {
    let full = Store::new("full", true);
    let c = build(&["in.js"], &full.toml()).unwrap();
    assert_eq!(c.library_index_problem(), None);
}

#[test]
fn the_from_bundle_flag_opts_into_the_run_time_build() {
    // The flag (or its key) is the ONLY way to the run-time build; the
    // build answers at run time, so an empty store is no problem with it.
    let empty = Store::new("from-bundle", false);
    let c = build(&["in.js", "--library-index-from-bundle"], &empty.toml()).unwrap();
    assert!(c.library.index_from_bundle);
    assert!(c.library.runs_index_machinery());
    assert_eq!(c.library_index_problem(), None);
    let c = build(&["in.js"], "[library]\nindex_from_bundle = true\n").unwrap();
    assert!(c.library.index_from_bundle);
}

#[test]
fn the_from_bundle_flag_is_refused_where_it_would_be_ignored() {
    refused(
        &[
            "in.js",
            "--library-index-from-bundle",
            "--library-matching",
            "off",
        ],
        "",
        "--library-index-from-bundle given with --library-matching off",
    );
    refused(
        &[
            "in.js",
            "--library-index-from-bundle",
            "--library-index",
            "ix",
        ],
        "",
        "--library-index-from-bundle given with --library-index",
    );
}

#[test]
fn the_retired_index_build_key_is_refused() {
    // library.index_build (off | auto) is replaced by the flag; no alias.
    assert!(
        ConfigFile::check("cfg.toml", "[library]\nindex_build = \"auto\"\n").is_err(),
        "an unknown key"
    );
}

#[test]
fn library_matching_off_is_the_opt_out_and_never_runs_the_machinery() {
    // The opt-out is the existing flag: it never searches the store, so
    // an empty one is no problem.
    let c = build(&["in.js", "--library-matching", "off"], "").unwrap();
    assert_eq!(c.library.matching, LibraryMatching::Off);
    assert!(!c.library.runs_index_machinery());
    assert_eq!(c.library_index_problem(), None, "off never opens an index");
    let c = build(&["in.js"], "[library]\nmatching = \"off\"\n").unwrap();
    assert_eq!(c.library.matching, LibraryMatching::Off);
    assert!(!c.library.runs_index_machinery());
}

#[test]
fn unnamed_model_is_the_old_no_skip_libraries() {
    let c = build(&["in.js"], "[library]\nunnamed = \"model\"\n").unwrap();
    assert!(!c.library.skips_libraries());
    let c = build(&["in.js"], "[library]\nunnamed = \"leave\"\n").unwrap();
    assert!(c.library.skips_libraries());
    assert!(
        ConfigFile::check("cfg.toml", "[library]\nunnamed = \"skip\"\n").is_err(),
        "only leave | model"
    );
}

#[test]
fn names_needs_no_unlock() {
    let ix = Index::new("names", |_| {});
    let c = build(
        &[
            "in.js",
            "--library-matching",
            "names",
            "--library-index",
            ix.path(),
        ],
        "",
    )
    .expect("names is a mode like any other since exp171");
    assert_eq!(c.library.matching, LibraryMatching::Names);
    assert!(!c.library.runs_index_machinery(), "an explicit index wins");
    assert_eq!(c.library_index_problem(), None);
}

#[test]
fn the_retired_unlock_key_is_refused() {
    // library.names_unlocked lifted a refusal that no longer exists: the
    // key is deleted, and a file that still sets it fails loud.
    assert!(
        ConfigFile::check("cfg.toml", "[library]\nnames_unlocked = true\n").is_err(),
        "an unknown key"
    );
}

#[test]
fn an_index_with_matching_off_is_refused_as_a_conflict() {
    // With the default (names) an index is simply the index to use.
    let c = build(&["in.js", "--library-index", "ix"], "").unwrap();
    assert_eq!(c.library.matching, LibraryMatching::Names);
    assert!(!c.library.runs_index_machinery(), "an explicit index wins");
    refused(
        &[
            "in.js",
            "--library-index",
            "ix",
            "--library-matching",
            "off",
        ],
        "",
        "--library-index given with --library-matching off",
    );
    refused(
        &[
            "in.js",
            "--library-index",
            "ix",
            "--library-matching",
            "off",
        ],
        "",
        "the index would be silently ignored",
    );
}

#[test]
fn an_unknown_mode_is_refused() {
    refused(
        &["in.js", "--library-matching", "on"],
        "",
        "--library-matching must be one of: off, report, names (got \"on\")",
    );
}

#[test]
fn the_flag_and_the_file_must_agree() {
    refused(
        &[
            "in.js",
            "--library-matching",
            "report",
            "--library-index",
            "a",
        ],
        "[library]\nmatching = \"off\"\n",
        "config conflict: library.matching = \"report\" (--library-matching) vs \"off\"",
    );
}

#[test]
fn a_missing_unreadable_or_stale_index_is_refused_before_work() {
    let report = |ix: &str| {
        build(
            &[
                "in.js",
                "--library-matching",
                "report",
                "--library-index",
                ix,
            ],
            "",
        )
        .expect("the parse accepts it")
        .library_index_problem()
    };
    let missing = report("/nonexistent/index").expect("refused");
    assert!(missing.contains("no such directory"), "{missing}");
    let unreadable = Index::new("unreadable", |_| {});
    std::fs::write(unreadable.0.join("manifest.json"), "{not json").unwrap();
    let e = report(unreadable.path()).expect("refused");
    assert!(e.contains("is not an index manifest"), "{e}");
    let fine = Index::new("fine", |_| {});
    assert_eq!(report(fine.path()), None);
    for (field, stale) in [
        ("format", "humanify-library-index/0"),
        ("module", "vendor-content-key/1"),
        ("units", "units/1"),
        ("literals", "literals/0"),
    ] {
        let ix = Index::new(field, |m| {
            if field == "format" {
                m["format"] = stale.into();
            } else {
                m["fingerprints"][field] = stale.into();
            }
        });
        let e = report(ix.path()).expect("stale is refused");
        assert!(
            e.contains(stale) && e.contains("this binary reads"),
            "{field}: {e}"
        );
        assert!(e.contains("rebuild"), "{e}");
    }
}

#[test]
fn an_index_id_resolves_under_the_store_or_is_refused() {
    let store = Index::new("store", |_| {});
    let id = "ab".repeat(32);
    let inner = store.0.join(&id);
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::copy(store.0.join("manifest.json"), inner.join("manifest.json")).unwrap();
    let argv = [
        "in.js",
        "--library-matching",
        "report",
        "--library-index",
        &id,
    ];
    let no_store = build(&argv, "")
        .unwrap()
        .library_index_problem()
        .expect("refused");
    assert!(no_store.contains("needs library.index_store"), "{no_store}");
    let toml = format!("[library]\nindex_store = {:?}\n", store.path());
    assert_eq!(build(&argv, &toml).unwrap().library_index_problem(), None);
}

/// `library.lookup.agreement` is the one library rule a run chooses; the
/// rest of the lookup and discovery settings are the shipped ones, and the
/// keys that once switched them are unknown.
#[test]
fn only_the_claim_rule_is_a_key() {
    use humanify_ag_core::libindex::lookup::LookupRules;
    let d = build(&["in.js"], "").unwrap();
    assert_eq!(
        format!("{:?}", d.library.rules()),
        format!("{:?}", LookupRules::recommended())
    );
    assert!(!d.library.rules().agreement, "the structural rule");
    let c = build(&["in.js"], "[library.lookup]\nagreement = true\n").unwrap();
    assert!(c.library.rules().agreement);
    for retired in [
        "[library.lookup]\nsupport = 0\n",
        "[library.lookup.targeted]\nmin_nodes = 25\n",
        "[library.discovery]\nveto_support = \"all-rules\"\n",
    ] {
        assert!(ConfigFile::check("cfg.toml", retired).is_err(), "{retired}");
    }
}
