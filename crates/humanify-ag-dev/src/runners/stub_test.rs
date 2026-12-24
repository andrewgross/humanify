//! `run stub`: the config's exact bytes, and the binary
//! is launched against the one stub with every ask answered.

use std::path::Path;

use super::stub::{Settings, State, config_text, run};
use crate::runners::recording_test::{Rec, write_exec};

#[test]
fn the_config_is_stub_run_mts_s() {
    let names = config_text(Path::new("/o"), &names_mode(&[]));
    assert_eq!(
        names,
        "[llm]\nretries = 0\n[split]\nenabled = true\n[diagnostics]\nlog_file = \"/o/run.log\"\ndiagnostics_file = \"/o/diag.json\"\nstats_json = \"/o/stats.json\"\n[library]\nmatching = \"names\"\nindex = \"/ix\"\n[library.lookup]\nagreement = false\n"
    );
    let off = config_text(Path::new("/o"), &Settings::default());
    assert!(!off.contains("[library]"));
}

fn names_mode(own_packages: &[String]) -> Settings<'_> {
    Settings {
        names_index: Some("/ix"),
        own_packages,
        ..Settings::default()
    }
}

#[test]
fn a_run_from_a_state_writes_no_report_of_the_naming() {
    let state = Path::new("/s/state.json");
    let off = ["emit-align".to_string(), "name-align".to_string()];
    let with = |state| Settings {
        state: Some(state),
        disable: &off,
        ..Settings::default()
    };
    let from = config_text(Path::new("/o"), &with(State::From(state)));
    assert_eq!(
        from,
        "[llm]\nretries = 0\n[split]\nenabled = true\nfrom_state = \"/s/state.json\"\n[diagnostics]\nlog_file = \"/o/run.log\"\n[switches]\ndisable = [\"emit-align\", \"name-align\"]\n"
    );
    let save = config_text(Path::new("/o"), &with(State::Save(state)));
    assert!(save.contains("save_state = \"/s/state.json\"\n"), "{save}");
    assert!(save.contains("stats_json = "), "{save}");
}

#[test]
fn the_app_s_own_packages_are_written_into_the_library_section() {
    let own = ["@acme/cli".to_string(), "@acme/sdk".to_string()];
    let names = config_text(Path::new("/o"), &names_mode(&own));
    assert!(
        names.contains(
            "[library]\nmatching = \"names\"\nindex = \"/ix\"\nown_packages = [\"@acme/cli\", \"@acme/sdk\"]\n[library.lookup]"
        ),
        "{names}"
    );
}

#[test]
fn the_binary_asks_the_stub_and_gets_every_name_renamed() {
    let rec = Rec::new("stub");
    // a "binary" that asks the endpoint it was handed once, like the pipeline
    let bin = rec.root.join("fake-bin");
    write_exec(
        &bin,
        "#!/usr/bin/env bash\nep=\"\"; prev=\"\"; for a in \"$@\"; do [[ \"$prev\" == --endpoint ]] && ep=\"$a\"; prev=\"$a\"; done\n\
         curl -s -X POST \"$ep/chat/completions\" -H 'content-type: application/json' \
         -d '{\"messages\":[{\"role\":\"user\",\"content\":\"Rename: a\"}]}' > \"$RECORDER_ROOT/answer\"\necho \"$HUMANIFY_API_KEY\" > \"$RECORDER_ROOT/key\"\nexit 0\n",
    );
    let bundle = rec.root.join("in.js");
    std::fs::write(&bundle, "a\n").unwrap();
    let ctx = rec.ctx(&rec.root);
    let out = rec.root.join("out");
    assert_eq!(
        run(&ctx, &bin, &bundle, &out, None, &names_mode(&[])).unwrap(),
        0
    );
    let config = std::fs::read_to_string(out.join("run.toml")).unwrap();
    assert!(config.contains("stats_json = "), "{config}");
    let answer = std::fs::read_to_string(rec.root.join("answer")).unwrap();
    assert!(answer.contains("\"chat.completion\""), "{answer}");
    assert_eq!(
        std::fs::read_to_string(rec.root.join("key"))
            .unwrap()
            .trim(),
        "exp166"
    );
}
