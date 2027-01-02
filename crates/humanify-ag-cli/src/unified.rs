//! The pipeline command's action: the checks before the pipeline, the
//! pipeline, and the report tail.
//!
//! The order is fixed, because each step's failure mode is contract
//! — the messages and their ORDER are the surface (the e2e drives the real
//! invocations):
//!
//! 1. the configuration — resolved and validated BEFORE this action runs
//!    (`crate::config`, the one parse point): every refusal `Error: <msg>`
//!    on stderr, all at once, exit 1;
//! 2. the input files: a missing input exits 1 with the red
//!    `File <x> not found`, a missing `--prior-version`
//!    with `Error: <flag> file not found: <path>` — before anything is
//!    created;
//! 3. verbosity and `--log-file` (implies -vv, appends);
//! 4. the renderer (TTY dashboard only when stderr is a terminal and not
//!    `-vv` without a log file);
//! 5. the provider: `--llm-cache` is created here;
//! 6. the pipeline, then the closing step that writes the profile and
//!    finishes the renderer: every failure below runs the closing step,
//!    then prints `Error: <msg>` and exits 1.
//!
//! Every stage runs natively.

use humanify_ag_core::place::assign::namer::SplitNamerBudget;
use std::borrow::Cow;
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use humanify_ag_core::libindex::lookup::LibraryIndex;
use humanify_ag_core::naming::driver::{NamingConfig, NamingInput, NamingOutcome, run_naming};
use humanify_ag_core::naming::waves::processor::DEFAULT_PROMPT_WINDOW;
use humanify_ag_core::place::method::MarkerOffer;
use humanify_ag_core::toolchain::{Toolchain, resolve_toolchain};
use humanify_ag_llm::LlmClient;
use humanify_ag_llm::provider::{LiveOptions, LiveStack};
use humanify_ag_model::call_ledger::CallLedger;
use humanify_ag_model::llm::{CacheKeyParams, LlmConfig, NameProvider, RateLimitConfig};

use crate::config::{Config, LibraryMatching};
use crate::kill_switches::Switch;
use crate::log::{debug_reset_output, debug_set_output, verbose};
use crate::pipeline_config::enum_name;
use crate::progress::{ProgressRenderer, create_progress_renderer};
use crate::replay::{Identity, NamedRun};
use crate::unminify::{filter_libraries, report_vendor_naming, unpack_bundle};
use crate::util::node_fs_error;

/// A failure below the configuration: `Error: <message>` after the
/// closing step.
struct Crash(String);

impl From<String> for Crash {
    fn from(s: String) -> Self {
        Crash(s)
    }
}

impl Crash {
    /// For `map_err`: a typed error's text as the crash line.
    fn of(e: impl std::fmt::Display) -> Crash {
        Crash(e.to_string())
    }
}

impl From<crate::output_tree::WriteError> for Crash {
    fn from(e: crate::output_tree::WriteError) -> Self {
        Crash::of(e)
    }
}

/// `fs.readFileSync(path, "utf-8")`: invalid UTF-8 becomes U+FFFD.
fn read_utf8(path: &str) -> Result<String, Crash> {
    std::fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .map_err(|e| Crash(node_fs_error(&e, "open", path)))
}

/// The action: `humanify-ag <input> [options]`, on the run's validated
/// configuration. Returns the process exit code.
pub fn run(config: &Config) -> i32 {
    let input = config.io.input.as_str();
    // ensureFileExists → err(): red message, exit 1 — now before anything
    // is created.
    if !Path::new(input).exists() {
        eprintln!("\x1b[31mFile {input} not found\x1b[0m");
        return 1;
    }
    let missing = config.missing_inputs();
    if !missing.is_empty() {
        for m in missing {
            eprintln!("Error: {m}");
        }
        return 1;
    }
    verbose().set_level(config.diagnostics.verbosity);
    let log_file = match open_log_file(config.diagnostics.log_file.as_deref()) {
        Ok(f) => f,
        Err(msg) => {
            eprintln!("Error: {msg}");
            return 1;
        }
    };
    let use_rich_ui = std::io::stderr().is_terminal()
        && (verbose().level() < 2 || config.diagnostics.log_file.is_some());
    let mut renderer = create_progress_renderer(use_rich_ui);
    let profiler = humanify_ag_core::profiling::Profiler::new(config.perf.perf_trace.is_some());
    profiler.install_global();
    // buildProvider: the cache wrapper mkdirs its dir at construction.
    if let Some(dir) = &config.llm.cache_dir
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        return crash(
            &mut *renderer,
            &node_fs_error(&e, "mkdir", dir),
            log_file.is_some(),
        );
    }

    // The run's call ledger: every LLM call's fate, per namer.
    let ledger = Arc::new(CallLedger::new(
        humanify_ag_core::rename::validated::target::is_valid_rename_target,
    ));
    let provider = match build_provider(&config.llm, &ledger) {
        Ok(p) => p,
        Err(e) => return crash(&mut *renderer, &e.to_string(), log_file.is_some()),
    };

    let ended = pipeline_body(config, &provider, &ledger, &profiler, &mut *renderer);
    report_memo(&provider, &mut *renderer);
    // The closing step: it runs however the pipeline ended.
    finalize_profile(config, &profiler, &mut *renderer);
    renderer.finish();
    if log_file.is_some() {
        crate::log::verbose().reset_output();
        debug_reset_output();
    }
    match ended {
        Ok(code) => code,
        Err(Crash(message)) => {
            eprintln!("Error: {message}");
            1
        }
    }
}

/// One line per run: how many requests reached the model and how many
/// identical copies were served an earlier answer instead (the
/// one-key-one-answer memo, which holds with or without `--llm-cache`).
fn report_memo(provider: &LlmClient<LiveStack>, renderer: &mut dyn ProgressRenderer) {
    let memo = provider.memo_stats();
    if memo.asked + memo.shared > 0 {
        renderer.message(&format!(
            "LLM requests: {} sent to the model, {} identical copies served an earlier answer",
            memo.asked, memo.shared
        ));
    }
}

/// A crash-class failure before the pipeline body: finish, print, exit 1.
fn crash(renderer: &mut dyn ProgressRenderer, message: &str, had_log: bool) -> i32 {
    renderer.finish();
    if had_log {
        crate::log::verbose().reset_output();
        debug_reset_output();
    }
    eprintln!("Error: {message}");
    1
}

type SharedFile = Arc<Mutex<std::fs::File>>;

/// `--log-file`: append the debug AND verbose streams, raise the level to
/// at least 2. An open failure is reported here.
fn open_log_file(path: Option<&str>) -> Result<Option<SharedFile>, crate::util::NodeFsError> {
    let Some(path) = path else {
        return Ok(None);
    };
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|source| crate::util::NodeFsError {
            source,
            syscall: "open",
            path: path.to_string(),
        })?;
    let file: SharedFile = Arc::new(Mutex::new(file));
    let writer = |f: SharedFile| {
        Box::new(move |text: &str| {
            let mut f = f.lock().unwrap();
            let _ = writeln!(f, "{text}");
        })
    };
    debug_set_output(writer(file.clone()));
    verbose().set_output(writer(file.clone()));
    verbose().set_level(verbose().level().max(2));
    Ok(Some(file))
}

fn finalize_profile(
    config: &Config,
    profiler: &humanify_ag_core::profiling::Profiler,
    renderer: &mut dyn ProgressRenderer,
) {
    let Some(path) = &config.perf.perf_trace else {
        return;
    };
    use humanify_ag_core::profiling::{format_profile_summary, to_trace_events};
    let report = profiler.finalize(Some(&config.io.input));
    let trace =
        serde_json::to_string_pretty(&to_trace_events(&report)).expect("a trace serializes");
    if let Err(e) = std::fs::write(path, trace) {
        renderer.message(&format!("Error: cannot write {path}: {e}"));
        return;
    }
    renderer.message(&format_profile_summary(&report));
    renderer.message(&format!("Profile written to {path}"));
}

/// How much backfill headroom the prompt window keeps beyond the outer
/// concurrency bound: enough that no slow request
/// starves the rate limiter.
const PROMPT_WINDOW_HEADROOM: usize = 16;

/// The split namer's prompt budget: the model context less the
/// completion reserve.
fn split_namer_budget(llm: &crate::config::Llm) -> SplitNamerBudget {
    SplitNamerBudget::for_model(llm.context_tokens, llm.completion_tokens())
}

/// The provider stack: cache OUTERMOST (hits bypass the limiter and the debug
/// wrapper), then the rate limiter sized over both lanes, the debug
/// wrapper, the HTTP client. A miss goes to the endpoint and a non-empty
/// answer is written to the cache.
fn build_provider(
    llm: &crate::config::Llm,
    ledger: &Arc<CallLedger>,
) -> std::io::Result<LlmClient<LiveStack>> {
    let reasoning_effort = llm.reasoning_effort.map(|e| e.name().to_string());
    let mut config = LlmConfig::new(&llm.endpoint, llm.api_key.expose(), &llm.model);
    config.timeout_ms = llm.timeout_ms;
    config.reasoning_effort = reasoning_effort.clone();
    if let Some(t) = llm.max_tokens {
        config.max_tokens = t;
    }
    let rate = RateLimitConfig {
        // The OUTER bound over both of the processor's limiters.
        max_concurrent: llm.outer_concurrency(),
        retry_attempts: llm.retries,
        ..RateLimitConfig::default()
    };
    LlmClient::live(LiveOptions {
        config,
        rate,
        key_params: cache_key_params(llm),
        cache_dir: llm.cache_dir.as_ref().map(std::path::PathBuf::from),
        ledger: Some(ledger.clone()),
        log: Some(crate::log::llm_log_sink()),
    })
}

/// What an LLM cache entry is keyed by beyond the prompt. The temperature
/// is always a literal 0.
fn cache_key_params(llm: &crate::config::Llm) -> CacheKeyParams {
    CacheKeyParams {
        model: llm.model.clone(),
        temperature: Some(0.0),
        max_tokens: llm.max_tokens,
        reasoning_effort: llm.reasoning_effort.map(|e| e.name().to_string()),
    }
}

