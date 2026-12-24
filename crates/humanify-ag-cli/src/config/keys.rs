//! THE key registry: every setting the run reads, declared once — section,
//! name, type and range, compiled-in default, meaning, and its
//! command-line flag: EVERY key is a flag and every flag but `--config`
//! is a key, both generated from this table (`Key::flag_name`;
//! `crate::surface` builds the clap command from it). `Config::build` reads every value through
//! it; `humanify.example.toml` and `--help` are rendered from it.

use humanify_ag_core::naming::waves::batch::WaveTunables;
use humanify_ag_model::detection::{SELECTABLE_BUNDLERS, SELECTABLE_MINIFIERS};
use humanify_ag_model::llm::DEFAULT_LLM_TIMEOUT_MS;

use super::file::{Key, Kind, Val};
use super::{
    DEFAULT_CONCURRENCY, DEFAULT_CONTEXT_TOKENS, DEFAULT_ENDPOINT, DEFAULT_MODEL,
    DEFAULT_MODULE_CONCURRENCY, DEFAULT_OUTPUT_DIR, default_retries,
};
use crate::pipeline_config::enum_name;
use crate::registry::Registry;
use humanify_ag_core::libindex::lookup::LookupRules;

const ANY: u64 = u64::MAX;
/// The ceiling of a setting held as a u32.
const U32: u64 = u32::MAX as u64;

fn none() -> Option<Val> {
    None
}
fn off() -> Option<Val> {
    Some(Val::Bool(false))
}
fn on() -> Option<Val> {
    Some(Val::Bool(true))
}
fn empty_list() -> Option<Val> {
    Some(Val::List(Vec::new()))
}
fn text(s: &str) -> Option<Val> {
    Some(Val::Text(s.to_string()))
}
fn int(n: u64) -> Option<Val> {
    Some(Val::Int(n))
}

fn tunables() -> WaveTunables {
    WaveTunables::default()
}

fn efforts() -> Vec<String> {
    ["low", "medium", "high"].map(String::from).to_vec()
}
fn bundlers() -> Vec<String> {
    SELECTABLE_BUNDLERS.iter().map(|b| enum_name(*b)).collect()
}
fn library_modes() -> Vec<String> {
    ["off", "report", "names"].map(String::from).to_vec()
}
fn unnamed_modes() -> Vec<String> {
    ["leave", "model"].map(String::from).to_vec()
}
fn minifiers() -> Vec<String> {
    SELECTABLE_MINIFIERS.iter().map(|m| enum_name(*m)).collect()
}

/// A path (or other named value) with no default.
const fn unset_text(
    section: &'static str,
    name: &'static str,
    unset: &'static str,
    doc: &'static str,
) -> Key {
    Key {
        section,
        name,
        kind: Kind::Text,
        flag: None,
        default: none,
        unset,
        doc,
    }
}

/// The single-letter aliases of the commonest flags.
pub const SHORT_FLAGS: &[(&str, char)] = &[
    ("io.output_dir", 'o'),
    ("llm.model", 'm'),
    ("diagnostics.verbosity", 'v'),
];

/// The one COUNTED flag: `-v` / `-vv` (or `--verbose` repeated) counts up
/// to the key's maximum; every other integer flag takes a value.
pub const COUNTED_FLAG: &str = "diagnostics.verbosity";

/// Each section's `--help` heading (the TOML table is shown beside it).
pub const SECTION_TITLES: &[(&str, &str)] = &[
    ("io", "Output"),
    ("llm", "LLM"),
    ("matching", "Cross-version matching"),
    ("naming", "Naming"),
    ("library", "Library matching"),
    ("library.lookup", "Library lookup tuning"),
    ("unpack", "Unpack"),
    ("split", "Split"),
    ("switches", "Switches"),
    ("diagnostics", "Diagnostics"),
    ("perf", "Performance"),
];

/// Sections `-h` leaves out (`--help` lists them): the library engine's
/// tuning knobs, measured settings few runs touch.
pub fn tuning_section(section: &str) -> bool {
    section.starts_with("library.lookup")
}

/// The pipeline's registry: its keys and its command-line rules (the
/// generic machinery is `crate::registry`; the harness has its own table).
pub static PIPELINE: Registry = Registry {
    keys: KEYS,
    short_flags: SHORT_FLAGS,
    counted_flag: Some(COUNTED_FLAG),
    repeatable: &[],
    section_titles: SECTION_TITLES,
    short_help_hides: tuning_section,
    value_names: &[
        ("library.index", "dir|id"),
        ("matching.prior_version", "folder|file"),
        ("llm.model", "model"),
        ("diagnostics.dump_artifacts", "dir"),
    ],
};

