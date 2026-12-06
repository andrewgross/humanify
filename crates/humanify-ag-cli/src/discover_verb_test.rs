//! `humanify-ag discover` — the library-matching score's instrument, on a
//! committed Bun fixture looked up in an index built from that fixture's
//! own unit prints (so every statement the lookup can reach is "indexed"):
//! the rule flag reaches the lookup, the unit listing is parallel to the
//! graph, two runs are byte-identical, and an unreadable index fails loud.

use std::path::{Path, PathBuf};

use humanify_ag_core::libindex::format::{Manifest, UnitRow, fingerprint_versions};
use serde_json::Value;

use crate::config::{ConfigFile, Library, library_from_file};
use crate::discover_verb::{DiscoverArgs, discover};

/// The `[library]` settings a config text gives (empty: the defaults).
fn library(toml: &str) -> Library {
    let f = ConfigFile::check("cfg.toml", toml).expect("a valid config");
    library_from_file(Some(&f)).expect("valid")
}

/// The rule under REPORT matching — the library score's instrument mode
/// (experiments/096-library-matching-score/run.py pins it since exp171,
/// when names became the default and a names request began reading the
/// index's module answers).
fn rule(name: &str) -> Library {
    match name {
        "agreement" => {
            library("[library]\nmatching = \"report\"\n[library.lookup]\nagreement = true\n")
        }
        "structural" => library("[library]\nmatching = \"report\"\n"),
        other => panic!("{other}"),
    }
}

