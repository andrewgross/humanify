//! The driver's red tests: each pins a regime no eval pair fires
//! and a fixture exposed.
// io: test code reads fixtures and writes scratch trees; it is not the pipeline
#![allow(clippy::let_underscore_must_use)]

use humanify_ag_io::diff::compute_normal_diff as gnu_diff;
use oxc_allocator::Allocator;

use crate::naming::waves::generate::TextView;
use crate::naming::waves::graph_ext::build_naming_graph;
use crate::naming::waves::processor::DEFAULT_PROMPT_WINDOW;

/// The naming graph's call sites per function session id, over `text`
/// parsed as the driver parses it (unambiguous).
fn call_sites(text: &str) -> Vec<(String, Vec<String>)> {
    let allocator = Allocator::default();
    let ingest = crate::prior::parse_side(&allocator, text, "input.js").expect("parses");
    let json = crate::ingest::program_estree_json(ingest.program);
    let parts = crate::prior::build_side_parts(
        &ingest,
        &json,
        "input.js",
        crate::graph::Eligibility::All,
        crate::toolchain::BundleLayout::SingleWrapperFunction,
    );
    let semantic = ingest.semantic();
    let view = TextView::build(semantic);
    let ng = build_naming_graph(semantic, &parts.graph, &view);
    // Printed as a prompt prints them, under a state with no renames.
    let state = crate::rename::validated::RenameState::new(
        semantic,
        crate::trail::Anchor::Fresh,
        crate::rename::name_profile::NameProfile::Bun,
    );
    let occ = crate::naming::waves::render::Occurrences::build(semantic, &state);
    let fns = crate::naming::waves::render::FnPrinter::nodes(semantic, &parts.graph);
    let printer = crate::naming::waves::render::FnPrinter {
        semantic,
        view: &view,
        graph: &parts.graph,
        state: &state,
        occ: &occ,
        fns: &fns,
    };
    parts
        .graph
        .functions
        .iter()
        .zip(&ng.fn_call_sites)
        .map(|(f, s)| {
            let codes = s.iter().map(|c| c.render(&printer)).collect();
            (f.session_id.clone(), codes)
        })
        .collect()
}

/// zustand (an ESM fixture): a call inside an `export const` arrow is a
/// call site of its callee — babel's statement parent is the export
/// declaration in the program body.
#[test]
fn a_call_inside_an_exported_arrow_records_its_call_site() {
    let text = "const impl = e => {\n  return e;\n};\nexport const make = e => e ? impl(e) : impl;\nconsole.log(import.meta.url);\n";
    let sites = call_sites(text);
    let impl_sites = &sites
        .iter()
        .find(|(id, _)| id == "input.js:1:13")
        .expect("impl row")
        .1;
    assert_eq!(
        impl_sites,
        &vec!["export const make=e=>e?impl(e):impl;".to_string()]
    );
}

/// Rename each (old, new) in its program-scope binding, then render.
fn rename_and_render(code: &str, renames: &[(&str, &str)]) -> String {
    use crate::naming::waves::render::render_program;
    use crate::rename::validated::test_support::with_semantic;
    use crate::rename::validated::{RenameRequest, RenameState, TrailSpec};
    use crate::trail::Anchor;
    with_semantic(code, true, |semantic| {
        let mut state = RenameState::new(
            semantic,
            Anchor::Fresh,
            crate::rename::name_profile::NameProfile::Bun,
        );
        let program = state.view().program_scope();
        for (old, new) in renames {
            let attempt = state.attempt_validated_rename(
                RenameRequest {
                    scope: program,
                    old_name: old,
                    new_name: new,
                    expected: None,
                },
                TrailSpec::Untrailed { why: "test" },
            );
            assert!(attempt.applied, "{old} -> {new}: {:?}", attempt.reason);
        }
        render_program(semantic, &state)
    })
}

/// nanoid: babel's ImportSpecifier printer drops ` as local` once the
/// local's name equals the imported one (and an ExportSpecifier its
/// ` as exported`).
#[test]
fn an_aliased_specifier_renamed_to_its_other_side_prints_shorthand() {
    let out = rename_and_render(
        "import { a as b } from \"m\";\nconst c = 1;\nexport { c as d };\nuse(b);\n",
        &[("b", "a"), ("c", "d")],
    );
    assert_eq!(
        out,
        "import { a } from \"m\";\nconst d = 1;\nexport { d };\nuse(a);\n"
    );
}

/// Attempt `<name>Renamed` for every program-scope binding, twice (a
/// second pass renames the already-renamed names again, as a later naming
/// pass or a prior carry would), then render. Rejections are ignored.
fn rename_every_binding_and_render(code: &str) -> String {
    use crate::naming::waves::render::render_program;
    use crate::rename::validated::test_support::with_semantic;
    use crate::rename::validated::{RenameRequest, RenameState, TrailSpec};
    use crate::trail::Anchor;
    with_semantic(code, true, |semantic| {
        let mut state = RenameState::new(
            semantic,
            Anchor::Fresh,
            crate::rename::name_profile::NameProfile::Bun,
        );
        let program = state.view().program_scope();
        for pass in ["Renamed", "Again"] {
            for (old, _) in state.bindings_in(program) {
                let new = format!("{old}{pass}");
                let _ = state.attempt_validated_rename(
                    RenameRequest {
                        scope: program,
                        old_name: &old,
                        new_name: &new,
                        expected: None,
                    },
                    TrailSpec::Untrailed { why: "test" },
                );
            }
        }
        render_program(semantic, &state)
    })
}

/// Rename one `export const` binding, then the other, then the first
/// again. Splitting the declaration on the first rename and renaming in
/// place after would print `export { first as a, b }` over locals named
/// `again`/`second` — dead names, a module that no longer loads. Export
/// names are not renamed, so the module prints as it came.
#[test]
fn export_const_renames_never_leave_a_specifier_on_a_dead_name() {
    use crate::naming::waves::render::render_program;
    use crate::rename::validated::test_support::with_semantic;
    use crate::rename::validated::{RenameRequest, RenameState, TrailSpec};
    use crate::trail::Anchor;
    let code = "export const a = 1, b = 2;\nuse(a, b);\n";
    let out = with_semantic(code, true, |semantic| {
        let mut state = RenameState::new(
            semantic,
            Anchor::Fresh,
            crate::rename::name_profile::NameProfile::Bun,
        );
        let program = state.view().program_scope();
        for (old, new) in [("a", "first"), ("b", "second"), ("first", "again")] {
            let _ = state.attempt_validated_rename(
                RenameRequest {
                    scope: program,
                    old_name: old,
                    new_name: new,
                    expected: None,
                },
                TrailSpec::Untrailed { why: "test" },
            );
        }
        render_program(semantic, &state)
    });
    assert_eq!(out, code);
}

