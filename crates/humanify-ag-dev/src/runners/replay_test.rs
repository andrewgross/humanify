//! The replay verbs over a stand-in binary that writes one file, whose
//! text says whether it was entered at a saved state.
// io: test code writes scratch files; it is not the pipeline
#![allow(clippy::disallowed_methods)]

use std::path::PathBuf;

use super::leg::LabelBin;
use super::replay::{Saved, prove, run, save, switches_off};
use super::score::Naming;
use crate::difflabel::Scope;
use crate::runners::recording_test::{Rec, write_exec};

/// A binary that saves a state when told to and writes `src/a.js`: `full`
/// after a full run, `replayed` after one entered at a state.
fn binary(rec: &Rec, name: &str, full: &str, replayed: &str, code: u8) -> PathBuf {
    let bin = rec.root.join(name);
    write_exec(
        &bin,
        &format!(
            "#!/usr/bin/env bash\nprev=\"\"; for a in \"$@\"; do\n\
             [[ \"$prev\" == -o ]] && out=\"$a\"; [[ \"$prev\" == --config ]] && cfg=\"$a\"; prev=\"$a\"; done\n\
             mkdir -p \"$out/src\"\n\
             state=$(sed -n 's/^save_state = \"\\(.*\\)\"$/\\1/p' \"$cfg\")\n\
             [[ -n \"$state\" ]] && echo state > \"$state\"\n\
             if grep -q '^from_state' \"$cfg\"; then echo '{replayed}'; else echo '{full}'; fi > \"$out/src/a.js\"\n\
             exit {code}\n"
        ),
    );
    bin
}

fn saved(rec: &Rec) -> Saved {
    let bundle = rec.root.join("in.js");
    std::fs::write(&bundle, "a\n").unwrap();
    let naming = Naming {
        mode: "off".to_string(),
        index: None,
        own_packages: Vec::new(),
    };
    let bin = LabelBin {
        path: "bin".to_string(),
        sha256: "0123456789abcdef".to_string(),
        commit: String::new(),
        dirty: true,
        built: false,
    };
    Saved::of((bundle, None), &naming, &bin)
}

#[test]
fn a_replay_is_proven_only_when_every_byte_is_the_full_runs() {
    let rec = Rec::new("replay-prove");
    let ctx = rec.ctx(&rec.root);
    let (dir, out) = (rec.root.join("saved"), rec.root.join("proof"));
    let same = binary(&rec, "same", "x", "x", 0);
    save(&ctx, &same, &dir, &saved(&rec)).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("state.json")).unwrap(),
        "state\n"
    );
    prove(&ctx, (&same, &dir, &out), &[]).unwrap();
    let said = ctx.transcript();
    assert!(said.contains("PROVEN: the replay's 1 files"), "{said}");
    assert!(
        said.contains("binary 0123456789ab of an unknown commit"),
        "{said}"
    );
    let other = binary(&rec, "other", "x", "y", 0);
    let refused = prove(&ctx, (&other, &dir, &out), &[]).unwrap_err();
    assert!(refused.contains("1 file(s) differ"), "{refused}");
    assert!(refused.contains("a.js"), "{refused}");
}

/// A save whose run failed leaves no saved run, an older one included.
#[test]
fn a_failed_save_leaves_nothing_to_replay() {
    let rec = Rec::new("replay-failed");
    let ctx = rec.ctx(&rec.root);
    let dir = rec.root.join("saved");
    let good = binary(&rec, "good", "x", "x", 0);
    save(&ctx, &good, &dir, &saved(&rec)).unwrap();
    let bad = binary(&rec, "bad", "x", "x", 1);
    let failed = save(&ctx, &bad, &dir, &saved(&rec)).unwrap_err();
    assert!(failed.contains("exit code 1"), "{failed}");
    let refused = run(
        &ctx,
        (&good, &dir, &rec.root.join("out")),
        &[],
        Scope::WHOLE,
    )
    .unwrap_err();
    assert!(refused.contains("record.json"), "{refused}");
}

/// The stand-in tree has no layout record: a replay that ran is still
/// refused by the check after it.
#[test]
fn a_replayed_tree_the_layout_check_refuses_is_an_error() {
    let rec = Rec::new("replay-check");
    let ctx = rec.ctx(&rec.root);
    let dir = rec.root.join("saved");
    let bin = binary(&rec, "bin", "x", "x", 0);
    save(&ctx, &bin, &dir, &saved(&rec)).unwrap();
    assert!(run(&ctx, (&bin, &dir, &rec.root.join("out")), &[], Scope::WHOLE).is_err());
    let said = ctx.transcript();
    assert!(said.contains("NOT run, so not tested"), "{said}");
    assert!(said.contains("replay: "), "{said}");
}

#[test]
fn a_replay_takes_switches_and_no_other_setting() {
    let sets = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let off = switches_off(&sets(&["switches.disable=a, b", "switches.disable=c"]));
    assert_eq!(off.unwrap(), ["a", "b", "c"]);
    let refused = switches_off(&sets(&["naming.batch_size=3"])).unwrap_err();
    assert!(refused.contains("only switches.disable"), "{refused}");
}
