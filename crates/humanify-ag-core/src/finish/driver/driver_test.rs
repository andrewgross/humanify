//! The finish driver's tests: the SPAN coverage (perf-instrumentation)
//! and the manifest gate (feat/esbuild-unpack).
// io: test code reads fixtures and writes scratch trees; it is not the pipeline
#![allow(clippy::disallowed_methods, clippy::let_underscore_must_use)]

//! The finish driver's SPAN coverage (docs/perf-inventory.md item 3):
//! `split:finish` was 40 s of serial work per with-prior hop with NO
//! internal spans — relink vs the reconcile's ledger read vs the
//! per-file reconcile vs the apply vs the carry was not measurable. The
//! reconcile+carry half is pinned here over the wp54 fixture's tree
//! materialized on disk, through the same disk-I/O driver
//! ([`super::reconcile_post_split`]) the pipeline calls; the relink half
//! needs a Bun manifest and is covered by the pipeline-level test
//! (crates/humanify-ag-cli/tests/pipeline_stages.rs).

//! The manifest gate's doc:
//! The finish driver's manifest gate: the re-link reads the vendor record
//! THIS run's adapter wrote — either bundler adapter's (the format is
//! shared; the esbuild adapter advertises the runnable split the same way
//! bun's does) — and never a record an earlier run left on disk (R6).

use humanify_ag_io::diff::compute_normal_diff as gnu_diff;
use std::fs;
use std::path::PathBuf;

use super::{
    FinishReport, FinishSwitches, leftover_vendor_files, reconcile_post_split, this_runs_manifest,
};
use crate::modules::NameSource;
use crate::modules::vendor_names::{BunModulesManifest, ManifestEntry};