/// Renaming every binding of a module that uses every export
/// form leaves every export NAME as it was — declarations keep their ids,
/// specifiers keep their external names, re-exports bind nothing — and the
/// multi-declarator `export const` (the zustand shape) is left unsplit,
/// so no specifier is left pointing at a dead name.
#[test]
fn renaming_every_binding_keeps_every_export_name() {
    let code = "import { sep as a } from \"node:path\";\n\
                export { basename } from \"node:path\";\n\
                export * as posix from \"node:path\";\n\
                export function createStore(e) {\n  return e;\n}\n\
                export class Counter {}\n\
                export const version = 1, limit = 3;\n\
                const o = e => e + a;\n\
                function i(e) {\n  return [e, limit];\n}\n\
                export { o as join, i };\n\
                export default function s(e) {\n  return createStore(e ?? version);\n}\n";
    assert_eq!(
        rename_every_binding_and_render(code),
        "import { sep as aRenamedAgain } from \"node:path\";\n\
         export { basename } from \"node:path\";\n\
         export * as posix from \"node:path\";\n\
         export function createStore(e) {\n  return e;\n}\n\
         export class Counter {}\n\
         export const version = 1, limit = 3;\n\
         const oRenamedAgain = e => e + aRenamedAgain;\n\
         function iRenamedAgain(e) {\n  return [e, limit];\n}\n\
         export { oRenamedAgain as join, iRenamedAgain as i };\n\
         export default function sRenamedAgain(e) {\n  return createStore(e ?? version);\n}\n"
    );
}

/// `sanitize_library_name`: a package name becomes an identifier prefix.
#[test]
fn library_names_sanitize_as_the_ts_does() {
    use super::library::sanitize_library_name;
    assert_eq!(sanitize_library_name("react-dom"), "react_dom");
    assert_eq!(sanitize_library_name("@babel/runtime"), "babel_runtime");
    assert_eq!(sanitize_library_name("lodash.debounce"), "lodash_debounce");
    assert_eq!(sanitize_library_name("3d-lib"), "_3d_lib");
    assert_eq!(sanitize_library_name("React"), "react");
}

/// The pipeline reports WHICH invariant failed (a parse
/// failure, else the structural signature, else the free-name/binding
/// measure) — the CLI's `ERROR:` blocks and the exit code read it.
#[test]
fn the_verdict_names_the_failed_invariant() {
    use crate::naming::driver::validate::{Verdict, baseline_of, verdict};
    let fresh = "var a = 1;\nconsole.log(a, x);\n";
    let b = baseline_of(fresh).expect("fresh parses");
    assert!(matches!(
        verdict("var count = 1;\nconsole.log(count, x);\n", &b),
        Verdict::Valid
    ));
    assert!(matches!(
        verdict("var a = 1;\nconsole.log(a, x;\n", &b),
        Verdict::ParseFailed
    ));
    assert!(matches!(
        verdict("var a = 2;\nconsole.log(a, x);\n", &b),
        Verdict::Structural
    ));
    // A capture changes the free-name set; the structural signature is
    // preferred when both fire.
    let captured = verdict("var x = 1;\nconsole.log(x, x);\n", &b);
    assert!(
        matches!(captured, Verdict::Structural | Verdict::Semantic { .. }),
        "{captured:?}"
    );
}

/// A fake naming every requested identifier `<id>Named`.
fn suffix() -> humanify_ag_testkit::fake::ShuffledFake {
    humanify_ag_testkit::fake::ShuffledFake::answering(1, |c| {
        humanify_ag_testkit::fake::names(c, |i| format!("{i}Named"))
    })
}

fn ledger_config() -> super::NamingConfig {
    super::NamingConfig {
        layout: crate::toolchain::BundleLayout::SingleWrapperFunction,
        module_wrappers: crate::toolchain::ModuleWrapperGrammar::BunAndEsbuild,
        name_profile: crate::rename::name_profile::NameProfile::Bun,
        prior_names: Default::default(),
        never_rename: crate::rename::eligibility::NeverRename::UNIVERSAL,
        module_group_size: 10,
        skip_libraries: true,
        reconcile_prior_diff: true,
        naming_floor: true,
        naming_floor_sweep: true,
        emit_rename_ledger: true,
        family_permute_disabled: false,
        params: humanify_ag_model::llm::CacheKeyParams {
            model: "m".into(),
            temperature: Some(0.0),
            max_tokens: None,
            reasoning_effort: None,
        },
        capture_dump: false,
        tunables: Default::default(),
        shingle_probe: false,
        prompt_window: DEFAULT_PROMPT_WINDOW,
        module_naming: None,
    }
}

/// The retaining test log: the ledger tests read the
/// outcomes; a couple read the dispatch records.
fn retain_log() -> crate::artifact_dump::DispatchLog {
    crate::artifact_dump::DispatchLog::retain_for_tests(ledger_config().params)
}

