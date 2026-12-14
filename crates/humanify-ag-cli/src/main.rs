//! The `humanify-ag` binary — the one product command.
//!
//! Three surfaces share the binary:
//! - the PIPELINE program (`humanify-ag <input> [options]`) — the surface the
//!   harness drives, declared for clap in `humanify_ag_cli::surface` (usage
//!   errors exit 1 there);
//! - the stage VERBS below (`detect`, `discover`, `format-check`) — one
//!   pipeline stage run on its own, for inspection and for the gate
//!   (`format-check` replays the committed formatter goldens,
//!   test/parity/format-goldens.json — the formatter's frozen spec). Parsed
//!   by clap too, as their own command. `argv[1]` naming a verb selects
//!   the verbs; anything else is the pipeline's (so an input file literally named like a verb must be
//!   passed as `./<name>`).
//! - the INDEX builder (`humanify-ag index build --spec …`,
//!   `humanify-ag index slim-cache …`): the offline library fingerprint
//!   index builder, `humanify_ag_index::cli` (it was the separate
//!   `humanify-index` binary; same flags, same output, one binary).
//!
//! A renamed or deleted verb flag is simply unknown to clap.

/// mimalloc, not glibc malloc: the parallel stages allocate from many
/// threads at once and glibc's arenas contend,
/// and the index builder's workers would otherwise keep the peak of every
/// large bundle they fingerprinted (allocator_test.rs).
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use clap::Parser;

#[derive(Parser)]
#[command(
    name = "humanify-ag",
    version,
    about = "Deobfuscate a minified JavaScript bundle into a readable, version-stable source tree"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(clap::Subcommand)]
enum Command {
    /// The offline library fingerprint index builder
    /// (docs/design/library-index.md): build an index from a spec, or slim
    /// a work dir's build maps. Not part of a deobfuscation run.
    Index {
        #[command(subcommand)]
        command: humanify_ag_index::cli::IndexCommand,
    },
    /// WPB.1's detection gate: the bundler/minifier verdict for one input,
    /// printed as the TS `JSON.stringify(detectBundle(code))` shape.
    Detect {
        /// The bundle to classify (read as UTF-8, invalid bytes replaced —
        /// the TS `readFileSync(path, "utf-8")`).
        input: String,
        /// Write a Chrome trace-event performance trace of the read +
        /// detection spans; the summary goes to stderr.
        #[arg(long)]
        perf_trace: Option<String>,
        /// Also print, on a second line, the toolchain the run would
        /// resolve from this verdict with no `--bundler`/`--minifier` flag:
        /// the stats file's `selection` and `toolchain` blocks (every
        /// plugin piece, its choice, and why).
        #[arg(long)]
        toolchain: bool,
        /// Also print, on its own line, the split method a fresh `--split`
        /// run would give this bundle — the module markers or the fresh
        /// grouping — the markers' coverage of the app code, and why
        /// (`{"splitMethod":…}`, the stats file's block). Parses the whole
        /// bundle.
        #[arg(long)]
        split_method: bool,
    },
    /// Library discovery on its own (exp096's library-matching score):
    /// detect → the unpack adapter (no namer, no prior, scratch dir) with
    /// discovery on → the `libraryDiscovery` report as JSON, every claimed
    /// unit listed. Report-only; no LLM path executes.
    Discover {
        /// The bundle (read as UTF-8, invalid bytes replaced).
        input: String,
        /// The library index directory (its slice is chosen by the
        /// detected bundler). An index that cannot be read fails the verb.
        #[arg(long)]
        library_index: Option<String>,
        /// A config file: its `[library]` keys tune the lookup and the
        /// discovery (`[library.lookup] agreement = false` is the
        /// structural rule; it was `--rule structural`). Default: the
        /// pipeline's compiled-in values.
        #[arg(long)]
        config: Option<String>,
        /// The pipeline's `--bundler` override (bun, esbuild, …); the
        /// detector's own verdict is recorded under `detected`.
        #[arg(long)]
        bundler: Option<String>,
        /// Also list every unit with its fingerprints (`unitRows`).
        #[arg(long)]
        unit_prints: bool,
        /// Also take the call-context census (`callContext`, exp153).
        #[arg(long)]
        call_context: bool,
        /// Also list every extracted module with the names-mode placement
        /// answer (`indexPath` / `indexLeave`) under `bundleOrder` (exp157).
        #[arg(long)]
        bundle_order: bool,
        /// Where the adapter unpacks (default: a scratch dir, removed).
        #[arg(long)]
        work_dir: Option<String>,
        /// Write the JSON here (default: stdout).
        #[arg(long)]
        out: Option<String>,
    },
    /// The formatter's golden check: every case of a goldens file (the
    /// committed test/parity/format-goldens.json — the formatter's frozen
    /// spec, captured from the TS beautifier — or a fuzz corpus of the same
    /// `{name, code, none, full}` shape) formatted both ways and compared
    /// with the recorded bytes / errors. Exit 1 on any difference; `--plant`
    /// proves the check can fail. The `rust:format-golden` gate stage.
    FormatCheck {
        goldens: String,
        /// Print at most this many differing cases.
        #[arg(long, default_value_t = 10)]
        show: usize,
        /// Plant a perturbation on the stage-6 legs (gate red runs):
        /// `drop:<visitor>` (a visitor's node type or plugin name),
        /// `requeue-reversed`, `rust-number-format`.
        #[arg(long)]
        plant: Option<String>,
    },
}

