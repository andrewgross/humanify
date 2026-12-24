//! The fossil assignment's cases. Bodies
//! come from the real inventory (program-body fixtures — no wrapper at
//! these sizes), hashes are the Rust statement hash (same partition).

use super::{FossilAssignment, FossilOptions, assign_fossil};
use crate::hash::forms::STATEMENT;
use crate::place::ledger::{FossilLedgerModule, StableSplitLedger};
use crate::place::trail::PlacementTrail;
use crate::twins::statement_inventory_with_values;
use serde_json::Value;

struct Body {
    values: Vec<Value>,
    spans: Vec<(u32, u32)>,
    hashes: Vec<String>,
}

fn body_of(lines: &[&str]) -> Body {
    let code = lines.join("\n");
    let (inv, values) = statement_inventory_with_values(
        &code,
        "shipped",
        None,
        crate::toolchain::BundleLayout::SingleWrapperFunction,
    )
    .expect("inventory");
    Body {
        values,
        spans: inv
            .statements
            .iter()
            .map(|s| (s.span.start, s.span.end))
            .collect(),
        hashes: inv.statements.iter().map(|s| s.hash.clone()).collect(),
    }
}

const ESM: &str = "var __esm = (fn, res) => () => (fn && (res = fn(fn = 0)), res);";

fn bundle() -> Body {
    body_of(&[
        ESM,
        "function alphaCore(x) { return x + 1; }",
        "var alphaState;",
        "var init_alpha = __esm(() => { alphaState = alphaCore(1); });",
        "function betaRender(y) { return alphaState + y; }",
        "var betaCache;",
        "var init_beta = __esm(() => { init_alpha(); betaCache = betaRender(2); });",
        "console.log(init_beta);",
    ])
}

fn assign(b: &Body, prior: Option<&StableSplitLedger>) -> FossilAssignment {
    assign_fossil(
        &b.values,
        &b.spans,
        &b.hashes,
        prior,
        FossilOptions::default(),
    )
    .expect("assign")
}

fn ledger(modules: Vec<FossilLedgerModule>) -> StableSplitLedger {
    StableSplitLedger {
        version: 1,
        hash_version: STATEMENT.version,
        fossil_modules: Some(modules),
        ..StableSplitLedger::default()
    }
}

fn folder_of(f: &str) -> &str {
    &f[..f.rfind('/').unwrap_or(0)]
}

#[test]
fn assigns_each_module_to_one_file_and_the_eager_tail_to_bootstrap() {
    let b = bundle();
    let out = assign(&b, None);
    let a = &out.assignment;
    assert_eq!(a.len(), b.values.len());
    assert_eq!(a[2], a[1]);
    assert_eq!(a[3], a[1]);
    assert_ne!(a[1], a[4]);
    assert_eq!(a[6], a[4]);
    assert_eq!(a[7], "src/index.js");
    assert!(a[1].starts_with("src/") && a[1].ends_with("alpha-core.js"));
    assert_eq!(out.fossil_modules.len(), 2);
    assert_eq!(out.fossil_modules[0].file, a[1]);
}

#[test]
fn matched_modules_inherit_their_prior_path_verbatim() {
    let b = bundle();
    let first = assign(&b, None);
    let mut kept = first.fossil_modules[0].clone();
    kept.file = "src/legacy/kept-name.js".into();
    let prior = ledger(vec![kept, first.fossil_modules[1].clone()]);
    let second = assign(&b, Some(&prior));
    assert_eq!(second.assignment[1], "src/legacy/kept-name.js");
    assert_eq!(second.fossil_modules[0].file, "src/legacy/kept-name.js");
}

#[test]
fn throws_loudly_when_the_bundle_records_no_fossils() {
    let b = body_of(&["var a = 1;", "console.log(a);"]);
    let err = assign_fossil(
        &b.values,
        &b.spans,
        &b.hashes,
        None,
        FossilOptions::default(),
    )
    .expect_err("no fossils");
    assert!(err.to_string().contains("no module fossils"), "{err}");
}

#[test]
fn a_barrel_module_anchors_a_folder() {
    let b = body_of(&[
        ESM,
        "function leafAlphaThing(x) { return x; }",
        "var init_a = __esm(() => { leafAlphaThing(1); });",
        "function leafBetaThing(x) { return x; }",
        "var init_b = __esm(() => { leafBetaThing(2); });",
        "var init_bundle = __esm(() => { init_a(); init_b(); });",
        "function useAll() { return 1; }",
        "var init_main = __esm(() => { init_bundle(); useAll(); });",
    ]);
    let out = assign(&b, None);
    let a = &out.assignment;
    assert_eq!(folder_of(&a[1]), folder_of(&a[5]));
    assert_eq!(folder_of(&a[3]), folder_of(&a[5]));
}

#[test]
fn shared_modules_with_identical_importer_sets_group() {
    let b = body_of(&[
        ESM,
        "function sharedOne(x) { return x; }",
        "var init_s1 = __esm(() => { sharedOne(1); });",
        "function sharedTwo(x) { return x; }",
        "var init_s2 = __esm(() => { sharedTwo(2); });",
        "function sharedThree(x) { return x; }",
        "var init_s3 = __esm(() => { sharedThree(3); });",
        "function consumerA() { return 1; }",
        "var init_ca = __esm(() => { init_s1(); init_s2(); init_s3(); consumerA(); });",
        "function consumerB() { return 2; }",
        "var init_cb = __esm(() => { init_s1(); init_s2(); init_s3(); consumerB(); });",
    ]);
    let out = assign(&b, None);
    let a = &out.assignment;
    assert_eq!(folder_of(&a[1]), folder_of(&a[3]));
    assert_ne!(folder_of(&a[1]), "src");
}

#[test]
fn a_flat_file_whose_importers_agree_moves_in_with_them() {
    let b = body_of(&[
        ESM,
        "function helper(x) { return x; }",
        "var init_h = __esm(() => { helper(0); });",
        "function leafA() { return 1; }",
        "var init_a = __esm(() => { init_h(); leafA(); });",
        "function leafB() { return 2; }",
        "var init_b = __esm(() => { init_h(); leafB(); });",
        "function leafC() { return 3; }",
        "var init_c = __esm(() => { init_h(); leafC(); });",
        "function anchor() { return 4; }",
        "var init_anchor = __esm(() => { init_a(); init_b(); init_c(); anchor(); });",
    ]);
    let out = assign(&b, None);
    let a = &out.assignment;
    assert_eq!(folder_of(&a[1]), folder_of(&a[3]));
    assert_ne!(folder_of(&a[1]), "src");
}

fn hoist_src() -> Body {
    body_of(&[
        ESM,
        "function leafA() { return 1; }",
        "var init_a = __esm(() => { leafA(); });",
        "function leafB() { return 2; }",
        "var init_b = __esm(() => { leafB(); });",
        "function leafC() { return 3; }",
        "var init_c = __esm(() => { leafC(); });",
        "function anchorMod() { return 4; }",
        "var init_anchor = __esm(() => { init_a(); init_b(); init_c(); anchorMod(); });",
    ])
}

#[test]
fn a_fresh_file_alone_in_its_folder_is_hoisted() {
    let b = hoist_src();
    let first = assign(&b, None);
    let carried: Vec<FossilLedgerModule> = first.fossil_modules[..3]
        .iter()
        .enumerate()
        .map(|(i, m)| FossilLedgerModule {
            file: format!("src/carried/mod-{i}.js"),
            ..m.clone()
        })
        .collect();
    let out = assign(&b, Some(&ledger(carried)));
    assert_eq!(out.assignment[7], "src/anchor-mod.js");
    assert_eq!(out.stats.hoisted_singletons, 1);
}

#[test]
fn never_hoists_an_inherited_path() {
    let b = hoist_src();
    let first = assign(&b, None);
    let lonely: Vec<FossilLedgerModule> = first
        .fossil_modules
        .iter()
        .enumerate()
        .map(|(i, m)| FossilLedgerModule {
            file: format!("src/lonely-{i}/mod-{i}.js"),
            ..m.clone()
        })
        .collect();
    let out = assign(&b, Some(&ledger(lonely)));
    assert_eq!(out.assignment[1], "src/lonely-0/mod-0.js");
    assert_eq!(out.stats.hoisted_singletons, 0);
}

#[test]
fn keeps_the_folder_when_hoisting_would_collide() {
    let b = hoist_src();
    let first = assign(&b, None);
    let modules: Vec<FossilLedgerModule> = first
        .fossil_modules
        .iter()
        .enumerate()
        .map(|(i, m)| match i {
            3 => FossilLedgerModule {
                hashes: vec!["no-match-1".into(), "no-match-2".into()],
                ..m.clone()
            },
            0 => FossilLedgerModule {
                file: "src/anchor-mod.js".into(),
                ..m.clone()
            },
            _ => FossilLedgerModule {
                file: format!("src/carried/mod-{i}.js"),
                ..m.clone()
            },
        })
        .collect();
    let out = assign(&b, Some(&ledger(modules)));
    assert_eq!(out.assignment[7], "src/anchor-mod/anchor-mod.js");
    assert_eq!(out.stats.hoisted_singletons, 0);
}

fn trail_run(b: &Body, prior: &StableSplitLedger) -> PlacementTrail {
    let mut trail = PlacementTrail::default();
    assign_fossil(
        &b.values,
        &b.spans,
        &b.hashes,
        Some(prior),
        FossilOptions {
            trail: Some(&mut trail),
            ..FossilOptions::default()
        },
    )
    .expect("assign");
    trail
}

#[test]
fn the_trail_records_every_statement_with_hash_keyed_prior_files() {
    let b = bundle();
    let first = assign(&b, None);
    let mut kept = first.fossil_modules[0].clone();
    kept.file = "src/legacy/kept-name.js".into();
    let prior = ledger(vec![kept, first.fossil_modules[1].clone()]);
    let trail = trail_run(&b, &prior);
    for i in 1..b.values.len() {
        assert!(
            trail.rows.iter().any(|r| r.index == i as u64),
            "statement {i} missing"
        );
    }
    let a = trail.rows.iter().find(|r| r.index == 1).expect("row 1");
    assert_eq!(a.file, "src/legacy/kept-name.js");
    assert!(a.placed_by.starts_with("fossil:"), "{}", a.placed_by);
    assert_eq!(a.prior_file.as_deref(), Some("src/legacy/kept-name.js"));
    assert_eq!(a.prior_file_from.as_deref(), Some("hash"));
    let last = (b.values.len() - 1) as u64;
    let eager = trail.rows.iter().find(|r| r.index == last).expect("eager");
    assert_eq!(eager.file, "src/index.js");
    assert_eq!(eager.placed_by, "fossil-eager");
}

#[test]
fn a_statement_whose_hash_lived_in_another_prior_module_stays_there() {
    let b = bundle();
    let first = assign(&b, None);
    let moved_hash = b.hashes[4].clone();
    let mut m0 = first.fossil_modules[0].clone();
    m0.hashes.push(moved_hash.clone());
    m0.file = "src/alpha.js".into();
    let mut m1 = first.fossil_modules[1].clone();
    m1.hashes.retain(|h| *h != moved_hash);
    m1.file = "src/beta.js".into();
    let trail = trail_run(&b, &ledger(vec![m0, m1]));
    // The statement's module is beta's, but the statement itself is
    // unchanged and lived in alpha's file: it stays there.
    let kept = trail.rows.iter().find(|r| r.index == 4).expect("row 4");
    assert_eq!(kept.prior_file.as_deref(), Some("src/alpha.js"));
    assert_eq!(kept.file, "src/alpha.js");
    assert_eq!(kept.placed_by, "fossil:kept-statement");
    let init = trail.rows.iter().find(|r| r.index == 6).expect("row 6");
    assert_eq!(init.file, "src/beta.js");
}

/// The names mode's pre-filled modules record their OWN trail tier: the trail is the one record of
/// what the run itself moved, so a run can state its placed bytes without
/// re-deriving the layout.
#[test]
fn the_trail_records_library_prefilled_modules_as_library_index() {
    let b = bundle();
    let mut trail = PlacementTrail::default();
    assign_fossil(
        &b.values,
        &b.spans,
        &b.hashes,
        None,
        FossilOptions {
            trail: Some(&mut trail),
            library: &[(0, "vendor/zod/index.js".to_string())],
            library_statements: &[],
            ..FossilOptions::default()
        },
    )
    .expect("assign");
    // Module 0 is statements 0-3, the __esm helper declaration included
    // (the fossil extract's partition of the whole body).
    for i in 0..=3u64 {
        let row = trail
            .rows
            .iter()
            .find(|r| r.index == i)
            .expect("module 0 row");
        assert_eq!(row.placed_by, "library-index", "statement {i}");
        assert_eq!(row.file, "vendor/zod/index.js", "statement {i}");
    }
    assert_eq!(
        trail
            .rows
            .iter()
            .filter(|r| r.placed_by == "library-index")
            .count(),
        4
    );
    // Nothing else inherits the tier: the beta module (statements 4-6)
    // still records its fresh fossil names.
    for i in 4..=6u64 {
        let beta = trail.rows.iter().find(|r| r.index == i).expect("beta row");
        assert_eq!(beta.placed_by, "fossil-fresh", "statement {i}");
    }
    let eager = trail.rows.iter().find(|r| r.index == 7).expect("eager");
    assert_eq!(eager.placed_by, "fossil-eager");
}

/// Two modules whose wrappers carry module names (the naming stage's
/// module step, docs/design/module-naming.md): the first is helper-first
/// (`roundToNearest` leads a color module), the second imports it.
fn module_named_bundle() -> Body {
    body_of(&[
        ESM,
        "function roundToNearest(x) { return Math.round(x); }",
        "var spinnerGlyphs;",
        "var initColorUtils = __esm(() => { spinnerGlyphs = roundToNearest(1); });",
        "function themeRender(y) { return spinnerGlyphs + y; }",
        "var themeCache;",
        "var initThemePicker = __esm(() => { initColorUtils(); themeCache = themeRender(2); });",
        "console.log(initThemePicker);",
    ])
}

#[test]
fn a_module_named_wrapper_names_its_file_and_its_folder() {
    let b = module_named_bundle();
    let out = assign(&b, None);
    assert_eq!(out.assignment[1], "src/theme-picker/color-utils.js");
    assert_eq!(out.assignment[4], "src/theme-picker/theme-picker.js");
    assert_eq!(out.stats.module_named_files, 2);
}

#[test]
fn the_ledger_records_each_modules_mechanical_stem() {
    let out = assign(&module_named_bundle(), None);
    let stems: Vec<&str> = out
        .fossil_modules
        .iter()
        .map(|m| m.mechanical_stem.as_str())
        .collect();
    assert_eq!(stems, vec!["round-to-nearest", "theme-render"]);
}

#[test]
fn an_inherited_path_is_never_renamed_by_a_module_name() {
    let b = module_named_bundle();
    let first = assign(&b, None);
    let mut kept = first.fossil_modules[1].clone();
    kept.file = "src/legacy/old-theme.js".into();
    let out = assign(&b, Some(&ledger(vec![kept])));
    assert_eq!(out.assignment[4], "src/legacy/old-theme.js");
    assert_eq!(out.stats.init_kept_files, 1);
    // The unmatched module still takes its module name.
    assert!(
        out.assignment[1].ends_with("/color-utils.js"),
        "{}",
        out.assignment[1]
    );
}