/// One scratch output tree with the fixture's files materialized where
/// the driver reads them (the prior side is in memory).
struct Scratch(PathBuf);
impl Scratch {
    fn new(tag: &str) -> Scratch {
        let root = std::env::temp_dir().join(format!(
            "humanify-finish-spans-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let out = root.join("out");
        std::fs::create_dir_all(out.join(".humanify")).unwrap();
        Scratch(out)
    }
    fn write(&self, root: &std::path::Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
    }
}
#[test]
fn the_finish_reconcile_records_its_constituent_spans() {
    let _guard = crate::profiling::SPAN_TEST_LOCK.lock().unwrap();
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test/parity/wp54-postsplit.json");
    let raw = std::fs::read_to_string(&path).unwrap();
    let fx: serde_json::Value = serde_json::from_str(&raw).unwrap();
    // The probe's ledger with the `hashVersion` this binary always writes
    // (the spans recorded here are independent of the ledger's key order).
    let mut ledger = fx["ledgerIn"].clone();
    ledger["hashVersion"] = serde_json::json!(3);
    let s = Scratch::new("wp54");
    s.write(&s.0, ".humanify/split-ledger.json", &ledger.to_string());
    s.write(
        &s.0,
        ".humanify/humanified.js",
        fx["bundle"].as_str().unwrap(),
    );
    for (file, text) in fx["fresh"].as_object().unwrap() {
        s.write(&s.0, file, text.as_str().unwrap());
    }
    let prior = crate::prior_tree::PriorFiles::new(
        fx["prior"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(file, text)| (file.clone(), text.as_str().unwrap().as_bytes().to_vec()))
            .collect(),
    );
    let profiler = crate::profiling::Profiler::new(true);
    profiler.install_global();
    let mut report = FinishReport::default();
    let mut tree = crate::output_tree::disk_test::tree_on_disk(&s.0);
    let result = reconcile_post_split(
        &mut tree,
        Some(&prior),
        FinishSwitches::default(),
        super::PostSplitRules {
            name_profile: crate::rename::name_profile::NameProfile::Bun,
            prior_names: &crate::rename::prior_names::PriorNameRule::NoPrior,
            never_rename: crate::rename::eligibility::NeverRename::UNIVERSAL,
            differ: &gnu_diff,
            pieces: &std::collections::HashMap::new(),
        },
        crate::toolchain::BundleLayout::SingleWrapperFunction,
        &mut report,
    )
    .expect("the reconcile runs");
    crate::output_tree::disk_test::write(&tree);
    let profile = profiler.finalize(None);
    crate::profiling::Profiler::uninstall_global();
    // The fixture's regime: one file considered, one changed, renames to
    // carry — so the apply and the carry really ran.
    let result = result.expect("a with-prior reconcile");
    assert_eq!(
        result.result.stats.changed, 1,
        "the fixture changes one file"
    );
    assert!(
        !result.result.renames.is_empty(),
        "the fixture restores names"
    );
    assert!(result.carry.is_some(), "the carry ran");
    let names: Vec<&str> = profile
        .spans
        .iter()
        .map(|s| s.name.as_str())
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    for expected in [
        "split:finish:reconcile-ledger",
        "split:finish:reconcile",
        "split:finish:reconcile-apply",
        "split:finish:carry",
    ] {
        assert!(
            names.contains(&expected),
            "span {expected} missing: {names:?}"
        );
    }
    // The observation-only guard: the spans changed no outcome — the
    // report still carries the restore line (the pipeline prints these).
    assert!(
        report
            .messages
            .iter()
            .any(|m| m.contains("restored") && m.contains("prior name")),
        "the messages survive: {:?}",
        report.messages
    );
}

// ---- the manifest gate's tests (feat/esbuild-unpack) ----

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> TempDir {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "humanify-finish-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(dir.join("vendor")).unwrap();
        TempDir(dir)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}
/// A vendor record with the given adapter stamp and one factory, as the
/// run's adapter hands it down.
fn record(adapter: &'static str) -> BunModulesManifest {
    BunModulesManifest {
        adapter,
        hash_version: 3,
        runtime_file: Some("runtime.js".into()),
        legal_comments: Vec::new(),
        factories: vec![ManifestEntry {
            file_name: "vendor/lib_aaaaaaaa.js".into(),
            name: "lib_aaaaaaaa".into(),
            name_source: "fallback",
            run_source: NameSource::Fallback,
            structural_hash: "aaaaaaaaaaaaaaaa".into(),
            runtime_identifier: Some("lib_aaaaaaaa".into()),
            source_path: None,
            identity: None,
            hash_ordinal: None,
            captures: Vec::new(),
        }],
    }
}
#[test]
fn the_manifest_gate_accepts_both_bundler_adapters() {
    let bun_record = record("bun");
    let bun = this_runs_manifest(Some(&bun_record)).expect("bun record loads");
    assert_eq!(bun.factories.len(), 1);
    // The esbuild adapter writes the same format under its own stamp —
    // the relink machinery is shared.
    let esbuild_record = record("esbuild");
    let esbuild =
        this_runs_manifest(Some(&esbuild_record)).expect("the esbuild record loads the same way");
    assert_eq!(esbuild.factories.len(), 1);
    assert_eq!(esbuild.runtime_file.as_deref(), Some("runtime.js"));
}
#[test]
fn unknown_adapter_stamps_still_decline() {
    assert!(this_runs_manifest(Some(&record("webcrack"))).is_none());
    assert!(this_runs_manifest(None).is_none());
}

/// R6: a run that wrote no vendor record re-links nothing, whatever record
/// an earlier run left in the folder — and names the earlier run's files.
#[test]
fn an_earlier_runs_record_on_disk_is_never_this_runs() {
    let dir = TempDir::new("stale");
    fs::write(
        dir.0.join("vendor/_bun-modules.json"),
        serde_json::to_string(&record("bun")).unwrap(),
    )
    .unwrap();
    fs::write(
        dir.0.join("vendor/lib_aaaaaaaa.js"),
        "module.exports = 1;\n",
    )
    .unwrap();
    assert!(this_runs_manifest(None).is_none());
    let on_disk = crate::output_tree::disk_test::tree_on_disk(&dir.0);
    assert_eq!(
        leftover_vendor_files(&on_disk, None, &[]),
        vec!["vendor/_bun-modules.json", "vendor/lib_aaaaaaaa.js"]
    );
    // The same files are THIS run's when its own record lists them, and a
    // vendor-folder file the split wrote is never a leftover either.
    fs::create_dir_all(dir.0.join("vendor/pkg")).unwrap();
    fs::write(dir.0.join("vendor/pkg/placed.js"), "1;\n").unwrap();
    let own = record("bun");
    assert!(leftover_vendor_files(&on_disk, Some(&own), &["vendor/pkg/placed.js"]).is_empty());
}

// ---- one name per binding: the files, the bundle and the ledger ----

const A_HEAD: &str = "\"use strict\";\nconst b = require(\"./b.js\");\n";

/// A two-file tree: `src/a.js` holds a function and a variable, and
/// `src/b.js` a variable called `cap`.
fn two_file_tree(tag: &str, param: &str, limit: &str) -> (Scratch, crate::prior_tree::PriorFiles) {
    let a = |param: &str, limit: &str| {
        format!(
            "{A_HEAD}function getId({param}) {{\n  return {param}.id + b.cap;\n}}\nvar {limit} = 200;\nfunction over(count) {{\n  return count > {limit};\n}}\n"
        )
    };
    let b = "\"use strict\";\nObject.defineProperty(module.exports, \"cap\", { get: () => cap, enumerable: true, configurable: true });\nvar cap = 7;\n";
    let bundle = format!(
        "(function () {{\n  function getId({param}) {{\n    return {param}.id + cap;\n  }}\n  var {limit} = 200;\n  function over(count) {{\n    return count > {limit};\n  }}\n  var cap = 7;\n}})();\n"
    );
    let s = Scratch::new(tag);
    s.write(&s.0, "src/a.js", &a(param, limit));
    s.write(&s.0, "src/b.js", b);
    s.write(&s.0, ".humanify/humanified.js", &bundle);
    let ledger = serde_json::json!({
        "version": 1,
        "files": ["src/a.js", "src/b.js"],
        "nameToFiles": {},
        "order": ["src/a.js", "src/a.js", "src/a.js", "src/b.js"],
        "hashes": ["h0", "h1", "h2", "h3"],
        "emitHashes": ["h0", "h1", "h2", "h3"],
        "emitNames": [format!("getId,{param}"), limit, "count,over", "cap"],
        "hashVersion": 3,
        "emitIndexes": [0, 1, 2, 3],
    });
    s.write(&s.0, ".humanify/split-ledger.json", &ledger.to_string());
    let prior = crate::prior_tree::PriorFiles::new(
        [
            ("src/a.js".to_string(), a("entity", "cap").into_bytes()),
            ("src/b.js".to_string(), b.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    );
    (s, prior)
}

fn reconciled(
    s: &Scratch,
    prior: &crate::prior_tree::PriorFiles,
) -> (FinishReport, crate::output_tree::OutputTree) {
    let mut report = FinishReport::default();
    let mut tree = crate::output_tree::disk_test::tree_on_disk(&s.0);
    reconcile_post_split(
        &mut tree,
        Some(prior),
        FinishSwitches::default(),
        super::PostSplitRules {
            name_profile: crate::rename::name_profile::NameProfile::Bun,
            prior_names: &crate::rename::prior_names::PriorNameRule::NoPrior,
            never_rename: crate::rename::eligibility::NeverRename::UNIVERSAL,
            differ: &gnu_diff,
            pieces: &std::collections::HashMap::new(),
        },
        crate::toolchain::BundleLayout::SingleWrapperFunction,
        &mut report,
    )
    .expect("the reconcile runs");
    crate::output_tree::disk_test::write(&tree);
    (report, tree)
}

/// The previous file called the parameter `entity` and the variable
/// `cap`. The bundle takes `entity`; it cannot take `cap`, which another
/// file's variable holds there. So the file gets `entity` and keeps
/// `limit`, and the bundle and the ledger say the same.
#[test]
fn a_restored_name_is_written_to_the_file_the_bundle_and_the_ledger_or_to_none() {
    let (s, prior) = two_file_tree("one-name", "obj", "limit");
    let (report, _tree) = reconciled(&s, &prior);
    let read = |rel: &str| fs::read_to_string(s.0.join(rel)).unwrap();
    let file = read("src/a.js");
    let bundle = read(".humanify/humanified.js");
    assert!(
        file.contains("function getId(entity) {\n  return entity.id + b.cap;"),
        "{file}"
    );
    assert!(
        bundle.contains("function getId(entity) {\n    return entity.id + cap;"),
        "{bundle}"
    );
    assert!(
        file.contains("var limit = 200;") && file.contains("count > limit"),
        "{file}"
    );
    assert!(
        bundle.contains("var limit = 200;") && bundle.contains("var cap = 7;"),
        "{bundle}"
    );
    let ledger: serde_json::Value =
        serde_json::from_str(&read(".humanify/split-ledger.json")).unwrap();
    assert_eq!(
        ledger["emitNames"],
        serde_json::json!(["entity,getId", "limit", "count,over", "cap"])
    );
    assert!(
        report
            .messages
            .iter()
            .any(|m| m.contains("not restored") && m.contains("target-in-scope")),
        "{:?}",
        report.messages
    );
}