/// The pipeline, stage by stage.
fn pipeline_body(
    config: &Config,
    provider: &dyn NameProvider,
    ledger: &CallLedger,
    profiler: &humanify_ag_core::profiling::Profiler,
    renderer: &mut dyn ProgressRenderer,
) -> Result<i32, Crash> {
    use humanify_ag_core::profiling::phase;
    use std::sync::atomic::{AtomicBool, Ordering};
    let input = config.io.input.as_str();
    let outputs = &config.diagnostics;
    let ph = phase("read+detect");
    // The one reader of the input file: a Bun code-split entry comes back
    // linked into one program, anything else as read.
    let prior_modules = prior_input_modules(config)?;
    let input_bundle = humanify_ag_core::unpack::input::input_from_text(
        Path::new(input),
        read_utf8(input)?,
        &crate::output_tree::Disk,
        prior_modules.as_ref(),
    )
    .map_err(|e| Crash(format!("cannot link the input {input}: {e}")))?;
    let input_link = input_bundle.link.clone();
    let input_link_map = input_bundle.link_map;
    if let Some(link) = &input_link {
        renderer.message(&format!(
            "Input: a Bun code-split layout, {} chunks linked into one program \
({} embedded text read(s) written as the text, {} embedded file(s) read by path)",
            link.chunks_linked,
            link.embedded_text,
            link.embedded.len()
        ));
    }
    let bundled_code = input_bundle.text;
    let (toolchain, markers) = detect_stage(&bundled_code, config, profiler);
    if let Some(state) = &config.split.from_state {
        let prior = load_prior_inputs(config, renderer)?;
        let params = naming_config(config, &toolchain).params;
        drop(ph);
        let inputs = BuildInputs {
            config,
            input,
            bundled_code: &bundled_code,
            input_link: input_link.as_ref(),
            input_link_map: input_link_map.as_ref(),
            toolchain,
            markers,
            prior: &prior,
            library: &LibraryLoad::default(),
            provider,
            profiler,
        };
        let mut log = humanify_ag_core::artifact_dump::DispatchLog::off(params);
        return replay_split(state, &inputs, &mut log, renderer);
    }
    // The run-time index machinery (`runtime_index`): the moment
    // detection resolves the bundler the store search — and, on a miss, the
    // build — starts on its own thread. The prior load, the dispatch setup
    // and the naming config overlap it; the library load takes its answer
    // through the joint (a deadline'd channel, never a poll). The scope
    // below must not end before that: `thread::scope` joins the job thread,
    // and the join IS the wait.
    //
    // The recipe — and with it the library-index KIND the run needs
    // — is read off the bundle ONCE, here, and handed to both the
    // machinery and the library load.
    let recipe = humanify_ag_core::libindex::recipe::detect_recipe(
        &bundled_code,
        toolchain.bundler,
        toolchain.minifier,
    );
    let machinery = config.library.runs_index_machinery();
    let stop = AtomicBool::new(false);
    let (prior, naming_config, mut dispatch_log, library) = std::thread::scope(|scope| {
        let index_job = machinery.then(|| {
            crate::runtime_index::start(
                scope,
                profiler,
                bundled_code.as_str(),
                config,
                &recipe,
                &stop,
            )
        });
        let setup = (|| -> Result<
            (
                crate::prior_tree::PriorInputs,
                NamingConfig,
                humanify_ag_core::artifact_dump::DispatchLog,
                LibraryLoad,
            ),
            Crash,
        > {
            let prior = load_prior_inputs(config, renderer)?;
            let mut naming_config = naming_config(config, &toolchain);
            if let Some(tree) = prior.tree.as_ref() {
                use humanify_ag_core::layout_record::LAYOUT_PATH;
                use humanify_ag_core::rename::prior_names::PriorNameRule;
                naming_config.prior_names = std::sync::Arc::new(PriorNameRule::of_previous_tree(
                    tree.files.text(LAYOUT_PATH),
                    naming_config.name_profile,
                ));
            }
            // The module step names each recorded module once, for its
            // wrapper and its file — offered whenever the toolchain offers
            // the module markers (the step checks they describe the bundle,
            // as the split does).
            naming_config.module_naming =
                (markers == MarkerOffer::Offered).then(|| split_namer_budget(&config.llm));
            // The run's per-dispatch recorder: `--dump-artifacts`
            // streams prompts.jsonl + cache-keys.jsonl rows to part files as
            // the dispatches commit; `--dump-asks` retains the small ask
            // rows; WITHOUT either flag nothing per ask survives its
            // dispatch — the accumulated dispatch records were the ~99GB
            // holder of a full-bundle fresh run.
            let dispatch_log = match outputs.dump_artifacts.as_deref() {
                Some(dir) => crate::writers::DumpDir::create(Path::new(dir))
                    .and_then(|folder| {
                        humanify_ag_core::artifact_dump::DispatchLog::dump(
                            naming_config.params.clone(),
                            Box::new(folder),
                        )
                    })
                    .map_err(|e| Crash(node_fs_error(&e, "open", dir)))?,
                None => {
                    if outputs.dump_asks.is_some() {
                        humanify_ag_core::artifact_dump::DispatchLog::asks(
                            naming_config.params.clone(),
                        )
                    } else {
                        humanify_ag_core::artifact_dump::DispatchLog::off(naming_config.params.clone())
                    }
                }
            };
            let library = load_library_index(
                &recipe,
                config,
                renderer,
                profiler,
                index_job,
                &stop,
            )?;
            Ok((prior, naming_config, dispatch_log, library))
        })();
        if setup.is_err() && machinery {
            // The run failed before it took the job's answer: stop the
            // build so the scope's join waits at most one in-flight
            // subprocess, never the build's own deadline.
            stop.store(true, Ordering::SeqCst);
        }
        setup
    })?;
    drop(ph);

    // armRecorders: the diagnostics/dump recorders arrive with the stages
    // that feed them.

    // Stages 3-12 build the output tree in memory; the shell writes it
    // ONCE, after the split's finish — and also when a stage fails after
    // the tree has content (what an earlier write-as-you-go run left on
    // disk at that point) and on the rename invariant's exit 1.
    let out_dir = config.io.output_dir.as_str();
    let Built {
        unpacked,
        last,
        failures,
        mixed_files,
        placement,
        split_sections,
        post_split,
        split_method,
        failed_calls,
        prompt_window,
        prior_rule,
        vendor_bodies,
    } = crate::output_tree::build_then_write(
        crate::output_tree::tree_for(Path::new(out_dir)),
        |tree| {
            build_tree(
                &BuildInputs {
                    config,
                    input,
                    bundled_code: &bundled_code,
                    input_link: input_link.as_ref(),
                    input_link_map: input_link_map.as_ref(),
                    toolchain,
                    markers,
                    prior: &prior,
                    library: &library,
                    provider,
                    profiler,
                },
                naming_config,
                &mut dispatch_log,
                tree,
                renderer,
            )
        },
    )?;
    // Every namer's failed calls, one WARNING (audit R2): the naming
    // stage's, the vendor namer's (stage 3) and the split's.
    if let Some(warning) = failed_calls.warning() {
        renderer.message(&warning);
    }
    if let Some(NamedFile {
        outcome,
        fresh,
        path,
        unbound,
        ..
    }) = &last
    {
        let _ph = phase("reports");
        let reports = RunReports {
            config,
            outcome,
            fresh,
            placement: &placement,
            split: split_sections.as_ref(),
            post_split: &post_split,
            content_carry: unpacked.content_carry.as_ref(),
            app_declarations: &unpacked.app_declarations,
            app_modules: &unpacked.app_modules,
            library_discovery: unpacked.library_discovery.as_ref(),
            library: &library,
        };
        reports.write_diagnostics(renderer)?;
        reports.write_library_report(renderer)?;
        if let Some(dest) = &outputs.stats_json {
            write_stats_json(
                dest,
                outcome,
                &post_split.claims,
                &unpacked.vendor_naming,
                &toolchain,
                RunLevelStats {
                    split_method,
                    failed_calls: &failed_calls,
                    ledger,
                    config,
                    library: &library,
                    input_link: input_link.as_ref(),
                    unbound,
                    vendor_bodies: &vendor_bodies,
                    prior_rule,
                },
                renderer,
            )?;
        }
        if let Some(dir) = &outputs.dump_artifacts {
            let regions: Vec<humanify_ag_core::libdetect::CommentRegion> = mixed_files
                .iter()
                .filter(|(p, _)| p == path)
                .flat_map(|(_, m)| m.regions.iter().cloned())
                .collect();
            // The streamed dispatch rows are the dump's prompts.jsonl:
            // assemble them exactly when the dump itself is written (an
            // invalid output writes no dump files at all — the parts are
            // discarded).
            if outcome.coverage.is_some() {
                dispatch_log.close().map_err(Crash::of)?;
            } else {
                dispatch_log.discard();
            }
            reports.write_dump(
                &DumpContext {
                    dir,
                    minified: &bundled_code,
                    regions: &regions,
                    layout: toolchain.layout.piece,
                    module_wrappers: toolchain.module_wrappers.piece,
                },
                renderer,
            )?;
        }
        // The naming waves' memory gauges. First: the peak count of
        // rendered prompts alive at once over the run, against its bound.
        // Second (docs/perf-inventory.md item 1), in the same print
        // path: what the wave era RETAINED until it ended, per owner, in
        // estimated deep heap bytes — the split of the fresh run's ~58 GB.
        // The two spans that are bounded or transient (the window above, a
        // round's lanes, the barrier's per-round entries) are not owners;
        // everything here lives until the era drops.
        // The pipeline-named library imports and the collisions handed to
        // a disclosed re-ask instead of a suffix ladder.
        renderer.message(&format!(
            "Retry hand-offs: {} lane-end, {} cut-off; library imports named: {} ({} left to the model)",
            outcome.processor.lane_end_handoffs,
            outcome.processor.collision_handoffs,
            outcome.library_imports.named.len(),
            outcome.library_imports.declined.len(),
        ));
        let published = &outcome.published;
        let mut refused = std::collections::BTreeMap::<&str, usize>::new();
        for (_, why) in &published.declined {
            *refused.entry(why).or_default() += 1;
        }
        renderer.message(&format!(
            "Published names: {} given before the model, {} refused {refused:?}",
            published.named.len(),
            published.declined.len(),
        ));
        // The module step (docs/design/module-naming.md): one name per new
        // module, for its wrapper and its file.
        let m = &outcome.module_names;
        if m.modules > 0 {
            renderer.message(&format!(
                "Module names: {} modules, {} asked + {} barrels ({} by rule, {} asked), {} carried from the \
prior, {} calls ({} failed), {} named, {} retried as duplicates, {} disclosed retries ({} named), \
{} by fallback, {} left to the sweep",
                m.modules,
                m.asked,
                m.barrels,
                m.barrel_rule.len(),
                m.barrels_asked,
                m.carried,
                m.calls,
                m.failed_calls,
                m.named.len(),
                m.retried,
                m.disclosed,
                m.named_on_disclosure.len(),
                m.fallback.len(),
                m.left.len(),
            ));
            // Wrappers named after the prior module they are by
            // content, before the plan.
            let id = &m.identity;
            renderer.message(&format!(
                "Module identity: {} modules paired with a prior module by content, {} already wore \
its init name, {} renamed to it, {} refused; {} unnamed inits named by their unique hash, {} by \
the names their module's statements kept, {} by the modules they start, {} by their place, {} by their callers; \
{} namespaces and inits named by their export table",
                id.paired,
                id.agreed,
                id.carried.len(),
                id.refused.len(),
                id.by_init_hash.len(),
                id.by_statement_names.len(),
                id.by_loads.len(),
                id.by_place.len(),
                id.by_callers.len(),
                id.by_exports.len(),
            ));
            let names = &m.init_names;
            let line =
                |c: &humanify_ag_core::naming::module_names::init_identity::InitNameCensus| {
                    format!(
                        "{} unique hash / {} module agrees / {} name only",
                        c.unique_hash,
                        c.module_agrees(),
                        c.name_only.len()
                    )
                };
            renderer.message(&format!(
                "Init names: wrappers wearing a prior init name after the transfer {}; after the \
module step {}; in the shipped text {}; {} prior init names refused",
                line(&names.after_transfer),
                line(&names.after_module_step),
                line(&names.shipped),
                names.refused.len(),
            ));
        }
        let peak = &outcome.waves;
        if peak.peak_live_dispatches > 0 {
            renderer.message(&format!(
                "LLM prompt window: peak {} prompt(s) alive, {:.0} MB (window {})",
                peak.peak_live_dispatches,
                peak.peak_live_prompt_bytes as f64 / (1024.0 * 1024.0),
                prompt_window
            ));
            renderer.message(&format!(
                "Context name-sets: {} name(s) held at era end (finding #56)",
                peak.context_set_names
            ));
            let m = |b: u64| b as f64 / (1024.0 * 1024.0);
            renderer.message(&format!(
                "Wave-era retained: strategies {:.0} MB, node contexts {:.0} MB, used-identifier \
                 layers {:.0} MB, name records {:.0} MB, bookkeeping {:.0} MB (finding #66 gauges)",
                m(peak.gauges.strategy_bytes),
                m(peak.gauges.ctx_bytes),
                m(peak.gauges.used_set_bytes),
                m(peak.gauges.name_record_bytes),
                m(peak.gauges.bookkeeping_bytes),
            ));
            renderer.message(&format!(
                "Strategy split: bindings {:.0} MB, taken sets {:.0} MB ({} names), callees {:.0} \
                 MB, callsites {:.0} MB, context vars {:.0} MB, module {:.0} MB (finding #66 \
                 sub-gauges)",
                m(peak.gauges.strategy_bindings_bytes),
                m(peak.gauges.strategy_taken_bytes),
                peak.gauges.taken_set_names,
                m(peak.gauges.strategy_callee_bytes),
                m(peak.gauges.strategy_callsite_bytes),
                m(peak.gauges.strategy_context_var_bytes),
                m(peak.gauges.strategy_module_bytes),
            ));
        }
        if let Some(dest) = &outputs.dump_asks {
            let n = crate::writers::write_ask_log(Path::new(dest), dispatch_log.ask_rows())
                .map_err(Crash::of)?;
            renderer.message(&format!("Ask log: {n} ask(s) → {dest}"));
        }
    }
    // No named file: the dump flags wrote nothing today, and the streamed
    // parts go the same way.
    dispatch_log.discard();
    Ok(failures.close(renderer))
}