fn fixture() -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../test/e2e/fixtures/bun-mixed/build/v1.0.0/build/index.js");
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// An index holding every unit print of `code`, owned by `fixture-lib`.
fn self_index(code: &str, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("humanify-discover-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let allocator = oxc_allocator::Allocator::default();
    let ingest = humanify_ag_core::ingest::Ingest::parse_unambiguous(&allocator, code);
    let tc = humanify_ag_core::toolchain::resolve_toolchain(
        &humanify_ag_core::detect::detect_bundle(code),
        None,
        None,
    );
    let prints = humanify_ag_core::libindex::units::bundle_unit_prints(
        code,
        &ingest,
        tc.layout.piece,
        tc.module_wrappers.piece,
        tc.interop.piece,
    );
    let rows: Vec<UnitRow> = prints
        .iter()
        .map(|(_, p)| UnitRow {
            hash: p.whole.hash.clone(),
            owner: "fixture-lib".into(),
            file: "index.js".into(),
            nodes: p.whole.nodes,
            content: p.whole.content,
            module_bytes: 100,
            versions: vec![("1.0.0".into(), "1.0.0".into())],
        })
        .collect();
    let units = [("bun-bun-cjs-min".to_string(), rows)]
        .into_iter()
        .collect();
    for (name, bytes) in
        humanify_ag_core::libindex::table::lookup_files(&units, Some(&Default::default()), &[])
            .unwrap()
    {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let manifest = Manifest {
        format: humanify_ag_core::libindex::format::INDEX_FORMAT.into(),
        as_of: "lab".into(),
        fingerprints: fingerprint_versions(),
        registry: Default::default(),
        slices: vec![humanify_ag_core::libindex::format::SliceRecord {
            slice: "bun-bun-cjs-min".into(),
            recipe: "bun:target=bun,format=cjs,minify".into(),
            default_for_bundler: true,
            bundler: "bun".into(),
            version: "1.4.0".into(),
            recipe_version: humanify_ag_core::libindex::format::RECIPE_VERSION.into(),
            published: None,
            newest_at_as_of: None,
            bundler_after_as_of: false,
        }],
        packages: vec![],
        refused: vec![],
        shards: Default::default(),
        tables: Default::default(),
        data: Default::default(),
    };
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_string(&manifest).unwrap(),
    )
    .unwrap();
    dir
}

fn index_claims(doc: &Value) -> usize {
    doc["libraryDiscovery"]["claims"]
        .as_array()
        .map(|cs| {
            cs.iter()
                .filter(|c| c["evidence"]["kind"] == "index")
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn the_rule_reaches_the_lookup_and_the_units_are_listed() {
    let code = fixture();
    let ix = self_index(&code, "rule");
    let run = |name: &str, unit_prints: bool| {
        discover(
            &code,
            None,
            &DiscoverArgs {
                input: "fixture",
                library_index: ix.to_str(),
                library: &rule(name),
                bundler: None,
                unit_prints,
                call_context: false,
                bundle_order: false,
                work_dir: None,
            },
        )
        .expect("runs")
    };
    let structural = run("structural", true);
    assert_eq!(structural["toolchain"]["slice"], "bun-bun-cjs-min");
    assert_eq!(
        structural["recipe"]["detected"], "bun:target=bun,format=cjs,minify",
        "the fixture's `// @bun @bun-cjs` banner"
    );
    assert_eq!(
        structural["detected"]["bundler"], "bun",
        "the detector's verdict"
    );
    assert!(index_claims(&structural) > 0, "the fixture indexes itself");
    assert_eq!(
        index_claims(&run("agreement", false)),
        0,
        "no literal table: the agreement rule never agrees"
    );
    let d = &structural["libraryDiscovery"];
    assert_eq!(
        d["unitRows"].as_array().map(Vec::len),
        d["graph"]["units"].as_u64().map(|n| n as usize),
        "one row per graph unit"
    );
    assert_eq!(d["indexId"].as_str().map(str::len), Some(64));
    assert_eq!(structural, run("structural", true), "deterministic");
    std::fs::remove_dir_all(&ix).ok();
}

#[test]
fn a_bad_setting_or_an_unreadable_index_fails_the_verb() {
    let code = fixture();
    let agreement = rule("agreement");
    let args = |library_index| DiscoverArgs {
        input: "fixture",
        library_index,
        library: &agreement,
        bundler: None,
        unit_prints: false,
        call_context: false,
        bundle_order: false,
        work_dir: None,
    };
    assert!(discover(&code, None, &args(Some("/nonexistent/index"))).is_err());
    assert!(
        discover(&code, None, &args(None)).is_ok(),
        "no index: evidence seeds only"
    );
    // The lab knobs are config keys, refused like any other.
    let bad = ConfigFile::check("cfg.toml", "[library.lookup]\ncover = 1.5\n").expect_err("x");
    assert_eq!(
        bad,
        ["cfg.toml: library.lookup.cover = 1.5 is outside 0..1"]
    );
    assert!(crate::discover_verb::library_settings(Some("/nonexistent/c.toml")).is_err());
}

#[test]
fn the_default_settings_are_the_shipped_recommendation() {
    use humanify_ag_core::libdetect::discovery::{DiscoveryOptions, DiscoveryRequest};
    use humanify_ag_core::libindex::lookup::{LibraryIndex, LookupRules};
    let ix = LibraryIndex::from_rows(vec![], vec![]);
    let l = library("");
    assert_eq!(
        format!("{:?}", l.rules()),
        format!("{:?}", LookupRules::recommended())
    );
    assert_eq!(
        format!("{:?}", l.discovery_options()),
        format!("{:?}", DiscoveryOptions::recommended())
    );
    let ours = l.discovery_request(Some(&ix)).lookup().expect("an index");
    let today = DiscoveryRequest {
        index: Some(&ix),
        rules: Some(LookupRules::recommended()),
        ..DiscoveryRequest::default()
    }
    .lookup()
    .expect("an index");
    assert_eq!(format!("{:?}", ours.rules), format!("{:?}", today.rules));
    assert_eq!(
        format!("{:?}", ours.targeted),
        format!("{:?}", today.targeted)
    );
}

#[test]
fn the_bundler_override_resolves_the_slice_and_the_verdict_is_kept() {
    // The fixture without its `// @bun` pragma (Bun writes none for
    // --target node: the exp096 held-out apps) reads as Bun by its module
    // helper's shape (finding #96; before it, esbuild by helper names).
    // The pipeline's `--bundler` picks the toolchain against that verdict,
    // and the detector's own verdict is kept beside it.
    let full = fixture();
    let code = full.split_once('\n').expect("a pragma line").1;
    let run = |bundler| {
        discover(
            code,
            None,
            &DiscoverArgs {
                input: "plain",
                library_index: None,
                library: &rule("agreement"),
                bundler,
                unit_prints: false,
                call_context: false,
                bundle_order: false,
                work_dir: None,
            },
        )
    };
    let doc = run(Some("esbuild")).expect("runs with the override");
    assert_eq!(doc["detected"]["bundler"], "bun");
    assert_eq!(
        doc["recipe"]["detected"],
        "esbuild:target=?,format=?,minify"
    );
    assert_eq!(doc["bundlerOverride"], "esbuild");
    assert!(
        run(Some("rollup-ish")).is_err(),
        "an unknown name fails loud"
    );
}

#[test]
fn a_bundle_no_module_helper_wraps_is_discovered_statement_by_statement() {
    // No module the unpacker recognises: the one-file floor. Its
    // statements are still the bundle's (exp105: rollup's scope-hoisted
    // output, a helper-less build): discovery runs over them.
    let doc = discover(
        "var a = function (e) { return e + 1; };\nvar b = a(2);\n",
        None,
        &DiscoverArgs {
            input: "plain",
            library_index: None,
            library: &rule("agreement"),
            bundler: Some("bun"),
            unit_prints: true,
            call_context: false,
            bundle_order: false,
            work_dir: None,
        },
    )
    .expect("runs");
    assert!(doc["noDiscovery"].is_null(), "{doc}");
    assert_eq!(
        doc["libraryDiscovery"]["unitRows"].as_array().map(Vec::len),
        Some(2),
        "{doc}"
    );
}

#[test]
fn a_bundle_that_does_not_parse_reports_that_no_discovery_ran() {
    let doc = discover(
        "var a = function (e { return e + 1; };\n",
        None,
        &DiscoverArgs {
            input: "broken",
            library_index: None,
            library: &rule("agreement"),
            bundler: Some("rollup"),
            unit_prints: true,
            call_context: false,
            bundle_order: false,
            work_dir: None,
        },
    )
    .expect("runs");
    assert!(doc["libraryDiscovery"].is_null());
    assert!(
        doc["noDiscovery"]
            .as_str()
            .is_some_and(|r| r.contains("no library discovery")),
        "{doc}"
    );
}

#[test]
fn webpack_and_rollup_bundles_are_discovered_with_their_own_grammar() {
    // exp105: webpack's adapter is webcrack (a subprocess the verb never
    // needs) and rollup has none: discovery runs on the raw bundle, cut by
    // the bundler's grammar — every module body's statements are units.
    for (code, bundler, body) in [
        (
            include_str!("../../../test/fixtures/bundlers/webpack5-terser.js.fixture"),
            "webpack",
            "LazyBody",
        ),
        (
            include_str!("../../../test/fixtures/bundlers/rollup4-terser.js.fixture"),
            "rollup",
            "LazyBody",
        ),
    ] {
        for forced in [Some(bundler), None] {
            let doc = discover(
                code,
                None,
                &DiscoverArgs {
                    input: bundler,
                    library_index: None,
                    library: &rule("structural"),
                    bundler: forced,
                    unit_prints: true,
                    call_context: false,
                    bundle_order: false,
                    work_dir: None,
                },
            )
            .expect("runs");
            assert_eq!(doc["toolchain"]["bundler"], bundler, "{forced:?}");
            assert!(doc["noDiscovery"].is_null(), "{doc}");
            let rows = doc["libraryDiscovery"]["unitRows"]
                .as_array()
                .expect("unit rows");
            assert!(
                rows.iter().any(|r| r["kind"] == body),
                "{bundler}: module bodies are units"
            );
        }
    }
}

#[test]
fn a_bundle_whose_recipe_the_index_lacks_fails_the_instrument() {
    // The fixture's index holds only its own target-bun slice; the same
    // code without its banner is a --target node build: no slice, and the
    // instrument refuses (a score without its index would read as a zero).
    let full = fixture();
    let ix = self_index(&full, "noslice");
    let code = full.split_once('\n').expect("a pragma line").1;
    let err = discover(
        code,
        None,
        &DiscoverArgs {
            input: "plain",
            library_index: ix.to_str(),
            library: &rule("structural"),
            bundler: Some("bun"),
            unit_prints: false,
            call_context: false,
            bundle_order: false,
            work_dir: None,
        },
    )
    .expect_err("no slice for bun:target=node")
    .to_string();
    assert!(err.contains("no slice for recipe bun:target=node"), "{err}");
}

/// A names-mode run reads the index's whole-module answers (library-names
/// plan step 4, exp156): the request says where they live, so the unpack
/// can place wholly claimed factories at the index's vendor paths. The
/// request is the ONE builder both the pipeline and this verb use — a
/// names run through the verb once silently placed nothing (zero
/// `indexPath` rows across 120 bun-corpus bundles) because only the
/// pipeline attached the source.
#[test]
fn a_names_request_carries_the_index_module_answers() {
    let code = fixture();
    let ix_dir = self_index(&code, "answers");
    let names = library("");
    assert_eq!(
        names.matching,
        crate::config::LibraryMatching::Names,
        "names is the default (exp171)"
    );
    let recipe = {
        let detection = humanify_ag_core::detect::detect_bundle(&code);
        let toolchain = humanify_ag_core::toolchain::resolve_toolchain(&detection, None, None);
        humanify_ag_core::libindex::recipe::detect_recipe(
            &code,
            toolchain.bundler,
            toolchain.minifier,
        )
    };
    let index = humanify_ag_core::libindex::lookup::LibraryIndex::load(
        crate::index_files::IndexDir::boxed(&ix_dir),
        &recipe,
        humanify_ag_core::libindex::recipe::TerserSlices::Off,
    )
    .expect("the fixture self-index loads");
    let request = names.discovery_request(Some(&index));
    assert!(request.list_units, "names reads the claim rows");
    assert!(request.placement_groups, "names asks for the groups");
    let source = request
        .module_answers
        .expect("names reads the index's whole-module answers");
    assert!(
        std::ptr::addr_eq(source.files, index.files.as_ref()),
        "the answers are read from the files the index was loaded from"
    );
    assert_eq!(source.slice, index.slice);
    // Every other mode asks for claims, never for answers.
    for report in [
        library("[library]\nmatching = \"report\"\n"),
        library("[library]\nmatching = \"off\"\n"),
    ] {
        assert!(
            report
                .discovery_request(Some(&index))
                .module_answers
                .is_none(),
            "report/off never read answers"
        );
    }
    std::fs::remove_dir_all(&ix_dir).ok();
}

#[test]
fn the_declared_own_packages_reach_the_discovery_request() {
    let declared = library("[library]\nown_packages = [\"@acme/cli\", \"@acme/sdk\"]\n");
    assert_eq!(
        declared.discovery_request(None).own_packages,
        ["@acme/cli".to_string(), "@acme/sdk".to_string()]
    );
    assert!(
        library("[library]\nmatching = \"report\"\n")
            .discovery_request(None)
            .own_packages
            .is_empty(),
        "none by default"
    );
}
