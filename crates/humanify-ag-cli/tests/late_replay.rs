//! A run saved after the naming and entered at the split again writes the
//! full run's tree, byte for byte: cold, with a previous tree, and with a
//! rule of the replayed stages changed.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use humanify_ag_testkit::ScratchDir as Scratch;
use humanify_ag_testkit::answers::renamed;
use humanify_ag_testkit::stub_server::StubServer;

fn fixture(name: &str) -> PathBuf {
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/e2e/fixtures");
    Path::new(fixtures).join(name)
}

/// One run of the pipeline into `out`; `settings`: TOML lines.
fn run(input: &Path, out: &Path, endpoint: &str, settings: &[String]) -> Output {
    let config = out.with_extension("toml");
    let mut toml = "llm.retries = 0\nlibrary.matching = \"off\"\n".to_string();
    toml.extend(settings.iter().map(|l| format!("{l}\n")));
    std::fs::write(&config, toml).unwrap();
    Command::new(env!("CARGO_BIN_EXE_humanify-ag"))
        .arg(input)
        .args(["--endpoint", endpoint, "--model", "stub"])
        .arg("--config")
        .arg(&config)
        .arg("-o")
        .arg(out)
        .env("HUMANIFY_API_KEY", "stub")
        .output()
        .unwrap()
}

fn ok(run: Output) {
    let err = String::from_utf8_lossy(&run.stderr).into_owned();
    assert!(run.status.success(), "{err}");
}

/// Every file of a tree with its bytes.
fn files(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_path_buf();
                out.push((rel, std::fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn assert_same_tree(a: &Path, b: &Path) {
    let (a, b) = (files(a), files(b));
    let names = |t: &[(PathBuf, Vec<u8>)]| t.iter().map(|f| f.0.clone()).collect::<Vec<_>>();
    assert_eq!(names(&a), names(&b));
    for (x, y) in a.iter().zip(&b) {
        assert!(x.1 == y.1, "{} differs", x.0.display());
    }
}

#[test]
fn a_replayed_split_writes_the_full_runs_tree() {
    let dir = Scratch::new("late-replay");
    let at = |name: &str| dir.path().join(name);
    let stub = StubServer::answering(renamed);
    let go = |input: &Path, out: &str, settings: &[String]| {
        run(input, &at(out), &stub.base_url, settings)
    };
    let (first, next) = (
        fixture("bun-chunk-parts/build/v1.0.0/build/index.js"),
        fixture("bun-chunk-parts/build/v1.1.0/build/index.js"),
    );
    let state = |key: &str, name: &str| format!("split.{key} = {:?}", at(name));

    // Cold.
    ok(go(&first, "cold", &[state("save_state", "cold.state")]));
    ok(go(
        &first,
        "cold-again",
        &[state("from_state", "cold.state")],
    ));
    assert_same_tree(&at("cold"), &at("cold-again"));

    // The next release on that tree.
    let prior = format!("matching.prior_version = {:?}", at("cold"));
    let save = [prior.clone(), state("save_state", "hop.state")];
    ok(go(&next, "hop", &save));
    let replay = [prior.clone(), state("from_state", "hop.state")];
    ok(go(&next, "hop-again", &replay));
    assert_same_tree(&at("hop"), &at("hop-again"));

    // A rule after the naming turned off: the state holds, and the replay
    // is the full run with that rule off, which is another tree.
    let off = "switches.disable = [\"emit-align\", \"post-split-reconcile\"]".to_string();
    ok(go(&next, "changed", &[prior.clone(), off.clone()]));
    ok(go(
        &next,
        "changed-again",
        &[replay.as_slice(), &[off]].concat(),
    ));
    assert_same_tree(&at("changed"), &at("changed-again"));
    assert!(files(&at("changed")) != files(&at("hop")));

    // Another input, and a run without the previous tree: refused, and
    // nothing is written.
    for (input, settings) in [(&first, &replay[..]), (&next, &replay[1..])] {
        let refused = go(input, "refused", settings);
        assert!(!refused.status.success());
        let said = String::from_utf8_lossy(&refused.stderr).into_owned();
        assert!(said.contains("is not this run's"), "{said}");
        assert!(!at("refused").exists());
    }
}
