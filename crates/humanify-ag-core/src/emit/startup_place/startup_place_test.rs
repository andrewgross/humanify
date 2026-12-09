use super::{Piece, PriorFile, PriorFunction, Startup, place, read_prior_startup, statement_key};
use crate::layout_record::Layout;

/// A previous file: each function as `(name, init, statements)`.
fn prior(functions: &[(&str, &str, &[&str])]) -> PriorFile {
    let mut file = PriorFile::default();
    for (name, init, statements) in functions {
        file.functions.push(PriorFunction {
            name: name.to_string(),
            init: init.to_string(),
            head: name == init,
        });
        let at = file.functions.len() - 1;
        for text in *statements {
            file.statements.push((at, text.to_string()));
        }
    }
    file
}

fn inits<'a>(list: &[(&'a str, &[&str])]) -> Vec<Startup<'a>> {
    list.iter()
        .map(|(name, statements)| Startup {
            name,
            statements: statements.iter().map(|s| s.to_string()).collect(),
        })
        .collect()
}

fn placed(now: &[(&str, &[&str])], before: &PriorFile) -> Option<Vec<Vec<Piece>>> {
    place(&inits(now), before, &|_| false)
}

/// Each place's pieces as `name[from..to]`, a part under its own name.
fn shown(now: &[(&str, &[&str])], before: &PriorFile) -> Vec<Vec<String>> {
    let pieces = placed(now, before).expect("a changed layout");
    let show = |p: &Piece| {
        let name = p.name.clone().unwrap_or_else(|| now[p.init].0.to_string());
        let next = p.next.as_ref().map_or(String::new(), |n| format!(">{n}"));
        format!("{name}[{}..{}]{next}", p.from, p.to)
    };
    pieces
        .iter()
        .map(|at| at.iter().map(show).collect())
        .collect()
}

#[test]
fn a_tree_with_the_same_startup_functions_is_left_alone() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "b = 2;"]),
        ("initC", "initC", &["c = 3;"]),
    ]);
    let now: &[(&str, &[&str])] = &[("initA", &["a = 1;", "b = 2;"]), ("initC", &["c = 3;"])];
    assert_eq!(placed(now, &before), None);
}

#[test]
fn statements_that_changed_order_inside_one_function_follow_the_input() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"])]);
    let now: &[(&str, &[&str])] = &[("initA", &["c = 3;", "a = 1;", "b = 2;"])];
    assert_eq!(placed(now, &before), None);
}

#[test]
fn a_function_with_no_statement_of_the_previous_tree_is_left_alone() {
    let before = prior(&[("initA", "initA", &["a = 1;"])]);
    let now: &[(&str, &[&str])] = &[("initN", &["n = 1;"]), ("initA", &["a = 1;"])];
    assert_eq!(placed(now, &before), None);
}

#[test]
fn statements_that_went_to_a_new_function_keep_their_place() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;", "d = 4;"])]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &["b = 2;", "c = 3;"]),
        ("initA", &["a = 1;", "d = 4;"]),
    ];
    assert_eq!(
        shown(now, &before),
        [
            vec![],
            vec![
                "initA[0..1]>initAPart2".to_string(),
                "initN[0..2]".to_string(),
                "initAPart2[1..2]".to_string(),
            ],
        ]
    );
}

#[test]
fn the_first_statements_leaving_put_the_new_function_first() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"])]);
    let now: &[(&str, &[&str])] = &[("initN", &["a = 1;"]), ("initA", &["b = 2;", "c = 3;"])];
    assert_eq!(
        shown(now, &before),
        [
            vec![],
            vec!["initN[0..1]".to_string(), "initA[0..2]".to_string()]
        ]
    );
}

#[test]
fn a_new_function_from_two_places_is_cut_too() {
    let before = prior(&[(
        "initA",
        "initA",
        &["a = 1;", "b = 2;", "c = 3;", "d = 4;", "e = 5;"],
    )]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &["b = 2;", "d = 4;"]),
        ("initA", &["a = 1;", "c = 3;", "e = 5;"]),
    ];
    assert_eq!(
        shown(now, &before)[1],
        [
            "initA[0..1]>initAPart2",
            "initN[0..1]>initNPart2",
            "initAPart2[1..2]>initAPart3",
            "initNPart2[1..2]",
            "initAPart3[2..3]",
        ]
    );
}

#[test]
fn a_cut_tree_is_written_the_same_again() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;"]),
        ("initN", "initN", &["b = 2;", "c = 3;"]),
        ("initAPart2", "initA", &["d = 4;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initA", &["a = 1;", "d = 4;"]),
        ("initN", &["b = 2;", "c = 3;"]),
    ];
    assert_eq!(
        shown(now, &before),
        [
            vec!["initA[0..1]>initAPart2".to_string()],
            vec!["initN[0..2]".to_string(), "initAPart2[1..2]".to_string()],
        ]
    );
}

