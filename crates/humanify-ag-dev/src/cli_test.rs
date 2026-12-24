use super::*;

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn every_verb_declares_usage_proves_and_cannot_prove() {
    for v in VERBS {
        let n = name(v);
        assert!(
            v.usage.starts_with(&n),
            "{n}: the usage starts with the verb"
        );
        assert!(!v.proves.trim().is_empty(), "{n}: no proves");
        assert!(!v.cannot_prove.trim().is_empty(), "{n}: no cannotProve");
    }
}

#[test]
fn every_declared_setting_is_a_harness_key_or_section() {
    for v in VERBS {
        for s in v.settings {
            let known = settings::keys::HARNESS_KEYS
                .iter()
                .any(|k| k.dotted() == *s || k.section == *s);
            assert!(known, "{}: {s} is not a harness key or section", name(v));
        }
    }
}

#[test]
fn no_arguments_prints_the_table() {
    let (code, out, _) = dispatch(&[]);
    assert_eq!(code, 0);
    assert!(
        out.contains("eval neutrality") && out.contains("cannot prove:"),
        "{out}"
    );
}

#[test]
fn an_unknown_verb_fails_with_the_table() {
    let (code, _, err) = dispatch(&args(&["eval", "scroe"]));
    assert_eq!(code, 2);
    assert!(err.starts_with("unknown verb: eval scroe"), "{err}");
}

#[test]
fn an_implemented_verb_refuses_an_unknown_flag_before_running() {
    let (code, _, err) = dispatch(&args(&["build-bin", "--workdr", "x"]));
    assert_eq!(code, 2);
    assert!(err.contains("did you mean --workdir"), "{err}");
    let (code, _, err) = dispatch(&args(&["build-bin", "--pairs", "x"]));
    assert_eq!(code, 2);
    assert!(err.contains("not a setting of `build-bin`"), "{err}");
}

#[test]
fn a_verbs_help_is_its_usage() {
    let (code, out, _) = dispatch(&args(&["library", "score", "--help"]));
    assert_eq!(code, 0);
    assert!(
        out.starts_with("usage: humanify-ag-dev library score <label>"),
        "{out}"
    );
}

/// No host-wide lock: the coordinating agent decides what runs
/// together, from each verb's declared footprint. Every verb that runs the
/// pipeline, an LLM, a build or an index/corpus build declares one in full
/// (memory, LLM, time, what it writes), and `cargo dev` prints it.
#[test]
fn every_heavy_verb_declares_its_footprint() {
    let heavy = [
        "check",
        "eval score",
        "eval neutrality",
        "eval walk",
        "eval vendor-precision",
        "run stub",
        "replay save",
        "replay run",
        "replay prove",
        "library score",
        "library npm",
        "library corpus",
        "index build",
        "boot-gate",
        "build-bin",
        "e2e",
    ];
    for v in VERBS {
        let n = name(v);
        let f = &v.footprint;
        assert_eq!(
            *f != LIGHT,
            heavy.contains(&n.as_str()),
            "{n}: footprint = {f:?}"
        );
        for (field, value) in [
            ("memory", f.memory),
            ("llm", f.llm),
            ("time", f.time),
            ("writes", f.writes),
        ] {
            assert!(!value.trim().is_empty(), "{n}: footprint {field} is empty");
        }
    }
    let t = table();
    assert!(t.contains("footprint:"), "the table prints each footprint");
    assert!(
        t.contains("30.8 GB"),
        "eval score's footprint carries the measured peak (exp207: five lanes' summed RSS)"
    );
}