#[test]
fn the_same_stem_match_reads_the_priors_recorded_mechanical_stem() {
    // The prior's file carries a module name, its ledger the first-function
    // stem: the same-file-name tier still pairs the module (a file stem
    // comparison cannot agree once files carry module names). The
    // init is edited, so no init pair is made before the tiers run.
    let lines = |init: &'static str| {
        body_of(&[
            ESM,
            "function betaRender(y) { return y + 1; }",
            "function betaSize(y) { return y.length * 2; }",
            "function betaKeys(y) { return Object.keys(y); }",
            "function betaJoin(a, b) { return [a, b].join(\"-\"); }",
            "var betaCache;",
            init,
            "console.log(init_beta);",
        ])
    };
    let first = assign(
        &lines("var init_beta = __esm(() => { betaCache = betaRender(2); });"),
        None,
    );
    let mut prior = first.fossil_modules[0].clone();
    prior.file = "src/rendering/beta-view.js".into();
    prior.mechanical_stem = "beta-render".into();
    prior.declared = Vec::new();
    prior.tokens = Vec::new();
    let b = lines("var init_beta = __esm(() => { betaCache = [betaRender(2), betaSize(\"\")]; });");
    let out = assign(&b, Some(&ledger(vec![prior])));
    assert_eq!(out.assignment[4], "src/rendering/beta-view.js");
    assert!(
        out.stats
            .match_tiers
            .contains(&("stem-corroborated".to_string(), 1)),
        "{:?}",
        out.stats.match_tiers
    );
}

#[test]
fn a_ts_era_ledgers_fossil_modules_are_refused() {
    // The prior's fossil modules carry another hash function's bytes
    // (hashVersion 1): never matched against the Rust's own hashes, even
    // when the bytes coincide — the module then places as with no prior
    // instead of inheriting `kept-name.js`.
    let b = bundle();
    let first = assign(&b, None);
    let mut kept = first.fossil_modules[0].clone();
    kept.file = "src/legacy/kept-name.js".into();
    let mut prior = ledger(vec![kept, first.fossil_modules[1].clone()]);
    prior.hash_version = 1;
    let second = assign(&b, Some(&prior));
    assert_ne!(second.assignment[1], "src/legacy/kept-name.js");
    assert_eq!(second.assignment, first.assignment);
}

/// No file name comes from a library import: a module
/// whose first declaration is `pathModule23 = require("path")` is named
/// after its next declaration, never `path-module23.js`.
#[test]
fn a_library_import_never_names_a_module() {
    let b = body_of(&[
        ESM,
        "function setupCore() { return 1; }",
        "var init_core = __esm(() => { setupCore(); });",
        "var pathModule23, baseSettingsPath;",
        "var init_settings = __esm(() => { pathModule23 = require(\"path\"); baseSettingsPath = pathModule23.join(\"a\", \"b\"); });",
        "var fsModule2;",
        "var init_fs = __esm(() => { init_settings(); fsModule2 = require(\"node:fs\"); });",
        "console.log(init_fs);",
    ]);
    let out = assign(&b, None);
    let a = &out.assignment;
    let base = |f: &str| f[f.rfind('/').map_or(0, |i| i + 1)..].to_string();
    assert_eq!(base(&a[3]), "base-settings-path.js", "{a:?}");
    // Every declaration but the init a library import: the init names it.
    assert_eq!(base(&a[5]), "init-fs.js", "{a:?}");
}

// ---- an unchanged module keeps its prior file when upstream splits it

/// v1: an init-less group (`groupRead`, `groupWrite`) is glued to the
/// line module that follows it — the markers record ONE module.
fn glued_v1() -> Body {
    body_of(&[
        ESM,
        "function groupRead(a) { return a.read(); }",
        "function groupWrite(a, b) { return a.write(b); }",
        "class LineCore { decode(x) { return x.split(\"\\n\"); } }",
        "var lineState;",
        "var init_line = __esm(() => { lineState = new WeakMap(); LineCore.CHARS = 2; });",
        "function betaRender(y) { return lineState + y; }",
        "var betaCache;",
        "var init_beta = __esm(() => { init_line(); betaCache = betaRender(2); });",
        "console.log(init_beta);",
    ])
}

/// v2: upstream gave the group its own init (and one new function): the
/// markers now record two modules where the prior had one. Every
/// statement of the line module is byte-for-byte the prior's.
fn glued_v2() -> Body {
    body_of(&[
        ESM,
        "function groupRead(a) { return a.read(); }",
        "function groupWrite(a, b) { return a.write(b); }",
        "function groupQuery(q) { return Object.keys(q).join(\"&\"); }",
        "var init_group = __esm(() => { groupQuery({}); });",
        "class LineCore { decode(x) { return x.split(\"\\n\"); } }",
        "var lineState;",
        "var init_line = __esm(() => { lineState = new WeakMap(); LineCore.CHARS = 2; });",
        "function betaRender(y) { return lineState + y; }",
        "var betaCache;",
        "var init_beta = __esm(() => { init_line(); betaCache = betaRender(2); });",
        "console.log(init_beta);",
    ])
}

fn glued_prior() -> StableSplitLedger {
    let first = assign(&glued_v1(), None);
    assert_eq!(first.fossil_modules.len(), 2, "v1 records the glued module");
    let mut glued = first.fossil_modules[0].clone();
    glued.file = "src/legacy/runtime.js".into();
    let mut beta = first.fossil_modules[1].clone();
    beta.file = "src/legacy/beta.js".into();
    ledger(vec![glued, beta])
}

#[test]
fn a_module_split_out_of_a_prior_module_keeps_the_prior_file() {
    let out = assign(&glued_v2(), Some(&glued_prior()));
    let a = &out.assignment;
    // Both halves of the prior module stay where the prior put them: the
    // group with its new function and init, and the unchanged line module.
    for i in [1, 2, 3, 4, 5, 6, 7] {
        assert_eq!(a[i], "src/legacy/runtime.js", "statement {i}: {a:?}");
    }
    assert_eq!(a[8], "src/legacy/beta.js");
    assert_eq!(out.stats.fresh_named_files, 0, "{:?}", out.stats);
    // The ledger records both modules at the one file, so the next hop
    // matches each to itself.
    let files: Vec<&str> = out.fossil_modules.iter().map(|m| m.file.as_str()).collect();
    assert_eq!(
        files,
        vec![
            "src/legacy/runtime.js",
            "src/legacy/runtime.js",
            "src/legacy/beta.js"
        ]
    );
}

#[test]
fn the_kept_file_holds_on_the_next_hop() {
    let second = assign(&glued_v2(), Some(&glued_prior()));
    let third = assign(&glued_v2(), Some(&ledger(second.fossil_modules.clone())));
    assert_eq!(third.assignment, second.assignment);
}

#[test]
fn a_module_whose_carried_statements_came_from_two_prior_files_takes_the_majority_file() {
    // The prior held the helper declaration and groupRead in one file and
    // groupWrite in another: two of the three carried statements name the
    // runtime file, so the module (its new function and its init) goes
    // there (before, any disagreement named it fresh).
    let b = glued_v2();
    let mut prior = glued_prior();
    let moved = b.hashes[2].clone();
    let modules = prior.fossil_modules.as_mut().expect("modules");
    modules[0].hashes.retain(|h| *h != moved);
    modules[1].hashes.push(moved);
    let out = assign(&b, Some(&prior));
    let a = &out.assignment;
    assert_eq!(a[3], "src/legacy/runtime.js", "{a:?}");
    assert_eq!(a[4], "src/legacy/runtime.js", "{a:?}");
    // Each carried statement stays in the file it lived in.
    assert_eq!(a[1], "src/legacy/runtime.js", "{a:?}");
    assert_eq!(a[2], "src/legacy/beta.js", "{a:?}");
}

#[test]
fn a_mostly_new_module_is_named_fresh() {
    // One carried statement among four is not the module's file.
    let b = body_of(&[
        ESM,
        "function groupRead(a) { return a.read(); }",
        "function freshOne(q) { return q + 1; }",
        "function freshTwo(q) { return q * 2; }",
        "var init_group = __esm(() => { freshOne(1); });",
        "class LineCore { decode(x) { return x.split(\"\\n\"); } }",
        "var lineState;",
        "var init_line = __esm(() => { lineState = new WeakMap(); LineCore.CHARS = 2; });",
        "function betaRender(y) { return lineState + y; }",
        "var betaCache;",
        "var init_beta = __esm(() => { init_line(); betaCache = betaRender(2); });",
        "console.log(init_beta);",
    ]);
    let out = assign(&b, Some(&glued_prior()));
    let a = &out.assignment;
    // The module's file is fresh; its one carried statement stays.
    for i in [2, 3, 4] {
        assert_ne!(a[i], "src/legacy/runtime.js", "statement {i}: {a:?}");
    }
    assert_eq!(a[1], "src/legacy/runtime.js", "{a:?}");
    assert_eq!(a[5], "src/legacy/runtime.js");
}

// ---- an unchanged statement keeps its prior file when its run is glued
// ---- to another module

/// The prior ledger as the split writes it: the modules AND the
/// per-statement layout (`hashes` + `order`, parallel to the body), with
/// each fresh file renamed through `rename`.
fn written_ledger(b: &Body, out: &FossilAssignment, rename: &[(&str, &str)]) -> StableSplitLedger {
    let to = |f: &str| -> String {
        rename
            .iter()
            .find(|(from, _)| *from == f)
            .map_or(f.to_string(), |(_, to)| to.to_string())
    };
    let modules = out
        .fossil_modules
        .iter()
        .map(|m| FossilLedgerModule {
            file: to(&m.file),
            ..m.clone()
        })
        .collect();
    let order: Vec<String> = out.assignment.iter().map(|f| to(f)).collect();
    let mut name_to_files: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for (stmt, file) in b.values.iter().zip(&order) {
        for n in crate::twins::fossil::declared_names(stmt) {
            name_to_files.entry(n).or_default().push(file.clone());
        }
    }
    let emit_names = b
        .values
        .iter()
        .map(|stmt| {
            let names = crate::twins::fossil::declared_names(stmt);
            (!names.is_empty()).then(|| names.join(","))
        })
        .collect();
    StableSplitLedger {
        order,
        hashes: Some(b.hashes.clone()),
        emit_hashes: Some(b.hashes.clone()),
        emit_names: Some(emit_names),
        name_to_files,
        ..ledger(modules)
    }
}

/// v1: two init-less helpers sit before the image module and are glued to
/// it; the limits module lives elsewhere in the bundle.
fn image_v1() -> Body {
    body_of(&[
        ESM,
        "function limitTiles(n) { return n * 4; }",
        "var limitMax;",
        "var init_limits = __esm(() => { limitMax = limitTiles(8); });",
        "function mimeOf(bytes) { return bytes[0] === 137 ? \"png\" : \"jpeg\"; }",
        "function dimensionsOf(bytes) { return { w: bytes[16], h: bytes[20] }; }",
        "function resizeImage(img) { return mimeOf(img) + dimensionsOf(img).w; }",
        "var resizeState;",
        "var init_resize = __esm(() => { init_limits(); resizeState = resizeImage([137]); });",
        "console.log(init_resize);",
    ])
}

/// v2: the bundler now emits the limits module between the helpers and
/// the image module (a new import moved it up), so the markers glue the
/// unchanged helpers to the limits module. Every statement is the
/// prior's, byte for byte.
fn image_v2() -> Body {
    body_of(&[
        ESM,
        "function mimeOf(bytes) { return bytes[0] === 137 ? \"png\" : \"jpeg\"; }",
        "function dimensionsOf(bytes) { return { w: bytes[16], h: bytes[20] }; }",
        "function limitTiles(n) { return n * 4; }",
        "var limitMax;",
        "var init_limits = __esm(() => { limitMax = limitTiles(8); });",
        "function resizeImage(img) { return mimeOf(img) + dimensionsOf(img).w; }",
        "var resizeState;",
        "var init_resize = __esm(() => { init_limits(); resizeState = resizeImage([137]); });",
        "console.log(init_resize);",
    ])
}

fn image_prior() -> StableSplitLedger {
    let b = image_v1();
    let first = assign(&b, None);
    let files: Vec<String> = first
        .fossil_modules
        .iter()
        .map(|m| m.file.clone())
        .collect();
    written_ledger(
        &b,
        &first,
        &[
            (files[0].as_str(), "src/media/limits.js"),
            (files[1].as_str(), "src/media/resize.js"),
        ],
    )
}

#[test]
fn an_unchanged_run_glued_to_another_module_stays_in_its_prior_file() {
    let out = assign(&image_v2(), Some(&image_prior()));
    let a = &out.assignment;
    assert_eq!(a[1], "src/media/resize.js", "{a:?}");
    assert_eq!(a[2], "src/media/resize.js", "{a:?}");
    for i in [3, 4, 5] {
        assert_eq!(a[i], "src/media/limits.js", "statement {i}: {a:?}");
    }
    for i in [6, 7, 8] {
        assert_eq!(a[i], "src/media/resize.js", "statement {i}: {a:?}");
    }
    // The two, and the init helper in its own file.
    assert_eq!(out.stats.kept_statements, 3, "{:?}", out.stats);
}

#[test]
fn a_kept_statement_holds_on_the_next_hop() {
    let b = image_v2();
    let second = assign(&b, Some(&image_prior()));
    let third = assign(&b, Some(&written_ledger(&b, &second, &[])));
    assert_eq!(third.assignment, second.assignment);
    // The two, and the init helper in its own file.
    assert_eq!(third.stats.kept_statements, 3, "{:?}", third.stats);
}

#[test]
fn an_unchanged_statement_stays_in_its_prior_vendor_file() {
    let b = image_v1();
    let first = assign(&b, None);
    let files: Vec<String> = first
        .fossil_modules
        .iter()
        .map(|m| m.file.clone())
        .collect();
    let mut prior = written_ledger(
        &b,
        &first,
        &[
            (files[0].as_str(), "src/media/limits.js"),
            (files[1].as_str(), "src/media/resize.js"),
        ],
    );
    // The prior filed the two helpers under vendor/ (a library claim);
    // this release has no claim on them, and they are glued to another
    // module. Unchanged code stays where it was.
    prior.order[4] = "vendor/pkg/module-aaaaaaaa.js".into();
    prior.order[5] = "vendor/pkg/module-aaaaaaaa.js".into();
    let out = assign(&image_v2(), Some(&prior));
    for s in [1, 2] {
        assert_eq!(
            out.assignment[s], "vendor/pkg/module-aaaaaaaa.js",
            "{:?}",
            out.assignment
        );
    }
    // The two, and the init helper in its own file.
    assert_eq!(out.stats.kept_statements, 3, "{:?}", out.stats);
    assert_eq!(out.held_back.vendor_unclaimed, 2, "{:?}", out.held_back);
}

