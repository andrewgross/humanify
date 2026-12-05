//! Every command line the harness launches the pipeline with is accepted by
//! today's flags and configures a run. The launches are read live from the
//! harness's launch goldens (`dev/eval/goldens/`), so a new launch shape is
//! covered the day its golden is committed. The test sits in this crate
//! because it checks this crate's private parse surface, and a product
//! crate does not depend on the dev crate that records the goldens.

use serde_json::Value;

use crate::config::{API_KEY_VAR, Config, ConfigFile};
use crate::surface::{PipelineParse, parse_pipeline};

fn repo_file(rel: &str) -> String {
    let path = format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The eval's launch golden: its own format, read by [`golden_launches`].
const RUN_LAUNCH_GOLDEN: &str = "run-launch.golden.txt";

/// One launch: its argv and the TOML of the `--config` file it passed
/// (empty: none).
type Launch = (Vec<String>, String);

/// Every launch in a launch golden: each `humanify-ag NODE_OPTIONS=... ::
/// <argv>` line with the `humanify-config| <line>` lines after it (the
/// recorder prints the file it was given), and each run config's `args`
/// with its `configToml`.
fn golden_launches(text: &str) -> Vec<Launch> {
    let mut out: Vec<Launch> = Vec::new();
    let mut block: Option<String> = None;
    for line in text.lines() {
        if let Some(b) = block.as_mut() {
            b.push_str(line);
            b.push('\n');
            if line == "}" {
                let cfg: Value = serde_json::from_str(b).expect("a run config is JSON");
                let args = cfg["args"].as_array().expect("a run config has args");
                let argv = args
                    .iter()
                    .map(|a| a.as_str().unwrap().to_string())
                    .collect();
                let toml = cfg["configToml"].as_str().unwrap_or("").to_string();
                out.push((argv, toml));
                block = None;
            }
        } else if let Some(rest) = line.strip_prefix("humanify-config| ") {
            let last = out.last_mut().expect("a config line follows its launch");
            last.1.push_str(rest);
            last.1.push('\n');
        } else if line == "humanify-config|" {
            out.last_mut()
                .expect("a config line follows its launch")
                .1
                .push('\n');
        } else if line.starts_with("humanify ") {
            let (_, argv) = line.split_once(" :: ").expect("a launch line has ' :: '");
            out.push((
                argv.split_whitespace().map(str::to_string).collect(),
                String::new(),
            ));
        } else if line.starts_with("runcfg-") && line.ends_with(": {") {
            block = Some("{\n".to_string());
        }
    }
    out
}

fn words(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_string).collect()
}

/// The harness's launch goldens (`humanify-ag-dev`'s `paths::LAUNCH_GOLDENS`;
/// a product crate does not depend on the dev crate, so the path and the
/// small parser below are this test's own): one recorded launch per line,
/// `<program> [(in <dir>)] [ENV=v ...] :: <argv>`, each followed by the
/// `humanify-config| <line>` lines of the `--config` file it was given.
const LAUNCH_GOLDENS: &str = "dev/eval/goldens";

/// Every PIPELINE launch of THIS binary in one recorded golden: the program is
/// `.../humanify-ag` and the argv is a run (not `--help`, not a
/// subcommand: the first word is the input path). A baseline leg's older binary (`.../humanify`) answers to
/// its own commit's surface, not this one.
fn recorded_launches(text: &str) -> Vec<Launch> {
    let mut out: Vec<Launch> = Vec::new();
    let mut attach = false;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("humanify-config|") {
            if attach {
                let last = out.last_mut().expect("a config line follows its launch");
                last.1.push_str(rest.strip_prefix(' ').unwrap_or(rest));
                last.1.push('\n');
            }
            continue;
        }
        attach = false;
        let Some((head, argv)) = line.split_once(" :: ") else {
            continue;
        };
        let program = head.split_whitespace().next().unwrap_or("");
        let argv = words(argv);
        let first = argv.first().map(String::as_str).unwrap_or("");
        // A run's first word is its input PATH; a subcommand's is a bare
        // word (`detect`, `discover`, `index`, ...).
        let is_run = first.contains('/') && !first.starts_with('-');
        if program.ends_with("/humanify-ag") && is_run {
            out.push((argv, String::new()));
            attach = true;
        }
    }
    out
}

/// Every pipeline launch in every recorded launch golden, by golden file name.
fn recorded_corpus() -> Vec<(String, Launch)> {
    let dir = format!("{}/../../{LAUNCH_GOLDENS}", env!("CARGO_MANIFEST_DIR"));
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{dir}: {e}"))
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".golden.txt"))
        // the eval's golden has its own format and reader
        .filter(|n| n != RUN_LAUNCH_GOLDEN)
        .collect();
    names.sort();
    let mut out = Vec::new();
    for name in names {
        let text = repo_file(&format!("{LAUNCH_GOLDENS}/{name}"));
        out.extend(
            recorded_launches(&text)
                .into_iter()
                .map(|l| (name.clone(), l)),
        );
    }
    out
}

/// Builds the run's configuration from one launch, as the binary does.
fn configure((argv, toml): &Launch) -> Result<Config, String> {
    let file = match toml.is_empty() {
        true => None,
        false => Some(ConfigFile::parse("humanify.toml", toml).map_err(|e| format!("{e:?}"))?),
    };
    let env = |name: &str| (name == API_KEY_VAR).then(|| "key".to_string());
    match parse_pipeline(argv) {
        PipelineParse::Run { input, opts } => {
            Config::build(&input, &opts, file.as_ref(), env).map_err(|e| e.join("\n"))
        }
        PipelineParse::Exit { code, stderr, .. } => Err(format!("exit {code}: {stderr}")),
    }
}

#[test]
fn every_golden_launch_is_accepted_and_configures_a_run() {
    let eval = golden_launches(&repo_file(&format!("{LAUNCH_GOLDENS}/{RUN_LAUNCH_GOLDEN}")));
    assert!(eval.len() >= 12, "the eval golden shrank: {}", eval.len());
    let recorded = recorded_corpus();
    for family in ["e2e", "ask-trace", "neutrality-off", "neutrality-names"] {
        let golden = format!("{family}.golden.txt");
        assert!(
            recorded.iter().any(|(g, _)| *g == golden),
            "no recorded pipeline launch in {golden}"
        );
    }
    let recorded = recorded.into_iter().map(|(_, launch)| launch);
    for launch in eval.into_iter().chain(recorded) {
        if let Err(why) = configure(&launch) {
            panic!("{launch:?}\n{why}");
        }
    }
}