/// Every setting, in the order the example file lists them.
pub static KEYS: &[Key] = &[
    // [io]
    Key {
        section: "io",
        name: "output_dir",
        kind: Kind::Text,
        flag: Some("--output-dir"),
        default: || text(DEFAULT_OUTPUT_DIR),
        unset: "",
        doc: "Output directory.",
    },
    // [llm]
    Key {
        section: "llm",
        name: "endpoint",
        kind: Kind::Url,
        flag: Some("--endpoint"),
        default: || text(DEFAULT_ENDPOINT),
        unset: "",
        doc: "OpenAI-compatible API endpoint. The API key is read from HUMANIFY_API_KEY in \
              the environment, never from a flag or this file.",
    },
    Key {
        section: "llm",
        name: "model",
        kind: Kind::Text,
        flag: Some("--model"),
        default: || text(DEFAULT_MODEL),
        unset: "",
        doc: "Model identifier.",
    },
    Key {
        section: "llm",
        name: "timeout_ms",
        kind: Kind::Int { min: 1, max: ANY },
        flag: None,
        default: || int(DEFAULT_LLM_TIMEOUT_MS),
        unset: "",
        doc: "LLM request timeout, milliseconds.",
    },
    Key {
        section: "llm",
        name: "retries",
        kind: Kind::Int { min: 0, max: U32 },
        flag: None,
        default: || int(u64::from(default_retries())),
        unset: "",
        doc: "Retry attempts for a failed API call.",
    },
    Key {
        section: "llm",
        name: "concurrency",
        kind: Kind::Int { min: 1, max: U32 },
        flag: None,
        default: || int(u64::from(DEFAULT_CONCURRENCY)),
        unset: "",
        doc: "Max concurrent function-lane LLM requests (the in-flight cap is this plus \
              module_concurrency).",
    },
    Key {
        section: "llm",
        name: "module_concurrency",
        kind: Kind::Int { min: 1, max: U32 },
        flag: None,
        default: || int(u64::from(DEFAULT_MODULE_CONCURRENCY)),
        unset: "",
        doc: "Max concurrent module-lane LLM requests.",
    },
    Key {
        section: "llm",
        name: "max_tokens",
        kind: Kind::Int { min: 1, max: ANY },
        flag: None,
        default: none,
        unset: "requests carry 6000, and the LLM cache key records \"unset\" — a different \
                key from an explicit 6000",
        doc: "Per-request completion token budget.",
    },
    Key {
        section: "llm",
        name: "context_tokens",
        kind: Kind::Int { min: 1, max: ANY },
        flag: None,
        default: || int(DEFAULT_CONTEXT_TOKENS),
        unset: "",
        doc: "Model context window, tokens; sizes the batched split-naming prompts.",
    },
    Key {
        section: "llm",
        name: "reasoning_effort",
        kind: Kind::Choice(efforts),
        flag: None,
        default: none,
        unset: "the server's default; only set it for reasoning models",
        doc: "Reasoning effort: low, medium or high ('low' is ~8x faster on gpt-oss).",
    },
    unset_text(
        "llm",
        "cache_dir",
        "no cache: every prompt is live",
        "Cache LLM responses on disk, keyed by request content (iteration only, never a \
         gate run).",
    ),
    // [matching]
    Key {
        section: "matching",
        name: "prior_version",
        kind: Kind::Text,
        flag: Some("--prior-version"),
        default: none,
        unset: "a fresh run, nothing to reuse",
        doc: "The prior release's humanify output folder (or the humanified file in it, \
              .humanify/humanified.js), for cross-version rename reuse.",
    },
    Key {
        section: "matching",
        name: "reconcile_prior_diff",
        kind: Kind::Bool,
        flag: None,
        default: on,
        unset: "",
        doc: "With a prior: snap rename-noise diff hunks back to the prior's names.",
    },
    // [naming]
    Key {
        section: "naming",
        name: "batch_size",
        kind: Kind::Int { min: 1, max: ANY },
        flag: None,
        default: || int(tunables().batch_size as u64),
        unset: "",
        doc: "Identifiers per LLM batch.",
    },
    Key {
        section: "naming",
        name: "max_retries",
        kind: Kind::Int { min: 1, max: U32 },
        flag: None,
        default: || int(u64::from(tunables().max_retries)),
        unset: "",
        doc: "Per-identifier LLM call limit, initial + retries.",
    },
    Key {
        section: "naming",
        name: "rename_retries",
        kind: Kind::Int { min: 0, max: ANY },
        flag: None,
        default: || int(tunables().reask_limit as u64),
        unset: "",
        doc: "Name-conflict re-asks per rejected suggestion, each disclosing every failed \
              one.",
    },
    Key {
        section: "naming",
        name: "max_free_retries",
        kind: Kind::Int { min: 0, max: U32 },
        flag: None,
        default: || tunables().max_free_retries.map(|n| Val::Int(u64::from(n))),
        unset: "the processor's own rule (100)",
        doc: "Cross-lane collision retry limit.",
    },
    Key {
        section: "naming",
        name: "lane_threshold",
        kind: Kind::Int { min: 0, max: ANY },
        flag: None,
        default: || int(tunables().lane_threshold as u64),
        unset: "",
        doc: "Min bindings to enable parallel lanes.",
    },
    Key {
        section: "naming",
        name: "code_window_lines",
        kind: Kind::Int { min: 1, max: ANY },
        flag: None,
        default: || int(tunables().code_window_lines as u64),
        unset: "",
        doc: "Most lines of a function the naming prompt shows (longer functions are \
              windowed around the names asked); lower it for a model with a small context \
              window.",
    },
    Key {
        section: "naming",
        name: "naming_floor",
        kind: Kind::Bool,
        flag: None,
        default: on,
        unset: "",
        doc: "The deterministic naming floor (closes minted-token gaps).",
    },
    Key {
        section: "naming",
        name: "naming_floor_sweep",
        kind: Kind::Bool,
        flag: None,
        default: on,
        unset: "",
        doc: "The LLM sweep of minted survivors (needs naming_floor).",
    },
    // [library] (config sweep step 6, docs/library-matching-config.md §2)
    Key {
        section: "library",
        name: "matching",
        kind: Kind::Choice(library_modes),
        flag: Some("--library-matching"),
        default: || text("names"),
        unset: "",
        doc: "What library matching does: \"names\" (the default since exp171: code the \
              library index recognises is placed under vendor/<package>/ and its original \
              identifier names are restored; with no --library-index the run uses an index \
              it finds in index_store_dir for the bundle's kind — its packing tool, read off \
              detection — and, finding none, prints one line and skips library name \
              matching (see index_from_bundle)), \"report\" (the index lookup + graph \
              discovery written to .humanify/library-report.json; output bytes as \"off\") or \
              \"off\" (path/banner detection only — the opt-out: no index is read, searched \
              for or built).",
    },
    Key {
        section: "library",
        name: "index",
        kind: Kind::Text,
        flag: Some("--library-index"),
        default: none,
        unset: "no index: names/report use one found in index_store_dir for the bundle's \
                kind (or build one with index_from_bundle), else skip library name matching \
                with one line; refused with \"off\"",
        doc: "The library fingerprint index: its directory, or its id (resolved under \
              index_store). One that has no slice for the bundle's kind fails a names run \
              loudly (it was named, so a mismatch is a mistake, never a skip).",
    },
    Key {
        section: "library",
        name: "index_store",
        kind: Kind::Text,
        // The derived --library-index-store is index_store_dir's flag.
        flag: Some("--library-index-id-store"),
        default: none,
        unset: "an index id cannot be resolved: pass the index directory",
        doc: "Where index ids live (<index_store>/<id>/manifest.json).",
    },
    // The run's index cache and the run-time build.
    Key {
        section: "library",
        name: "index_store_dir",
        kind: Kind::Text,
        flag: Some("--library-index-store"),
        default: || text(".humanify/library-index"),
        unset: "",
        doc: "The run's library-index store, resolved against the WORKING directory (exp174; \
              an absolute path is used as given): every merged index as <id>/ (the sha256 of \
              its manifest.json) — the indexes a run with no --library-index searches — plus, \
              when index_from_bundle builds, the shard store/ (reused across builds), the \
              packument snapshot registry/, the pinned bundler tools tools/ and each built \
              index's build.json sidecar. Nothing outside it is ever autoloaded.",
    },
    Key {
        section: "library",
        name: "index_from_bundle",
        kind: Kind::Bool,
        flag: Some("--library-index-from-bundle"),
        default: off,
        unset: "",
        doc: "Build the library index AT RUN TIME from the npm packages the bundle itself \
              reveals (its library banner comments and inlined package.json files) when \
              index_store_dir holds none for the bundle's kind (exp154/exp171; opt-in since \
              exp174): each package is installed from the npm registry (install scripts \
              skipped) and bundled with the recipe the bundle needs — Bun, esbuild, webpack or \
              rollup, by the pinned tool fetched into index_store_dir's tools/ (exp181) — \
              after a notice with the estimated disk and time. A bundle of a kind no index \
              recipe exists for yet (browserify, parcel, unrecognised), or one that reveals no \
              package, skips library name matching with one line. Without it, names/report with no \
              --library-index use an index FOUND in index_store_dir for the bundle's kind, \
              and skip library name matching with one line when there is none (exp175).",
    },
    Key {
        section: "library",
        name: "index_build_max_packages",
        kind: Kind::Int { min: 1, max: U32 },
        flag: None,
        default: || int(300),
        unset: "",
        doc: "The safety cap on the packages a run-time index build may plan from the \
              bundle's own evidence: over it the run refuses instead of indexing.",
    },
    Key {
        section: "library",
        name: "unnamed",
        kind: Kind::Choice(unnamed_modes),
        flag: None,
        default: || text("leave"),
        unset: "",
        doc: "Library code with no index name: \"leave\" (library files not model-named, \
              library functions in mixed files frozen with the <library>_<name> prefix) or \
              \"model\" (the model names everything).",
    },
    Key {
        section: "library",
        name: "report_units",
        kind: Kind::Bool,
        flag: None,
        default: off,
        unset: "",
        doc: "List every claimed, vetoed, library-class and queued unit in the report \
              (default: totals and packages).",
    },
    Key {
        section: "library",
        name: "own_packages",
        kind: Kind::List(None),
        flag: None,
        default: empty_list,
        unset: "",
        doc: "Packages of the library index that ship this app's own code (an SDK that \
              bundles the app, the app's own published package). Code they match stays \
              app code: it is not claimed, not named from the index and not moved to \
              vendor/. The entry rule finds the own package of a bundle whose entry is \
              one wrapped module; any other bundle has to be told.",
    },
    // [library.lookup]: the one rule a run may choose (the rest of
    // libindex::lookup::LookupRules is the shipped recommendation).
    Key {
        section: "library.lookup",
        name: "agreement",
        kind: Kind::Bool,
        flag: None,
        default: || Some(Val::Bool(LookupRules::recommended().agreement)),
        unset: "",
        doc: "Require the literal rule to agree (same package family); false = the \
              structural rule.",
    },
    // [unpack]
    Key {
        section: "unpack",
        name: "bundler",
        kind: Kind::Choice(bundlers),
        flag: Some("--bundler"),
        default: none,
        unset: "detected",
        doc: "Force the bundler verdict.",
    },
    Key {
        section: "unpack",
        name: "minifier",
        kind: Kind::Choice(minifiers),
        flag: Some("--minifier"),
        default: none,
        unset: "detected",
        doc: "Force the minifier verdict.",
    },
    // [split]
    Key {
        section: "split",
        name: "enabled",
        kind: Kind::Bool,
        flag: Some("--split"),
        // On by default: a plain run writes the tree.
        default: on,
        unset: "",
        doc: "Split the output into a multi-file tree (src/ + vendor/ + run scaffold); off \
              writes one humanified file.",
    },
    Key {
        section: "split",
        name: "pure",
        kind: Kind::Bool,
        flag: None,
        default: off,
        unset: "",
        doc: "Emit the byte-exact review tree instead of the runnable module graph (needs \
              enabled).",
    },
    unset_text(
        "split",
        "save_state",
        "not written",
        "Save what the split starts from (the state after the naming) to this file, for \
         from_state.",
    ),
    unset_text(
        "split",
        "from_state",
        "the whole pipeline runs",
        "Start at the split from a state save_state wrote, to test placement, emission and \
         finish changes. The stages before it do not run; a state of another input, prior, \
         setting or version of their code is refused.",
    ),
    // [switches]
    Key {
        section: "switches",
        name: "disable",
        kind: Kind::List(None),
        flag: None,
        default: empty_list,
        unset: "",
        doc: "Ablation: pass switches to turn OFF (unknown names are refused, listing the \
              valid set).",
    },
    Key {
        section: "switches",
        name: "probe",
        kind: Kind::List(None),
        flag: None,
        default: empty_list,
        unset: "",
        doc: "Instrumentation probes to turn ON.",
    },
    // [diagnostics]
    Key {
        section: "diagnostics",
        name: "verbosity",
        kind: Kind::Int { min: 0, max: 2 },
        flag: Some("--verbose"),
        default: || int(0),
        unset: "",
        doc: "0, 1 (info) or 2 (debug); the flag counts: -v is 1, -vv is 2.",
    },
    unset_text(
        "diagnostics",
        "log_file",
        "no log file",
        "Write debug logs to this file (implies verbosity 2).",
    ),
    unset_text(
        "diagnostics",
        "diagnostics_file",
        "not written",
        "Write detailed rename diagnostics to this JSON file.",
    ),
    unset_text(
        "diagnostics",
        "stats_json",
        "not written",
        "Write the eval harness's match/rename breakdown (and this config) as JSON.",
    ),
    unset_text(
        "diagnostics",
        "dump_artifacts",
        "not written",
        "Write the span-keyed decision-record dump to this directory.",
    ),
    unset_text(
        "diagnostics",
        "dump_asks",
        "not written",
        "Write the reason-labelled ask log (one JSONL row per LLM ask) to this path.",
    ),
    // [perf]
    unset_text(
        "perf",
        "perf_trace",
        "not written",
        "Write a Chrome Trace Event performance trace to this JSON file.",
    ),
];