/// The prior ledger of [`image_v1`] with its two module RECORDS' files
/// swapped: what the module matcher reads says the limits module lived in
/// the resize file, while the per-statement layout still says where each
/// statement was written.
fn image_prior_with_swapped_records() -> StableSplitLedger {
    let mut prior = image_prior();
    let modules = prior.fossil_modules.as_mut().expect("modules");
    let (limits, resize) = (modules[0].file.clone(), modules[1].file.clone());
    modules[0].file = resize;
    modules[1].file = limits;
    prior
}

#[test]
fn a_module_goes_where_its_own_init_was_whatever_module_the_matcher_pairs_it_with() {
    let b = image_v1();
    let out = assign(&b, Some(&image_prior_with_swapped_records()));
    let a = &out.assignment;
    assert_eq!(a[3], "src/media/limits.js", "{a:?}");
    assert_eq!(a[8], "src/media/resize.js", "{a:?}");
    assert_eq!(out.fossil_modules[0].file, "src/media/limits.js");
    assert_eq!(out.fossil_modules[1].file, "src/media/resize.js");
    assert_eq!(out.stats.init_kept_files, 2, "{:?}", out.stats);
    let moved = crate::place::prior_moves::count_prior_moves(&out.prior_pairs, a);
    assert_eq!(moved.moved, 0, "{moved:?}");
    assert!(moved.paired >= 8, "{moved:?}");
}

#[test]
fn two_modules_of_one_prior_file_both_stay_in_it() {
    // The prior held two modules in one file. One init is the prior's,
    // the other was edited: the first goes there by its init, the second
    // by the module match — the file had room for two.
    let first = assign(&glued_v2(), Some(&glued_prior()));
    let prior = written_ledger(&glued_v2(), &first, &[]);
    let edited = body_of(&[
        ESM,
        "function groupRead(a) { return a.read(); }",
        "function groupWrite(a, b) { return a.write(b); }",
        "function groupQuery(q) { return Object.keys(q).join(\"&\"); }",
        "var init_group = __esm(() => { groupQuery({}); });",
        "class LineCore { decode(x) { return x.split(\"\\n\"); } }",
        "var lineState;",
        "var init_line_edited = __esm(() => { lineState = new Map(); LineCore.CHARS = 3; lineState.clear(); });",
        "function betaRender(y) { return lineState + y; }",
        "var betaCache;",
        "var init_beta = __esm(() => { init_line_edited(); betaCache = betaRender(2); });",
        "console.log(init_beta);",
    ]);
    let out = assign(&edited, Some(&prior));
    assert_eq!(out.assignment[4], "src/legacy/runtime.js");
    assert_eq!(
        out.assignment[7], "src/legacy/runtime.js",
        "{:?}",
        out.stats
    );
    assert_eq!(
        (out.stats.inherited_files, out.stats.kept_files),
        (1, 0),
        "{:?}",
        out.stats
    );
}

#[test]
fn the_trail_names_a_module_placed_by_its_init_against_the_matcher() {
    let trail = trail_run(&image_v1(), &image_prior_with_swapped_records());
    let row = trail.rows.iter().find(|r| r.index == 3).expect("row 3");
    assert_eq!(row.placed_by, "fossil:kept-by-init");
}

#[test]
fn an_edited_init_follows_the_module_match() {
    // The init's body changed: it has no prior statement of its own, so
    // the module's file is the matched prior module's.
    let b = body_of(&[
        ESM,
        "function limitTiles(n) { return n * 4; }",
        "var limitMax;",
        "var init_limits = __esm(() => { limitMax = limitTiles(16) + 1; });",
        "function mimeOf(bytes) { return bytes[0] === 137 ? \"png\" : \"jpeg\"; }",
        "function dimensionsOf(bytes) { return { w: bytes[16], h: bytes[20] }; }",
        "function resizeImage(img) { return mimeOf(img) + dimensionsOf(img).w; }",
        "var resizeState;",
        "var init_resize = __esm(() => { init_limits(); resizeState = resizeImage([137]); });",
        "console.log(init_resize);",
    ]);
    let out = assign(&b, Some(&image_prior()));
    assert_eq!(out.assignment[3], "src/media/limits.js");
}

/// v1 of the look-alike case: a cache module, a locale module and a
/// third module. The locale's and the third module's setup bodies are
/// both empty, so their init statements share one hash.
fn lookalike_v1() -> Body {
    body_of(&[
        ESM,
        "function cacheGet(k) { return cacheMap.get(k); }",
        "function cachePut(k, v) { cacheMap.set(k, v); return v; }",
        "function cacheHas(k) { return cacheMap.has(k) === true; }",
        "function cacheSize() { return cacheMap.size + 0; }",
        "var cacheMap;",
        "var init_cache = __esm(() => { cacheMap = new Map(); });",
        "function localeNl(issue) { return \"Ongeldige invoer: \" + issue; }",
        "var init_locale = __esm(() => {});",
        "function otherNoop(a, b) { return [a, b]; }",
        "var init_other = __esm(() => {});",
        "console.log(init_cache, init_locale, init_other);",
    ])
}

fn lookalike_prior() -> StableSplitLedger {
    let b = lookalike_v1();
    let first = assign(&b, None);
    let files: Vec<String> = first
        .fossil_modules
        .iter()
        .map(|m| m.file.clone())
        .collect();
    written_ledger(
        &b,
        &first,
        &[
            (files[0].as_str(), "src/tools/cache.js"),
            (files[1].as_str(), "src/locale/nl.js"),
            (files[2].as_str(), "src/other.js"),
        ],
    )
}

#[test]
fn an_init_wearing_another_module_s_name_does_not_take_that_module_s_file() {
    // The locale module left the bundle and the cache module's setup body
    // became empty. The naming stage names an init from its setup body's
    // shape, so the cache module's init now wears the locale's init name.
    // The module is still the cache module: it stays in the cache file.
    let b = body_of(&[
        ESM,
        "function cacheGet(k) { return cacheMap.get(k); }",
        "function cachePut(k, v) { cacheMap.set(k, v); return v; }",
        "function cacheHas(k) { return cacheMap.has(k) === true; }",
        "function cacheSize() { return cacheMap.size + 0; }",
        "function cacheDrop(k) { cacheMap.delete(k); return null; }",
        "var cacheMap;",
        "var init_locale = __esm(() => {});",
        "function otherNoop(a, b) { return [a, b]; }",
        "var init_other = __esm(() => {});",
        "console.log(init_locale, init_other);",
    ]);
    let out = assign(&b, Some(&lookalike_prior()));
    let a = &out.assignment;
    assert_eq!(a[7], "src/tools/cache.js", "the init: {a:?}");
    assert_eq!(a[5], "src/tools/cache.js", "the new statement: {a:?}");
    assert_eq!(out.fossil_modules[0].file, "src/tools/cache.js");
    assert!(out.prior_pairs[7].is_none(), "{:?}", out.prior_pairs[7]);
    let moved = crate::place::prior_moves::count_prior_moves(&out.prior_pairs, a);
    assert_eq!(moved.moved, 0, "{moved:?}");
}

#[test]
fn an_init_paired_by_name_keeps_its_file_when_its_module_is_the_prior_module() {
    // The locale module is still here, edited by one statement; its init
    // shares its hash with another init, so only its name pairs it.
    let b = body_of(&[
        ESM,
        "function localeNl(issue) { return \"Ongeldige invoer: \" + issue; }",
        "var init_locale = __esm(() => {});",
        "function otherNoop(a, b) { return [a, b]; }",
        "var init_other = __esm(() => {});",
        "console.log(init_locale, init_other);",
    ]);
    let out = assign(&b, Some(&lookalike_prior()));
    assert_eq!(out.assignment[2], "src/locale/nl.js");
    assert_eq!(out.assignment[4], "src/other.js");
    assert_eq!(out.stats.init_kept_files, 2, "{:?}", out.stats);
}

#[test]
fn a_regrouped_module_keeps_its_init_s_file_when_its_own_statements_lived_there() {
    // Upstream cut the module down and rewrote most of it, so it shares
    // under half its statements with the prior module. Its init is paired
    // by name alone (two inits share the empty shape), and two of its
    // statements are the prior's, in that same file: the name is right.
    let grown = |lines: &[&'static str]| {
        let mut all = vec![ESM];
        all.extend_from_slice(lines);
        all.extend_from_slice(&[
            "var init_cache = __esm(() => {});",
            "function otherNoop(a, b) { return [a, b]; }",
            "var init_other = __esm(() => {});",
            "console.log(init_cache, init_other);",
        ]);
        body_of(&all)
    };
    let v1 = grown(&[
        "function cacheGet(k) { return cacheMap.get(k); }",
        "function cachePut(k, v) { cacheMap.set(k, v); return v; }",
        "function cacheHas(k) { return cacheMap.has(k) === true; }",
        "function cacheSize() { return cacheMap.size + 0; }",
        "function cacheKeys() { return [...cacheMap.keys()].sort(); }",
        "function cacheClear() { cacheMap.clear(); return 0; }",
        "var cacheMap = new Map();",
    ]);
    let first = assign(&v1, None);
    let file = first.fossil_modules[0].file.clone();
    let prior = written_ledger(&v1, &first, &[(file.as_str(), "src/tools/cache.js")]);
    let v2 = grown(&[
        "function cacheGet(k) { return cacheMap.get(k); }",
        "function cachePut(k, v) { cacheMap.set(k, v); return v; }",
        "class CacheEntry { constructor(v) { this.value = v; this.at = Date.now(); } }",
        "function cacheTouch(e) { e.at = Date.now() + 1; return e; }",
        "function cacheAge(e) { return Date.now() - e.at - 2; }",
        "var cacheMap = new WeakMap([]);",
    ]);
    let out = assign(&v2, Some(&prior));
    let a = &out.assignment;
    assert_eq!(a[7], "src/tools/cache.js", "the init: {a:?}");
    assert_eq!(a[3], "src/tools/cache.js", "a new statement: {a:?}");
    assert!(out.prior_pairs[7].is_some());
}

#[test]
fn every_init_pair_is_handed_to_the_module_matcher_as_a_made_match() {
    // Unchanged bundle: each module's init is the prior's, so all three
    // pairs are the matcher's before its first tier runs, and no tier
    // may hand one of those prior modules to another module.
    let out = assign(&lookalike_v1(), Some(&lookalike_prior()));
    assert_eq!(
        out.stats.match_tiers,
        vec![("kept-by-init".to_string(), 3)],
        "{:?}",
        out.stats
    );
    assert_eq!(out.stats.init_kept_files, 3);
}

#[test]
fn the_trail_records_a_kept_statement_with_its_own_tier() {
    let trail = trail_run(&image_v2(), &image_prior());
    let row = trail.rows.iter().find(|r| r.index == 1).expect("row 1");
    assert_eq!(row.file, "src/media/resize.js");
    assert_eq!(row.placed_by, "fossil:kept-statement");
    assert_eq!(row.prior_file.as_deref(), Some("src/media/resize.js"));
}

#[test]
fn a_statement_whose_shape_this_bundle_holds_twice_is_refiled_by_its_name() {
    // A new function with the same rename-blind shape as a carried one:
    // the hash no longer says which statement the prior's was, but the
    // name does — the carried copy kept the prior's name, the new
    // one has a name the prior never declared.
    let b = body_of(&[
        ESM,
        "function mimeOf(bytes) { return bytes[0] === 137 ? \"png\" : \"jpeg\"; }",
        "function dimensionsOf(bytes) { return { w: bytes[16], h: bytes[20] }; }",
        "function limitTiles(n) { return n * 4; }",
        "function tileKind(t) { return t[0] === 137 ? \"png\" : \"jpeg\"; }",
        "var limitMax;",
        "var init_limits = __esm(() => { limitMax = limitTiles(8); });",
        "function resizeImage(img) { return mimeOf(img) + dimensionsOf(img).w; }",
        "var resizeState;",
        "var init_resize = __esm(() => { init_limits(); resizeState = resizeImage([137]); });",
        "console.log(init_resize);",
    ]);
    assert_eq!(b.hashes[1], b.hashes[4], "the two functions share a shape");
    let out = assign(&b, Some(&image_prior()));
    let a = &out.assignment;
    assert_eq!(a[1], "src/media/resize.js", "{a:?}");
    assert_eq!(a[4], "src/media/limits.js", "{a:?}");
    assert_eq!(a[2], "src/media/resize.js", "{a:?}");
    // The two, and the init helper in its own file.
    assert_eq!(out.stats.kept_statements, 3, "{:?}", out.stats);
}

#[test]
fn an_edited_statement_keeps_its_file_when_others_have_the_shape_it_had() {
    // `mimeOf` was edited. Two new functions have the shape it had, which
    // does not make either of them the prior's `mimeOf`.
    let b = body_of(&[
        ESM,
        "function limitTiles(n) { return n * 4; }",
        "function mimeOf(bytes) { return bytes[1] === 80 ? \"png\" : bytes[2]; }",
        "function tileKind(t) { return t[0] === 137 ? \"png\" : \"jpeg\"; }",
        "function tileName(t) { return t[0] === 137 ? \"png\" : \"jpeg\"; }",
        "var limitMax;",
        "var init_limits = __esm(() => { limitMax = limitTiles(8); });",
        "function dimensionsOf(bytes) { return { w: bytes[16], h: bytes[20] }; }",
        "function resizeImage(img) { return mimeOf(img) + dimensionsOf(img).w; }",
        "var resizeState;",
        "var init_resize = __esm(() => { init_limits(); resizeState = resizeImage([137]); });",
        "console.log(init_resize);",
    ]);
    assert_eq!(b.hashes[3], b.hashes[4], "the two functions share a shape");
    assert_eq!(
        b.hashes[3],
        image_v1().hashes[4],
        "it is the shape mimeOf had"
    );
    let out = assign(&b, Some(&image_prior()));
    assert_eq!(
        out.assignment[2], "src/media/resize.js",
        "{:?}",
        out.assignment
    );
}

#[test]
fn a_name_two_statements_of_this_bundle_declare_pairs_nothing() {
    // `var` lists can repeat a name; a name declared twice says nothing.
    let b = body_of(&[
        ESM,
        "function mimeOf(bytes) { return bytes[0] === 137 ? \"png\" : \"jpeg\"; }",
        "function dimensionsOf(bytes) { return { w: bytes[16], h: bytes[20] }; }",
        "function limitTiles(n) { return n * 4; }",
        "function tileKind(t) { return t[0] === 137 ? \"png\" : \"jpeg\"; }",
        "var limitMax, mimeOf;",
        "var init_limits = __esm(() => { limitMax = limitTiles(8); });",
        "function resizeImage(img) { return mimeOf(img) + dimensionsOf(img).w; }",
        "var resizeState;",
        "var init_resize = __esm(() => { init_limits(); resizeState = resizeImage([137]); });",
        "console.log(init_resize);",
    ]);
    let out = assign(&b, Some(&image_prior()));
    assert!(out.prior_pairs[1].is_none(), "{:?}", out.prior_pairs[1]);
    // The statement after it says where it goes: the prior held this shape
    // in that file.
    assert_eq!(
        out.assignment[1], "src/media/resize.js",
        "{:?}",
        out.assignment
    );
}