/// What the stages that build the output tree read, beyond the naming
/// config, the dispatch log and the tree.
struct BuildInputs<'a> {
    config: &'a Config,
    input: &'a str,
    bundled_code: &'a str,
    input_link: Option<&'a humanify_ag_core::unpack::chunk_link::LinkReport>,
    input_link_map: Option<&'a humanify_ag_core::unpack::chunk_link::LinkMap>,
    toolchain: Toolchain,
    markers: MarkerOffer,
    prior: &'a crate::prior_tree::PriorInputs,
    library: &'a LibraryLoad,
    provider: &'a dyn NameProvider,
    profiler: &'a humanify_ag_core::profiling::Profiler,
}

/// What the stages that build the output tree hand the run's reports.
struct Built {
    unpacked: crate::unminify::Unpacked,
    last: Option<NamedFile>,
    failures: Failures,
    mixed_files: Vec<(
        std::path::PathBuf,
        humanify_ag_core::libdetect::MixedFileDetection,
    )>,
    placement: humanify_ag_core::place::trail::PlacementTrail,
    split_sections: Option<humanify_ag_core::artifact_dump::SplitSections>,
    post_split: crate::split_stage::PostSplitRecords,
    split_method: Option<humanify_ag_model::stats::SplitMethodStats>,
    failed_calls: crate::provider_failures::ProviderFailures,
    prompt_window: usize,
    vendor_bodies: VendorBodyRun,
    /// How the previous tree's names were judged (the stats file's
    /// `minifiedLeftovers.priorNames.rule`).
    prior_rule: &'static str,
}

