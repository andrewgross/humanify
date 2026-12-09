//! The pipelined LLM dispatch is deterministic under any completion order.
//! One provider here completes calls in the worst order it can (last
//! started, first done), so a lane's follow-up races the rest of its
//! round; others complete in seeded shuffled orders. The tests below
//! compare every order's bytes and dispatch records.
// io: test code reads fixtures and writes scratch trees; it is not the pipeline
#![allow(clippy::disallowed_methods, clippy::let_underscore_must_use)]

use humanify_ag_io::diff::compute_normal_diff as gnu_diff;
use std::cell::Cell;

use humanify_ag_model::llm::{
    BatchRenameResponse, LlmCall, LlmError, NameProvider, OnCallDone, Renames,
};

use super::{NamingConfig, NamingInput, NamingOutcome, run_naming};
use crate::artifact_dump::{Dispatch, ask_rows, dispatch_rows};
use crate::naming::waves::processor::DEFAULT_PROMPT_WINDOW;

/// Answers every identifier with one of three words (by its first
/// letter), so names collide inside a function and lanes retry. Pipelined
/// runs complete calls LIFO and record whether a follow-up call ever
/// started while an earlier-started call was still in flight.
#[derive(Default)]
struct LifoProvider {
    overlapped: Cell<bool>,
    calls: Cell<usize>,
    /// Dispatch generations with at least one call (a round = one).
    rounds: Cell<usize>,
    /// Lane chains: the longest run of follow-ups from one initial call.
    longest_chain: Cell<usize>,
}

fn answer(call: &LlmCall) -> Result<BatchRenameResponse, LlmError> {
    const WORDS: [&str; 3] = ["item", "value", "node"];
    Ok(BatchRenameResponse {
        renames: Renames::from_entries(call.request.identifiers.iter().map(|i| {
            let w = WORDS[usize::from(i.as_bytes()[0]) % WORDS.len()];
            (i.clone(), Some(format!("{w}{}", i.len())))
        })),
        finish_reason: None,
        usage: None,
    })
}

impl NameProvider for LifoProvider {
    fn run_wave(&self, calls: Vec<LlmCall>) -> Vec<Result<BatchRenameResponse, LlmError>> {
        self.calls.set(self.calls.get() + calls.len());
        if !calls.is_empty() {
            self.rounds.set(self.rounds.get() + 1);
        }
        calls.iter().map(answer).collect()
    }

    fn run_pipelined(&self, initial: Vec<(usize, LlmCall)>, on_done: &mut OnCallDone<'_>) {
        if !initial.is_empty() {
            self.rounds.set(self.rounds.get() + 1);
        }
        // In flight, as a stack: the newest call completes first. Each
        // entry carries its chain depth.
        let mut in_flight: Vec<(usize, LlmCall, usize)> =
            initial.into_iter().map(|(id, c)| (id, c, 1)).collect();
        let initial_len = in_flight.len();
        let mut done = 0usize;
        while let Some((id, call, depth)) = in_flight.pop() {
            self.calls.set(self.calls.get() + 1);
            self.longest_chain.set(self.longest_chain.get().max(depth));
            done += 1;
            let follow = on_done(id, answer(&call));
            if !follow.is_empty() && done < initial_len && !in_flight.is_empty() {
                self.overlapped.set(true);
            }
            in_flight.extend(follow.into_iter().map(|(i, c)| (i, c, depth + 1)));
        }
    }
}

fn config() -> NamingConfig {
    NamingConfig {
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
        emit_rename_ledger: false,
        family_permute_disabled: false,
        params: humanify_ag_model::llm::CacheKeyParams {
            model: "m".into(),
            temperature: Some(0.0),
            max_tokens: None,
            reasoning_effort: None,
        },
        capture_dump: false,
        // Small windows: every lane needs several calls.
        tunables: crate::naming::waves::batch::WaveTunables {
            batch_size: 3,
            ..Default::default()
        },
        shingle_probe: false,
        prompt_window: DEFAULT_PROMPT_WINDOW,
        module_naming: None,
    }
}

/// The retaining test log: the full records stay readable
/// for the fingerprints, and the streamed rows land in its in-memory
/// oracle (the bulk builders' byte-identity comparison).
fn retain_log() -> crate::artifact_dump::DispatchLog {
    crate::artifact_dump::DispatchLog::retain_for_tests(config().params)
}