/// v2 of the image bundle: upstream moved `dimensionsOf` into a module of
/// its own (a new init) and edited it. Its hash is new; its name is the
/// prior's.
fn image_v2_split_edit() -> Body {
    body_of(&[
        ESM,
        "function limitTiles(n) { return n * 4; }",
        "var limitMax;",
        "var init_limits = __esm(() => { limitMax = limitTiles(8); });",
        "function dimensionsOf(bytes) { return { w: bytes[16], h: bytes[20], d: bytes[24] }; }",
        "var dimsReady;",
        "var init_dims = __esm(() => { dimsReady = dimensionsOf([1]).d; });",
        "function mimeOf(bytes) { return bytes[0] === 137 ? \"png\" : \"jpeg\"; }",
        "function resizeImage(img) { return mimeOf(img) + dimensionsOf(img).w; }",
        "var resizeState;",
        "var init_resize = __esm(() => { init_limits(); init_dims(); resizeState = resizeImage([137]); });",
        "console.log(init_resize);",
    ])
}

#[test]
fn an_edited_statement_split_into_a_new_module_stays_in_its_prior_file() {
    let out = assign(&image_v2_split_edit(), Some(&image_prior()));
    let a = &out.assignment;
    assert_eq!(a[4], "src/media/resize.js", "{a:?}");
    // The new module's own statements are not the prior's.
    assert_ne!(a[6], "src/media/resize.js", "{a:?}");
    assert_eq!(a[7], "src/media/resize.js", "{a:?}");
}

#[test]
fn a_statement_refiled_by_name_holds_on_the_next_hop() {
    let b = image_v2_split_edit();
    let second = assign(&b, Some(&image_prior()));
    let third = assign(&b, Some(&written_ledger(&b, &second, &[])));
    assert_eq!(third.assignment, second.assignment);
}

#[test]
fn an_export_registration_follows_its_namespace() {
    // The namespace object and its registrar are glued to the image
    // module in v1. In v2 the run is glued to the limits module; the
    // registrar's shape (one getter) is also the limits module's, so its
    // hash says nothing — it follows the namespace it registers.
    let v1 = body_of(&[
        ESM,
        "var reg = (ns, all) => { for (var k in all) ns[k] = all[k]; };",
        "var limitNs = {};",
        "reg(limitNs, { limitTiles: () => limitTiles });",
        "function limitTiles(n) { return n * 4; }",
        "var limitMax;",
        "var init_limits = __esm(() => { limitMax = limitTiles(8); });",
        "var mimeNs = {};",
        "reg(mimeNs, { mimeOf: () => mimeOf });",
        "function mimeOf(bytes) { return bytes[0] === 137 ? \"png\" : \"jpeg\"; }",
        "function resizeImage(img) { return mimeOf(img) + 1; }",
        "var resizeState;",
        "var init_resize = __esm(() => { init_limits(); resizeState = resizeImage([137]); });",
        "console.log(init_resize, limitNs, mimeNs);",
    ]);
    let first = assign(&v1, None);
    let files: Vec<String> = first
        .fossil_modules
        .iter()
        .map(|m| m.file.clone())
        .collect();
    let prior = written_ledger(
        &v1,
        &first,
        &[
            (files[0].as_str(), "src/media/limits.js"),
            (files[1].as_str(), "src/media/resize.js"),
        ],
    );
    let v2 = body_of(&[
        ESM,
        "var reg = (ns, all) => { for (var k in all) ns[k] = all[k]; };",
        "var mimeNs = {};",
        "reg(mimeNs, { mimeOf: () => mimeOf });",
        "function mimeOf(bytes) { return bytes[0] === 137 ? \"png\" : \"jpeg\"; }",
        "var limitNs = {};",
        "reg(limitNs, { limitTiles: () => limitTiles });",
        "function limitTiles(n) { return n * 4; }",
        "var limitMax;",
        "var init_limits = __esm(() => { limitMax = limitTiles(8); });",
        "function resizeImage(img) { return mimeOf(img) + 1; }",
        "var resizeState;",
        "var init_resize = __esm(() => { init_limits(); resizeState = resizeImage([137]); });",
        "console.log(init_resize, limitNs, mimeNs);",
    ]);
    assert_eq!(
        v2.hashes[3], v2.hashes[6],
        "the two registrars share a shape"
    );
    let out = assign(&v2, Some(&prior));
    let a = &out.assignment;
    assert_eq!(a[2], "src/media/resize.js", "{a:?}");
    assert_eq!(a[3], "src/media/resize.js", "{a:?}");
    assert_eq!(a[6], "src/media/limits.js", "{a:?}");
}

#[test]
fn a_new_statement_wearing_a_prior_name_whose_code_is_still_here_stays_put() {
    // Before the per-file reconcile, a new function can carry the name the
    // prior gave another statement — one this bundle still holds under a
    // new name. The name is not that statement's evidence.
    let b = body_of(&[
        ESM,
        "function mimeOf(bytes) { return bytes[0] === 137 ? \"png\" : \"jpeg\"; }",
        "function dimsOf(bytes) { return { w: bytes[16], h: bytes[20] }; }",
        "function dimensionsOf(t) { return t.length * 3 + 1; }",
        "function limitTiles(n) { return n * 4; }",
        "var limitMax;",
        "var init_limits = __esm(() => { limitMax = limitTiles(8); });",
        "function resizeImage(img) { return mimeOf(img) + dimsOf(img).w; }",
        "var resizeState;",
        "var init_resize = __esm(() => { init_limits(); resizeState = resizeImage([137]); });",
        "console.log(init_resize, dimensionsOf);",
    ]);
    let out = assign(&b, Some(&image_prior()));
    let a = &out.assignment;
    assert_eq!(a[2], "src/media/resize.js", "{a:?}");
    assert_eq!(a[3], "src/media/limits.js", "{a:?}");
}

// ---- a module upstream carved out of prior modules takes the file most
// ---- of its carried statements came from

/// v1: an alpha module (three helpers), a beta module (one helper), and a
/// main module that uses them.
fn carved_v1() -> Body {
    body_of(&[
        ESM,
        "function alphaOne(x) { return x + 1; }",
        "function alphaTwo(x) { return x * 2; }",
        "function alphaThree(x) { return x - 3; }",
        "var alphaState;",
        "var init_alpha = __esm(() => { alphaState = alphaOne(1); });",
        "function betaOne(y) { return y + \"b\"; }",
        "var betaState;",
        "var init_beta = __esm(() => { betaState = betaOne(2); });",
        "function useAll() { return alphaTwo(1) + alphaThree(2) + betaOne(3); }",
        "var init_main = __esm(() => { init_alpha(); init_beta(); useAll(); });",
        "console.log(init_main);",
    ])
}

/// v2: upstream carved a shared module out of alpha (two helpers) and
/// beta (one helper) and gave it its own new init. Every carried helper
/// is byte for byte the prior's.
fn carved_v2() -> Body {
    body_of(&[
        ESM,
        "function alphaTwo(x) { return x * 2; }",
        "function alphaThree(x) { return x - 3; }",
        "function betaOne(y) { return y + \"b\"; }",
        "var sharedReady;",
        "var init_shared = __esm(() => { sharedReady = alphaTwo(0) > 0; });",
        "function alphaOne(x) { return x + 1; }",
        "var alphaState;",
        "var init_alpha = __esm(() => { init_shared(); alphaState = alphaOne(1); });",
        "var betaState;",
        "var init_beta = __esm(() => { init_shared(); betaState = betaOne(2); });",
        "function useAll() { return alphaTwo(1) + alphaThree(2) + betaOne(3); }",
        "var init_main = __esm(() => { init_shared(); init_alpha(); init_beta(); useAll(); });",
        "console.log(init_main);",
    ])
}

fn carved_prior() -> StableSplitLedger {
    let b = carved_v1();
    let first = assign(&b, None);
    let files: Vec<String> = first
        .fossil_modules
        .iter()
        .map(|m| m.file.clone())
        .collect();
    assert_eq!(files.len(), 3, "{files:?}");
    written_ledger(
        &b,
        &first,
        &[
            (files[0].as_str(), "src/alpha.js"),
            (files[1].as_str(), "src/beta.js"),
            (files[2].as_str(), "src/main.js"),
        ],
    )
}

#[test]
fn a_module_carved_mostly_from_one_prior_file_takes_that_file() {
    let out = assign(&carved_v2(), Some(&carved_prior()));
    let a = &out.assignment;
    // Each carried helper stays where it was ...
    assert_eq!(a[1], "src/alpha.js", "{a:?}");
    assert_eq!(a[2], "src/alpha.js", "{a:?}");
    assert_eq!(a[3], "src/beta.js", "{a:?}");
    // ... and the new module (its new state and its init) joins the file
    // two of its three carried statements came from, instead of a new
    // file every importer of the init would have to require.
    assert_eq!(a[4], "src/alpha.js", "{a:?}");
    assert_eq!(a[5], "src/alpha.js", "{a:?}");
    assert_eq!(out.fossil_modules[0].file, "src/alpha.js");
}

#[test]
fn a_carved_module_holds_its_file_on_the_next_hop() {
    let b = carved_v2();
    let second = assign(&b, Some(&carved_prior()));
    let third = assign(&b, Some(&written_ledger(&b, &second, &[])));
    assert_eq!(third.assignment, second.assignment);
}

#[test]
fn a_carved_module_whose_carried_statements_split_evenly_is_named_fresh() {
    // One helper from alpha, one from beta: no prior file holds most. (The
    // carved module is not the bundle's first, so the bundler helper
    // declaration does not vote in it.)
    let b = body_of(&[
        ESM,
        "function alphaOne(x) { return x + 1; }",
        "function alphaThree(x) { return x - 3; }",
        "var alphaState;",
        "var init_alpha = __esm(() => { alphaState = alphaOne(1); });",
        "function alphaTwo(x) { return x * 2; }",
        "function betaOne(y) { return y + \"b\"; }",
        "var init_shared = __esm(() => { init_alpha(); alphaTwo(0); });",
        "var betaState;",
        "var init_beta = __esm(() => { init_shared(); betaState = betaOne(2); });",
        "function useAll() { return alphaTwo(1) + alphaThree(2) + betaOne(3); }",
        "var init_main = __esm(() => { init_shared(); init_alpha(); init_beta(); useAll(); });",
        "console.log(init_main);",
    ]);
    let out = assign(&b, Some(&carved_prior()));
    let a = &out.assignment;
    assert_eq!(a[5], "src/alpha.js", "{a:?}");
    assert_eq!(a[6], "src/beta.js", "{a:?}");
    for f in ["src/alpha.js", "src/beta.js", "src/main.js"] {
        assert_ne!(a[7], f, "{a:?}");
    }
}

#[test]
fn a_carved_module_never_joins_a_vendor_file_by_majority() {
    // The prior filed alpha's helpers under vendor/: the majority is not
    // an app file, so the new module is named fresh (its helpers stay).
    let b = carved_v1();
    let first = assign(&b, None);
    let files: Vec<String> = first
        .fossil_modules
        .iter()
        .map(|m| m.file.clone())
        .collect();
    let prior = written_ledger(
        &b,
        &first,
        &[
            (files[0].as_str(), "vendor/alpha-lib/index.js"),
            (files[1].as_str(), "src/beta.js"),
            (files[2].as_str(), "src/main.js"),
        ],
    );
    let out = assign(&carved_v2(), Some(&prior));
    let a = &out.assignment;
    assert!(!a[5].starts_with("vendor/"), "{a:?}");
}

// ---- a library module named by its own content keeps its prior name when
// ---- an edit changes the content

fn assign_with_library(
    b: &Body,
    prior: Option<&StableSplitLedger>,
    library: &[(usize, String)],
) -> FossilAssignment {
    assign_fossil(
        &b.values,
        &b.spans,
        &b.hashes,
        prior,
        FossilOptions {
            library,
            ..FossilOptions::default()
        },
    )
    .expect("assign")
}

fn lazy_library(edited: bool) -> Body {
    body_of(&[
        ESM,
        "class LazyBox { constructor() { this.resets = []; } }",
        if edited {
            "function lazyValue(make) { let v; return () => { if (v === undefined) v = make(); return v; }; }"
        } else {
            "function lazyValue(make) { let v; return () => v ??= make(); }"
        },
        "var lazyRoot;",
        "var init_lazy = __esm(() => { lazyRoot = new LazyBox(); });",
        "function appMain() { return lazyValue(() => 1)(); }",
        "var init_app = __esm(() => { init_lazy(); appMain(); });",
        "console.log(init_app);",
    ])
}

/// [`lazy_library`] with one more function in the library module.
fn lazy_library_grown() -> Body {
    body_of(&[
        ESM,
        "class LazyBox { constructor() { this.resets = []; } }",
        "function lazyValue(make) { let v; return () => v ??= make(); }",
        "function lazyReset(box) { box.resets.length = 0; return box; }",
        "var lazyRoot;",
        "var init_lazy = __esm(() => { lazyRoot = new LazyBox(); });",
        "function appMain() { return lazyValue(() => 1)(); }",
        "var init_app = __esm(() => { init_lazy(); appMain(); });",
        "console.log(init_app);",
    ])
}

#[test]
fn an_edited_library_module_keeps_its_prior_content_named_file() {
    let v1 = lazy_library(false);
    let first = assign_with_library(&v1, None, &[(0, "vendor/pkg/module-aaaaaaaa.js".into())]);
    let prior = written_ledger(&v1, &first, &[]);
    // The edit changes the module's content key, so the library placement
    // names it anew; the module is the prior's (the matcher pairs them).
    let v2 = lazy_library(true);
    let out = assign_with_library(
        &v2,
        Some(&prior),
        &[(0, "vendor/pkg/module-bbbbbbbb.js".into())],
    );
    let a = &out.assignment;
    for i in 0..=4 {
        assert_eq!(
            a[i], "vendor/pkg/module-aaaaaaaa.js",
            "statement {i}: {a:?}"
        );
    }
    assert_eq!(out.fossil_modules[0].file, "vendor/pkg/module-aaaaaaaa.js");
}

#[test]
fn a_library_module_s_new_code_never_takes_a_prior_name_from_another_package_or_an_index_file() {
    let v1 = lazy_library(false);
    let v2 = lazy_library_grown();
    for (prior_path, fresh_path) in [
        // another package's folder
        (
            "vendor/other/module-aaaaaaaa.js",
            "vendor/pkg/module-bbbbbbbb.js",
        ),
        // the index named the file
        ("vendor/pkg/module-aaaaaaaa.js", "vendor/pkg/lazy.js"),
    ] {
        let first = assign_with_library(&v1, None, &[(0, prior_path.into())]);
        let prior = written_ledger(&v1, &first, &[]);
        let out = assign_with_library(&v2, Some(&prior), &[(0, fresh_path.into())]);
        // The new statement is judged anew ...
        assert_eq!(
            out.assignment[3], fresh_path,
            "{prior_path} -> {fresh_path}"
        );
        // ... and the prior's statements, the init among them, stay.
        for s in [1, 2, 4, 5] {
            assert_eq!(
                out.assignment[s], prior_path,
                "{prior_path} -> {fresh_path}"
            );
        }
        assert_eq!(out.fossil_modules[0].file, prior_path);
    }
}