/// Stages 3-12 into the output tree: unpack (the Bun adapter names its
/// vendor files inside), library detection, the per-file naming, the
/// vendor-body naming, then the split, emit and finish. Nothing here
/// writes the tree; the caller does, once, whatever this returns.
fn build_tree(
    inputs: &BuildInputs<'_>,
    naming_config: NamingConfig,
    dispatch_log: &mut humanify_ag_core::artifact_dump::DispatchLog,
    tree: &mut humanify_ag_core::output_tree::OutputTree,
    renderer: &mut dyn ProgressRenderer,
) -> Result<Built, Crash> {
    use humanify_ag_core::profiling::phase;
    let BuildInputs {
        config,
        input,
        bundled_code,
        input_link_map,
        toolchain,
        prior,
        library,
        provider,
        profiler,
        ..
    } = *inputs;
    let switches = &config.switches;
    // Stages 3-5: unpack (the Bun adapter names its vendor files inside),
    // then library detection picks the files the per-file stages process.
    let out_dir = config.io.output_dir.as_str();
    let ph = phase("unpack+vendor");
    let input_origin =
        input_link_map.map(|map| move |start: u32, end: u32| map.first_source_in(start, end));
    let mut unpacked = unpack_bundle(
        bundled_code,
        tree,
        &toolchain,
        provider,
        dispatch_log,
        prior.tree.as_ref(),
        switches.switch_on(Switch::ManifestPriorOrder),
        // `--library-matching report`: discovery runs, its rows go to the
        // library report (and the diagnostics), nowhere else. `names`
        // (the default) asks for the same report and
        // reads the index's whole-module answers — the unpack places
        // wholly claimed factories at the index's vendor paths, and
        // nothing else reads them. The request builder attaches the
        // answers itself (the discover verb builds the same request).
        (config.library.matching != LibraryMatching::Off && library.skipped.is_none()).then(|| {
            humanify_ag_core::libdetect::discovery::DiscoveryRequest {
                input_origin: input_origin
                    .as_ref()
                    .map(|f| f as humanify_ag_core::libdetect::runs::InputOrigin<'_>),
                ..config.library.discovery_request(library.index.as_ref())
            }
        }),
        profiler,
        renderer,
    )
    .map_err(Crash::of)?;
    if let (Some(bridge), Some(map)) = (unpacked.era_bridge.as_mut(), input_link_map) {
        bridge.module_starts = map.module_starts.clone();
    }
    drop(ph);
    let ph = phase("library-detection");
    let unpacked_files = std::mem::take(&mut unpacked.files);
    let (files_to_process, mixed_files) = if config.library.skips_libraries() {
        let filtered = filter_libraries(
            unpacked_files,
            tree,
            toolchain.library_detector.piece,
            profiler,
            renderer,
        )
        .map_err(Crash::of)?;
        (filtered.files_to_process, filtered.mixed_files)
    } else {
        (unpacked_files, Vec::new())
    };

    // Stages 6-9 per file.
    let mut failures = Failures::default();
    let prompt_window = naming_config.prompt_window;
    // The restoration answers ride the discovery report (the run's carried
    // artifact); the map is rebuilt from its rows — the report's row IS
    // the map's entry.
    let restorations = unpacked
        .library_discovery
        .as_ref()
        .map(|r| r.restoration_map())
        .unwrap_or_default();
    let prior_modules = prior_module_carry(
        &unpacked.claimed_module_regions,
        prior.ledger.as_ref(),
        renderer,
    );
    let mut naming = NamingRun {
        split: config.split.enabled,
        config: naming_config,
        log: &mut *dispatch_log,
        prior: prior.tree.as_ref().map(|t| t.code.as_str()),
        provider,
        profiler,
        mixed_files: &mixed_files,
        failed_calls: Default::default(),
        claimed_regions: &unpacked.claimed_module_regions,
        prior_modules: &prior_modules,
        era_bridge: unpacked.era_bridge.as_ref(),
        restorations: &restorations,
    };
    drop(ph);
    let ph = phase("format+naming");
    let last = naming.run(
        &files_to_process,
        tree,
        toolchain.app_file.piece,
        &mut failures,
        renderer,
    )?;
    drop(ph);
    // Names mode only (the bridge exists only there): the
    // vendored factory bodies' unrestored identifiers, named like app
    // code — the prior's carry first, then the model.
    let mut vendor_bodies = VendorBodyRun::default();
    if let Some(bridge) = unpacked.era_bridge.as_ref() {
        let ph = phase("vendor-body-naming");
        vendor_bodies = name_vendor_bodies_stage(
            tree,
            bridge,
            prior.tree.as_ref().and_then(|t| t.vendor_naming.as_deref()),
            &naming.config,
            provider,
            renderer,
        )?;
        naming.failed_calls.naming += vendor_bodies.errors;
        drop(ph);
    }
    let prior_names = std::sync::Arc::clone(&naming.config.prior_names);
    renderer.message(&format!(
        "Done! You can find your unminified code in {out_dir}"
    ));
    report_vendor_naming(&unpacked.vendor_naming, renderer);
    failures.preserve(tree, renderer);

    // Stages 10-12: the split, emit and finish (crate::split_stage).
    let mut placement = humanify_ag_core::place::trail::PlacementTrail::default();
    let mut split_sections = None;
    let mut post_split = crate::split_stage::PostSplitRecords::default();
    let mut split_method = None;
    let mut state_saved = false;
    let mut failed_calls = naming.failed_calls;
    failed_calls.vendor = unpacked.vendor_naming.batches_failed;
    let input_names = last
        .as_ref()
        .and_then(|named| named.outcome.leftovers.as_ref())
        .map(|app| {
            humanify_ag_core::naming::passes::leftovers::input_names(
                app,
                vendor_bodies.leftovers.as_ref(),
                &prior_names,
            )
        });
    let layout = last.as_ref().map(|named| crate::layout_stage::LayoutInput {
        input_names: input_names.as_ref(),
        link: input_link_map,
        unpack: unpacked.origins.as_ref(),
        marks: &named.marks,
        fresh: &named.fresh,
        input_file: Path::new(input),
        prior: prior.tree.as_ref(),
    });
    if !config.split.enabled
        && let (Some(named), Some(layout)) = (&last, &layout)
        && let Some(code) = &named.outcome.code
    {
        let carry = named.outcome.prior_carry.as_ref();
        let written =
            crate::layout_stage::write_layout(layout, code, &named.path, carry, None, tree);
        if let Err(e) = written {
            renderer.message(&format!("WARNING: no layout record written: {e}"));
        }
    }
    if config.split.enabled
        && let (Some(named), Some(layout)) = (&last, layout)
        && let Some(code) = &named.outcome.code
    {
        let NamedFile {
            outcome,
            path: source,
            fresh,
            ..
        } = named;
        let app_module_vars: Vec<String> = unpacked
            .app_modules
            .iter()
            .map(|r| r.factory_var.clone())
            .collect();
        let named_run = NamedRun {
            code: code.into(),
            carry: outcome.prior_carry.as_ref().map(Cow::Borrowed),
            fresh: fresh.into(),
            source: source.into(),
            marks: Cow::Borrowed(layout.marks),
            origins: layout.unpack.map(Cow::Borrowed),
            input_names: layout.input_names.map(Cow::Borrowed),
            vendor_record: unpacked.vendor_record.as_ref().map(Cow::Borrowed),
            // The naming stage's layout — which modules the names
            // mode placed at the index's vendor paths.
            library: outcome.library_layout.moved.as_slice().into(),
            library_statements: outcome.library_layout.moved_statements.as_slice().into(),
            module_of: outcome.library_layout.module_of.as_slice().into(),
            // The app's own CommonJS modules, by raw name.
            app_modules: app_module_vars.into(),
            prompt_window,
        };
        if let Some(path) = &config.split.save_state {
            failures.refuse_to_save()?;
            let identity = Identity::of(config, bundled_code, prior.tree.as_ref());
            crate::replay::save(Path::new(path), &identity, named_run.clone(), tree)
                .map_err(Crash::of)?;
            renderer.message(&format!("State after the naming saved to {path}"));
            state_saved = true;
        }
        let records = split_named_run(inputs, &named_run, dispatch_log, tree, renderer)?;
        placement = records.trail;
        split_sections = records.dump;
        split_method = Some(records.method);
        post_split = records.post_split;
        failed_calls.split = records.failed_calls.namer;
        failed_calls.tree_reviser = records.failed_calls.tree_reviser;
        failures.runnable_declined = records.declined;
    }
    if config.split.save_state.is_some() && !state_saved {
        return Err(Crash(
            "no state saved: the run named no text to split".into(),
        ));
    }
    Ok(Built {
        unpacked,
        last,
        failures,
        mixed_files,
        placement,
        split_sections,
        post_split,
        split_method,
        failed_calls,
        prompt_window,
        vendor_bodies,
        prior_rule: prior_names.label(),
    })
}

/// Stages 10-12 over a named run: this run's own, or one read back from a
/// saved state.
fn split_named_run(
    inputs: &BuildInputs<'_>,
    named: &NamedRun<'_>,
    log: &mut humanify_ag_core::artifact_dump::DispatchLog,
    tree: &mut humanify_ag_core::output_tree::OutputTree,
    renderer: &mut dyn ProgressRenderer,
) -> Result<crate::split_stage::SplitRecords, Crash> {
    let config = inputs.config;
    let working_dir = config.io.working_dir.as_deref().ok_or_else(|| {
        Crash("no working directory: the config was not read from a process".into())
    })?;
    let mut split = crate::split_stage::SplitStageInput {
        layout: crate::layout_stage::LayoutInput {
            input_names: named.input_names.as_deref(),
            link: inputs.input_link_map,
            unpack: named.origins.as_deref(),
            marks: &named.marks,
            fresh: &named.fresh,
            input_file: Path::new(inputs.input),
            prior: inputs.prior.tree.as_ref(),
        },
        embedded_files: inputs.input_link.map_or(&[], |l| l.embedded.as_slice()),
        input_file: Path::new(inputs.input),
        working_dir,
        processed_source: Some(&named.source),
        toolchain: inputs.toolchain,
        vendor_record: named.vendor_record.as_deref(),
        prior: inputs.prior.tree.as_ref(),
        ledger: inputs.prior.ledger.as_ref(),
        split_pure: config.split.pure,
        markers: inputs.markers,
        switches: &config.switches,
        provider: inputs.provider,
        log,
        namer_budget: split_namer_budget(&config.llm),
        prompt_window: named.prompt_window,
        // The vendor bridge resolves the manifest's raw
        // capture names against this PRE-RENAME text.
        fresh: Some(&named.fresh),
        // The ≥50 wrapper-binding gate reads the run's ORIGINAL input
        // (what the unpack stage saw), never the post-extraction
        // runtime the split is handed — being a bundled app is a
        // property of the input.
        input_bundle: Some(inputs.bundled_code),
        library: &named.library,
        library_statements: &named.library_statements,
        module_of: &named.module_of,
        app_modules: &named.app_modules,
    };
    let _ph = humanify_ag_core::profiling::phase("split");
    let span = inputs.profiler.pipeline_span("split");
    let carry = named.carry.as_deref();
    let records = crate::split_stage::run_split(&named.code, carry, &mut split, tree, renderer)
        .map_err(Crash::of)?;
    span.end(Some(humanify_ag_model::profiling::Fields::new().with(
        "stable",
        matches!(records.ended, crate::split_stage::SplitEnded::Complete),
    )));
    Ok(records)
}

/// The run of a saved state (`split.from_state`): the split, emit and
/// finish, then the tree on disk. Returns the exit code.
fn replay_split(
    state: &str,
    inputs: &BuildInputs<'_>,
    log: &mut humanify_ag_core::artifact_dump::DispatchLog,
    renderer: &mut dyn ProgressRenderer,
) -> Result<i32, Crash> {
    let config = inputs.config;
    renderer.message(crate::replay::NOT_COVERED);
    let identity = Identity::of(config, inputs.bundled_code, inputs.prior.tree.as_ref());
    // A refused state writes nothing.
    let mut tree = crate::output_tree::tree_for(Path::new(&config.io.output_dir));
    let named = crate::replay::load(Path::new(state), &identity, &mut tree).map_err(Crash::of)?;
    let records = crate::output_tree::build_then_write(tree, |tree| {
        split_named_run(inputs, &named, log, tree, renderer)
    })?;
    let failures = Failures {
        runnable_declined: records.declined,
        ..Failures::default()
    };
    Ok(failures.close(renderer))
}

/// The run's recorded reports, written after the split in a fixed order
/// (diagnostics, the library report, eval stats, the artifact dump).
struct RunReports<'a> {
    config: &'a Config,
    outcome: &'a NamingOutcome,
    /// The formatted text the naming stage ran on.
    fresh: &'a str,
    placement: &'a humanify_ag_core::place::trail::PlacementTrail,
    /// The split's dump sections (its input text is the placement
    /// trail's anchor); None without a split (the trail is empty then).
    split: Option<&'a humanify_ag_core::artifact_dump::SplitSections>,
    /// The finishing passes' trail rows and claims.
    post_split: &'a crate::split_stage::PostSplitRecords,
    /// The vendor content carry: every module carried from a
    /// prior module by content, with its score.
    content_carry: Option<&'a humanify_ag_core::unpack::bun::ContentCarryReport>,
    /// Library declarations read in APP code: report-only —
    /// byte ranges of the input bundle and what each declares.
    app_declarations: &'a [humanify_ag_core::modules::identity::AppDeclaration],
    /// The factories kept in the app as its own CommonJS modules:
    /// raw spans, factory var and the reason.
    app_modules: &'a [humanify_ag_core::unpack::bun::AppModuleRow],
    /// Library discovery: report-only — claimed statements by
    /// rule, round and evidence, the vetoed seeds, library class, the
    /// candidate queue.
    library_discovery: Option<&'a humanify_ag_core::libdetect::discovery::DiscoveryReport>,
    /// What the library decision opened (report mode).
    library: &'a LibraryLoad,
}

