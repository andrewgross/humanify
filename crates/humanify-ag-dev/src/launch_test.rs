use super::*;

fn s(a: &[&str]) -> Vec<String> {
    a.iter().map(|x| x.to_string()).collect()
}

#[test]
fn settings_render_as_the_pipeline_config_text() {
    let text = render_config(&s(&[
        "llm.reasoning_effort=low",
        "llm.concurrency=472",
        "split.enabled=true",
        "diagnostics.log_file=/r/2.1.85-rebase.log",
        "library.index=/work/library-index/cb64",
        "library.lookup.agreement=false",
        "naming.lane_threshold=30",
        "naming.batch_size=10",
        "x.list=[\"a\",\"b\"]",
        "x.quoted=\"q\"",
    ]))
    .unwrap();
    assert_eq!(
        text,
        "[llm]\nreasoning_effort = \"low\"\nconcurrency = 472\n[split]\nenabled = true\n\
         [diagnostics]\nlog_file = \"/r/2.1.85-rebase.log\"\n[library]\n\
         index = \"/work/library-index/cb64\"\n[library.lookup]\nagreement = false\n\
         [naming]\nlane_threshold = 30\nbatch_size = 10\n\
         [x]\nlist = [\"a\", \"b\"]\nquoted = \"q\"\n"
    );
}

#[test]
fn a_key_set_twice_or_a_malformed_entry_is_refused() {
    let e = render_config(&s(&["llm.concurrency=1", "llm.concurrency=2"])).unwrap_err();
    assert!(e.contains("set twice"), "{e}");
    assert!(render_config(&s(&["nodot=1"])).is_err());
    assert!(render_config(&s(&["Upper.key=1"])).is_err());
    assert!(render_config(&s(&["novalue"])).is_err());
}

#[test]
fn a_launch_argv_keeps_the_golden_order() {
    let a = HumanifyArgs {
        input: "in.js",
        config: "c.toml",
        endpoint: "http://e/v1",
        model: "m",
        out: "o",
        prior: Some("p.js"),
        verbose: true,
    };
    assert_eq!(
        a.argv().join(" "),
        "in.js --config c.toml --endpoint http://e/v1 --model m -o o --prior-version p.js -vv"
    );
}

#[test]
fn library_settings_are_the_index_the_own_packages_then_the_run_s_sets() {
    let own = s(&["@acme/cli", "@acme/sdk"]);
    let sets = s(&[
        "naming.batch_size=10",
        "library.own_packages=@acme/cli,@acme/sdk",
    ]);
    assert_eq!(
        library_settings(Some("/ix"), &own, &sets),
        s(&[
            "library.index=/ix",
            "library.own_packages=[\"@acme/cli\",\"@acme/sdk\"]",
            "naming.batch_size=10",
        ])
    );
    assert_eq!(
        render_config(&library_settings(Some("/ix"), &own, &[])).unwrap(),
        "[library]\nindex = \"/ix\"\nown_packages = [\"@acme/cli\", \"@acme/sdk\"]\n"
    );
    assert_eq!(
        library_settings(
            None,
            &[],
            &s(&["library.matching=off", "library.own_packages="])
        ),
        s(&["library.matching=off"])
    );
}