#[test]
fn a_library_module_that_gains_a_statement_keeps_its_prior_content_named_file() {
    let v1 = lazy_library(false);
    let first = assign_with_library(&v1, None, &[(0, "vendor/pkg/module-aaaaaaaa.js".into())]);
    let prior = written_ledger(&v1, &first, &[]);
    let out = assign_with_library(
        &lazy_library_grown(),
        Some(&prior),
        &[(0, "vendor/pkg/module-bbbbbbbb.js".into())],
    );
    for s in 0..=5 {
        assert_eq!(
            out.assignment[s], "vendor/pkg/module-aaaaaaaa.js",
            "{:?}",
            out.assignment
        );
    }
    assert_eq!(out.held_back, Default::default());
}

#[test]
fn an_unchanged_module_the_index_newly_claims_stays_in_its_app_file() {
    let b = lazy_library(false);
    let first = assign(&b, None);
    let prior = written_ledger(&b, &first, &[]);
    let app_file = first.fossil_modules[0].file.clone();
    assert!(app_file.starts_with("src/"), "{app_file}");
    let out = assign_with_library(
        &b,
        Some(&prior),
        &[(0, "vendor/pkg/module-bbbbbbbb.js".into())],
    );
    assert_eq!(out.assignment, first.assignment);
    assert_eq!(out.fossil_modules[0].file, app_file);
    // What the stability preference cost: the claimed statements kept in
    // the app (the bundler helper, glued to the module, among them).
    assert_eq!(out.held_back.in_app, 5, "{:?}", out.held_back);
}

#[test]
fn a_library_module_whose_claim_is_gone_stays_in_its_vendor_file() {
    let b = lazy_library(false);
    let first = assign_with_library(&b, None, &[(0, "vendor/pkg/module-aaaaaaaa.js".into())]);
    let prior = written_ledger(&b, &first, &[]);
    let out = assign(&b, Some(&prior));
    assert_eq!(out.assignment, first.assignment);
    assert_eq!(out.fossil_modules[0].file, "vendor/pkg/module-aaaaaaaa.js");
    assert_eq!(out.held_back.vendor_unclaimed, 5, "{:?}", out.held_back);
}

#[test]
fn a_library_module_claimed_for_another_package_stays_in_its_prior_package() {
    let b = lazy_library(false);
    let first = assign_with_library(
        &b,
        None,
        &[(0, "vendor/lodash-es/module-aaaaaaaa.js".into())],
    );
    let prior = written_ledger(&b, &first, &[]);
    let out = assign_with_library(
        &b,
        Some(&prior),
        &[(0, "vendor/lodash/module-aaaaaaaa.js".into())],
    );
    assert_eq!(out.assignment, first.assignment);
    assert_eq!(out.held_back.in_other_package, 5, "{:?}", out.held_back);
}

#[test]
fn a_prior_content_name_another_library_module_claims_is_not_carried() {
    let v1 = lazy_library(false);
    let first = assign_with_library(&v1, None, &[(0, "vendor/pkg/module-aaaaaaaa.js".into())]);
    let prior = written_ledger(&v1, &first, &[]);
    let v2 = lazy_library_grown();
    let out = assign_with_library(
        &v2,
        Some(&prior),
        &[
            (0, "vendor/pkg/module-bbbbbbbb.js".into()),
            (1, "vendor/pkg/module-aaaaaaaa.js".into()),
        ],
    );
    // The new statement does not join the prior file (another region of
    // this run is planned there); the prior's statements stay in it.
    assert_eq!(out.assignment[3], "vendor/pkg/module-bbbbbbbb.js");
    assert_eq!(out.assignment[1], "vendor/pkg/module-aaaaaaaa.js");
}

// ---- neighbour runs: statements of a module that stays go to the run's file

fn assign_with_runs(
    b: &Body,
    prior: Option<&StableSplitLedger>,
    runs: &[(usize, String)],
) -> FossilAssignment {
    assign_fossil(
        &b.values,
        &b.spans,
        &b.hashes,
        prior,
        FossilOptions {
            library_statements: runs,
            ..FossilOptions::default()
        },
    )
    .expect("assign")
}

/// One module that mixes library helpers with app code.
fn mixed(edited: bool) -> Body {
    body_of(&[
        ESM,
        "function libParse(text) { return text.split(\",\").map((part) => part.trim()); }",
        if edited {
            "function libJoin(parts) { return parts.filter(Boolean).join(\", \") + \".\"; }"
        } else {
            "function libJoin(parts) { return parts.join(\", \"); }"
        },
        "function libCount(parts) { return parts.length * 2; }",
        "function appMain(text) { return libJoin(libParse(text)) + libCount([text]); }",
        "var appState;",
        "var init_app = __esm(() => { appState = appMain(\"a,b\"); });",
        "console.log(init_app);",
    ])
}

/// [`mixed`] with `libJoin` gone and a new helper in its place.
fn mixed_replaced() -> Body {
    body_of(&[
        ESM,
        "function libParse(text) { return text.split(\",\").map((part) => part.trim()); }",
        "function joinRewritten(parts) { return parts.filter(Boolean).join(\", \") + \".\"; }",
        "function libCount(parts) { return parts.length * 2; }",
        "function appMain(text) { return joinRewritten(libParse(text)) + libCount([text]); }",
        "var appState;",
        "var init_app = __esm(() => { appState = appMain(\"a,b\"); });",
        "console.log(init_app);",
    ])
}

fn run_at(path: &str) -> Vec<(usize, String)> {
    (1..=3).map(|s| (s, path.to_string())).collect()
}

#[test]
fn a_run_s_statements_go_to_its_file_and_the_module_keeps_its_own() {
    let b = mixed(false);
    let plain = assign(&b, None);
    let out = assign_with_runs(&b, None, &run_at("vendor/zod/module-aaaaaaaa.js"));
    for s in 1..=3 {
        assert_eq!(out.assignment[s], "vendor/zod/module-aaaaaaaa.js");
    }
    // Everything else is where it was without the run, the module's
    // recorded file included.
    for s in [0, 4, 5, 6, 7] {
        assert_eq!(out.assignment[s], plain.assignment[s], "statement {s}");
    }
    assert_eq!(out.fossil_modules[0].file, plain.fossil_modules[0].file);
    assert!(!out.fossil_modules[0].file.starts_with("vendor/"));
}

#[test]
fn the_trail_records_a_run_s_statements_with_their_own_tier() {
    let b = mixed(false);
    let mut trail = PlacementTrail::default();
    assign_fossil(
        &b.values,
        &b.spans,
        &b.hashes,
        None,
        FossilOptions {
            trail: Some(&mut trail),
            library_statements: &run_at("vendor/zod/module-aaaaaaaa.js"),
            ..FossilOptions::default()
        },
    )
    .expect("assign");
    let tiers: Vec<&str> = (1..=3u64)
        .map(|i| {
            trail
                .rows
                .iter()
                .find(|r| r.index == i)
                .expect("row")
                .placed_by
                .as_str()
        })
        .collect();
    assert_eq!(tiers, vec!["library-run"; 3]);
    let other = trail.rows.iter().find(|r| r.index == 4).expect("row 4");
    assert_ne!(other.placed_by, "library-run");
}

#[test]
fn a_run_of_bare_declarations_alone_stays_with_the_code_that_sets_them() {
    // The run's rule takes a declaration from its library neighbours; one
    // that comes with no library code of its own is the module's.
    let b = body_of(&[
        ESM,
        "var table, cursor;",
        "function fill(rows) { return rows.map((row) => row * 2); }",
        "var initTable = __esm(() => { for (cursor = 0; cursor < 9; cursor++) table = fill([cursor]); });",
        "function main() { return initTable(); }",
    ]);
    let vendor = "vendor/fflate/module-aaaaaaaa.js".to_string();
    let alone = assign_with_runs(&b, None, &[(1, vendor.clone())]);
    assert_eq!(alone.assignment[1], alone.assignment[3]);
    let with_code = assign_with_runs(&b, None, &[(1, vendor.clone()), (2, vendor.clone())]);
    assert_eq!(with_code.assignment[1], vendor);
    assert_eq!(with_code.assignment[2], vendor);
}

#[test]
fn a_repeated_bare_declaration_goes_with_the_first() {
    // Bun writes `var cursor;` once more for every loop that had its own.
    let b = body_of(&[
        ESM,
        "var table, cursor;",
        "function fill(rows) { return rows.map((row) => row * 2); }",
        "var cursor;",
        "function main() { return fill([cursor]); }",
        "var initTable = __esm(() => { table = main(); });",
        "console.log(initTable);",
    ]);
    let vendor = "vendor/fflate/module-aaaaaaaa.js".to_string();
    let out = assign_with_runs(&b, None, &[(1, vendor.clone()), (2, vendor.clone())]);
    assert_eq!(out.assignment[1], vendor);
    assert_eq!(out.assignment[3], vendor);
    assert_ne!(out.assignment[4], vendor);
}

#[test]
fn a_run_statement_outside_the_bundle_is_refused() {
    let b = mixed(false);
    let err = assign_fossil(
        &b.values,
        &b.spans,
        &b.hashes,
        None,
        FossilOptions {
            library_statements: &[(99, "vendor/zod/module-aaaaaaaa.js".to_string())],
            ..FossilOptions::default()
        },
    )
    .expect_err("out of range");
    assert_eq!(err, super::FossilSplitError::RunOutside { statement: 99 });
}

#[test]
fn an_unchanged_statement_a_run_newly_claims_stays_in_its_app_file() {
    // The prior had no run: the helpers sat in the module's file. Now the
    // index knows them. The prior's code keeps its place; the new helper
    // is judged anew and goes to the run's file.
    let v1 = mixed(false);
    let first = assign(&v1, None);
    let prior = written_ledger(&v1, &first, &[]);
    let app_file = first.fossil_modules[0].file.clone();
    let out = assign_with_runs(
        &mixed_replaced(),
        Some(&prior),
        &run_at("vendor/zod/module-aaaaaaaa.js"),
    );
    assert_eq!(out.assignment[1], app_file);
    assert_eq!(out.assignment[2], "vendor/zod/module-aaaaaaaa.js");
    assert_eq!(out.assignment[3], app_file);
    assert_eq!(out.held_back.in_app, 2, "{:?}", out.held_back);
    // The cycle guard may release a held statement to the claimed file.
    assert_eq!(
        out.claimed[1].as_deref(),
        Some("vendor/zod/module-aaaaaaaa.js")
    );
    assert_eq!(out.claimed[2], None);
}

/// [`mixed`] with four more library helpers in the run.
fn mixed_grown() -> Body {
    body_of(&[
        ESM,
        "function libParse(text) { return text.split(\",\").map((part) => part.trim()); }",
        "function libJoin(parts) { return parts.join(\", \"); }",
        "function libCount(parts) { return parts.length * 2; }",
        "function libFirst(parts) { return parts[0] ?? null; }",
        "function libLast(parts) { return parts[parts.length - 1] ?? null; }",
        "function libSwap(pair) { return [pair[1], pair[0]]; }",
        "function libKeys(record) { return Object.keys(record).sort(); }",
        "function appMain(text) { return libJoin(libParse(text)) + libCount([text]); }",
        "var appState;",
        "var init_app = __esm(() => { appState = appMain(\"a,b\"); });",
        "console.log(init_app);",
    ])
}

#[test]
fn a_run_that_gains_statements_keeps_its_prior_file() {
    // Three of the run's seven statements lived in the prior run's file:
    // fewer than half, and still the run's one predecessor. The new
    // statements join it, so no file is renamed.
    let v1 = mixed(false);
    let first = assign_with_runs(&v1, None, &run_at("vendor/zod/module-aaaaaaaa.js"));
    let prior = written_ledger(&v1, &first, &[]);
    let runs: Vec<(usize, String)> = (1..=7)
        .map(|s| (s, "vendor/zod/module-bbbbbbbb.js".to_string()))
        .collect();
    let out = assign_with_runs(&mixed_grown(), Some(&prior), &runs);
    for s in 1..=7 {
        assert_eq!(
            out.assignment[s], "vendor/zod/module-aaaaaaaa.js",
            "{:?}",
            out.assignment
        );
    }
}

#[test]
fn two_runs_from_one_prior_file_do_not_both_take_its_name() {
    // The prior run split in two: the half with more of its statements
    // keeps the file for its new code, the other names its own.
    let v1 = mixed_grown();
    let all: Vec<(usize, String)> = (1..=7)
        .map(|s| (s, "vendor/zod/module-aaaaaaaa.js".to_string()))
        .collect();
    let first = assign_with_runs(&v1, None, &all);
    let prior = written_ledger(&v1, &first, &[]);
    let v2 = body_of(&[
        ESM,
        "function libParse(text) { return text.split(\",\").map((part) => part.trim()); }",
        "function libJoin(parts) { return parts.join(\", \"); }",
        "function newOne(a) { return a ? a.one : 1; }",
        "function appMain(text) { return libJoin(libParse(text)) + libCount([text]); }",
        "function libCount(parts) { return parts.length * 2; }",
        "function libFirst(parts) { return parts[0] ?? null; }",
        "function libLast(parts) { return parts[parts.length - 1] ?? null; }",
        "function newTwo(b) { return b ? b.two : 2; }",
        "var appState;",
        "var init_app = __esm(() => { appState = appMain(\"a,b\"); });",
        "console.log(init_app);",
    ]);
    let mut runs: Vec<(usize, String)> = (1..=3)
        .map(|s| (s, "vendor/zod/module-bbbbbbbb.js".to_string()))
        .collect();
    runs.extend((5..=8).map(|s| (s, "vendor/zod/module-cccccccc.js".to_string())));
    let out = assign_with_runs(&v2, Some(&prior), &runs);
    let a = &out.assignment;
    for s in [1, 2, 5, 6, 7] {
        assert_eq!(a[s], "vendor/zod/module-aaaaaaaa.js", "{a:?}");
    }
    assert_eq!(a[3], "vendor/zod/module-bbbbbbbb.js", "{a:?}");
    assert_eq!(a[8], "vendor/zod/module-aaaaaaaa.js", "{a:?}");
}

#[test]
fn an_edited_run_keeps_its_prior_content_named_file() {
    let v1 = mixed(false);
    let first = assign_with_runs(&v1, None, &run_at("vendor/zod/module-aaaaaaaa.js"));
    let prior = written_ledger(&v1, &first, &[]);
    // One of the three statements changed, so the run's content name did;
    // most of the run lived in the prior file, and it stays there.
    let v2 = mixed(true);
    let out = assign_with_runs(&v2, Some(&prior), &run_at("vendor/zod/module-bbbbbbbb.js"));
    for s in 1..=3 {
        assert_eq!(
            out.assignment[s], "vendor/zod/module-aaaaaaaa.js",
            "{:?}",
            out.assignment
        );
    }
}