/// The stage verbs clap owns (every `Command` variant's kebab name).
fn is_stage_verb(arg: &str) -> bool {
    Cli::command()
        .get_subcommands()
        .any(|c| c.get_name() == arg)
}

fn main() {
    let argv = humanify_ag_cli::env::user_args();
    if !argv.first().is_some_and(|a| is_stage_verb(a)) {
        std::process::exit(humanify_ag_cli::pipeline_main(&argv));
    }
    let cli = Cli::parse();
    match cli.command {
        Some(Command::Index { command }) => {
            std::process::exit(humanify_ag_index::cli::run_index(command));
        }
        Some(Command::Detect {
            input,
            perf_trace,
            toolchain,
            split_method,
        }) => run_detect(&input, perf_trace.as_deref(), toolchain, split_method),
        Some(Command::Discover {
            input,
            library_index,
            config,
            bundler,
            unit_prints,
            call_context,
            bundle_order,
            work_dir,
            out,
        }) => {
            let library = match humanify_ag_cli::discover_verb::library_settings(config.as_deref())
            {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("ERROR: {e}");
                    std::process::exit(1);
                }
            };
            let args = humanify_ag_cli::discover_verb::DiscoverArgs {
                input: &input,
                library_index: library_index.as_deref(),
                library: &library,
                bundler: bundler.as_deref(),
                unit_prints,
                call_context,
                bundle_order,
                work_dir: work_dir.as_deref(),
            };
            if let Err(e) = humanify_ag_cli::discover_verb::run_discover(&args, out.as_deref()) {
                eprintln!("ERROR: {e}");
                std::process::exit(1);
            }
        }
        Some(Command::FormatCheck {
            goldens,
            show,
            plant,
        }) => format_check_verb(&goldens, show, plant.as_deref()),
        None => {
            // No subcommand: print help.
            Cli::command().print_help().expect("help should print");
        }
    }
}

/// `humanify-ag detect`: read the input as the pipeline does (lossy UTF-8,
/// BOM kept), classify, print one JSON line. With `--perf-trace`, the read
/// and the detection run inside spans (`file-io:read` {path, bytes} and
/// `detection` {bundler}). With `--toolchain`, a second line: the toolchain
/// resolved from the verdict (no flags), as the stats file records it.
fn run_detect(input: &str, profile: Option<&str>, toolchain: bool, split_method: bool) {
    use humanify_ag_core::profiling::{Profiler, format_profile_summary, to_trace_events};
    use humanify_ag_model::profiling::{Fields, trace_tid};

    let profiler = Profiler::new(profile.is_some());
    let read = profiler.start_span("file-io:read", "io", trace_tid::PIPELINE, None);
    let code = match humanify_ag_core::unpack::input::read_input(
        std::path::Path::new(input),
        &humanify_ag_cli::output_tree::Disk,
    ) {
        Ok(b) => b.text,
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
    };
    // `bytes` is the text's length in UTF-16 code units.
    read.end(Some(
        Fields::new()
            .with("path", input)
            .with("bytes", code.encode_utf16().count()),
    ));
    let span = profiler.pipeline_span("detection");
    let verdict = humanify_ag_core::detect::detect_bundle(&code);
    let bundler = serde_json::to_value(verdict.bundler.kind).expect("an enum serializes");
    span.end(Some(Fields::new().with("bundler", bundler)));
    println!(
        "{}",
        serde_json::to_string(&verdict).expect("a detection verdict serializes")
    );
    if toolchain {
        println!("{}", toolchain_line(&verdict));
    }
    if split_method {
        println!("{}", split_method_line(&code, &verdict));
    }
    if let Some(path) = profile {
        let report = profiler.finalize(Some(input));
        let trace =
            serde_json::to_string_pretty(&to_trace_events(&report)).expect("a trace serializes");
        if let Err(e) = std::fs::write(path, trace) {
            eprintln!("Error: cannot write {path}: {e}");
            std::process::exit(1);
        }
        eprintln!("{}", format_profile_summary(&report));
        eprintln!("Profile written to {path}");
    }
}