#[test]
fn a_part_keeps_its_name_when_another_cut_comes_before_it() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "x = 9;"]),
        ("initN", "initN", &["b = 2;"]),
        ("initAPart2", "initA", &["d = 4;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initM", &["x = 9;"]),
        ("initA", &["a = 1;", "d = 4;"]),
        ("initN", &["b = 2;"]),
    ];
    let got = shown(now, &before);
    assert_eq!(got[0], Vec::<String>::new());
    assert_eq!(got[1], ["initA[0..1]>initAPart2", "initM[0..1]"]);
    assert_eq!(got[2], ["initN[0..1]", "initAPart2[1..2]"]);
    let now: &[(&str, &[&str])] = &[
        ("initM", &["a = 1;"]),
        ("initA", &["x = 9;", "d = 4;"]),
        ("initN", &["b = 2;"]),
    ];
    let got = shown(now, &before);
    assert_eq!(got[1], ["initM[0..1]", "initA[0..1]>initAPart2"]);
    assert_eq!(got[2], ["initN[0..1]", "initAPart2[1..2]"]);
}

#[test]
fn a_new_part_takes_a_number_no_previous_part_had() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "x = 9;", "y = 8;"]),
        ("initN", "initN", &["b = 2;"]),
        ("initAPart2", "initA", &["d = 4;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initM", &["x = 9;"]),
        ("initA", &["a = 1;", "y = 8;", "d = 4;"]),
        ("initN", &["b = 2;"]),
    ];
    let got = shown(now, &before);
    assert_eq!(
        got[1],
        [
            "initA[0..1]>initAPart3",
            "initM[0..1]",
            "initAPart3[1..2]>initAPart2"
        ]
    );
    assert_eq!(got[2], ["initN[0..1]", "initAPart2[2..3]"]);
}

#[test]
fn a_part_name_the_program_uses_is_not_taken() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"])]);
    let now = inits(&[("initN", &["b = 2;"]), ("initA", &["a = 1;", "c = 3;"])]);
    let pieces = place(&now, &before, &|name| name == "initAPart2").expect("cut");
    assert_eq!(pieces[1][0].next.as_deref(), Some("initAPart3"));
}

#[test]
fn statements_a_function_took_from_another_stay_where_they_were() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"]),
        ("initB", "initB", &["p = 1;", "q = 2;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initA", &["a = 1;", "c = 3;"]),
        ("initB", &["b = 2;", "p = 1;", "q = 2;"]),
    ];
    assert_eq!(
        shown(now, &before),
        [
            vec![
                "initA[0..1]>initAPart2".to_string(),
                "initB[0..1]>initBPart2".to_string(),
                "initAPart2[1..2]".to_string(),
            ],
            vec!["initBPart2[1..3]".to_string()],
        ]
    );
}

#[test]
fn a_function_that_took_in_another_keeps_both_places() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "b = 2;"]),
        ("initB", "initB", &["p = 1;", "q = 2;"]),
    ]);
    let now: &[(&str, &[&str])] = &[("initA", &["p = 1;", "q = 2;", "a = 1;", "b = 2;"])];
    assert_eq!(
        shown(now, &before),
        [vec![
            "initAPart2[2..4]".to_string(),
            "initA[0..2]>initAPart2".to_string()
        ]]
    );
}

#[test]
fn a_new_statement_stays_with_the_statement_before_it() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"])]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &["b = 2;", "fresh();"]),
        ("initA", &["a = 1;", "also();", "c = 3;"]),
    ];
    assert_eq!(
        shown(now, &before)[1],
        ["initA[0..2]>initAPart2", "initN[0..2]", "initAPart2[2..3]"]
    );
}

/// `a`'s function took `p` from a function that is gone. `p` keeps its
/// text's place; the statement after it that the previous tree does not
/// have stays in `a`'s own text, after the last statement that was there
/// before, not with `p`.
#[test]
fn a_new_statement_after_one_from_another_function_stays_with_its_own_function() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "c = 3;"]),
        ("initB", "initB", &["p = 1;"]),
    ]);
    let now: &[(&str, &[&str])] = &[("initA", &["a = 1;", "p = 1;", "fresh();", "c = 3;"])];
    assert_eq!(
        shown(now, &before),
        [vec![
            "initA[0..1]>initAPart2".to_string(),
            "initAPart3[2..4]".to_string(),
            "initAPart2[1..2]>initAPart3".to_string(),
        ]]
    );
    // At the start of the function it goes before the function's first
    // statement of its own.
    let now: &[(&str, &[&str])] = &[("initA", &["p = 1;", "fresh();", "a = 1;", "c = 3;"])];
    assert_eq!(
        shown(now, &before),
        [vec![
            "initAPart2[1..4]".to_string(),
            "initA[0..1]>initAPart2".to_string(),
        ]]
    );
}