/// What `--dump-artifacts` reads beyond the naming outcome.
struct DumpContext<'a> {
    dir: &'a str,
    minified: &'a str,
    regions: &'a [humanify_ag_core::libdetect::CommentRegion],
    layout: humanify_ag_core::toolchain::BundleLayout,
    module_wrappers: humanify_ag_core::toolchain::ModuleWrapperGrammar,
}

/// Claimed units in a serialized discovery report (`claims`, any shape).
fn count_claims(report: &serde_json::Value) -> usize {
    match &report["claims"] {
        serde_json::Value::Array(a) => a.len(),
        serde_json::Value::Object(o) => o.len(),
        _ => 0,
    }
}

/// What the library decision opened for this run: the index slice, its
/// id, the run-time machinery's usage trail when it ran, and — `report`
/// with no slice for the bundle's recipe — the loud warning's text (the
/// run goes on with path/banner detection).
#[derive(Default)]
struct LibraryLoad {
    index: Option<LibraryIndex>,
    index_id: Option<String>,
    recipe_missing: Option<String>,
    /// The machinery's answer (`indexSource` in the library report): set
    /// only when the run searched its store.
    source: Option<crate::runtime_index::IndexSource>,
    /// No index for the bundle's kind and none to build: the run
    /// goes on with library name matching skipped, as `off` — discovery
    /// never runs — and this is the line it printed.
    skipped: Option<String>,
    /// The bundle's library-index kind (`DetectedRecipe::kind`).
    kind: &'static str,
}

impl LibraryLoad {
    /// What the library decision came to, recorded in the stats'
    /// `libraryMatching` and the library report's `outcome`, so a run that
    /// skipped library names can never pass for a names run: `used` (an
    /// index, `indexFrom` explicit or store), `built` (at run time),
    /// `skipped` (with the line it printed as `why`), or `off`.
    fn outcome(&self, matching: LibraryMatching) -> serde_json::Value {
        let built = self.source.as_ref().is_some_and(|s| s.outcome == "built");
        let (outcome, index_from) = if matching == LibraryMatching::Off {
            ("off", None)
        } else if self.skipped.is_some() || self.recipe_missing.is_some() {
            ("skipped", None)
        } else if built {
            ("built", Some("run-time build"))
        } else if self.source.is_some() {
            ("used", Some("store"))
        } else {
            ("used", Some("explicit"))
        };
        serde_json::json!({
            "matching": serde_json::to_value(matching).expect("serializable"),
            "outcome": outcome,
            "kind": self.kind,
            "indexFrom": index_from,
            "indexId": if outcome == "skipped" { None } else { self.index_id.clone() },
            "why": self.skipped.clone().or_else(|| self.recipe_missing.clone()),
        })
    }
}

/// `--library-matching report`: open the index's slice for the recipe the
/// bundle was built with (`libindex::recipe`: read once off the bundle and
/// the toolchain, in `pipeline_body`; the slice chosen in one place,
/// `choose_slice`). The index's stamps were checked before any work
/// (`Config::library_index_problem`); a missing slice is a WARNING, not a
/// refusal — report changes no output byte, so a run that cannot look up
/// has lost only its report.
///
/// The index itself comes one of two ways: as given
/// (`--library-index <dir|id>` — an explicit index wins, the machinery
/// stays off; one that does not fit the bundle's kind fails a names run
/// loudly), or from the machinery — `index_job` is the handle to the
/// store search / run-time build `pipeline_body` started beside the run;
/// taking its answer here is the joint. A machinery failure fails the run
/// loudly; no index for the kind (`Skipped`) runs as `off`.
fn load_library_index(
    recipe: &humanify_ag_core::libindex::recipe::DetectedRecipe,
    config: &Config,
    renderer: &mut dyn ProgressRenderer,
    profiler: &humanify_ag_core::profiling::Profiler,
    index_job: Option<crate::runtime_index::IndexJob>,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<LibraryLoad, Crash> {
    use humanify_ag_core::libindex::lookup::LoadError;
    let kind = recipe.kind;
    // `names` loads the slice too (its placement answers live beside it);
    // only `off` skips the machinery entirely.
    if config.library.matching == LibraryMatching::Off {
        return Ok(LibraryLoad {
            kind,
            ..LibraryLoad::default()
        });
    }
    let (dir, source) = match index_job {
        Some(job) => match job.join(profiler, stop) {
            crate::runtime_index::JobAnswer::Found(dir, source)
            | crate::runtime_index::JobAnswer::Built(dir, source) => (dir, Some(source)),
            crate::runtime_index::JobAnswer::Skipped(line, source) => {
                renderer.message(&line);
                return Ok(LibraryLoad {
                    skipped: Some(line),
                    source: Some(source),
                    kind,
                    ..LibraryLoad::default()
                });
            }
            crate::runtime_index::JobAnswer::Failed(error) => {
                return Err(Crash(format!("library index: {error}")));
            }
        },
        None => (
            config
                .library
                .index_dir()
                .expect("report needs an index or the machinery (checked at the parse point)")
                .map_err(Crash::of)?,
            None,
        ),
    };
    let load = match LibraryIndex::load(
        crate::index_files::IndexDir::boxed(&dir),
        recipe,
        humanify_ag_core::libindex::recipe::TerserSlices::Off,
    ) {
        Ok(index) => LibraryLoad {
            index_id: Some(index.id.clone()),
            index: Some(index),
            source,
            kind,
            ..LibraryLoad::default()
        },
        Err(LoadError::NoSlice { id, why }) => {
            // A report run goes on with path/banner detection only; a
            // names run has nothing to place WITH, so it refuses, loudly,
            // with the same reason the report would warn about.
            if config.library.matching == LibraryMatching::Names {
                return Err(Crash(format!(
                    "--library-matching names cannot run: the index passed with \
                     --library-index has no slice for {kind} bundles (it was named, so this \
                     is not skipped) — {why}"
                )));
            }
            let warning =
                format!("WARNING: {why} — library matching reports path/banner detection only");
            renderer.message(&warning);
            LibraryLoad {
                index_id: Some(id),
                recipe_missing: Some(warning),
                source,
                kind,
                ..LibraryLoad::default()
            }
        }
        Err(LoadError::Unusable(e)) => {
            return Err(Crash(format!("library index {}: {e}", dir.display())));
        }
    };
    Ok(load)
}

impl RunReports<'_> {
    /// The library decision's record: the mode, the index id, and a
    /// missing recipe slice (`recipeMissing`, the warning's text).
    fn library_matching_block(&self) -> serde_json::Value {
        let mut doc = serde_json::json!({
            "matching": "report",
            "indexId": self.library.index_id,
            "recipeMissing": self.library.recipe_missing,
        });
        doc["outcome"] = self.library.outcome(self.config.library.matching);
        // The machinery's usage trail — only when it ran (the explicit
        // index path records nothing new).
        if let Some(source) = &self.library.source {
            doc["indexSource"] = serde_json::to_value(source).expect("serializable");
        }
        doc
    }

    /// `--library-matching report` writes its report whether or not
    /// diagnostics are asked for: `.humanify/library-report.json`, a
    /// diagnostics-only sidecar (no decision reads it; neutrality excludes
    /// it), plus one line on stderr.
    fn write_library_report(&self, renderer: &mut dyn ProgressRenderer) -> Result<(), Crash> {
        if self.config.library.matching != LibraryMatching::Report {
            return Ok(());
        }
        let mut doc = self.library_matching_block();
        doc["libraryDiscovery"] =
            serde_json::to_value(self.library_discovery).expect("serializable");
        let claimed = self.library_discovery.map_or(0, |r| {
            serde_json::to_value(r).ok().map_or(0, |v| count_claims(&v))
        });
        let path = Path::new(&self.config.io.output_dir).join(crate::writers::LIBRARY_REPORT_PATH);
        crate::writers::write_json_file(&path, &doc)
            .map_err(|e| Crash(node_fs_error(&e, "open", &path.display().to_string())))?;
        renderer.message(&format!(
            "Library matching (report): {claimed} claimed unit(s); index {}; written to {}",
            self.library.index_id.as_deref().unwrap_or("-"),
            path.display()
        ));
        Ok(())
    }

    /// `--diagnostics` (buildDiagnosticsReport + writeDiagnosticsFile):
    /// the naming stage's report with the split's placement trail after
    /// the strategy trail; indent 2 and a trailing newline.
    fn write_diagnostics(&self, renderer: &mut dyn ProgressRenderer) -> Result<(), Crash> {
        use humanify_ag_core::naming::report::diagnostics::{
            AnchorTexts, DiagnosticsInputs, build_diagnostics_report,
        };
        let (Some(dest), Some(coverage)) = (
            &self.config.diagnostics.diagnostics_file,
            &self.outcome.coverage,
        ) else {
            return Ok(());
        };
        let out = self.outcome;
        let transfer = out
            .prior
            .as_ref()
            .map(humanify_ag_core::naming::driver::transfer_stats_by_tier);
        let mut report = build_diagnostics_report(&DiagnosticsInputs {
            timestamp: humanify_ag_model::time::iso_from_system_time(std::time::SystemTime::now()),
            reports: &out.reports,
            coverage,
            transfer_stats: transfer.as_ref(),
            trail: &out.trail,
            texts: AnchorTexts {
                fresh: self.fresh,
                generated: out.generated.as_deref(),
                reconciled: out.reconcile.as_ref().and_then(|r| r.code.as_deref()),
                shipped: out.code.as_deref(),
            },
            contention: &out.processor.contention,
            extra_trail: &self.post_split.trail,
        });
        report.placement_trails =
            Some(to_json(&self.placement.diagnostics_report(
                self.split.map_or("", |s| s.shipped.as_str()),
            )));
        let extra = &mut report.extra;
        if let Some(r) = self.content_carry {
            extra.insert(
                "vendorContentCarry".into(),
                serde_json::json!({
                    "candidates": r.candidates,
                    "leftovers": r.leftovers,
                    "carries": r.carries,
                }),
            );
        }
        if !self.app_declarations.is_empty() {
            extra.insert(
                "appDeclaredLibraries".into(),
                to_json(self.app_declarations),
            );
        }
        if !self.app_modules.is_empty() {
            extra.insert("appModules".into(), to_json(self.app_modules));
        }
        if let Some(report) = self.library_discovery {
            extra.insert("libraryDiscovery".into(), to_json(report));
        }
        if let Some(dump) = out.era_dump.as_ref() {
            // The restoration's measurement evidence — the era's
            // statement coordinates, the library freeze's bindings, the
            // converted claimed regions and Site A's per-statement rows.
            // Diagnostics only; no decision reads it.
            let json = serde_json::json!({
                "bodyLen": dump.body_len,
                "bodySpans": dump.body_spans,
                "frozen": dump.frozen,
                "regions": dump.regions,
                "sites": dump.sites,
                "permuteMoves": out.permute.as_ref().map_or(0, |p| p.moves.len()),
                // The exact raw-to-era bridge's placement inputs.
                "bodyRawSpans": dump.body_raw_spans,
                "movedSpans": dump.moved_spans,
                "factoryFiles": dump.factory_files,
                "movedFiles": dump.moved_files,
                "ordinalRegions": dump.ordinal_regions,
                "ordinalMovedFiles": dump.ordinal_moved_files,
                "conversion": dump.conversion,
                "runs": dump.runs,
                "runStatements": dump.run_statements,
            });
            extra.insert("eraRestoration".into(), json);
        }
        if self.config.library.matching == LibraryMatching::Report {
            extra.insert("libraryMatching".into(), self.library_matching_block());
        }
        let text = serde_json::to_string_pretty(&report).expect("the report serializes");
        std::fs::write(dest, format!("{text}\n"))
            .map_err(|e| Crash(node_fs_error(&e, "open", dest)))?;
        renderer.message(&format!("Diagnostics written to {dest}"));
        Ok(())
    }

    /// `--dump-artifacts`: every section the run reached.
    fn write_dump(
        &self,
        ctx: &DumpContext<'_>,
        renderer: &mut dyn ProgressRenderer,
    ) -> Result<(), Crash> {
        if self.outcome.coverage.is_none() {
            return Ok(());
        }
        let dir = Path::new(ctx.dir);
        let folder = crate::writers::DumpDir::create(dir).map_err(|e| {
            use humanify_ag_core::error::{FileError, FileOp};
            Crash(FileError::at(FileOp::Mkdir, dir)(e).to_string())
        })?;
        humanify_ag_core::artifact_dump::write_artifact_dump(
            &humanify_ag_core::artifact_dump::DumpInputs {
                minified: ctx.minified,
                outcome: self.outcome,
                split: self.split,
                comment_regions: ctx.regions,
                layout: ctx.layout,
                module_wrappers: ctx.module_wrappers,
                extra_trail: &self.post_split.trail,
            },
            &folder,
        )
        .map_err(Crash::of)?;
        renderer.message(&format!("Artifact dump written to {}", ctx.dir));
        Ok(())
    }
}