/// `--rename-ledger`: the base stage
/// derives from the naming-era renames over the FRESH text, each
/// post-generate pass that applied a rename (the prior-diff reconcile, the
/// deferred sweep) adds a stage over the text IT renamed, and the whole
/// ledger replays onto the fresh text to the SHIPPED code — the ledger's
/// self-check.
#[test]
fn the_rename_ledger_replays_the_fresh_text_to_the_shipped_code() {
    use crate::rename::validated::ledger::apply_rename_ledger;
    let fresh =
        "function a(b) {\n  var c = b + 1;\n  return c;\n}\nvar d = a(2);\nconsole.log(d);\n";
    let prior = "function addOne(value) {\n  var result = value + 1;\n  return result;\n}\nvar total = addOne(2);\nconsole.log(total);\n";
    for prior in [None, Some(prior)] {
        let out = super::run_naming(
            &super::NamingInput {
                fresh,
                prior,
                library: None,
                claimed_regions: &[],
                prior_modules: &Default::default(),
                era_bridge: None,
                restorations: crate::naming::driver::no_restorations(),
                statement_holds: &[],
            },
            &ledger_config(),
            &suffix(),
            &gnu_diff,
            &mut retain_log(),
        )
        .expect("the stage runs");
        let bundle = out.rename_ledger.as_ref().expect("a ledger in ledger mode");
        assert_eq!(bundle.source, fresh);
        assert!(!bundle.ledger.entries.is_empty(), "the waves renamed");
        assert_eq!(
            bundle.stage_sources.len(),
            bundle.ledger.post.as_ref().map_or(0, Vec::len)
        );
        assert_eq!(
            apply_rename_ledger(fresh, &bundle.ledger).as_deref(),
            Ok(out.code.as_deref().expect("shipped")),
            "prior {}",
            prior.is_some()
        );
    }
    // A renamed shorthand property prints `key: name` — the
    // ledger records the printed form and pins the shipped text's hash.
    let shorthand =
        "function a(b) {\n  var c = b + 1;\n  return { c };\n}\nvar d = a(2);\nconsole.log(d);\n";
    let out = super::run_naming(
        &super::NamingInput {
            fresh: shorthand,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &ledger_config(),
        &suffix(),
        &gnu_diff,
        &mut retain_log(),
    )
    .expect("the stage runs");
    let shipped = out.code.as_deref().expect("shipped");
    assert!(shipped.contains("{ c: cNamed }"), "{shipped}");
    let bundle = out.rename_ledger.as_ref().expect("a ledger");
    assert_eq!(
        bundle.ledger.output_sha256.as_deref(),
        Some(crate::rename::validated::ledger::sha256_hex(shipped).as_str())
    );
    assert_eq!(
        apply_rename_ledger(shorthand, &bundle.ledger).as_deref(),
        Ok(shipped)
    );
    // Without the flag there is no ledger.
    let mut config = ledger_config();
    config.emit_rename_ledger = false;
    let out = super::run_naming(
        &super::NamingInput {
            fresh,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config,
        &suffix(),
        &gnu_diff,
        &mut retain_log(),
    )
    .expect("the stage runs");
    assert!(out.rename_ledger.is_none());
}

/// An `llm` trail row's `refCount` counts each reference and
/// write of the binding ONCE. With a prior (the two scope epochs) a
/// function's own-scope binding referenced inside a nested block is
/// still counted once, not once per epoch.
#[test]
fn the_llm_ref_count_counts_each_reference_once() {
    let fresh = "function a(b) {\n  if (b) {\n    let q = b;\n    use(q, b);\n  }\n  b = 2;\n  return b;\n}\nuse(a);\n";
    let prior = "var unrelated = 1;\nconsole.log(unrelated);\n";
    for prior in [None, Some(prior)] {
        let out = super::run_naming(
            &super::NamingInput {
                fresh,
                prior,
                library: None,
                claimed_regions: &[],
                prior_modules: &Default::default(),
                era_bridge: None,
                restorations: crate::naming::driver::no_restorations(),
                statement_holds: &[],
            },
            &ledger_config(),
            &suffix(),
            &gnu_diff,
            &mut retain_log(),
        )
        .expect("the stage runs");
        let counts: Vec<Option<u32>> = out
            .trail
            .entries()
            .iter()
            .filter(|e| e.old_name == "b")
            .flat_map(|e| &e.attempts)
            .filter(|a| a.tier == crate::trail::Tier::Llm)
            .map(|a| a.ref_count)
            .collect();
        // Reads: `if (b)`, `q = b`, `use(q, b)`, `return b`; write: `b = 2`.
        assert_eq!(counts, [Some(5)], "prior {}", prior.is_some());
    }
}

/// A structural failure NAMES its first diverging token
/// (`describe_structural_divergence`) — indented lines.
#[test]
fn a_structural_divergence_is_localised() {
    use crate::naming::driver::validate::describe_structural_divergence;
    let fresh = "var a = 1;\nconsole.log(a);\n";
    assert_eq!(
        describe_structural_divergence(fresh, "var count = 1;\nconsole.log(count);\n"),
        None
    );
    let detail = describe_structural_divergence(fresh, "var a = 2;\nconsole.log(a);\n")
        .expect("a divergence");
    let lines: Vec<&str> = detail.lines().collect();
    assert_eq!(lines.len(), 5, "{detail}");
    assert!(
        lines[0].starts_with("  first divergence at token "),
        "{detail}"
    );
    assert!(lines[0].ends_with(" tokens each"), "{detail}");
    // The Rust serializer's literal token (its bytes are its own).
    assert_eq!(lines[1], "    original: \"N=1;\"");
    assert_eq!(lines[2], "    output:   \"N=2;\"");
    assert!(
        lines[3].starts_with("    original context: ")
            && lines[4].starts_with("    output context:   ")
    );
    let longer = describe_structural_divergence(fresh, "var a = 1;\nconsole.log(a);\nfoo();\n")
        .expect("a divergence");
    assert!(longer.contains(" tokens before vs "), "{longer}");
}

/// An `export { x } from "m"` local names a
/// binding of ANOTHER module, so a correct rename that gives a local binding
/// the same name is still a pure rename (the nanoid fixture's first version).
#[test]
fn a_rename_onto_a_reexport_local_name_is_valid() {
    use crate::naming::driver::validate::{baseline_of, output_valid};
    let fresh = "import { urlAlphabet as a } from \"./url.js\";\nexport { urlAlphabet } from \"./url.js\";\nexport const f = () => a;\n";
    let renamed = "import { urlAlphabet } from \"./url.js\";\nexport { urlAlphabet } from \"./url.js\";\nexport const f = () => urlAlphabet;\n";
    let baseline = baseline_of(fresh).expect("fresh parses");
    assert!(output_valid(renamed, &baseline));
    // A real change to the re-export itself still fails.
    let changed = "import { urlAlphabet as a } from \"./url.js\";\nexport { otherName } from \"./url.js\";\nexport const f = () => a;\n";
    assert!(!output_valid(changed, &baseline));
}

/// A first-version run (no prior) names EVERY function, and
/// each function context's used-identifiers Set used to COPY the module
/// scope's names — functions x module names strings, 62 GB peak on the
/// smallest bundle and a crash on 2.1.182. The Sets share the scope
/// tables' snapshots, so what they hold grows with the input, not with
/// its square.
#[test]
fn a_cold_run_holds_the_module_names_once_not_once_per_function() {
    use std::fmt::Write;
    const TOP: usize = 400;
    const FUNCTIONS: usize = 300;
    let mut fresh = String::new();
    for i in 0..TOP {
        writeln!(fresh, "var t{i} = {i};").unwrap();
    }
    for i in 0..FUNCTIONS {
        writeln!(fresh, "function f{i}(p) {{\n  return p + t{};\n}}", i % TOP).unwrap();
    }
    writeln!(fresh, "console.log(f0, t0);").unwrap();
    let mut config = ledger_config();
    config.emit_rename_ledger = false;
    let out = super::run_naming(
        &super::NamingInput {
            fresh: &fresh,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config,
        &suffix(),
        &gnu_diff,
        &mut retain_log(),
    )
    .expect("the stage runs");
    assert!(
        out.processor.completed_calls >= FUNCTIONS,
        "every function was asked ({})",
        out.processor.completed_calls
    );
    let held = out.waves.context_set_names;
    assert!(
        held < 10 * (TOP + FUNCTIONS),
        "the context Sets hold {held} names for {FUNCTIONS} functions over {TOP} module names"
    );
}

/// The memory gauges (docs/perf-inventory.md item 1): every
/// wave run reports what its `Run` retained at era end, per owner, in
/// estimated deep heap bytes — the gauges that split the fresh run's
/// ~58 GB between the candidate owners. The values are load-bearing in
/// three ways: every owner is LIVE on a cold run (a gauge that reads
/// zero would hide its owner from the hunt), the estimates are
/// DETERMINISTIC (two identical runs report identical gauges — a gauge
/// that read allocator slack or iteration order would not), and the
/// computation observes only (two identical runs ship identical output
/// bytes; the cross-binary half of that proof — that a run WITH gauges
/// ships the bytes a run WITHOUT them shipped — is the e2e gate's
/// committed fixtures and twice-run byte-determinism).
#[test]
fn the_wave_gauges_read_every_retained_owner_on_a_cold_run() {
    use std::fmt::Write;
    let mut fresh = String::new();
    for i in 0..12 {
        writeln!(fresh, "var t{i} = {i};").unwrap();
    }
    for i in 0..5 {
        writeln!(fresh, "function f{i}(p) {{\n  return p + t{};\n}}", i).unwrap();
    }
    writeln!(fresh, "console.log(f0, f1, t0, t11);").unwrap();
    let mut config = ledger_config();
    config.emit_rename_ledger = false;
    let run = |log: &mut crate::artifact_dump::DispatchLog| {
        super::run_naming(
            &super::NamingInput {
                fresh: &fresh,
                prior: None,
                library: None,
                claimed_regions: &[],
                prior_modules: &Default::default(),
                era_bridge: None,
                restorations: crate::naming::driver::no_restorations(),
                statement_holds: &[],
            },
            &config,
            &suffix(),
            &gnu_diff,
            log,
        )
        .expect("the stage runs")
    };
    let out = run(&mut retain_log());
    assert!(
        out.processor.completed_calls >= 5,
        "the functions were asked ({})",
        out.processor.completed_calls
    );
    let g = out.waves.gauges;
    for (owner, bytes) in [
        ("strategy_bytes", g.strategy_bytes),
        ("ctx_bytes", g.ctx_bytes),
        ("used_set_bytes", g.used_set_bytes),
        ("name_record_bytes", g.name_record_bytes),
        ("bookkeeping_bytes", g.bookkeeping_bytes),
    ] {
        assert!(bytes > 0, "{owner} read {bytes} on a run that renamed");
    }
    assert!(
        out.waves.context_set_names > 0,
        "the #56 observable is live ({})",
        out.waves.context_set_names
    );
    // Observation only: an identical second run reports the same gauges
    // and ships identical bytes — the computation retains nothing the
    // decisions read.
    let out2 = run(&mut retain_log());
    assert_eq!(out2.waves.gauges, g, "the gauges are deterministic");
    assert_eq!(out2.code, out.code, "the gauges do not touch the output");
    assert_eq!(
        out2.generated, out.generated,
        "the gauges do not touch the generated text"
    );
}

/// The sub-spans of the three un-attributed serial stretches
/// (docs/perf-inventory.md item 2): the wave round setup's constituents
/// were dark (60% of 118 s fresh had no span), and the per-ask prompt
/// render sat un-split inside the dispatch spans. A run under an
/// installed profiler must record a span per constituent, named for what
/// the time actually went to.
#[test]
fn the_profile_names_the_wave_setup_and_render_constituents() {
    let _guard = crate::profiling::SPAN_TEST_LOCK.lock().unwrap();
    let fresh = "var q1 = 1;\n\
                 var q2 = 2;\n\
                 function e0(p) {\n  return p + q1;\n}\n\
                 console.log(e0(q2), q1, q2);\n";
    let profiler = crate::profiling::Profiler::new(true);
    profiler.install_global();
    let out = super::run_naming(
        &super::NamingInput {
            fresh,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &ledger_config(),
        &suffix(),
        &gnu_diff,
        &mut retain_log(),
    );
    let report = profiler.finalize(None);
    crate::profiling::Profiler::uninstall_global();
    out.expect("the stage runs");
    let names: std::collections::HashSet<&str> =
        report.spans.iter().map(|s| s.name.as_str()).collect();
    for expected in [
        // the round-setup constituents that had no span (the dark 60%):
        // the eligible-binding clone, the per-node registration into the
        // run's retained maps, the lane split, the module groups' lanes.
        "setup:select-bindings",
        "setup:register-bindings",
        "setup:lane-assembly",
        "setup:module-lanes",
        // the per-ask floor's render half (the 6.9 ms/ask split).
        "waves:prompt-render",
    ] {
        assert!(
            names.contains(expected),
            "span {expected} missing: {names:?}"
        );
    }
}

/// The useless-prior incident (docs/perf-inventory.md item 4): passing a
/// wrong `--prior-version` file (the survey's case: a 285 KB entry stub)
/// silently degraded a walk-shaped run to a FULL-ASK fresh pass — 3.7x
/// wall, 4.8x memory, zero carried functions, exit 0. The run's own
/// evidence at that point (the transfer counts: no functions matched,
/// none already named, no close matches, no binding renames) must surface
/// as a loud WARNING.
#[test]
fn a_prior_that_binds_nothing_warns() {
    let fresh =
        "function a(b) {\n  var c = b + 1;\n  return c;\n}\nvar d = a(2);\nconsole.log(d);\n";
    // A stub that shares NOTHING with the program: no functions, no
    // structurally-matching statements (the `console.log` argument is a
    // computed member here, an identifier there — not a twin either).
    let useless = "var stub = { a: 1, b: 2 };\nfor (var k in stub) {\n  console.log(stub[k]);\n}\n";
    let out = super::run_naming(
        &super::NamingInput {
            fresh,
            prior: Some(useless),
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &ledger_config(),
        &suffix(),
        &gnu_diff,
        &mut retain_log(),
    )
    .expect("the stage runs");
    let warning = out.broken_prior_warning().expect("the useless prior warns");
    assert!(
        warning.contains("bound nothing"),
        "the warning names the evidence: {warning}"
    );
    assert!(
        warning.contains("--prior-version"),
        "the warning points at the flag: {warning}"
    );
    assert!(
        warning.contains("WARNING"),
        "the warning is loud: {warning}"
    );
}

/// The warning's boundary must not cry wolf (docs/perf-inventory.md item
/// 4): a genuinely small prior — a single-module tree that matches — and
/// a prior whose names are all already applied are both healthy. Without
/// a prior there is nothing to warn about.
#[test]
fn a_bound_prior_does_not_warn() {
    let fresh =
        "function a(b) {\n  var c = b + 1;\n  return c;\n}\nvar d = a(2);\nconsole.log(d);\n";
    let named = "function addOne(value) {\n  var result = value + 1;\n  return result;\n}\nvar total = addOne(2);\nconsole.log(total);\n";
    let cases: [(&str, Option<&str>); 3] = [
        ("a prior with translated names", Some(named)),
        ("a prior whose names are all applied", Some(fresh)),
        ("no prior at all", None),
    ];
    for (what, prior) in cases {
        let out = super::run_naming(
            &super::NamingInput {
                fresh,
                prior,
                library: None,
                claimed_regions: &[],
                prior_modules: &Default::default(),
                era_bridge: None,
                restorations: crate::naming::driver::no_restorations(),
                statement_holds: &[],
            },
            &ledger_config(),
            &suffix(),
            &gnu_diff,
            &mut retain_log(),
        )
        .expect("the stage runs");
        assert!(out.broken_prior_warning().is_none(), "{what}: no warning");
    }
}

/// The survivor split of
/// `the_census_splits_single_letter_survivors_by_provenance`'s fixture:
/// two survivors — `i` (model-chosen) and `x` (not processed). The
/// declined `j` is no survivor: it got a fallback name. Both are single
/// letters, so the general split and its single-letter slice assert the
/// same numbers.
fn assert_survivor_split(p: &humanify_ag_model::stats::ProvenanceSplit) {
    assert_eq!(p.total, 2, "i and x survive");
    assert_eq!(p.model_chosen, 1, "the deliberately applied i");
    assert_eq!(
        p.asked_kept, 0,
        "the declined j was named by the fallback rule"
    );
    assert_eq!(p.exhausted, 0);
    assert_eq!(p.never_asked, 1, "the taint-hidden x — finding #64's class");
}

/// The same fixture's in-stage per-binding classification, as the sweep
/// left it (before the fallback names): the eval-taint rule keeps `x`
/// and every module-level name out of the universe (protected, not
/// missed), leaving `i` (carried) and `j` (asked, kept) — neverAsked
/// ZERO: the sweep asked everything that had no record.
fn assert_binding_split(b: &humanify_ag_model::stats::BindingProvenance) {
    assert_eq!(b.join, "per-binding");
    assert_eq!(
        b.total, 2,
        "i and j — the eval-taint rule keeps the rest out"
    );
    assert_eq!(
        b.renamed, 0,
        "the waves' fn renames sit in the frozen module scope"
    );
    assert_eq!(b.model_chosen, 1, "the carried i");
    assert_eq!(b.asked_kept, 1, "the declined j");
    assert_eq!(b.exhausted, 0);
    assert_eq!(b.never_asked, 0);
}

/// End to end: single letters are
/// processed like every other name, and the minted census SPLITS their
/// provenance so the moved numbers stay interpretable. Three letters in
/// one run:
///
/// - `i` — the model DELIBERATELY answered a letter for `Kq_`; it lands
///   (carried, protected from re-rolling): `model-chosen`.
/// - `j` — asked by the waves AND the sweep, declined both times: the
///   fallback rule names it `value` from its initializer.
/// - `x` — lives in `keep`, the eval-tainted function (skipped by the
///   waves pre-emptively, excluded from the sweep targets by the taint
///   freeze): no record anywhere: `unprocessed` — the real-gap
///   class.
#[test]
fn the_census_splits_single_letter_survivors_by_provenance() {
    let meter = humanify_ag_testkit::fake::ShuffledFake::answering(1, |c| {
        humanify_ag_testkit::fake::reply(c.request.identifiers.iter().map(|id| {
            let answer = if id == "Kq_" {
                Some("i".to_string())
            } else if id.encode_utf16().count() == 1 {
                None // the model declines to rename a single letter
            } else {
                Some(format!("{id}Named"))
            };
            (id.clone(), answer)
        }))
    });
    let fresh = "function one() {\n  var Kq_ = start();\n  var j = Kq_ + 1;\n  return Kq_ * j;\n}\nfunction keep() {\n  var x = 1;\n  eval(\"x\");\n  return x;\n}\nconsume(one, keep);\n";
    let mut config = ledger_config();
    config.emit_rename_ledger = false;
    let mut log = retain_log();
    let out = super::run_naming(
        &super::NamingInput {
            fresh,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config,
        &meter,
        &gnu_diff,
        &mut log,
    )
    .expect("the stage runs");
    let code = out.code.as_deref().expect("shipped");
    assert!(code.contains("var i = start();"), "landed: {code}");
    assert!(
        code.contains("var value = i + 1;"),
        "declined twice, named by the fallback rule: {code}"
    );
    let leftovers = out.leftovers.as_ref().expect("counted");
    assert_eq!(leftovers.not_renamed, 0, "{:?}", leftovers.examples);
    assert_eq!(leftovers.fallback.named, 1);
    assert_eq!(leftovers.fallback.examples, ["j -> value"]);
    assert_eq!(
        leftovers.asked_as_unnamed, 1,
        "the sweep asked about j again"
    );
    assert!(code.contains("var x = 1;"), "never reached: {code}");

    let census = out
        .coverage
        .as_ref()
        .and_then(|c| c.minted_census.as_ref())
        .expect("a minted census");
    // The single-letter slice: i and x survive as single letters.
    assert_survivor_split(census.single_letters.as_ref().expect("the slice"));
    // The GENERAL provenance block: every census survivor has
    // a class now, not just the letters — same two survivors here (all
    // single letters in this fixture), so the slice equals the whole.
    assert_survivor_split(census.provenance.as_ref().expect("the general split"));
    // The in-stage PER-BINDING half — exact (a fresh run's era sweep holds
    // its own records, `join: "per-binding"`). Eval-taint is SOUNDNESS,
    // not provenance: a binding frozen by `keep`'s eval site — `x`, and
    // every module-level name the taint rule protects (`one`, `keep`)
    // — is deliberately OUTSIDE the universe (protected, not missed).
    assert_binding_split(
        census
            .binding_provenance
            .as_ref()
            .expect("the classification"),
    );
    // The printed coverage block names the classes, so a run's output can
    // be read without the JSON.
    let text = out.coverage_text.as_deref().expect("coverage printed");
    assert!(text.contains("Provenance:"), "{text}");
    assert!(text.contains("Single-letter:"), "{text}");
    assert!(text.contains("Binding provenance:"), "{text}");
    assert!(text.contains("(per-binding join)"), "{text}");
    assert!(text.contains("Model-chosen:"), "{text}");
    // `Retries exhausted:` follows the printed block's zero-suppression
    // rule (`push_count_line` skips empty classes) — it is pinned by the
    // JSON blocks above, not by this fixture's text.
    assert!(text.contains("Never processed:"), "{text}");
}

/// The `--stats-json` `reask` block: the
/// collision-retry counters reach the record — the
/// processor's lane half direct, the sweep's re-ask half SUMMED over the
/// pre-generate and deferred sweeps (both are sweeps).
#[test]
fn the_stats_reask_block_maps_the_processor_and_sweep_counters() {
    let processor = crate::naming::report::ProcessorReport {
        unrecoverable_rejections: 1,
        late_rejections: 2,
        invalid_suggestion_finishes: 3,
        all_failed_windows: 4,
        collision_handoffs: 7,
        lane_end_handoffs: 8,
        contention: ["remaining", "remaining", "wave"]
            .iter()
            .map(|site| crate::naming::report::ContentionEvent {
                requested: "x".to_string(),
                resolved_to: "x2".to_string(),
                old_name: "a".to_string(),
                site,
            })
            .collect(),
        ..crate::naming::report::ProcessorReport::default()
    };
    let pre = crate::naming::passes::sweep::SweepResult {
        reasked: 5,
        reask_applied: 3,
        reask_dropped: 2,
        ..crate::naming::passes::sweep::SweepResult::default()
    };
    let deferred = crate::naming::passes::sweep::SweepResult {
        reasked: 1,
        reask_applied: 1,
        ..crate::naming::passes::sweep::SweepResult::default()
    };
    let stats = super::reask_stats(&processor, Some(&pre), Some(&deferred));
    assert_eq!(
        stats,
        humanify_ag_model::stats::ReaskStats {
            unrecoverable_rejections: 1,
            late_rejections: 2,
            invalid_suggestion_finishes: 3,
            all_failed_windows: 4,
            sweep_reasked: 6,
            sweep_reask_applied: 4,
            sweep_reask_dropped: 2,
            collision_handoffs: Some(7),
            lane_end_handoffs: Some(8),
            ladder_at_lane_end: Some(2),
            ladder_at_barrier: Some(1),
        }
    );
    // An absent sweep is zero, not an error; the backup counters are
    // written (zero), never absent, on runs from this writer.
    let empty = super::reask_stats(
        &crate::naming::report::ProcessorReport::default(),
        None,
        None,
    );
    assert_eq!(
        empty,
        humanify_ag_model::stats::ReaskStats {
            collision_handoffs: Some(0),
            lane_end_handoffs: Some(0),
            ladder_at_lane_end: Some(0),
            ladder_at_barrier: Some(0),
            ..humanify_ag_model::stats::ReaskStats::default()
        }
    );
}

/// Which code is a bundled
/// module is the UNPACKER's decision, made once. A factory the esbuild
/// unpack left in the app (its body writes an app binding, so a vendor
/// file could not hold it) is APP code: its inner functions are named in
/// the main naming waves, with call-graph context — never pulled out by a
/// second, naming-time factory scan and left to the coverage sweep's
/// one-function-per-ask fallback. (The naming stage used to re-run the
/// module grammar on every file: on Bun's formatted text it never fired,
/// on esbuild's it found the kept factory and skipped it.)
#[test]
fn a_factory_the_unpacker_kept_in_the_app_is_named_in_the_main_waves() {
    // The app text as the esbuild unpack hands it on (top level: too few
    // bindings for the bundle layout to call it a wrapper), with the one
    // factory it kept.
    let fresh = "var __getOwnPropNames = Object.getOwnPropertyNames;
var appCounter = 0;
var __commonJS = (cb, mod) =>
  function __require() {
    return (
      mod ||
        (0, cb[__getOwnPropNames(cb)[0]])((mod = { exports: {} }).exports, mod),
      mod.exports
    );
  };
var require_dep = __commonJS({
  \"src/dep.cjs\"(exports, module) {
    appCounter = appCounter + 1;
    function doubled(x) {
      return x * 2;
    }
    function label(x) {
      return `v:${doubled(x)}`;
    }
    module.exports = { doubled, label };
  }
});
console.log(require_dep().label(appCounter));
";
    let mut config = ledger_config();
    config.emit_rename_ledger = false;
    let mut log = crate::artifact_dump::DispatchLog::asks(config.params.clone());
    let out = super::run_naming(
        &super::NamingInput {
            fresh,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config,
        &suffix(),
        &gnu_diff,
        &mut log,
    )
    .expect("the stage runs");
    assert!(out.code.is_some(), "shipped");
    let rows: Vec<String> = log
        .ask_rows()
        .iter()
        .map(|r| serde_json::to_string(r).expect("a row"))
        .collect();
    let asked_in = |site: &str, name: &str| {
        rows.iter().any(|r| {
            r.contains(&format!("\"site\":\"{site}\"")) && r.contains(&format!("\"{name}\""))
        })
    };
    for name in ["doubled", "label"] {
        assert!(
            asked_in("naming", name),
            "{name} is asked in the main waves: {rows:#?}"
        );
        assert!(
            !asked_in("sweep", name),
            "{name} is not left to the coverage sweep: {rows:#?}"
        );
    }
}

/// A fake naming every requested identifier a fresh descriptive word
/// (`renamedA`, `renamedB`, … in answer order — never a minified stem, so
/// no answer is refused); the fake keeps every call it was sent.
fn recording() -> humanify_ag_testkit::fake::ShuffledFake {
    let minted = std::cell::Cell::new(0usize);
    humanify_ag_testkit::fake::ShuffledFake::answering(1, move |c| {
        humanify_ag_testkit::fake::names(c, |_| {
            let mut k = minted.replace(minted.get() + 1);
            let mut word = String::from("renamed");
            loop {
                word.push(char::from(b'A' + (k % 26) as u8));
                k /= 26;
                if k == 0 {
                    return word;
                }
            }
        })
    })
}

/// Every user prompt `fake` was sent, in answer order.
fn prompts(fake: &humanify_ag_testkit::fake::ShuffledFake) -> Vec<String> {
    fake.calls().into_iter().map(|c| c.user_prompt).collect()
}

/// Every user prompt a fresh run of `fresh` sends, in dispatch order.
fn prompts_of(fresh: &str, group: usize) -> Vec<String> {
    let provider = recording();
    let mut config = ledger_config();
    config.module_group_size = group;
    super::run_naming(
        &super::NamingInput {
            fresh,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config,
        &provider,
        &gnu_diff,
        &mut retain_log(),
    )
    .expect("the stage runs");
    prompts(&provider)
}

/// The one prompt that asks for `id` in its first round.
fn first_ask<'p>(prompts: &'p [String], id: &str) -> &'p str {
    let module = format!("Identifier: {id}\n");
    prompts
        .iter()
        .find(|p| {
            p.contains(&module)
                || p.lines().any(|l| {
                    l.strip_prefix("Identifiers to rename: ")
                        .is_some_and(|ids| ids.split(", ").any(|i| i == id))
                })
        })
        .unwrap_or_else(|| panic!("no prompt asks for {id}: {prompts:#?}"))
}

/// `word` appears in `text` as a whole identifier.
fn mentions(text: &str, word: &str) -> bool {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$'))
        .any(|t| t == word)
}

/// A prompt shows the code under the names
/// CURRENT at the moment of asking. `Co9`, `W` and `PT8` are all named
/// before `JT8` is asked; its declaration used to be the text captured at
/// graph time — `var JT8 = W(() => { PT8 = Co9; })` — so the only words
/// the model could see were the minified ones it then borrowed. The asked
/// identifier itself keeps its minified name (that is what is asked).
#[test]
fn a_module_prompt_shows_the_names_already_applied() {
    let fresh = "function Co9(x) {\n  return x + 1;\n}\nvar PT8;\nvar JT8 = W(() => {\n  PT8 = Co9;\n});\nfunction W(f) {\n  return f;\n}\nJT8();\nconsole.log(PT8(2));\n";
    let prompts = prompts_of(fresh, 1);
    let jt8 = first_ask(&prompts, "JT8");
    assert!(jt8.contains("var JT8 = "), "the asked name stays: {jt8}");
    for stale in ["Co9", "W", "PT8"] {
        assert!(
            !mentions(jt8, stale),
            "{stale} was named before JT8 was asked: {jt8}"
        );
    }
}

/// The same for a function's call sites ("This function is called as:"):
/// `Co9` is named in the first wave, its caller `h` in the second, and the
/// call site of `h` inside `k` reads `Co9`'s new name.
#[test]
fn a_call_site_shows_the_names_already_applied() {
    let fresh = "function Co9(x) {\n  return x + 1;\n}\nfunction h(y) {\n  return Co9(y) * 2;\n}\nfunction k() {\n  return h(Co9(1));\n}\nconsole.log(k());\n";
    let prompts = prompts_of(fresh, 1);
    let h = first_ask(&prompts, "h");
    let sites = h
        .split("This function is called as:\n")
        .nth(1)
        .unwrap_or_else(|| panic!("h's call sites are shown: {h}"));
    let sites = sites.split("\n\n").next().unwrap_or_default();
    assert!(mentions(sites, "h"), "{sites}");
    assert!(!mentions(h, "Co9"), "Co9 was named before h was asked: {h}");
}

/// A private member the class itself names is named before the first
/// prompt, so the method's ask reads it.
#[test]
fn a_prompt_shows_the_private_names_the_class_implies() {
    let fresh = "class Q {\n  #a = new Map();\n  add(k, v) {\n    this.#a.set(k, v);\n  }\n}\nconsole.log(new Q());\n";
    let prompts = prompts_of(fresh, 1);
    assert!(
        prompts.iter().any(|p| p.contains("this.#map.set(")),
        "{prompts:#?}"
    );
    assert!(!prompts.iter().any(|p| p.contains("#a")), "{prompts:#?}");
}

/// Bun's lazy-init helper (`__esm`, minified to `b`) with two module
/// initializers that call it — the shape of every lazy-init wrapper.
const LAZY_INIT_BUNDLE: &str = "var b = (e, t) => () => (e && (t = e(e = 0)), t);\nvar r;\nvar o = b(() => {\n  r = 1;\n});\nvar s = b(() => {\n  o();\n});\ns();\nconsole.log(r);\n";

/// Does any prompt ask for `id` (a module ask or a function ask)?
fn asks_for(prompts: &[String], id: &str) -> bool {
    let module = format!("Identifier: {id}\n");
    prompts.iter().any(|p| {
        p.contains(&module)
            || p.lines().any(|l| {
                [
                    "Identifiers to rename: ",
                    "Identifiers still needing names: ",
                ]
                .iter()
                .any(|h| {
                    l.strip_prefix(h)
                        .is_some_and(|ids| ids.split(", ").any(|i| i == id))
                })
            })
    })
}

/// The "Once" pattern: the lazy-init
/// helper is plumbing the toolchain recognises by shape, so the PIPELINE
/// names it — Bun's and esbuild's own name for it, `__esm` — and the model
/// is never asked. In 2.1.197/198 the model had named it `once`; every
/// wrapper prompt then showed `once(() => …)` and 40% of the wrapper
/// answers echoed it (`initErrorHandlingOnce`, 1,642 names in 2.1.198).
#[test]
fn the_lazy_init_helper_is_named_by_the_pipeline_not_the_model() {
    let provider = recording();
    let out = super::run_naming(
        &super::NamingInput {
            fresh: LAZY_INIT_BUNDLE,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &ledger_config(),
        &provider,
        &gnu_diff,
        &mut retain_log(),
    )
    .expect("the stage runs");
    let prompts = prompts(&provider);
    assert!(
        !asks_for(&prompts, "b"),
        "the helper is never asked: {prompts:#?}"
    );
    let wrapper = first_ask(&prompts, "o");
    assert!(
        wrapper.contains("__esm(() => {"),
        "a wrapper's prompt shows the helper's plumbing name: {wrapper}"
    );
    let code = out.code.expect("shipped");
    assert!(code.contains("var __esm = ("), "{code}");
    assert_eq!(code.matches("__esm(() => {").count(), 2, "{code}");
}

/// With a prior whose helper carried a MODEL name (`once`, the 2.1.197
/// tree), the exact-match transfer would hand that name on; the plumbing
/// name wins, and no post pass (reconcile, family permute) reverts it.
#[test]
fn the_plumbing_name_overrides_a_model_name_carried_from_the_prior() {
    let prior = "var once = (e, t) => () => (e && (t = e(e = 0)), t);\nvar counter;\nvar initCounterOnce = once(() => {\n  counter = 1;\n});\nvar initAppOnce = once(() => {\n  initCounterOnce();\n});\ninitAppOnce();\nconsole.log(counter);\n";
    let out = super::run_naming(
        &super::NamingInput {
            fresh: LAZY_INIT_BUNDLE,
            prior: Some(prior),
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &ledger_config(),
        &recording(),
        &gnu_diff,
        &mut retain_log(),
    )
    .expect("the stage runs");
    let code = out.code.expect("shipped");
    assert!(code.contains("var __esm = ("), "{code}");
    assert!(!mentions(&code, "once"), "{code}");
}

/// The repeated library-import shape (`pathModule → pathUtil →
/// pathLib` ×31; 46% of the barrier's exhausted re-asks): module bindings
/// written by exactly one `X = require("<package>")`.
const LIBRARY_IMPORT_BUNDLE: &str = "var Ap, Bq, Cr, Dz, Ez, Fw;\nfunction In() {\n  Ap = require(\"path\");\n  Bq = require(\"path\");\n  Cr = require(\"node:fs/promises\");\n  Dz = require(\"./local.js\");\n  Ez = require(\"os\");\n  Ez = Ez.platform();\n  Fw = interop(require(\"crypto\"), 1);\n}\nfunction Lf(p) {\n  var Gk = require(\"path\");\n  return Gk.join(p);\n}\nIn();\nconsole.log(Ap.join(\"a\"), Bq.sep, Cr.readFile, Dz, Ez, Fw, Lf(\"b\"));\n";

/// A module binding whose ONLY write is
/// `require("<package>")` is named from the specifier by the pipeline —
/// `path` → `pathModule`, then `pathModule2` in source order — and never
/// asked. Precision: an app module (`./local.js`), a binding written
/// twice, a wrapped require and a function-local binding stay the model's.
#[test]
fn a_repeated_library_import_is_named_from_its_specifier_not_asked() {
    let provider = recording();
    let out = super::run_naming(
        &super::NamingInput {
            fresh: LIBRARY_IMPORT_BUNDLE,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &ledger_config(),
        &provider,
        &gnu_diff,
        &mut retain_log(),
    )
    .expect("the stage runs");
    let prompts = prompts(&provider);
    for id in ["Ap", "Bq", "Cr"] {
        assert!(!asks_for(&prompts, id), "{id} is never asked: {prompts:#?}");
    }
    for id in ["Dz", "Ez", "Fw", "Gk"] {
        assert!(
            asks_for(&prompts, id),
            "{id} stays the model's: {prompts:#?}"
        );
    }
    let code = out.code.expect("shipped");
    assert!(code.contains("pathModule = require(\"path\")"), "{code}");
    assert!(code.contains("pathModule2 = require(\"path\")"), "{code}");
    assert!(
        code.contains("fsPromisesModule = require(\"node:fs/promises\")"),
        "{code}"
    );
    assert_eq!(
        out.library_imports.named,
        vec![
            ("Ap".to_string(), "pathModule".to_string()),
            ("Bq".to_string(), "pathModule2".to_string()),
            ("Cr".to_string(), "fsPromisesModule".to_string()),
        ]
    );
}

/// With a prior that carried a name to one import, the carried name stays
/// (cross-version stability) and the numbering skips it.
#[test]
fn a_library_import_carried_from_the_prior_keeps_its_name() {
    let prior = "var pathLib;\nfunction initPaths() {\n  pathLib = require(\"path\");\n}\ninitPaths();\nconsole.log(pathLib.join(\"a\"));\n";
    let fresh = "var Ap, Bq;\nfunction In() {\n  Ap = require(\"path\");\n}\nfunction Jn() {\n  Bq = require(\"path\");\n  return Bq.sep;\n}\nIn();\nconsole.log(Ap.join(\"a\"), Jn());\n";
    let out = super::run_naming(
        &super::NamingInput {
            fresh,
            prior: Some(prior),
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &ledger_config(),
        &recording(),
        &gnu_diff,
        &mut retain_log(),
    )
    .expect("the stage runs");
    let code = out.code.expect("shipped");
    assert!(code.contains("pathLib = require(\"path\")"), "{code}");
    assert!(code.contains("pathModule = require(\"path\")"), "{code}");
    assert_eq!(
        out.library_imports.named,
        vec![("Bq".to_string(), "pathModule".to_string())]
    );
}

/// A usage excerpt shows the line that MENTIONS the asked identifier: the
/// only use of `x0u` sits deep inside a long registration call, past the
/// ten lines a positional cut keeps (2.1.197's env-var table: the excerpt
/// stopped before `GOOGLE_CLOUD_WORKSTATIONS: () => x0u`).
#[test]
fn a_usage_excerpt_includes_the_line_naming_the_identifier() {
    let mut fresh = String::from("var x0u = process.env.WS;\nregister({\n");
    for i in 0..20 {
        fresh += &format!("  KEY_{i}: () => {i},\n");
    }
    fresh += "  GOOGLE_CLOUD_WORKSTATIONS: () => x0u,\n";
    for i in 20..30 {
        fresh += &format!("  KEY_{i}: () => {i},\n");
    }
    fresh += "});\n";
    let prompts = prompts_of(&fresh, 1);
    let ask = first_ask(&prompts, "x0u");
    let usage = ask
        .split("  Usage:\n")
        .nth(1)
        .unwrap_or_else(|| panic!("a usage is shown: {ask}"));
    assert!(
        usage.contains("GOOGLE_CLOUD_WORKSTATIONS: () => x0u"),
        "{ask}"
    );
}

/// Audit R3: the prior-diff reconcile used to drop its error — a failed
/// (or, now, timed-out) `diff` skipped the whole pass in silence. The
/// error comes back from the pass, and the outcome turns it into a
/// WARNING the CLI prints.
#[test]
fn a_reconcile_that_could_not_run_keeps_its_error_for_a_warning() {
    let eligible = crate::rename::eligibility::Eligibility::new(
        crate::rename::eligibility::NeverRename::UNIVERSAL,
    );
    let (_trail, done) = super::reconcile_pass(
        "var = ;",
        "var a = 1;\n",
        crate::naming::reconcile::step::StepRules {
            eligible: &eligible,
            profile: crate::rename::name_profile::NameProfile::Bun,
            differ: &gnu_diff,
        },
        crate::trail::StrategyTrail::enabled(),
        None,
        &[],
    );
    let error = done.err().expect("the pass reports why it did not run");
    assert!(error.to_string().contains("does not parse"), "{error}");
    let warning = super::reconcile_skipped_warning(&error);
    assert!(
        warning.starts_with("WARNING: the prior-diff reconcile did not run ("),
        "{warning}"
    );
    assert!(warning.contains("does not parse"), "{warning}");
}

#[test]
fn a_reconcile_the_corpus_gate_stopped_says_so() {
    let eligible = crate::rename::eligibility::Eligibility::new(
        crate::rename::eligibility::NeverRename::UNIVERSAL,
    );
    let lines = |make: fn(usize) -> String| (1..=9).map(make).collect::<String>();
    let (_trail, done) = super::reconcile_pass(
        &lines(|i| format!("let z{i} = \"{i}\";\n")),
        &lines(|i| format!("var a{i} = {i};\n")),
        crate::naming::reconcile::step::StepRules {
            eligible: &eligible,
            profile: crate::rename::name_profile::NameProfile::Bun,
            differ: &gnu_diff,
        },
        crate::trail::StrategyTrail::enabled(),
        None,
        &[],
    );
    let Ok((run, _, _)) = done else {
        panic!("the pass ran");
    };
    assert!(run.result.prior_too_dissimilar);
    let warning = super::reconcile_warning(None, Some(&run)).expect("a warning");
    assert!(
        warning.starts_with("WARNING: the prior-diff reconcile restored nothing"),
        "{warning}"
    );
}