/// One run over the fixture under `cfg`'s window, through the retaining
/// log.
fn run_cfg(fresh: &str, cfg: &NamingConfig, provider: &dyn NameProvider) -> NamingOutcome {
    run_naming(
        &NamingInput {
            fresh,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        cfg,
        &provider,
        &gnu_diff,
        &mut retain_log(),
    )
    .expect("the stage runs")
}

/// A program with one function big enough for four lanes, a few small
/// functions calling each other (several waves) and module bindings.
fn fixture() -> String {
    let names: Vec<String> = (0..40)
        .map(|i| format!("{}{}", char::from(b'a' + (i % 26) as u8), i / 26))
        .collect();
    let decls: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(i, n)| format!("  var {n} = q + {i};"))
        .collect();
    let sum = names.join(" + ");
    format!(
        "var m0 = 1, m1 = 2, m2 = 3;\nfunction h(q) {{\n{}\n  return {sum};\n}}\n\
         function g(x, y) {{\n  var z = x * y;\n  return h(z) + m0;\n}}\n\
         function k(u) {{\n  {{\n    let t = u + 1;\n    console.log(t);\n  }}\n  {{\n    let t = u + 2;\n    console.log(t);\n  }}\n  return u;\n}}\n\
         function f(p) {{\n  var r = g(p, m1);\n  var s = g(k(r), m2);\n  return r + s;\n}}\n\
         console.log(f(4));\n",
        decls.join("\n")
    )
}

fn run(fresh: &str, provider: &dyn NameProvider) -> NamingOutcome {
    run_cfg(fresh, &config(), provider)
}

/// What a run decided and recorded, in comparable form.
fn fingerprint(out: &NamingOutcome) -> (String, Vec<String>, String) {
    let dispatches = out
        .waves
        .dispatches
        .iter()
        .map(|d| {
            format!(
                "{} {} {} {} {}",
                d.seq, d.function_id, d.round, d.wave, d.cache_key
            )
        })
        .collect();
    (
        out.code.clone().expect("shipped"),
        dispatches,
        format!("{:?}", out.processor),
    )
}

/// Answers like [`LifoProvider`] but completes every pipelined round in
/// a SEEDED SHUFFLED order (the testkit's one fake): any other order the
/// real provider may produce.
fn shuffled(seed: u64) -> humanify_ag_testkit::fake::ShuffledFake {
    humanify_ag_testkit::fake::ShuffledFake::answering(seed, answer)
}

#[test]
fn pipelined_dispatch_ships_the_same_bytes_under_any_completion_order() {
    let fresh = fixture();
    let provider = LifoProvider::default();
    let lifo = run(&fresh, &provider);
    assert!(
        provider.overlapped.get(),
        "the run never pipelined: no follow-up started while its round was in flight"
    );
    assert!(
        lifo.waves.dispatches.len() > 10,
        "the fixture exercises lanes"
    );
    assert!(lifo.output_valid, "{:?}", lifo.verdict);
    for seed in 1..=3 {
        let other = run(&fresh, &shuffled(seed));
        assert_eq!(
            fingerprint(&lifo),
            fingerprint(&other),
            "LIFO vs shuffled (seed {seed})"
        );
    }
}

#[test]
fn a_run_is_byte_identical_to_itself() {
    let fresh = fixture();
    let a = run(&fresh, &LifoProvider::default());
    let b = run(&fresh, &LifoProvider::default());
    assert_eq!(fingerprint(&a), fingerprint(&b));
}