/// Stages 1-2: detect, resolve the run's toolchain (every plugin piece,
/// chosen ONCE — `humanify_ag_core::toolchain`), decide the fossil split
/// (once, from the adapter's capability).
fn detect_stage(
    bundled_code: &str,
    config: &Config,
    profiler: &humanify_ag_core::profiling::Profiler,
) -> (Toolchain, MarkerOffer) {
    let span = profiler.pipeline_span("detection");
    let detection = humanify_ag_core::detect::detect_bundle(bundled_code);
    let toolchain = resolve_toolchain(&detection, config.unpack.bundler, config.unpack.minifier);
    let bundler_name = enum_name(toolchain.bundler);
    let adapter = toolchain.unpack.piece;
    span.end(Some(
        humanify_ag_model::profiling::Fields::new()
            .with("bundler", bundler_name.clone())
            .with("adapter", adapter.name()),
    ));
    verbose().log(&format!(
        "Bundle detection: bundler={bundler_name} ({}), minifier={}, adapter={}",
        enum_name(toolchain.bundler_tier),
        enum_name(toolchain.minifier),
        adapter.name()
    ));
    if let Some(conflict) = &detection.bundler.conflict {
        let named: Vec<String> = conflict
            .candidates
            .iter()
            .map(|c| {
                format!(
                    "{} ({}: {})",
                    enum_name(c.bundler),
                    enum_name(c.strength),
                    c.pattern
                )
            })
            .collect();
        verbose().log(&format!(
            "Bundle detection conflict, settled by {}: {}",
            enum_name(conflict.resolution),
            named.join(" > ")
        ));
    }
    verbose().debug(&format!(
        "Toolchain: {}",
        toolchain
            .record()
            .iter()
            .map(|r| format!("{}={} ({})", r.piece, r.choice, r.reason.name()))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    // The split method is chosen from what the bundle CONTAINS, at the
    // split (place::method); detection only says whether the toolchain
    // offers the module markers at all.
    let markers = if !adapter.provides_module_fossils() {
        MarkerOffer::NotProvided
    } else if config.switches.switch_on(Switch::FossilSplit) {
        MarkerOffer::Disabled
    } else {
        verbose()
            .log("Module markers offered: the split measures how much of the bundle they cover");
        MarkerOffer::Offered
    };
    if !detection.signals.is_empty() {
        let signals: Vec<String> = detection
            .signals
            .iter()
            .map(|s| format!("{}:{}", s.source, s.pattern))
            .collect();
        verbose().debug(&format!("Detection signals: {}", signals.join(", ")));
    }
    (toolchain, markers)
}

/// Name the vendored factory bodies (names mode), write them
/// back and the joined text the next release reads. Returns the pass's
/// failed calls. One progress line with its size and time (its requests
/// are in the run's one `LLM requests:` line).
fn name_vendor_bodies_stage(
    tree: &mut humanify_ag_core::output_tree::OutputTree,
    bridge: &humanify_ag_core::naming::module_names::EraBridge,
    prior: Option<&str>,
    config: &NamingConfig,
    provider: &dyn NameProvider,
    renderer: &mut dyn ProgressRenderer,
) -> Result<VendorBodyRun, Crash> {
    use humanify_ag_core::naming::vendor_bodies as vb;
    let started = std::time::Instant::now();
    let bodies = vb::bodies_of_bridge(tree, bridge).map_err(Crash::of)?;
    // No module step: the bodies are not the bundle's module markers.
    let mut config = config.clone();
    config.module_naming = None;
    let mut log = humanify_ag_core::artifact_dump::DispatchLog::off(config.params.clone());
    let Some(named) = vb::name_vendor_bodies(
        &bodies,
        prior,
        &config,
        &provider,
        &humanify_ag_io::diff::compute_normal_diff,
        &mut log,
    )
    .map_err(Crash::of)?
    else {
        return Ok(VendorBodyRun::default());
    };
    let written = vb::write_vendor_naming(tree, &bodies, &named);
    let held: usize = bodies.iter().map(|b| b.restored.len()).sum();
    let mut skipped: std::collections::BTreeMap<&str, usize> = Default::default();
    for (_, why) in &named.skipped {
        *skipped.entry(why.as_str()).or_default() += 1;
    }
    for (path, why) in &named.skipped {
        verbose().log(&format!(
            "Vendor body left as extracted ({}): {path}",
            why.as_str()
        ));
    }
    let prior_state = match (named.prior_used, &named.prior_refusal) {
        (true, _) => "used".to_string(),
        (false, Some(why)) => format!("refused ({why})"),
        (false, None) => "none".to_string(),
    };
    renderer.message(&format!(
        "Vendor body naming: {} bodies ({} rewritten, {} left as extracted {:?}, {} restored names held), \
prior {}, {} provider errors, valid output: {}, {:.1}s",
        bodies.len(),
        written,
        named.skipped.len(),
        skipped,
        held,
        prior_state,
        named.outcome.errors,
        named.outcome.output_valid,
        started.elapsed().as_secs_f64()
    ));
    Ok(VendorBodyRun {
        errors: named.outcome.errors,
        unformatted: named.skipped.len(),
        leftovers: named.outcome.leftovers,
    })
}

/// What the vendor body naming hands the run's reports.
#[derive(Default)]
struct VendorBodyRun {
    /// Its failed calls.
    errors: usize,
    /// Bodies the formatter refused, left as extracted.
    unformatted: usize,
    /// The bodies' names that are still the minifier's.
    leftovers: Option<humanify_ag_core::naming::passes::leftovers::Leftovers>,
}

/// The last processed file: its naming outcome, its unpacked path, and
/// the formatted text the stage ran on (the diagnostics' fresh anchor).
struct NamedFile {
    outcome: NamingOutcome,
    path: std::path::PathBuf,
    fresh: String,
    /// The unbound names the file's formatted text had, renamed or left.
    unbound: humanify_ag_core::unbound::UnboundReport,
    marks: crate::layout_stage::FormatMarks,
}

/// Stages 6-9 per processed file (unminify's plugin loop): the formatted
/// text, then the naming stage (graph, match, transfer, waves, floor,
/// generate, the post-generate passes) — core::naming::driver::run_naming,
/// the one owner.
struct NamingRun<'a> {
    /// `--split`: the tree is written by the split, not file by file.
    split: bool,
    config: NamingConfig,
    /// The run's per-dispatch recorder.
    log: &'a mut humanify_ag_core::artifact_dump::DispatchLog,
    prior: Option<&'a str>,
    provider: &'a dyn NameProvider,
    profiler: &'a humanify_ag_core::profiling::Profiler,
    /// Stage 4's mixed files (their banner regions): the library carry.
    mixed_files: &'a [(
        std::path::PathBuf,
        humanify_ag_core::libdetect::MixedFileDetection,
    )],
    /// The naming stage's failed calls over every file (the waves and
    /// sweeps, the module namer) — the run's `providerErrors`.
    failed_calls: crate::provider_failures::ProviderFailures,
    /// The names mode's claimed placement groups:
    /// the unpack already converted them into the naming
    /// era's wrapper-body ordinals for the bundle's runtime file. Empty
    /// in every other mode.
    claimed_regions: &'a [humanify_ag_core::naming::module_names::ClaimedRegion],
    /// The prior release's modules from its split ledger: the library
    /// placement by content key (only with claimed regions) and
    /// the app modules' init names by content.
    prior_modules: &'a humanify_ag_core::naming::module_names::PriorModuleCarry,
    /// The raw-to-era bridge: the file it names is formatted
    /// with statement provenance and handed both.
    era_bridge: Option<&'a humanify_ag_core::naming::module_names::EraBridge>,
    /// The claimed units' captured restoration answers, keyed by
    /// unit print hash — the discovery capture's map, empty for an index
    /// without names tables.
    restorations:
        &'a std::collections::BTreeMap<String, humanify_ag_core::libindex::table::RestorationRow>,
}