#[test]
fn a_run_claimed_for_another_package_leaves_the_prior_s_statements_where_they_were() {
    let v1 = mixed(false);
    let first = assign_with_runs(&v1, None, &run_at("vendor/lodash-es/module-aaaaaaaa.js"));
    let prior = written_ledger(&v1, &first, &[]);
    let out = assign_with_runs(
        &mixed_replaced(),
        Some(&prior),
        &run_at("vendor/lodash/module-bbbbbbbb.js"),
    );
    assert_eq!(out.assignment[1], "vendor/lodash-es/module-aaaaaaaa.js");
    assert_eq!(out.assignment[3], "vendor/lodash-es/module-aaaaaaaa.js");
    // The new statement goes where the claim says, not into the other
    // package's file.
    assert_eq!(out.assignment[2], "vendor/lodash/module-bbbbbbbb.js");
    assert_eq!(out.held_back.in_other_package, 2, "{:?}", out.held_back);
}

#[test]
fn an_edited_statement_keeps_the_place_its_name_had() {
    // A statement the naming stage carried the prior's name to is the
    // prior's statement, edited: it stays in its file like an unchanged
    // one, claim or no claim.
    let v1 = mixed(false);
    let first = assign(&v1, None);
    let prior = written_ledger(&v1, &first, &[]);
    let out = assign_with_runs(
        &mixed(true),
        Some(&prior),
        &run_at("vendor/zod/module-aaaaaaaa.js"),
    );
    assert_eq!(out.assignment[2], first.fossil_modules[0].file);
}

#[test]
fn unchanged_statements_that_left_a_run_stay_in_the_run_s_file() {
    // The prior moved the helpers; this release's claims no longer make a
    // run of them (a claim came and went with no change to the code).
    // Unchanged code does not change file: they stay where the prior put
    // them, as a carried statement stays in its prior app file.
    let b = mixed(false);
    let first = assign_with_runs(&b, None, &run_at("vendor/zod/module-aaaaaaaa.js"));
    let prior = written_ledger(&b, &first, &[]);
    let out = assign(&b, Some(&prior));
    for s in 1..=3 {
        assert_eq!(out.assignment[s], "vendor/zod/module-aaaaaaaa.js", "{s}");
    }
    // The app's own statements and the module's file are untouched.
    assert!(!out.fossil_modules[0].file.starts_with("vendor/"));
    for s in [4, 5, 6] {
        assert_eq!(out.assignment[s], out.fossil_modules[0].file, "{s}");
    }
    // And it holds on the next release.
    let again = assign(&b, Some(&written_ledger(&b, &out, &[])));
    assert_eq!(again.assignment, out.assignment);
}

#[test]
fn an_edited_statement_that_left_a_run_goes_back_to_its_module_s_file() {
    // Changed code is judged anew: with no claim it is app code.
    let v1 = mixed(false);
    let first = assign_with_runs(&v1, None, &run_at("vendor/zod/module-aaaaaaaa.js"));
    let prior = written_ledger(&v1, &first, &[]);
    let v2 = body_of(&[
        ESM,
        "function libParse(text) { return text.split(\",\").map((part) => part.trim()); }",
        "function joinRewritten(parts) { return parts.filter(Boolean).join(\", \") + \".\"; }",
        "function libCount(parts) { return parts.length * 2; }",
        "function appMain(text) { return joinRewritten(libParse(text)) + libCount([text]); }",
        "var appState;",
        "var init_app = __esm(() => { appState = appMain(\"a,b\"); });",
        "console.log(init_app);",
    ]);
    let out = assign(&v2, Some(&prior));
    assert_eq!(out.assignment[1], "vendor/zod/module-aaaaaaaa.js");
    assert_eq!(out.assignment[2], out.fossil_modules[0].file);
    assert!(!out.assignment[2].starts_with("vendor/"));
}

#[test]
fn a_new_module_made_of_a_prior_run_s_statements_is_not_filed_into_the_run_s_file() {
    // The prior held the three helpers in a run's file. Upstream now gives
    // them a module of their own (a new init, after the app's) and the
    // index no longer claims them: the new module is app code with a file
    // of its own, not the vendor file its statements came from.
    let v1 = mixed(false);
    let first = assign_with_runs(&v1, None, &run_at("vendor/zod/module-aaaaaaaa.js"));
    let prior = written_ledger(&v1, &first, &[]);
    let v2 = body_of(&[
        ESM,
        "function appMain(text) { return libJoin(libParse(text)) + libCount([text]); }",
        "var appState;",
        "var init_app = __esm(() => { appState = appMain(\"a,b\"); });",
        "function libParse(text) { return text.split(\",\").map((part) => part.trim()); }",
        "function libJoin(parts) { return parts.join(\", \"); }",
        "function libCount(parts) { return parts.length * 2; }",
        "var init_lib = __esm(() => { init_app(); });",
        "console.log(init_lib);",
    ]);
    let out = assign(&v2, Some(&prior));
    // The module's init (7) and its recorded file are the app's; the
    // unchanged helpers stay in the file they were in.
    assert!(
        !out.assignment[7].starts_with("vendor/"),
        "{:?}",
        out.assignment
    );
    assert!(
        out.fossil_modules
            .iter()
            .all(|m| !m.file.starts_with("vendor/"))
    );
    for s in 4..=6 {
        assert_eq!(out.assignment[s], "vendor/zod/module-aaaaaaaa.js");
    }
}

#[test]
fn every_statement_with_one_prior_statement_is_paired_with_its_file() {
    let out = assign(&image_v2(), Some(&image_prior()));
    let files: Vec<Option<&str>> = out
        .prior_pairs
        .iter()
        .map(|p| p.as_ref().map(|p| p.file.as_str()))
        .collect();
    assert_eq!(files[1], Some("src/media/resize.js"));
    assert_eq!(files[3], Some("src/media/limits.js"));
    // The entry file is the eager zone's: no pair.
    assert_eq!(files[9], None);
    let moves = crate::place::prior_moves::count_prior_moves(&out.prior_pairs, &out.assignment);
    assert_eq!((moves.paired, moves.moved), (9, 0), "{moves:?}");
}

#[test]
fn a_run_without_a_prior_pairs_nothing() {
    assert!(assign(&image_v2(), None).prior_pairs.is_empty());
}

/// One chunk whose statements lived in three prior files: two config
/// helpers, two render helpers, and the chunk's own code. `extra` holds
/// `(body index to insert before, statement)`.
fn spread(extra: &[(usize, &str)]) -> Body {
    let mut lines = vec![
        ESM,
        "function readConfig(path) { return path + \".json\"; }",
        "function parseConfig(text) { return text.split(\"=\"); }",
        "function drawBox(width) { return \"#\".repeat(width); }",
        "function drawLine(width) { return \"-\".repeat(width); }",
        "function chunkMain() { return drawBox(2) + readConfig(\"a\"); }",
        "var chunkState;",
        "var init_chunk = __esm(() => { chunkState = chunkMain(); });",
        "console.log(init_chunk);",
    ];
    let mut at: Vec<(usize, &str)> = extra.to_vec();
    at.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (i, line) in at {
        lines.insert(i, line);
    }
    body_of(&lines)
}

const CONFIG: &str = "src/config.js";
const RENDER: &str = "src/render.js";
const CHUNK: &str = "src/chunk.js";

/// The prior of [`spread`] with the helpers in `first` and `second`.
fn spread_prior(first: &str, second: &str) -> StableSplitLedger {
    let b = spread(&[]);
    let cold = assign(&b, None);
    let mut prior = written_ledger(&b, &cold, &[(cold.fossil_modules[0].file.as_str(), CHUNK)]);
    for (s, file) in [(1, first), (2, first), (3, second), (4, second)] {
        prior.order[s] = file.to_string();
        for n in crate::twins::fossil::declared_names(&b.values[s]) {
            prior.name_to_files.insert(n, vec![file.to_string()]);
        }
    }
    prior
}

fn file_of<'a>(b: &Body, out: &'a FossilAssignment, name: &str) -> &'a str {
    let s = b
        .values
        .iter()
        .position(|v| {
            crate::twins::fossil::declared_names(v)
                .iter()
                .any(|n| n == name)
        })
        .expect("declared");
    &out.assignment[s]
}

#[test]
fn an_edited_statement_keeps_its_file_when_another_file_binds_its_name_inside() {
    // The record lists every name a statement binds, its parameters too:
    // a render helper that takes a `readConfig` parameter lists the name.
    // That helper is unchanged and declares no `readConfig` of its own, so
    // the name still says where the edited `readConfig` lived.
    let mut prior = spread_prior(CONFIG, RENDER);
    let names = prior.emit_names.as_mut().expect("names");
    names[3] = Some("drawBox,readConfig".to_string());
    (prior.name_to_files.get_mut("readConfig").expect("declared")).push(RENDER.to_string());
    let b = body_of(&[
        ESM,
        "function readConfig(path) { return path + \".yaml\"; }",
        "function parseConfig(text) { return text.split(\"=\"); }",
        "function drawBox(width) { return \"#\".repeat(width); }",
        "function drawLine(width) { return \"-\".repeat(width); }",
        "function chunkMain() { return drawBox(2) + readConfig(\"a\"); }",
        "var chunkState;",
        "var init_chunk = __esm(() => { chunkState = chunkMain(); });",
        "console.log(init_chunk);",
    ]);
    let out = assign(&b, Some(&prior));
    assert_eq!(
        file_of(&b, &out, "readConfig"),
        CONFIG,
        "{:?}",
        out.assignment
    );
}

#[test]
fn a_new_statement_between_two_statements_of_one_file_joins_that_file() {
    let b = spread(&[(2, "function mergeConfig(a, b) { return { ...a, ...b }; }")]);
    let out = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    assert_eq!(
        file_of(&b, &out, "mergeConfig"),
        CONFIG,
        "{:?}",
        out.assignment
    );
    assert_eq!(file_of(&b, &out, "readConfig"), CONFIG);
    assert_eq!(file_of(&b, &out, "drawBox"), RENDER);
    assert_eq!(file_of(&b, &out, "init_chunk"), CHUNK);
    assert_eq!(out.new_code.joined, 1, "{:?}", out.new_code);
}

#[test]
fn a_new_statement_between_two_statements_of_the_chunk_s_file_stays_there() {
    let b = spread(&[
        (6, "function chunkHelper() { return 1; }"),
        (7, "var chunkExtra;"),
    ]);
    let out = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    assert_eq!(file_of(&b, &out, "chunkHelper"), CHUNK);
    assert_eq!(file_of(&b, &out, "chunkExtra"), CHUNK);
    assert_eq!((out.new_code.joined, out.new_code.stayed), (0, 2));
    let trail = trail_run(&b, &spread_prior(CONFIG, RENDER));
    let helper = b
        .values
        .iter()
        .position(|v| crate::twins::fossil::declared_names(v) == ["chunkHelper"]);
    let row = trail.rows.iter().find(|r| Some(r.index as usize) == helper);
    assert_eq!(row.expect("row").placed_by, "fossil:beside-neighbours");
}

#[test]
fn a_short_run_between_two_files_joins_the_one_it_reads() {
    let b = spread(&[(
        3,
        "function drawFrame(width) { return drawBox(width) + drawLine(width); }",
    )]);
    let out = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    assert_eq!(
        file_of(&b, &out, "drawFrame"),
        RENDER,
        "{:?}",
        out.assignment
    );
}

#[test]
fn a_short_run_that_reads_neither_file_joins_the_file_before_it() {
    let b = spread(&[
        (3, "function plainOne() { return 1; }"),
        (3, "var plainTwo;"),
    ]);
    let out = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    assert_eq!(
        file_of(&b, &out, "plainOne"),
        CONFIG,
        "{:?}",
        out.assignment
    );
    assert_eq!(file_of(&b, &out, "plainTwo"), CONFIG, "one run, one file");
}

/// A function long enough to make its run a file.
fn long_function(name: &str) -> String {
    format!(
        "function {name}() {{ return [{}]; }}",
        vec!["\"a long literal that fills the body\""; 80].join(", ")
    )
}

#[test]
fn a_long_run_between_two_files_becomes_a_file_named_by_its_first_function() {
    let long = long_function("paintCanvas");
    let b = spread(&[(3, "var canvasState;"), (3, long.as_str())]);
    let out = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    assert_eq!(
        file_of(&b, &out, "paintCanvas"),
        "src/paint-canvas.js",
        "{:?}",
        out.assignment
    );
    assert_eq!(file_of(&b, &out, "canvasState"), "src/paint-canvas.js");
    assert_eq!(file_of(&b, &out, "parseConfig"), CONFIG);
    assert_eq!((out.new_code.new_files, out.new_code.in_new_files), (1, 2));
}

#[test]
fn a_run_s_new_file_never_takes_a_path_in_use() {
    let long = long_function("render");
    let b = spread(&[(3, long.as_str())]);
    let out = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    assert_eq!(
        file_of(&b, &out, "render"),
        "src/render-2.js",
        "{:?}",
        out.assignment
    );
}

#[test]
fn a_run_s_new_file_holds_on_the_next_hop_and_takes_what_is_added_inside_it() {
    let long = long_function("paintCanvas");
    let b = spread(&[(3, "var canvasState;"), (3, long.as_str())]);
    let second = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    let prior = written_ledger(&b, &second, &[]);
    let grown = spread(&[
        (3, "var canvasState;"),
        (3, "function canvasSize() { return 4; }"),
        (3, long.as_str()),
    ]);
    let third = assign(&grown, Some(&prior));
    for name in ["paintCanvas", "canvasSize", "canvasState"] {
        assert_eq!(
            file_of(&grown, &third, name),
            "src/paint-canvas.js",
            "{name}"
        );
    }
    assert_eq!(third.new_code.new_files, 0);
}

#[test]
fn a_new_statement_beside_library_code_stays_in_its_module_s_file() {
    let vendor = "vendor/boxes/module-aaaaaaaa.js";
    let b = spread(&[(4, "function drawDot() { return \".\"; }")]);
    let out = assign(&b, Some(&spread_prior(CONFIG, vendor)));
    assert_eq!(file_of(&b, &out, "drawBox"), vendor);
    assert_eq!(file_of(&b, &out, "drawDot"), CHUNK, "{:?}", out.assignment);
    // Library code on one side only: the app file on the other side.
    let b = spread(&[(3, "function configDefaults() { return {}; }")]);
    let out = assign(&b, Some(&spread_prior(CONFIG, vendor)));
    assert_eq!(
        file_of(&b, &out, "configDefaults"),
        CONFIG,
        "{:?}",
        out.assignment
    );
}

#[test]
fn the_trail_names_the_tier_that_placed_a_new_statement() {
    let long = long_function("paintCanvas");
    let b = spread(&[
        (3, long.as_str()),
        (2, "function mergeConfig(a, b) { return { ...a, ...b }; }"),
    ]);
    let trail = trail_run(&b, &spread_prior(CONFIG, RENDER));
    let tier = |name: &str| {
        let s = b
            .values
            .iter()
            .position(|v| {
                crate::twins::fossil::declared_names(v)
                    .iter()
                    .any(|n| n == name)
            })
            .expect("declared");
        trail
            .rows
            .iter()
            .find(|r| r.index == s as u64)
            .map(|r| r.placed_by.clone())
            .expect("row")
    };
    assert_eq!(tier("mergeConfig"), "fossil:beside-neighbours");
    assert_eq!(tier("readConfig"), "fossil:kept-statement");
    assert_eq!(tier("paintCanvas"), "fossil:new-run-file");
}