/// `detect --split-method`'s line: `{"splitMethod":…}` — the split
/// method a fresh `--split` run would give the bundle (no flags, no prior).
fn split_method_line(
    code: &str,
    verdict: &humanify_ag_model::detection::BundlerDetectionResult,
) -> String {
    use humanify_ag_core::place::method::split_method_of_input;

    let resolved = humanify_ag_core::toolchain::resolve_toolchain(verdict, None, None);
    let record = split_method_of_input(code, &resolved).record();
    serde_json::to_string(&serde_json::json!({ "splitMethod": record }))
        .expect("a record serializes")
}

/// `detect --toolchain`'s second line: `{"selection":…,"toolchain":[…]}`,
/// the two blocks a run's stats file carries, resolved with no flags.
fn toolchain_line(verdict: &humanify_ag_model::detection::BundlerDetectionResult) -> String {
    use humanify_ag_cli::pipeline_config::{pipeline_selection_record, toolchain_record};

    let resolved = humanify_ag_core::toolchain::resolve_toolchain(verdict, None, None);
    serde_json::to_string(&serde_json::json!({
        "selection": pipeline_selection_record(&resolved),
        "toolchain": toolchain_record(&resolved),
    }))
    .expect("a record serializes")
}

/// `humanify-ag format-check`: a goldens file against the formatter.
fn format_check_verb(path: &str, show: usize, plant: Option<&str>) {
    use humanify_ag_core::format::{FormatOptions, Plant, Plugins, format};
    let plant = match plant.map(Plant::parse) {
        None => None,
        Some(Ok(p)) => Some(p),
        Some(Err(e)) => {
            eprintln!("ERROR: {e}");
            std::process::exit(2);
        }
    };
    let rows: Vec<serde_json::Value> = match std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("ERROR: {path}: {e}");
            std::process::exit(2);
        }
    };
    let (mut same, mut differ) = (0usize, 0usize);
    for row in &rows {
        let name = row["name"].as_str().unwrap_or("?");
        let code = row["code"].as_str().unwrap_or("");
        for (leg, plugins) in [("none", Plugins::NONE), ("full", Plugins::STAGE6)] {
            let want = &row[leg];
            let plant = if plugins.is_empty() { None } else { plant };
            let opts = FormatOptions {
                plugins,
                plant,
                label_names: false,
            };
            let got = format(code, &opts);
            let ok = match (want.get("text").and_then(serde_json::Value::as_str), &got) {
                (Some(w), Ok(g)) => w == g,
                (None, Err(_)) => true,
                _ => false,
            };
            if ok {
                same += 1;
                continue;
            }
            differ += 1;
            if differ <= show {
                println!(
                    "== {name} [{leg}]\n-- code\n{code}\n-- ts\n{}\n-- rust\n{}",
                    want,
                    match got {
                        Ok(t) => t,
                        Err(e) => format!("ERROR {e}"),
                    }
                );
            }
        }
    }
    println!(
        "format-check: {} legs, identical {same}, differing {differ}",
        same + differ
    );
    if differ > 0 {
        std::process::exit(1);
    }
}

use clap::CommandFactory;

#[cfg(test)]
mod verb_parse_test {
    use super::{Cli, is_stage_verb};
    use clap::Parser;

    #[test]
    fn the_new_verb_spellings_parse() {
        assert!(
            Cli::try_parse_from(["humanify-ag", "detect", "in.js", "--perf-trace", "p"]).is_ok()
        );
    }

    /// The index builder is the `index` subcommand of the one
    /// binary (it was the separate `humanify-index`), its flags unchanged.
    #[test]
    fn the_index_builder_is_a_subcommand() {
        assert!(is_stage_verb("index"));
        let build = [
            "humanify-ag",
            "index",
            "build",
            "--spec",
            "s.toml",
            "--registry",
            "r",
            "--store",
            "st",
            "--work",
            "w",
            "--out",
            "o",
            "--jobs",
            "4",
            "--merge-jobs",
            "2",
            "--offline",
            "--merge-only",
            "--chunk",
            "0/2",
            "--dry-run",
        ];
        assert!(Cli::try_parse_from(build).is_ok());
        let slim = [
            "humanify-ag",
            "index",
            "slim-cache",
            "--work",
            "w",
            "--journal",
            "j",
        ];
        assert!(Cli::try_parse_from(slim).is_ok());
        // no flag of the old binary's was dropped, none added
        assert!(Cli::try_parse_from(["humanify-ag", "index", "build", "--spec", "s"]).is_err());
        assert!(
            Cli::try_parse_from(["humanify-ag", "index", "slim-cache", "--work", "w"]).is_err()
        );
    }

    /// `libdetect` is not a verb.
    #[test]
    fn libdetect_is_not_a_verb() {
        assert!(!is_stage_verb("libdetect"));
    }
}

#[cfg(test)]
#[path = "allocator_test.rs"]
mod allocator_test;