impl NamingRun<'_> {
    /// Every file named; the app file's outcome (what the split reads) and
    /// its path — the toolchain's P13 rule picks which file that is.
    fn run(
        &mut self,
        files: &[humanify_ag_core::unpack::UnpackedFile],
        tree: &mut humanify_ag_core::output_tree::OutputTree,
        app_file: humanify_ag_core::toolchain::AppFile,
        failures: &mut Failures,
        renderer: &mut dyn ProgressRenderer,
    ) -> Result<Option<NamedFile>, Crash> {
        let total = files.len();
        let mut last = None;
        for (i, file) in files.iter().enumerate() {
            renderer.message(&format!("Processing file {}/{total}", i + 1));
            let path = file.path.display().to_string();
            let code = tree
                .read(&file.path)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .map_err(|e| Crash(node_fs_error(&e, "open", &path)))?;
            if humanify_ag_model::js::trim(&code).is_empty() {
                verbose().log(&format!("Skipping empty file {path}"));
                continue;
            }
            // Stage 6, the formatter (createBabelPlugin), with the library
            // carry when the file has banner regions.
            let bridge = self
                .era_bridge
                .filter(|b| file.path.ends_with(&b.runtime_file));
            let mut formatted = self.format_one(&code, &file.path, true)?;
            // Unbound renamer names get their fixed names here, before the
            // graph reads the text.
            let unbound = humanify_ag_core::unbound::name_unbound_in(
                &mut formatted,
                self.config.name_profile,
            );
            if let Some(line) = unbound.summary() {
                renderer.message(&line);
            }
            let library = formatted
                .library_carry
                .map(humanify_ag_core::libdetect::function_carry::LibraryClassification::Carried);
            let era_bridge =
                bridge.map(|bridge| humanify_ag_core::naming::driver::EraBridgeInput {
                    bridge,
                    origins: &formatted.statement_origins,
                });
            let outcome = self.name_one(&formatted.text, library.as_ref(), era_bridge, renderer)?;
            log_input_output(&code, outcome.code.as_deref().unwrap_or_default());
            if !self.split
                && let Some(shipped) = &outcome.code
            {
                // skipFileWrite is off without --split: the file is rewritten.
                tree.put(file.path.clone(), shipped.as_str());
            }
            failures.record(&outcome, &path, &formatted.text);
            if last.is_none() || app_file.replaces_earlier() {
                last = Some(NamedFile {
                    outcome,
                    path: file.path.clone(),
                    fresh: formatted.text,
                    unbound,
                    marks: crate::layout_stage::FormatMarks {
                        statements: formatted.statement_origins,
                        depths: formatted.statement_depths,
                        functions: formatted.function_origins,
                    },
                });
            }
        }
        Ok(last)
    }

    /// Stage 6 for one file: the native formatter (core::format), carrying
    /// the library classification when stage 4 found banner regions in this
    /// file. A formatter error crashes the run.
    fn format_one(
        &self,
        code: &str,
        file: &Path,
        origins: bool,
    ) -> Result<humanify_ag_core::format::Formatted, Crash> {
        let regions = self
            .mixed_files
            .iter()
            .find(|(p, _)| p == file)
            .map_or(&[][..], |(_, m)| m.regions.as_slice());
        let span = self.profiler.pipeline_span("babel-transforms");
        let format = if origins {
            humanify_ag_core::format::format_file_with_origins
        } else {
            humanify_ag_core::format::format_file
        };
        let formatted = format(
            code,
            &humanify_ag_core::format::FormatOptions::default(),
            regions,
        )
        .map_err(|e| e.to_string())?;
        span.end(None);
        Ok(formatted)
    }

    fn name_one(
        &mut self,
        formatted: &str,
        library: Option<&humanify_ag_core::libdetect::function_carry::LibraryClassification>,
        era_bridge: Option<humanify_ag_core::naming::driver::EraBridgeInput<'_>>,
        renderer: &mut dyn ProgressRenderer,
    ) -> Result<NamingOutcome, Crash> {
        // Every file's naming rows start a fresh dump section (the dump's
        // last-file rule).
        self.log.begin_named_file();
        let outcome = run_naming(
            &NamingInput {
                fresh: formatted,
                prior: self.prior,
                library,
                claimed_regions: self.claimed_regions,
                prior_modules: self.prior_modules,
                era_bridge,
                restorations: self.restorations,
                statement_holds: &[],
            },
            &self.config,
            &self.provider,
            &humanify_ag_io::diff::compute_normal_diff,
            self.log,
        )
        .map_err(|e| e.to_string())?;
        // `--probe shingle-probe`: the close tier's per-pair census, logged
        // after the stage.
        for line in &outcome.probe_lines {
            crate::log::debug_log("prior-version", line);
        }
        if let Some(text) = &outcome.coverage_text {
            renderer.message(text);
        }
        // The useless-prior WARNING (docs/perf-inventory.md item 4): a
        // prior that bound nothing silently degrades the run to a full
        // fresh pass; this is the loud line the incident had no version
        // of. Print-only — no decision reads it.
        if let Some(warning) = outcome.broken_prior_warning() {
            renderer.message(&warning);
        }
        // A prior-diff reconcile that was due and did not run (its `diff`
        // failed or ran past its deadline, audit R3). Print-only.
        if let Some(warning) = outcome.reconcile_skipped_warning() {
            renderer.message(&warning);
        }
        // A failed call is a hole in the output (the run is fail-soft and
        // still exits 0), so it is more than a `-v` line (docs/concurrency.md
        // pattern 7): tallied here, WARNED once for every namer
        // after the split (crate::provider_failures).
        self.failed_calls.naming += outcome.errors;
        self.failed_calls.modules += outcome.module_names.failed_calls;
        if outcome.misses > 0 || outcome.errors > 0 {
            verbose().log(&format!(
                "Naming: {} cache miss(es), {} provider error(s)",
                outcome.misses, outcome.errors
            ));
        }
        Ok(outcome)
    }
}

/// processFile's two `-vv` lines: the file as read and the plugin chain's
/// output, each cut to 2,000 UTF-16 units (`slice(0, 2000)`).
fn log_input_output(input: &str, output: &str) {
    if verbose().level() < 2 {
        return;
    }
    let head = |s: &str| {
        let cut = humanify_ag_model::js::utf16_prefix(s, 2000);
        if humanify_ag_model::js::utf16_len(s) > 2000 {
            format!("{cut}\n... truncated")
        } else {
            cut.to_string()
        }
    };
    verbose().debug(&format!("Input:  {}", head(input)));
    verbose().debug(&format!("Output:  {}", head(output)));
}

/// What only the whole run knows, for `--stats-json`: the split's method
/// and every namer's failed calls.
struct RunLevelStats<'a> {
    split_method: Option<humanify_ag_model::stats::SplitMethodStats>,
    failed_calls: &'a crate::provider_failures::ProviderFailures,
    /// Every LLM call's fate: the `llmCalls` block and the
    /// coverage block's LLM fields.
    ledger: &'a CallLedger,
    /// The run's configuration: the stats file's `config` block.
    config: &'a Config,
    /// What the library decision came to: the `libraryMatching` block.
    library: &'a LibraryLoad,
    /// The chunk link, when the input was a Bun code-split layout: the
    /// `inputLink` block.
    input_link: Option<&'a humanify_ag_core::unpack::chunk_link::LinkReport>,
    /// The unbound names of the named file: the `unboundNames` block.
    unbound: &'a humanify_ag_core::unbound::UnboundReport,
    /// The vendor body naming's part of the `minifiedLeftovers` block.
    vendor_bodies: &'a VendorBodyRun,
    /// How the previous tree's names were judged.
    prior_rule: &'a str,
}

/// A record as a JSON value (the diagnostics' run-level blocks).
fn to_json<T: serde::Serialize + ?Sized>(value: &T) -> serde_json::Value {
    serde_json::to_value(value).expect("a record serializes")
}

/// `--stats-json` (writeEvalStats): the naming stage's record + the vendor
/// namer's tally (only when it was asked anything) + the selection record
/// + the run-level blocks.
fn write_stats_json(
    dest: &str,
    outcome: &NamingOutcome,
    later_claims: &humanify_ag_core::rename::validated::RenameClaimStats,
    vendor: &humanify_ag_core::modules::vendor_names::VendorNamingStats,
    toolchain: &Toolchain,
    run: RunLevelStats<'_>,
    renderer: &mut dyn ProgressRenderer,
) -> Result<(), Crash> {
    if outcome.coverage.is_none() {
        return Ok(());
    }
    let mut stats = outcome.eval_stats_with(later_claims);
    if vendor.named + vendor.declined + vendor.echoed + vendor.batches_failed > 0 {
        stats.vendor_naming = Some(humanify_ag_model::stats::VendorNamingStats {
            named: vendor.named as u64,
            declined: vendor.declined as u64,
            echoed: vendor.echoed as u64,
            batches_failed: vendor.batches_failed as u64,
        });
    }
    stats.selection = Some(crate::pipeline_config::pipeline_selection_record(toolchain));
    stats.toolchain = Some(crate::pipeline_config::toolchain_record(toolchain));
    stats.split_method = run.split_method;
    stats.provider_errors = Some(run.failed_calls.stats());
    stats.llm_calls = Some(run.ledger.stats());
    if let Some(cov) = stats.coverage.as_mut()
        && let Some(llm) = cov.llm.as_mut()
    {
        // The call ledger fills these.
        let l = run.ledger.coverage_llm();
        llm.retries = l.retries;
        llm.avg_response_time_ms = l.avg_response_time_ms;
        llm.total_tokens = l.total_tokens;
        llm.input_tokens = l.input_tokens;
        llm.output_tokens = l.output_tokens;
    }
    stats.config = Some(run.config.record());
    stats.library_matching = Some(run.library.outcome(run.config.library.matching));
    stats.input_link = run.input_link.map(|link| link.to_json());
    stats.unbound_names = run.unbound.summary().map(|_| to_json(run.unbound));
    let leftovers = humanify_ag_core::naming::passes::leftovers::RunLeftovers {
        app: outcome.leftovers.as_ref(),
        vendor_bodies: run.vendor_bodies.leftovers.as_ref(),
        unbound_left: run.unbound.left.len(),
        unformatted_bodies: run.vendor_bodies.unformatted,
        prior_rule: run.prior_rule,
    };
    stats.minified_leftovers = Some(leftovers.record());
    if outcome.module_names.modules > 0 {
        stats.init_names = Some(outcome.module_names.init_names.record());
    }
    crate::writers::write_eval_stats(Path::new(dest), &stats)
        .map_err(|e| Crash(node_fs_error(&e, "open", dest)))?;
    renderer.message(&format!("Eval stats written to {dest}"));
    Ok(())
}