#[test]
fn a_statement_the_prior_names_in_two_files_goes_to_the_one_beside_it() {
    // `drawBox` is known to the prior under two files, so it has no pair
    // and is no new code; one of the two files is its neighbour's.
    let b = spread(&[]);
    let mut prior = spread_prior(CONFIG, RENDER);
    prior.name_to_files.insert(
        "drawBox".into(),
        vec![RENDER.to_string(), "src/other.js".to_string()],
    );
    prior.order[3] = "src/other.js".into();
    prior
        .hashes
        .as_mut()
        .expect("hashes")
        .push(b.hashes[3].clone());
    prior.order.push(RENDER.into());
    let out = assign(&b, Some(&prior));
    assert_eq!(file_of(&b, &out, "drawBox"), RENDER, "{:?}", out.assignment);
    assert_eq!(out.new_code.statements, 0, "{:?}", out.new_code);
}

#[test]
fn a_statement_whose_prior_files_are_not_beside_it_stays_with_its_module() {
    let b = spread(&[]);
    let mut prior = spread_prior(CONFIG, RENDER);
    let others = ["src/other.js", "src/third.js"];
    (prior.name_to_files).insert("drawBox".into(), others.map(String::from).to_vec());
    prior.order[3] = others[0].into();
    (prior.hashes.as_mut().expect("hashes")).push(b.hashes[3].clone());
    prior.order.push(others[1].into());
    let out = assign(&b, Some(&prior));
    assert_eq!(file_of(&b, &out, "drawBox"), CHUNK, "{:?}", out.assignment);
}

#[test]
fn an_edited_statement_that_was_a_whole_file_keeps_that_file() {
    let mut prior = spread_prior(CONFIG, RENDER);
    prior.order[2] = "src/parse-config.js".into();
    (prior.name_to_files).insert("parseConfig".into(), vec!["src/parse-config.js".into()]);
    // Edited past recognition, under another name, and long enough to be
    // a new file by itself.
    let edited = format!(
        "function readPairs(text) {{ return [text, \"{}\"]; }}",
        "x".repeat(3_000)
    );
    let b = body_of(&[
        ESM,
        "function readConfig(path) { return path + \".json\"; }",
        &edited,
        "function drawBox(width) { return \"#\".repeat(width); }",
        "function drawLine(width) { return \"-\".repeat(width); }",
        "function chunkMain() { return drawBox(2) + readConfig(\"a\"); }",
        "var chunkState;",
        "var init_chunk = __esm(() => { chunkState = chunkMain(); });",
        "console.log(init_chunk);",
    ]);
    let out = assign(&b, Some(&prior));
    let file = file_of(&b, &out, "readPairs");
    assert_eq!(file, "src/parse-config.js", "{:?}", out.assignment);
}

#[test]
fn a_statement_whose_shape_the_prior_holds_is_not_new() {
    // The same code under a name the prior does not know: the prior's
    // statement renamed, as far as anyone can tell.
    let b = spread(&[]);
    let mut prior = spread_prior(CONFIG, RENDER);
    prior.name_to_files.remove("parseConfig");
    prior.emit_names.as_mut().expect("names")[2] = Some("parseOld".into());
    prior
        .name_to_files
        .insert("parseOld".into(), vec![CONFIG.to_string()]);
    // Two prior files held the shape, so the hash pairs nothing; both are
    // beside it, and the one before it is taken.
    prior
        .hashes
        .as_mut()
        .expect("hashes")
        .push(b.hashes[2].clone());
    prior.order.push(RENDER.into());
    let out = assign(&b, Some(&prior));
    assert_eq!(
        file_of(&b, &out, "parseConfig"),
        CONFIG,
        "{:?}",
        out.assignment
    );
    assert_eq!(out.new_code.statements, 0, "{:?}", out.new_code);
}

#[test]
fn a_new_bare_declaration_is_new_whatever_its_shape() {
    // Every `var x;` has one hash; its name says it is new.
    let b = spread(&[(2, "var configCache;")]);
    let out = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    assert_eq!(
        file_of(&b, &out, "configCache"),
        CONFIG,
        "{:?}",
        out.assignment
    );
}

#[test]
fn a_prior_name_whose_statement_lives_on_elsewhere_does_not_make_new_code_old() {
    // The new function wears `drawBox`, the name the prior gave code this
    // bundle still holds under another name.
    let b = body_of(&[
        ESM,
        "function readConfig(path) { return path + \".json\"; }",
        "function drawBox(a, b) { return { ...a, ...b }; }",
        "function parseConfig(text) { return text.split(\"=\"); }",
        "function boxOfWidth(width) { return \"#\".repeat(width); }",
        "function drawLine(width) { return \"-\".repeat(width); }",
        "function chunkMain() { return boxOfWidth(2) + readConfig(\"a\"); }",
        "var chunkState;",
        "var init_chunk = __esm(() => { chunkState = chunkMain(); });",
        "console.log(init_chunk);",
    ]);
    let out = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    assert_eq!(out.assignment[2], CONFIG, "{:?}", out.assignment);
}

/// Two declarations of the config file, so that a declaration of two or
/// three names has a shape the prior and the bundle both hold elsewhere.
const CONFIG_VARS: [&str; 2] = ["var cfgA, cfgB, cfgC;", "var cfgD, cfgE;"];

/// [`spread`] with the config declarations and `declaration`.
fn spread_declaring(declaration: &str) -> Body {
    spread(&[(6, declaration), (2, CONFIG_VARS[0]), (2, CONFIG_VARS[1])])
}

/// The prior of [`spread_declaring`]: the config declarations in the
/// config file, and each of `declarations` in the file given with it.
fn declaration_prior(declarations: &[(&str, &str)]) -> StableSplitLedger {
    let config = CONFIG_VARS.iter().map(|d| (*d, CONFIG));
    let all: Vec<(&str, &str)> = declarations.iter().copied().chain(config).collect();
    let extra: Vec<(usize, &str)> = all.iter().map(|d| (5, d.0)).collect();
    let b = spread(&extra);
    let cold = assign(&b, None);
    let mut prior = written_ledger(&b, &cold, &[(cold.fossil_modules[0].file.as_str(), CHUNK)]);
    let mut files: Vec<(usize, &str)> = vec![(1, CONFIG), (2, CONFIG), (3, RENDER), (4, RENDER)];
    for (declaration, file) in all {
        let code = declaration.trim_end_matches(';');
        let first = code
            .trim_start_matches("var ")
            .split(',')
            .next()
            .expect("a name");
        let at = b.values.iter().position(|v| {
            crate::twins::fossil::declared_names(v)
                .first()
                .map(String::as_str)
                == Some(first)
        });
        files.push((at.expect("declared"), file));
    }
    for (s, file) in files {
        prior.order[s] = file.to_string();
        for n in crate::twins::fossil::declared_names(&b.values[s]) {
            prior.name_to_files.insert(n, vec![file.to_string()]);
        }
    }
    prior
}

const BOX_VARS: &str = "var boxWidth, boxStyle, boxTool;";

#[test]
fn a_declaration_with_one_name_changed_stays_in_its_prior_file() {
    // The third binding took a new name; two names are the prior's.
    let b = spread_declaring("var boxWidth, boxStyle, boxPanel;");
    let out = assign(&b, Some(&declaration_prior(&[(BOX_VARS, RENDER)])));
    assert_eq!(
        file_of(&b, &out, "boxPanel"),
        RENDER,
        "{:?}",
        out.assignment
    );
    assert_eq!(file_of(&b, &out, "chunkState"), CHUNK);
    assert_eq!(file_of(&b, &out, "cfgA"), CONFIG);
}

#[test]
fn a_declaration_that_gains_a_name_stays_in_its_prior_file() {
    let b = spread_declaring("var boxWidth, boxStyle, boxTool, boxPanel;");
    let out = assign(&b, Some(&declaration_prior(&[(BOX_VARS, RENDER)])));
    assert_eq!(
        file_of(&b, &out, "boxPanel"),
        RENDER,
        "{:?}",
        out.assignment
    );
}

#[test]
fn a_declaration_that_loses_a_name_stays_in_its_prior_file() {
    let b = spread_declaring("var boxWidth, boxStyle;");
    let out = assign(&b, Some(&declaration_prior(&[(BOX_VARS, RENDER)])));
    assert_eq!(
        file_of(&b, &out, "boxStyle"),
        RENDER,
        "{:?}",
        out.assignment
    );
}

#[test]
fn a_declaration_keeps_its_file_when_an_edited_function_binds_its_name_inside() {
    // The config reader took a `boxStyle` parameter, and upstream edited
    // it: the record lists the name in the config file too, and nothing
    // says that statement only bound it inside. A declaration lists only
    // what it declares, so the one prior declaration of the name says
    // where it lived.
    let mut prior = declaration_prior(&[(BOX_VARS, RENDER)]);
    let names = prior.emit_names.as_mut().expect("names");
    names[1] = Some("boxStyle,readConfig".to_string());
    (prior.name_to_files.get_mut("boxStyle").expect("declared")).push(CONFIG.to_string());
    let b = body_of(&[
        ESM,
        "function readConfig(path) { return path + \".yaml\"; }",
        CONFIG_VARS[1],
        CONFIG_VARS[0],
        "function parseConfig(text) { return text.split(\"=\"); }",
        "function drawBox(width) { return \"#\".repeat(width); }",
        "function drawLine(width) { return \"-\".repeat(width); }",
        "function chunkMain() { return drawBox(2) + readConfig(\"a\"); }",
        "var boxWidth, boxStyle;",
        "var chunkState;",
        "var init_chunk = __esm(() => { chunkState = chunkMain(); });",
        "console.log(init_chunk);",
    ]);
    let out = assign(&b, Some(&prior));
    assert_eq!(
        file_of(&b, &out, "boxStyle"),
        RENDER,
        "{:?}",
        out.assignment
    );
}

#[test]
fn a_declaration_with_one_prior_name_of_two_stays_in_its_prior_file() {
    let b = spread_declaring("var boxWidth, boxPanel;");
    let prior = declaration_prior(&[("var boxWidth, boxTool;", RENDER)]);
    let out = assign(&b, Some(&prior));
    assert_eq!(
        file_of(&b, &out, "boxPanel"),
        RENDER,
        "{:?}",
        out.assignment
    );
}

#[test]
fn a_declaration_whose_prior_names_came_from_two_files_stays_with_its_module() {
    let b = spread_declaring("var boxWidth, cfgF, boxPanel;");
    let prior = declaration_prior(&[("var boxWidth, boxStyle;", RENDER), ("var cfgF;", CONFIG)]);
    let out = assign(&b, Some(&prior));
    assert_eq!(file_of(&b, &out, "boxPanel"), CHUNK, "{:?}", out.assignment);
}

#[test]
fn a_declaration_wearing_the_name_of_code_that_is_still_here_stays_with_its_module() {
    // `drawBox` is the prior's name of a function this bundle still holds
    // under another name.
    let b = body_of(&[
        ESM,
        "function readConfig(path) { return path + \".json\"; }",
        "function parseConfig(text) { return text.split(\"=\"); }",
        "function boxOfWidth(width) { return \"#\".repeat(width); }",
        "function drawLine(width) { return \"-\".repeat(width); }",
        "function chunkMain() { return boxOfWidth(2) + readConfig(\"a\"); }",
        "var drawBox, boxPanel;",
        "var chunkState;",
        "var init_chunk = __esm(() => { chunkState = chunkMain(); });",
        "console.log(init_chunk);",
    ]);
    let out = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    assert_eq!(file_of(&b, &out, "boxPanel"), CHUNK, "{:?}", out.assignment);
}

#[test]
fn a_declaration_kept_by_some_of_its_names_holds_on_the_next_hop() {
    let b = spread_declaring("var boxWidth, boxStyle, boxPanel;");
    let second = assign(&b, Some(&declaration_prior(&[(BOX_VARS, RENDER)])));
    assert_eq!(file_of(&b, &second, "boxPanel"), RENDER);
    let third = assign(&b, Some(&written_ledger(&b, &second, &[])));
    assert_eq!(third.assignment, second.assignment);
}

#[test]
fn a_run_that_declares_only_minified_names_is_no_file_of_its_own() {
    let long = long_function("Qx7$1");
    let b = spread(&[(3, long.as_str())]);
    let out = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    assert_eq!(out.assignment[3], CONFIG, "{:?}", out.assignment);
    assert_eq!(out.new_code.new_files, 0);
}

/// v1 of the barrel case: two modules whose setup bodies only start
/// another module, one call and two calls.
fn barrels_v1() -> Body {
    body_of(&[
        ESM,
        "function cOne(k) { return !k; }",
        "var init_c = __esm(() => {});",
        "function aOne(k) { return k + 1; }",
        "function aTwo(k) { return k * 2; }",
        "function aThree(k) { return k - 3; }",
        "var init_a = __esm(() => { init_c(); });",
        "function bOne(k) { return [k]; }",
        "function bTwo(k) { return { k }; }",
        "function bThree(k) { return typeof k; }",
        "var init_b = __esm(() => { init_c(); init_c(); });",
        "console.log(init_a, init_b);",
    ])
}

#[test]
fn an_init_whose_masked_shape_moved_to_another_module_stays_with_its_own_module() {
    let b = barrels_v1();
    let first = assign(&b, None);
    let files: Vec<String> = (first.fossil_modules.iter())
        .map(|m| m.file.clone())
        .collect();
    let prior = written_ledger(
        &b,
        &first,
        &[
            (files[0].as_str(), "src/c.js"),
            (files[1].as_str(), "src/a.js"),
            (files[2].as_str(), "src/b.js"),
        ],
    );
    // Each setup body gained a call: the first module's init now has the
    // second's prior shape, once on both sides.
    let v2 = body_of(&[
        ESM,
        "function cOne(k) { return !k; }",
        "var init_c = __esm(() => {});",
        "function aOne(k) { return k + 1; }",
        "function aTwo(k) { return k * 2; }",
        "function aThree(k) { return k - 3; }",
        "var init_a = __esm(() => { init_c(); init_c(); });",
        "function bOne(k) { return [k]; }",
        "function bTwo(k) { return { k }; }",
        "function bThree(k) { return typeof k; }",
        "var init_b = __esm(() => { init_c(); init_c(); init_c(); });",
        "console.log(init_a, init_b);",
    ]);
    let out = assign(&v2, Some(&prior));
    let a = &out.assignment;
    assert_eq!(a[6], "src/a.js", "{a:?}");
    assert_eq!(a[10], "src/b.js", "{a:?}");
    let moved = crate::place::prior_moves::count_prior_moves(&out.prior_pairs, a);
    assert_eq!(moved.moved, 0, "{moved:?}");
}