/// With a prior: the prior match, the close contexts (mapped on the pool)
/// and the speculative reconcile beside the verdict ship the same bytes
/// under any completion order too.
#[test]
fn with_a_prior_any_completion_order_ships_the_same_bytes() {
    let fresh = fixture();
    // The prior release: humanified names, one function body different
    // (a close match), one extra statement.
    let prior = fixture()
        .replace(
            "function g(x, y) {\n  var z = x * y;",
            "function combine(left, right) {\n  var product = left * right + 0;",
        )
        .replace("return h(z) + m0;", "return h(product) + m0;")
        .replace(
            "var r = g(p, m1);\n  var s = g(r, m2);",
            "var r = combine(p, m1);\n  var s = combine(r, m2);",
        )
        .replace("console.log(f(4));", "console.log(f(4));\nconsole.log(1);");
    let run_with = |provider: &dyn NameProvider| {
        // A fresh log per leg (the reconcile test reads the outcomes, not
        // the accumulated rows).
        let mut log = retain_log();
        run_naming(
            &NamingInput {
                fresh: &fresh,
                prior: Some(&prior),
                library: None,
                claimed_regions: &[],
                prior_modules: &Default::default(),
                era_bridge: None,
                restorations: crate::naming::driver::no_restorations(),
                statement_holds: &[],
            },
            &config(),
            &provider,
            &gnu_diff,
            &mut log,
        )
        .expect("the stage runs")
    };
    let lifo = run_with(&LifoProvider::default());
    assert!(lifo.reconcile.is_some(), "the reconcile ran");
    let counts = lifo.prior.as_ref().expect("a prior run").counts;
    assert!(counts.close_match_count > 0, "a close match: {counts:?}");
    for seed in 1..=3 {
        let other = run_with(&shuffled(seed));
        assert_eq!(fingerprint(&other), fingerprint(&lifo), "seed {seed}");
        assert_eq!(
            other.reconcile.as_ref().map(|r| &r.code),
            lifo.reconcile.as_ref().map(|r| &r.code),
            "seed {seed}"
        );
    }
}

/// A name the previous run left as the minifier wrote it (`Ql4`) is not
/// carried: every other name of the function still is, and the binding is
/// left for the passes that ask the model.
#[test]
fn a_name_the_previous_run_left_minified_is_not_carried() {
    let fresh = fixture();
    let prior = fixture()
        .replace(
            "function g(x, y) {\n  var z = x * y;",
            "function combine(left, right) {\n  var Ql4 = left * right;",
        )
        .replace("return h(z) + m0;", "return h(Ql4) + m0;")
        .replace(
            "var r = g(p, m1);\n  var s = g(r, m2);",
            "var r = combine(p, m1);\n  var s = combine(r, m2);",
        );
    let run_with = |rule: crate::rename::prior_names::PriorNameRule| {
        let mut log = retain_log();
        let mut config = config();
        config.prior_names = std::sync::Arc::new(rule);
        run_naming(
            &NamingInput {
                fresh: &fresh,
                prior: Some(&prior),
                library: None,
                claimed_regions: &[],
                prior_modules: &Default::default(),
                era_bridge: None,
                restorations: crate::naming::driver::no_restorations(),
                statement_holds: &[],
            },
            &config,
            &LifoProvider::default(),
            &gnu_diff,
            &mut log,
        )
        .expect("the stage runs")
    };
    use crate::rename::prior_names::PriorNameRule;
    let carried = run_with(PriorNameRule::NoPrior);
    let code = carried.code.as_deref().expect("code");
    assert!(code.contains("var Ql4 = left * right"), "{code}");

    let listed = PriorNameRule::recorded(&["Ql4".to_string()], &[]);
    for rule in [
        listed,
        PriorNameRule::Shape(crate::rename::name_profile::NameProfile::Bun),
    ] {
        let refused = run_with(rule.clone());
        let code = refused.code.as_deref().expect("code");
        assert!(!code.contains("Ql4"), "{rule:?}: {code}");
        assert!(code.contains("function combine(left, right)"), "{code}");
        let leftovers = refused.leftovers.as_ref().expect("comparable");
        assert!(leftovers.prior_refusals >= 1, "{leftovers:?}");
        assert_eq!(leftovers.prior_refused_names, 1, "{leftovers:?}");
    }

    // Kept once, the name is carried again.
    let kept = run_with(PriorNameRule::recorded(
        &["Ql4".to_string()],
        &["Ql4".to_string()],
    ));
    assert!(kept.code.as_deref().expect("code").contains("var Ql4 ="));
}