/// The per-file failures the closing reports read.
#[derive(Default)]
struct Failures {
    parse: Vec<(String, crate::output_validation::OutputParseFailure)>,
    semantic: Vec<(String, crate::output_validation::OutputSemanticFailure)>,
    preserved: Vec<crate::failed_output::FailedOutputFile>,
    internal_errors: usize,
    /// Why the runnable emit declined (the review tree was written).
    runnable_declined: Option<String>,
}

/// The structural failure's headline; the first diverging token window
/// (`describe_structural_divergence`) follows it on INDENTED lines, because
/// the harness keeps an `ERROR:` headline's indented continuation and ends
/// the block at an unindented line. The window is over the serializer's
/// token stream, so its index and token texts are the serializer's own.
const STRUCTURAL_FAILURE: &str = "Rename changed program structure beyond identifier names \
(structural signature mismatch): the output is not a pure rename of the input — a statement, \
literal, operator, or property access differs.";

/// The structural failure's message: the headline + the divergence detail.
fn structural_failure_message(original: &str, generated: &str) -> String {
    use humanify_ag_core::naming::driver::validate::describe_structural_divergence;
    match describe_structural_divergence(original, generated) {
        Some(detail) => format!("{STRUCTURAL_FAILURE}\n{detail}"),
        None => STRUCTURAL_FAILURE.to_string(),
    }
}

impl Failures {
    /// `preserveFailedOutput` — BEFORE the split, which consumes and
    /// deletes the processed source (the only window a rejected file
    /// still exists).
    fn preserve(
        &self,
        tree: &humanify_ag_core::output_tree::OutputTree,
        renderer: &mut dyn ProgressRenderer,
    ) {
        if self.preserved.is_empty() {
            return;
        }
        crate::failed_output::preserve_failed_output(tree, &self.preserved);
        renderer.message(&format!(
            "Preserved {} rejected file(s) for inspection under {}/",
            self.preserved.len(),
            crate::report::FAILED_OUTPUT_DIR
        ));
    }

    /// A naming that failed is no state to start later runs from.
    fn refuse_to_save(&self) -> Result<(), Crash> {
        if self.parse.is_empty() && self.semantic.is_empty() && self.internal_errors == 0 {
            return Ok(());
        }
        Err(Crash("no state saved: the naming failed".into()))
    }

    /// The closing reports (parse, semantic, internal errors), in order;
    /// each marks the run failed when it fires — the output was written
    /// for inspection either way. Returns the exit code.
    fn close(&self, renderer: &mut dyn ProgressRenderer) -> i32 {
        let mut code = 0;
        for report in [
            crate::report::report_parse_failures(&self.parse),
            crate::report::report_semantic_failures(&self.semantic),
            crate::report::report_internal_errors(self.internal_errors),
            crate::report::report_runnable_declined(self.runnable_declined.as_deref()),
        ] {
            for m in &report.messages {
                renderer.message(m);
            }
            if report.fails_run {
                code = 1;
            }
        }
        code
    }

    fn record(&mut self, outcome: &NamingOutcome, file: &str, original: &str) {
        use crate::output_validation::{
            FreeNameMeasure, OutputSemanticFailure, compare_semantics, parse_failure_of,
        };
        use humanify_ag_core::naming::driver::validate::Verdict;
        self.internal_errors += outcome.processor.failed;
        let generated = outcome.generated.as_deref().unwrap_or_default();
        let semantic = match &outcome.verdict {
            None | Some(Verdict::Valid) => None,
            Some(Verdict::ParseFailed) => {
                if let Some(f) = parse_failure_of(generated) {
                    self.parse.push((file.to_string(), f));
                }
                None
            }
            Some(Verdict::Structural) => Some(OutputSemanticFailure {
                message: structural_failure_message(original, generated),
                ..OutputSemanticFailure::default()
            }),
            Some(Verdict::Semantic {
                free_before,
                free_after,
                bindings_before,
                bindings_after,
            }) => compare_semantics(
                &FreeNameMeasure {
                    free_names: free_before.clone(),
                    total_binding_count: *bindings_before as u64,
                },
                &FreeNameMeasure {
                    free_names: free_after.clone(),
                    total_binding_count: *bindings_after as u64,
                },
            ),
        };
        if let Some(f) = semantic {
            self.semantic.push((file.to_string(), f));
            self.preserved.push(crate::failed_output::FailedOutputFile {
                file_path: file.to_string(),
                original_code: original.to_string(),
                validated_code: Some(generated.to_string()),
            });
        }
    }
}

/// The plugin options the naming stage decides by (createRenamePlugin's).
fn naming_config(config: &Config, toolchain: &Toolchain) -> NamingConfig {
    NamingConfig {
        never_rename: toolchain.never_rename.piece,
        module_group_size: toolchain.tuning.piece.module_group_size(),
        layout: toolchain.layout.piece,
        module_wrappers: toolchain.module_wrappers.piece,
        name_profile: toolchain.name_profile.piece,
        // Set by the caller once the previous tree is read.
        prior_names: Default::default(),
        skip_libraries: config.library.skips_libraries(),
        reconcile_prior_diff: config.matching.reconcile_prior_diff,
        naming_floor: config.naming.naming_floor,
        naming_floor_sweep: config.naming.naming_floor_sweep,
        family_permute_disabled: config.switches.switch_on(Switch::FamilyPermute),
        params: cache_key_params(&config.llm),
        capture_dump: config.diagnostics.dump_artifacts.is_some(),
        shingle_probe: config.switches.switch_on(Switch::ShingleProbe),
        // The rendered-prompt window: every in-flight call
        // plus a backfill headroom over the provider stack's outer
        // concurrency bound (build_provider's), never the whole round.
        prompt_window: DEFAULT_PROMPT_WINDOW
            .max(config.llm.outer_concurrency() + PROMPT_WINDOW_HEADROOM),
        tunables: config.naming.tunables(),
        // Set by the caller from the toolchain's marker offer.
        module_naming: None,
    }
}

/// What the prior's split ledger says about its modules: the library
/// placement by module content key (names mode — only when the unpack
/// claimed regions, the era's placement plan being its one reader) and the
/// app modules' init names by content (the module step's identity carry).
/// A ledger of another hash era carries nothing.
fn prior_module_carry(
    regions: &[humanify_ag_core::naming::module_names::ClaimedRegion],
    ledger: Option<&crate::prior_tree::PriorLedger>,
    renderer: &mut dyn ProgressRenderer,
) -> humanify_ag_core::naming::module_names::PriorModuleCarry {
    use humanify_ag_core::naming::module_names::{
        PriorModuleCarry, init_identity, prior_library_packages,
    };
    let Some(ledger) = ledger.map(|l| &l.ledger) else {
        return PriorModuleCarry::default();
    };
    let mut carry = PriorModuleCarry {
        inits: init_identity::prior_module_inits(ledger),
        statement_files: init_identity::prior_statement_files(ledger),
        declared: init_identity::prior_declared_names(ledger),
        ..PriorModuleCarry::default()
    };
    if !regions.is_empty() {
        carry.library = prior_library_packages(ledger);
        renderer.message(&format!(
            "Library placement: {} prior vendor module(s) carry their package by content",
            carry.library.len()
        ));
    }
    carry
}

/// The modules the prior's run cut its input into, when it recorded them
/// (a single-file input records none).
fn prior_input_modules(
    config: &Config,
) -> Result<Option<humanify_ag_core::unpack::chunk_link::InputModules>, Crash> {
    use humanify_ag_core::unpack::chunk_link::INPUT_MODULES_PATH;
    let Some(prior) = config.matching.prior_version.as_deref() else {
        return Ok(None);
    };
    let path = humanify_ag_core::place::layout::split_tree_root_of(Path::new(prior))
        .join(INPUT_MODULES_PATH);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Crash(format!("cannot read {}: {e}", path.display()))),
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|e| Crash(format!("cannot read {}: {e}", path.display())))
}

/// The whole prior, read once
/// (`crate::prior_tree`): an empty prior is an error, not a silent
/// zero-transfer run.
fn load_prior_inputs(
    config: &Config,
    renderer: &mut dyn ProgressRenderer,
) -> Result<crate::prior_tree::PriorInputs, Crash> {
    let prior_file = config.matching.prior_version.as_deref();
    let inputs = crate::prior_tree::load_prior(prior_file.map(Path::new)).map_err(Crash::of)?;
    if let (Some(path), Some(tree)) = (prior_file, &inputs.tree) {
        if humanify_ag_model::js::trim(&tree.code).is_empty() {
            return Err(Crash(format!("--prior-version file is empty: {path}")));
        }
        renderer.message(&format!("Prior version: loaded from {path}"));
    }
    Ok(inputs)
}

#[cfg(test)]
#[path = "unified_test.rs"]
mod unified_test;