/// A function that is no previous function has no text of its own: a
/// new statement stays with the statement before it.
#[test]
fn a_new_statement_of_a_new_function_stays_with_the_statement_before_it() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;", "d = 4;"])]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &["b = 2;", "fresh();", "c = 3;"]),
        ("initA", &["a = 1;", "d = 4;"]),
    ];
    assert_eq!(
        shown(now, &before)[1],
        ["initA[0..1]>initAPart2", "initN[0..3]", "initAPart2[1..2]"]
    );
}

#[test]
fn an_edited_statement_is_known_by_the_name_it_sets() {
    let before = prior(&[("initA", "initA", &["a = 1;", "other.b = old();", "c = 3;"])]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &["b = fresh();"]),
        ("initA", &["a = 1;", "c = 3;"]),
    ];
    assert_eq!(
        shown(now, &before)[1],
        ["initA[0..1]>initAPart2", "initN[0..1]", "initAPart2[1..2]"]
    );
}

#[test]
fn a_repeated_statement_claims_no_place() {
    let before = prior(&[("initA", "initA", &["a = 1;", "run();", "c = 3;", "run();"])]);
    let now: &[(&str, &[&str])] = &[("initN", &["run();"]), ("initA", &["a = 1;", "c = 3;"])];
    assert_eq!(placed(now, &before), None);
}

#[test]
fn a_renamed_function_with_its_statements_keeps_its_place() {
    let before = prior(&[
        ("initOld", "initOld", &["a = 1;", "b = 2;"]),
        ("initC", "initC", &["c = 3;"]),
    ]);
    let now: &[(&str, &[&str])] = &[("initNew", &["a = 1;", "b = 2;"]), ("initC", &["c = 3;"])];
    assert_eq!(placed(now, &before), None);
}

#[test]
fn the_key_of_a_statement_ignores_indentation() {
    assert_eq!(statement_key("  a = {\n    b: 1\n  };"), "a = {\nb: 1\n};");
}

/// A tree's startup statements are read from its layout record and its
/// files: each startup function and each later part with the text of
/// its statements, without its start list and the call of its next part.
#[test]
fn the_startup_statements_of_a_tree_are_read_from_its_record() {
    let layout = serde_json::json!({
        "format": 1,
        "inputs": ["a.js", "b.js"],
        "priorLayout": null,
        "namedText": ".humanify/humanified.js",
        "files": {
            ".humanify/humanified.js": {"units": [
                {"at": [1, null], "linker": "init", "line": 1, "names": ["initB"],
                 "body": [{"at": [1, 4], "line": 2}]},
            ]},
            "src/b.js": {"units": [
                {"at": [1, 0], "line": 2, "n": 0, "hash": "h0", "names": ["value"]},
                {"at": [1, null], "linker": "init", "line": 3, "n": 2, "hash": "h2",
                 "names": ["initB"], "body": [
                    {"at": [1, null], "linker": "startList", "line": 4},
                    {"at": [1, 40], "line": 5},
                    {"at": [1, null], "linker": "nextPart", "nth": 0, "line": 8},
                 ]},
                {"at": [0, null], "linker": "init", "line": 10, "n": 1, "hash": "h1",
                 "names": ["initA"], "body": [{"at": [0, 7], "line": 11}]},
                {"at": [1, null], "linker": "initPart", "nth": 1, "line": 13,
                 "names": ["initBPart2"],
                 "body": [{"at": [1, 44], "line": 14}, {"at": [1, 48], "line": 15}]},
            ]},
        },
        "priorAmbiguous": [],
    });
    let layout = Layout::parse(&layout.to_string()).unwrap();
    let text = "const loadOrder = require(\"x\");\nvar value = 1;\nvar initB = w(() => {\n  (0, loadOrder.beforeB)();\n  y = {\n    a: 1\n  };\n  initBPart2();\n});\nvar initA = w(() => {\n  x();\n});\nfunction initBPart2() {\n  z();\n  v();\n}\n";
    let read = read_prior_startup(&layout, |path| {
        (path == "src/b.js").then(|| text.to_string())
    });
    let function = |name: &str, init: &str| PriorFunction {
        name: name.to_string(),
        init: init.to_string(),
        head: name == init,
    };
    let want = PriorFile {
        functions: vec![
            function("initB", "initB"),
            function("initA", "initA"),
            function("initBPart2", "initB"),
        ],
        statements: vec![
            (0, "y = {\na: 1\n};".to_string()),
            (1, "x();".to_string()),
            (2, "z();".to_string()),
            (2, "v();".to_string()),
        ],
    };
    assert_eq!(read.len(), 1, "{read:?}");
    assert_eq!(read["src/b.js"], want);
}