/// A bare `var a, b, c, d;` has no shape but its length, so a list that
/// lost one variable and gained another is the same statement by its
/// hash. Each variable keeps its name by what it is assigned, not by its
/// place: the two after the dropped one keep their own names, and the
/// new one takes none.
#[test]
fn a_bare_declaration_list_that_changed_carries_names_by_variable_not_by_place() {
    let setter = |name: &str, var: &str, value: &str| {
        format!("function {name}(input) {{\n  {var} = {value};\n  return {var};\n}}\n")
    };
    let prior = [
        "var alpha, beta, gamma, delta;\n".to_string(),
        setter("setAlpha", "alpha", "input * 2"),
        setter("setBeta", "beta", "input + \"b\""),
        setter("setGamma", "gamma", "[input, input]"),
        setter("setDelta", "delta", "new Map([[input, 1]])"),
        "console.log(setAlpha(1), setBeta(2), setGamma(3), setDelta(4));\n".to_string(),
    ]
    .concat();
    let fresh = [
        "var a, c, d, e;\n".to_string(),
        setter("f1", "a", "input * 2"),
        setter("f3", "c", "[input, input]"),
        setter("f4", "d", "new Map([[input, 1]])"),
        setter("f5", "e", "input % 9"),
        "console.log(f1(1), f3(3), f4(4), f5(5));\n".to_string(),
    ]
    .concat();
    let out = run_naming(
        &NamingInput {
            fresh: &fresh,
            prior: Some(&prior),
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config(),
        &LifoProvider::default(),
        &gnu_diff,
        &mut retain_log(),
    )
    .expect("the stage runs");
    let code = out.code.as_deref().expect("code");
    assert!(code.contains("alpha = input * 2;"), "{code}");
    assert!(code.contains("gamma = [input, input];"), "{code}");
    assert!(code.contains("delta = new Map([[input, 1]]);"), "{code}");
    assert!(!code.contains("beta"), "{code}");
    let list = code.lines().next().expect("a first line");
    assert!(list.starts_with("var alpha, gamma, delta, "), "{list}");
}

// ---------------------------------------------------------------------------
// The bounded rendered-prompt window, and the per-dispatch
// log's modes
// ---------------------------------------------------------------------------

/// A two-slot window ships the unbounded round's bytes — and never has
/// more than two rendered prompts alive. The pipelined round is
/// completion-order-independent BY DESIGN, and the window only changes
/// when a lane's first call is STARTED (its material is frozen), so the
/// dispatch records, their canonical order and the output cannot move.
#[test]
fn a_bounded_prompt_window_ships_the_unbounded_rounds_bytes() {
    let fresh = fixture();
    let mut unbounded = config();
    unbounded.prompt_window = usize::MAX;
    let wide = run_cfg(&fresh, &unbounded, &LifoProvider::default());
    assert!(
        wide.waves.peak_live_dispatches > 10,
        "the fixture fills an unbounded round (peak {})",
        wide.waves.peak_live_dispatches
    );
    let mut bounded = config();
    bounded.prompt_window = 2;
    let narrow = run_cfg(&fresh, &bounded, &LifoProvider::default());
    assert_eq!(
        fingerprint(&narrow),
        fingerprint(&wide),
        "the window changes dispatch timing only"
    );
    assert!(
        narrow.waves.peak_live_dispatches <= 2,
        "the bound holds: peak {} > window 2",
        narrow.waves.peak_live_dispatches
    );
    // The fingerprint equality is also the backfill's proof: a refill
    // that never fired would silently drop every lane that never got a
    // slot, and the ask set — and the bytes — could not match.
}

/// The log's streamed rows are BYTE-IDENTICAL to the bulk builders over
/// the same dispatches (the frozen dump format), and the ask rows match
/// the bulk ask builder.
#[test]
fn the_log_streams_the_bulk_builders_bytes() {
    let fresh = fixture();
    let mut log = retain_log();
    let out = run_naming(
        &NamingInput {
            fresh: &fresh,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config(),
        &LifoProvider::default(),
        &gnu_diff,
        &mut log,
    )
    .expect("the stage runs");
    assert!(
        out.waves.dispatches.len() > 10,
        "the fixture dispatches enough to compare"
    );
    // The bulk form over the retained dispatches, in the dump's own
    // recording order (the waves, then the pre-generate sweep).
    let mut dispatches: Vec<Dispatch<'_>> =
        out.waves.dispatches.iter().map(Dispatch::Naming).collect();
    let sweep: Vec<Dispatch<'_>> = out
        .pre_sweep
        .as_ref()
        .map(|s| {
            s.dispatches
                .iter()
                .map(|d| Dispatch::Sweep(crate::trail::Anchor::Fresh, d))
                .collect()
        })
        .unwrap_or_default();
    dispatches.extend(sweep);
    let params = config().params;
    let prompts = dispatch_rows(&dispatches, &params);
    let mut streamed = String::new();
    for p in log.memory_rows() {
        streamed.push_str(p);
        streamed.push('\n');
    }
    assert_eq!(streamed, prompts, "prompts.jsonl, row for row");
    let asks = ask_rows(&dispatches);
    assert_eq!(log.ask_rows(), asks, "asks.jsonl, row for row");
}

/// A run with neither dump flag retains NOTHING per ask (the
/// accumulated records were the ~99GB holder) — no records, no ask rows,
/// no prompt rows; `--dump-asks` alone keeps the ask rows but never a
/// prompt.
#[test]
fn the_off_log_retains_nothing_and_the_asks_log_keeps_rows_only() {
    let fresh = fixture();
    let params = config().params;
    let mut off = crate::artifact_dump::DispatchLog::off(params.clone());
    let out = run_naming(
        &NamingInput {
            fresh: &fresh,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config(),
        &LifoProvider::default(),
        &gnu_diff,
        &mut off,
    )
    .expect("the stage runs");
    assert!(
        out.waves.dispatches.is_empty(),
        "no flag: no dispatch record survives its round"
    );
    assert!(off.ask_rows().is_empty(), "no ask rows either");
    assert!(off.memory_rows().is_empty(), "no prompt rows either");

    let mut asks = crate::artifact_dump::DispatchLog::asks(params);
    let out = run_naming(
        &NamingInput {
            fresh: &fresh,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config(),
        &LifoProvider::default(),
        &gnu_diff,
        &mut asks,
    )
    .expect("the stage runs");
    assert!(
        out.waves.dispatches.is_empty(),
        "the asks mode never retains a record"
    );
    assert!(
        !asks.ask_rows().is_empty(),
        "the ask rows are there for the log"
    );
    assert!(
        asks.memory_rows().is_empty(),
        "the asks mode keeps no prompt material"
    );
    assert!(asks.ask_rows().len() > 10, "the fixture dispatched");
}

/// A dump-streaming run (`--dump-artifacts`, real part files) ships the
/// SAME prompts.jsonl bytes as the bulk builders over
/// a retaining run's dispatches — the pipelined rounds' records were
/// REBUILT at their canonical commit ([`Prepared::Replay`]),
/// so this is the rebuild's byte-identity proof.
#[test]
fn a_dump_streaming_run_replays_the_prepared_records_bytes() {
    let fresh = fixture();
    let params = config().params;
    // The bulk oracle: the same fixture through the retaining log.
    let retained = run_cfg(&fresh, &config(), &LifoProvider::default());
    let mut dispatches: Vec<Dispatch<'_>> = retained
        .waves
        .dispatches
        .iter()
        .map(Dispatch::Naming)
        .collect();
    if let Some(sweep) = &retained.pre_sweep {
        dispatches.extend(
            sweep
                .dispatches
                .iter()
                .map(|d| Dispatch::Sweep(crate::trail::Anchor::Fresh, d)),
        );
    }
    let prompts = dispatch_rows(&dispatches, &params);

    // The streaming run: its pipelined records exist only as replay
    // sources, and the rows are written to real files at commit.
    let dir = std::env::temp_dir().join(format!("humanify-dump65-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let mut log = crate::artifact_dump::DispatchLog::dump(
        params,
        Box::new(crate::output_tree::disk_test::DumpDisk::create(&dir)),
    )
    .expect("open parts");
    let streamed = run_naming(
        &NamingInput {
            fresh: &fresh,
            prior: None,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config(),
        &LifoProvider::default(),
        &gnu_diff,
        &mut log,
    )
    .expect("the stage runs");
    assert!(
        streamed.waves.dispatches.is_empty(),
        "the dump mode retains no record"
    );
    log.close().expect("assemble");
    assert_eq!(
        std::fs::read_to_string(dir.join("prompts.jsonl")).expect("prompts.jsonl"),
        prompts,
        "the replayed rows are the prepared rows"
    );
    assert!(
        !dir.join("cache-keys.jsonl").exists(),
        "the dump writes no cache-key rows"
    );
    for part in ["prompts.jsonl.vendorpart", "prompts.jsonl.namingpart"] {
        assert!(
            !dir.join(part).exists(),
            "close removes the part files ({part})"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