#[test]
fn a_long_run_in_the_place_of_a_vanished_prior_statement_stays_in_its_file() {
    // Upstream edited the config parser and the run renamed it: it is new
    // code, long, between the config file and the render file. In the
    // prior the config file's next statement after `readConfig` was the
    // parser, which nothing here is any more: the run is that statement.
    let long = long_function("parseConfigText");
    let b = body_of(&[
        ESM,
        "function readConfig(path) { return path + \".json\"; }",
        long.as_str(),
        "function drawBox(width) { return \"#\".repeat(width); }",
        "function drawLine(width) { return \"-\".repeat(width); }",
        "function chunkMain() { return drawBox(2) + readConfig(\"a\"); }",
        "var chunkState;",
        "var init_chunk = __esm(() => { chunkState = chunkMain(); });",
        "console.log(init_chunk);",
    ]);
    let out = assign(&b, Some(&spread_prior(CONFIG, RENDER)));
    assert_eq!(
        file_of(&b, &out, "parseConfigText"),
        CONFIG,
        "{:?}",
        out.assignment
    );
    assert_eq!(out.new_code.new_files, 0, "{:?}", out.new_code);
}

#[test]
fn an_init_does_not_follow_the_code_of_a_module_that_lost_its_init() {
    let fixture = [
        "function openFixture(name) { return name + \".json\"; }",
        "function cleanFixture(text) { return text.trim().toLowerCase(); }",
        "function storeFixture(name, text) { return [openFixture(name), cleanFixture(text)]; }",
        "function dropFixture(list, name) { return list.filter((n) => n !== name); }",
    ];
    let read = "function readPart(part, size) { return part.slice(0, size); }";
    let v1 = body_of(
        &[
            &[ESM],
            fixture.as_slice(),
            &[
                "var kinds;",
                "var init_fixture = __esm(() => { kinds = storeFixture(\"a\", \"b\"); });",
                read,
                "var limit;",
                "var init_read = __esm(() => { limit = readPart(\"abc\", 2); });",
                "console.log(init_read, init_fixture);",
            ],
        ]
        .concat(),
    );
    let first = assign(&v1, None);
    let prior = written_ledger(&v1, &first, &[]);
    // The next build evaluates `kinds` in place, and the reader's setup
    // code was edited, so its init has a new name and new code.
    let v2 = body_of(
        &[
            &[ESM],
            fixture.as_slice(),
            &[
                "var kinds = [\"a.json\", \"b\"];",
                read,
                "var limit;",
                "var init_part = __esm(() => { limit = readPart(\"abcd\", 3) + dropFixture([], 1); });",
                "console.log(init_part);",
            ],
        ]
        .concat(),
    );
    let module_of = [0, 1, 1, 1, 1, 1, 2, 2, 2, 3];
    let second = assign_fossil(
        &v2.values,
        &v2.spans,
        &v2.hashes,
        Some(&prior),
        FossilOptions {
            module_of: &module_of,
            ..FossilOptions::default()
        },
    )
    .expect("assign");
    assert_eq!(second.assignment[8], first.assignment[9]);
    assert_eq!(second.assignment[1], first.assignment[1]);
}

/// A module of `groups` runs of six functions, about 24,000 bytes a run;
/// the functions of a run call each other. Then the module's init.
fn long_module(groups: usize) -> Body {
    let mut lines = vec![ESM.to_string()];
    for g in 0..groups {
        for f in 0..6 {
            let calls: String = (0..6)
                .map(|o| format!("group{g}Function{o}(input);"))
                .collect();
            let filler = format!("text = text + \"{}\";", "x".repeat(3_700));
            lines.push(format!(
                "function group{g}Function{f}(input) {{ let text = \"\"; {calls} {filler} return text; }}"
            ));
        }
    }
    lines.push("var init_long = __esm(() => { group0Function0(1); });".into());
    body_of(&lines.iter().map(String::as_str).collect::<Vec<_>>())
}

#[test]
fn a_long_module_without_a_prior_is_laid_out_in_files_of_related_code() {
    let b = long_module(4);
    let a = assign(&b, None).assignment;
    let files: Vec<&str> = (0..4).map(|g| a[1 + 6 * g].as_str()).collect();
    for g in 0..4 {
        for f in 0..6 {
            assert_eq!(a[1 + 6 * g + f], files[g], "group {g}, function {f}");
        }
    }
    let own = a[25].as_str();
    assert_eq!(files[3], own, "the init's run keeps the module's file");
    let folder = own.strip_suffix(".js").expect("a script");
    assert_eq!(files[1], format!("{folder}/group1-function0.js"));
    assert_eq!(files[2], format!("{folder}/group2-function0.js"));
}

#[test]
fn a_long_module_with_a_prior_keeps_the_prior_s_file() {
    let b = long_module(4);
    let mut first = assign(&b, None);
    first.fossil_modules[0].file = "src/kept.js".into();
    let second = assign(&b, Some(&ledger(first.fossil_modules.clone())));
    assert!(second.assignment[1..26].iter().all(|f| f == "src/kept.js"));
}

const REGISTER: &str = "var reg = (ns, all) => { for (var k in all) ns[k] = all[k]; };";

/// Two modules with code, then a module that holds only an export table of
/// the first, one that only starts the second, and one that starts both.
fn stand_ins() -> Body {
    body_of(&[
        ESM,
        REGISTER,
        "function alphaCore(x) { return x + 1; }",
        "function alphaMore(x) { return alphaCore(x) + 2; }",
        "var init_alpha = __esm(() => { alphaMore(1); });",
        "function betaRender(y) { return y * 3; }",
        "var init_beta = __esm(() => { betaRender(2); });",
        "var alphaNs = {};",
        "reg(alphaNs, { core: () => alphaCore, more: () => alphaMore });",
        "var init_alpha_entry = __esm(() => { init_alpha(); });",
        "var init_beta_entry = __esm(() => { init_beta(); });",
        "var init_both = __esm(() => { init_alpha(); init_beta(); });",
        "console.log(init_alpha_entry, init_beta_entry, init_both, alphaNs);",
    ])
}

#[test]
fn without_a_prior_an_export_table_stands_with_the_code_it_exports() {
    let out = assign(&stand_ins(), None);
    let a = &out.assignment;
    assert_eq!([&a[7], &a[8], &a[9]], [&a[2]; 3], "{a:?}");
    assert_eq!(
        out.fossil_modules[2].file, a[2],
        "the record names the file"
    );
}

#[test]
fn without_a_prior_a_module_that_only_starts_one_other_stands_with_it() {
    let out = assign(&stand_ins(), None);
    let a = &out.assignment;
    assert_eq!(a[10], a[5], "{a:?}");
    assert_eq!(out.fossil_modules[3].file, a[5]);
    assert!(
        a[11] != a[2] && a[11] != a[5],
        "it stands for no one module"
    );
}

#[test]
fn an_export_table_of_code_in_two_files_stays_with_its_module() {
    let b = body_of(&[
        ESM,
        REGISTER,
        "function alphaCore(x) { return x + 1; }",
        "var init_alpha = __esm(() => { alphaCore(1); });",
        "function betaRender(y) { return y * 3; }",
        "var init_beta = __esm(() => { betaRender(2); });",
        "var bothNs = {};",
        "reg(bothNs, { core: () => alphaCore, render: () => betaRender });",
        "var init_both = __esm(() => { init_alpha(); init_beta(); });",
        "console.log(init_both, bothNs);",
    ]);
    let a = assign(&b, None).assignment;
    assert_eq!([&a[6], &a[7]], [&a[8]; 2], "{a:?}");
    assert!(a[8] != a[2] && a[8] != a[4]);
}

#[test]
fn with_a_prior_a_module_of_its_own_export_table_keeps_its_file() {
    let b = stand_ins();
    let mut first = assign(&b, None);
    first.fossil_modules[2].file = "src/alpha-entry.js".into();
    let a = assign(&b, Some(&ledger(first.fossil_modules.clone()))).assignment;
    assert_eq!(a[9], "src/alpha-entry.js", "{a:?}");
}

#[test]
fn without_a_prior_the_bundler_s_helpers_have_a_file_of_their_own() {
    let b = stand_ins();
    let first = assign(&b, None);
    let a = &first.assignment;
    assert_eq!([&a[0], &a[1]], ["src/bundler-helpers.js"; 2], "{a:?}");
    assert!(a[2..].iter().all(|f| f != "src/bundler-helpers.js"));
}

#[test]
fn what_the_helpers_are_made_of_goes_with_them() {
    let b = body_of(&[
        "function pathOf(name) { return name + \"/\"; }",
        "var create = Object.create;",
        "var { defineProperty: define, getOwnPropertyNames: ownNames } = Object;",
        "var seen, unrelated;",
        "var has = Object.prototype.hasOwnProperty;",
        "var toModule = (define, target) => { seen ??= new WeakMap(); return ownNames(target).filter((n) => has.call(target, n)); };",
        "var reg = (ns, pathOf) => { for (var k in pathOf) define(ns, k, { get: pathOf[k] }); };",
        ESM,
        "var made = create(null);",
        "var pathNs = {};",
        "reg(pathNs, { of: () => pathOf, join: () => joinPaths });",
        "function joinPaths(a, b) { return pathOf(a) + b; }",
        "var fs = toModule(null, {});",
        "var init_paths = __esm(() => { fs = pathOf(\"x\"); });",
        "console.log(init_paths, made, pathNs, fs);",
    ]);
    let a = assign(&b, None).assignment;
    let helpers: Vec<usize> = (0..a.len())
        .filter(|&s| a[s] == "src/bundler-helpers.js")
        .collect();
    // Not `create`: no helper of this bundle uses it. Not `pathOf`: the
    // registrar's parameter has its name.
    assert_eq!(helpers, [2, 3, 4, 5, 6, 7], "{a:?}");
}

#[test]
fn new_code_beside_the_helpers_does_not_join_their_file() {
    let v1 = body_of(&[
        ESM,
        REGISTER,
        "function pathOf(name) { return name + \"/\"; }",
        "var pathNs = {};",
        "reg(pathNs, { of: () => pathOf });",
        "var pathState;",
        "var init_paths = __esm(() => { pathState = pathOf(\"x\"); });",
        "console.log(init_paths, pathNs);",
    ]);
    let first = assign(&v1, None);
    let v2 = body_of(&[
        ESM,
        REGISTER,
        "function readSettings(file) { return file.trim().split(\",\"); }",
        "function pathOf(name) { return name + \"/\"; }",
        "var pathNs = {};",
        "reg(pathNs, { of: () => pathOf });",
        "var pathState;",
        "var init_paths = __esm(() => { pathState = pathOf(readSettings(\"x\")[0]) + 1; });",
        "console.log(init_paths, pathNs);",
    ]);
    // The function after the new code has a file of its own.
    let mut prior = written_ledger(&v1, &first, &[]);
    prior.order[2] = "src/paths/cut-piece.js".into();
    (prior.name_to_files).insert("pathOf".into(), vec!["src/paths/cut-piece.js".into()]);
    let a = assign(&v2, Some(&prior)).assignment;
    assert_eq!([&a[0], &a[1]], ["src/bundler-helpers.js"; 2], "{a:?}");
    assert_eq!([&a[2], &a[3]], ["src/paths/cut-piece.js"; 2], "{a:?}");
}

/// Two functions the prior holds in a file of their own, then the module's
/// other code and its init. With `split`, upstream gave the two functions
/// an init that runs `first` of what the one init ran.
fn one_init_or_two(split: bool) -> Body {
    let first = "limits = { rows: 40, columns: 120 }; labels = [\"open\", \"closed\", \"held\"];";
    let rest = "modes = new Set([\"read\", \"write\"]); shapes = { box: \"#\", line: \"-\" };";
    let (piece, whole) = match split {
        true => (
            format!("var init_piece = __esm(() => {{ {first} }});"),
            format!("var init_chunk = __esm(() => {{ {rest} }});"),
        ),
        false => (
            String::new(),
            format!("var init_chunk = __esm(() => {{ {first} {rest} }});"),
        ),
    };
    let lines = [
        ESM,
        "var limits, labels, modes, shapes;",
        "function readConfig(path) { return path + \".json\"; }",
        "function parseConfig(text) { return text.trim().split(\",\"); }",
        &piece,
        "function drawBox(width) { return shapes.box.repeat(width); }",
        "function drawLine(width) { return shapes.line.repeat(width); }",
        "function canRead(mode) { return modes.has(mode) || mode === \"all\"; }",
        "function frame(text) { return [drawLine(text.length), text, drawLine(text.length)]; }",
        "function banner(text) { return frame(text).join(\"\\n\") + drawBox(1); }",
        &whole,
        "console.log(init_chunk);",
    ];
    body_of(
        &lines
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>(),
    )
}

#[test]
fn an_init_broken_off_another_stays_where_the_code_it_runs_was() {
    let v1 = one_init_or_two(false);
    let first = assign(&v1, None);
    let own = file_of(&v1, &first, "init_chunk").to_string();
    let mut prior = written_ledger(&v1, &first, &[]);
    for (s, name) in [(2, "readConfig"), (3, "parseConfig")] {
        prior.order[s] = CONFIG.into();
        (prior.name_to_files).insert(name.into(), vec![CONFIG.into()]);
    }
    let v2 = one_init_or_two(true);
    let out = assign(&v2, Some(&prior));
    assert_eq!(
        file_of(&v2, &out, "readConfig"),
        CONFIG,
        "{:?}",
        out.assignment
    );
    assert_eq!(
        file_of(&v2, &out, "init_chunk"),
        own,
        "{:?}",
        out.assignment
    );
    assert_eq!(
        file_of(&v2, &out, "init_piece"),
        own,
        "{:?}",
        out.assignment
    );
}

#[test]
fn an_init_broken_off_another_stays_though_other_files_hold_code_of_the_same_shape() {
    let v1 = one_init_or_two(false);
    let first = assign(&v1, None);
    let own = file_of(&v1, &first, "init_chunk").to_string();
    let mut prior = written_ledger(&v1, &first, &[]);
    for (s, name) in [(2, "readConfig"), (3, "parseConfig")] {
        prior.order[s] = CONFIG.into();
        (prior.name_to_files).insert(name.into(), vec![CONFIG.into()]);
    }
    let v2 = one_init_or_two(true);
    // One of the two things the new init runs has a shape that a module of
    // a third file runs too.
    let modules = prior.fossil_modules.as_mut().expect("modules");
    let mut other = modules[0].clone();
    other.file = RENDER.into();
    other.code = (0..12).map(|k| format!("other{k}")).collect();
    other.code.push(init_runs_of(&v2, 0)[0].clone());
    other.tokens = other.code.clone();
    other.hashes = vec!["other".into()];
    other.init_code = "other".into();
    other.declared = vec!["init_other".into()];
    modules.push(other);
    prior.order.push(RENDER.into());
    (prior.hashes.as_mut().expect("hashes")).push("other".into());
    let out = assign(&v2, Some(&prior));
    let file = file_of(&v2, &out, "init_piece");
    assert_eq!(file, own, "{:?}", out.assignment);
}

fn init_runs_of(b: &Body, module: usize) -> Vec<String> {
    let extract = crate::twins::fossil::extract_fossil_modules(&b.values, &b.hashes);
    extract.expect("modules").modules[module].init_runs.clone()
}
