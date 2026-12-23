use serde_json::{Value, json};

use std::collections::BTreeMap;

use super::ledger_view::{LedgerViewError, ledger_of};
use super::write::{Input, LayoutError, Previous, Run, Split, Text, layout_of};
use super::{FunctionId, Layout, Match};
use crate::emit::cjs::{FileLines, PartLines};
use crate::format::{FormatOptions, Formatted, format_file_with_origins};
use crate::matching::decisions::MatchDecisions;
use crate::place::ledger::{FossilLedgerModule, SplitLedger};
use crate::unpack::chunk_link::{ChunkSpan, LinkMap, LinkMark, LinkRun, LinkerText};

const CODE: &str = "function a(){return()=>1}var b=2;";

fn formatted(code: &str) -> Formatted {
    format_file_with_origins(code, &FormatOptions::default(), &[]).unwrap()
}

fn text<'a>(f: &'a Formatted, shipped: &'a str) -> Text<'a> {
    Text {
        fresh: &f.text,
        shipped,
        statements: &f.statement_origins,
        depths: &f.statement_depths,
        functions: &f.function_origins,
        written_line_ends: shipped.matches('\n').count() as u32,
    }
}

fn one_file<'a>(f: &'a Formatted, previous: Option<Previous<'a>>) -> Run<'a> {
    Run {
        input: Input {
            link: None,
            name: "in.js",
            unpack: None,
        },
        text: text(f, &f.text),
        previous,
        named_text: "out.js",
        split: None,
    }
}

fn value(layout: &Layout) -> Value {
    serde_json::from_str(&layout.to_json()).unwrap()
}

#[test]
fn a_text_written_as_one_file_lists_its_statements_and_functions() {
    let f = formatted(CODE);
    assert_eq!(f.text, "function a() {\n  return () => 1;\n}\nvar b = 2;");
    let layout = layout_of(&one_file(&f, None)).unwrap();
    assert_eq!(
        value(&layout),
        json!({
            "format": 1,
            "inputs": ["in.js"],
            "priorLayout": null,
            "namedText": "out.js",
            "files": {"out.js": {"units": [
                {"at": [0, 0], "line": 1, "rows": [[1, 0, "new"], [2, 13], [2, 19, "new"]]},
                {"at": [0, 25], "line": 4},
            ]}},
            "priorAmbiguous": [],
        })
    );
    assert_eq!(Layout::parse(&layout.to_json()).unwrap(), layout);
}

fn matches(f: &Formatted) -> MatchDecisions {
    MatchDecisions {
        fresh: f.function_origins.iter().map(|m| m.0).collect(),
        prior: 2,
        exact: vec![(1, 0)],
        close: vec![],
        ambiguous: vec![0],
    }
}

#[test]
fn a_matched_function_names_its_partner_in_the_previous_layout() {
    let before = formatted("var z=()=>2;function a(){return 1}");
    let previous = layout_of(&one_file(&before, None)).unwrap().to_json();
    let f = formatted(CODE);
    let decided = matches(&f);
    let layout = layout_of(&one_file(
        &f,
        Some(Previous {
            matches: &decided,
            layout: Some(&previous),
        }),
    ))
    .unwrap();
    let got = value(&layout);
    assert_eq!(
        got["files"]["out.js"]["units"][0]["rows"],
        json!([[1, 0, "exact", 0, 12], [2, 13], [2, 19, "new"]])
    );
    assert_eq!(got["priorAmbiguous"], json!([[0, 6]]));
    assert_eq!(got["priorLayout"].as_str().map(str::len), Some(16));
}

#[test]
fn a_previous_layout_with_another_function_count_is_refused() {
    let before = formatted("function a(){return 1}");
    let previous = layout_of(&one_file(&before, None)).unwrap().to_json();
    let f = formatted(CODE);
    let decided = matches(&f);
    let got = layout_of(&one_file(
        &f,
        Some(Previous {
            matches: &decided,
            layout: Some(&previous),
        }),
    ));
    assert_eq!(
        got,
        Err(LayoutError::PreviousFunctions {
            layout: 1,
            matcher: 2
        })
    );
}

#[test]
fn a_match_against_a_tree_with_no_layout_names_no_partner() {
    let f = formatted(CODE);
    let decided = matches(&f);
    let layout = layout_of(&one_file(
        &f,
        Some(Previous {
            matches: &decided,
            layout: None,
        }),
    ))
    .unwrap();
    let got = value(&layout);
    assert_eq!(
        got["files"]["out.js"]["units"][0]["rows"],
        json!([[1, 0, "exact", null, null], [2, 13], [2, 19, "new"]])
    );
    assert_eq!(got["priorLayout"], json!(null));
}

#[test]
fn a_split_tree_lists_each_file_in_written_order() {
    let got = value(&split_layout(None));
    assert_eq!(
        got["files"],
        json!({
            ".humanify/humanified.js": {"units": [{"at": [0, 0], "line": 1, "rows": [
                [1, 1, "new"], [2, 12], [2, 12, "new"], [3, 25], [3, 31, "new"], [5, 37],
            ]}]},
            "src/a.js": {"units": [
                {"at": [0, 37], "line": 3},
                {"at": [0, 12], "line": 4, "rows": [[5, 25]]},
            ]},
        })
    );
}

#[test]
fn a_statement_written_with_other_lines_is_one_unit_without_rows() {
    let f = formatted(CODE);
    let end = f.text.find("}\n").unwrap() as u32 + 1;
    let spans = [(0, end), (end + 1, f.text.len() as u32)];
    let files = [FileLines {
        path: "src/a.js".into(),
        header_lines: 0,
        statements: vec![(0, 5), (1, 1)],
        lifted: Vec::new(),
        parts: Vec::new(),
    }];
    let run = Run {
        named_text: ".humanify/humanified.js",
        split: Some(Split {
            spans: &spans,
            files: &files,
            line_count: &|path| if path == "src/a.js" { 6 } else { 3 },
            ledger: None,
        }),
        ..one_file(&f, None)
    };
    let got = value(&layout_of(&run).unwrap());
    assert_eq!(
        got["files"]["src/a.js"]["units"],
        json!([{"at": [0, 0], "line": 1}, {"at": [0, 25], "line": 6}])
    );
}

/// Two chunks linked by hand: `a.js` holds `x();`, and the linker wrote
/// `b.js` an init that calls `a.js`'s and runs `y();`.
fn linked() -> (&'static str, LinkMap) {
    let (code, map) = linked_calling(1);
    (code.leak(), map)
}

/// [`linked`], with `b.js`'s init calling `a.js`'s `calls` times.
fn linked_calling(calls: usize) -> (String, LinkMap) {
    let code = format!(
        "var ia=w(()=>{{x()}});var ib=w(()=>{{{}y()}});",
        "ia();".repeat(calls)
    );
    let at = |needle: &str| code.find(needle).unwrap() as u32;
    let mark = |out: u32, len: usize, chunk, text| LinkMark {
        out,
        len: len as u32,
        chunk,
        text,
    };
    let run = |from: &str, chunk, src| LinkRun {
        out: at(from),
        chunk,
        src,
        len: 3,
        edited: false,
    };
    let first_call = at("ia();");
    let mut marks = vec![
        mark(at("var ia"), "var ia=w(()=>{".len(), 0, LinkerText::Init),
        mark(at("});var ib"), 3, 0, LinkerText::Init),
        mark(at("var ib"), "var ib=w(()=>{".len(), 1, LinkerText::Init),
    ];
    for n in 0..calls as u32 {
        marks.push(mark(
            first_call + 5 * n,
            5,
            1,
            LinkerText::Call { target: n },
        ));
    }
    marks.push(mark(
        code.rfind("});").unwrap() as u32,
        3,
        1,
        LinkerText::Init,
    ));
    let map = LinkMap {
        modules: Default::default(),
        module_starts: Vec::new(),
        files: vec!["a.js".into(), "b.js".into()],
        runs: vec![run("x()", 0, 7), run("y()", 1, 40)],
        spans: vec![
            ChunkSpan {
                out: 0,
                end: at("var ib"),
                chunk: 0,
            },
            ChunkSpan {
                out: at("var ib"),
                end: code.len() as u32,
                chunk: 1,
            },
        ],
        marks,
    };
    (code, map)
}

#[test]
fn a_start_list_written_as_one_line_keeps_the_lines_after_it() {
    let (code, map) = linked_calling(3);
    let f = formatted(&code);
    let second = f.text.find("var ib").unwrap() as u32;
    let spans = [(0, second - 1), (second, f.text.len() as u32)];
    let files = [FileLines {
        path: "src/b.js".into(),
        header_lines: 2,
        statements: vec![(1, 4)],
        lifted: vec![(1, 1, 3)],
        parts: Vec::new(),
    }];
    let run = Run {
        input: Input {
            link: Some(&map),
            name: "a.js",
            unpack: None,
        },
        named_text: ".humanify/humanified.js",
        split: Some(Split {
            spans: &spans,
            files: &files,
            line_count: &|_| 6,
            ledger: None,
        }),
        ..one_file(&f, None)
    };
    let got = value(&layout_of(&run).unwrap());
    assert_eq!(
        got["files"]["src/b.js"]["units"],
        json!([
            {"at": [1, null], "linker": "init", "line": 3,
             "body": [
                {"at": [1, null], "linker": "startList", "line": 4},
                {"at": [1, 40], "line": 5},
             ]},
        ])
    );
}

#[test]
fn linker_text_is_named_by_its_kind_and_a_startup_function_lists_its_body() {
    let (code, map) = linked();
    let f = formatted(code);
    let run = Run {
        input: Input {
            link: Some(&map),
            name: "a.js",
            unpack: None,
        },
        ..one_file(&f, None)
    };
    let got = value(&layout_of(&run).unwrap());
    assert_eq!(got["inputs"], json!(["a.js", "b.js"]));
    assert_eq!(
        got["files"]["out.js"]["units"],
        json!([
            {"at": [0, null], "linker": "init", "line": 1,
             "rows": [[1, "init+9", "new"]],
             "body": [{"at": [0, 7], "line": 2}]},
            {"at": [1, null], "linker": "init", "line": 4,
             "rows": [[4, "init+9", "new"]],
             "body": [
                {"at": [1, null], "linker": "call", "target": 0, "line": 5},
                {"at": [1, 40], "line": 6},
             ]},
        ])
    );
}

#[test]
fn a_wrapper_with_no_input_text_lists_the_statements_inside_it() {
    let (inner, mut map) = linked();
    let code = format!("(function(){{var h=()=>{{k()}};{inner}}})();");
    let shift = "(function(){var h=()=>{k()};".len() as u32;
    map.runs.iter_mut().for_each(|r| r.out += shift);
    map.marks.iter_mut().for_each(|m| m.out += shift);
    for span in &mut map.spans {
        span.out += shift;
        span.end += shift;
    }
    let f = formatted(&code);
    let run = Run {
        input: Input {
            link: Some(&map),
            name: "a.js",
            unpack: None,
        },
        ..one_file(&f, None)
    };
    let got = value(&layout_of(&run).unwrap());
    let units = &got["files"]["out.js"]["units"];
    assert_eq!(units.as_array().map(Vec::len), Some(1));
    assert_eq!(units[0]["at"], json!(null));
    assert_eq!(units[0]["rows"], json!([[1, "program+1", "new"]]));
    let body = units[0]["body"].as_array().unwrap();
    assert_eq!(
        body[0],
        json!({"at": null, "line": 2, "rows": [[2, "program+18", "new"]]}),
        "a helper is one unit: only the outermost wrapper lists what is inside it"
    );
    assert_eq!(body[1]["linker"], json!("init"));
    assert_eq!(body[1]["body"], json!([{"at": [0, 7], "line": 6}]));
    assert_eq!(body.len(), 3);
}

#[test]
fn linker_text_the_linker_did_not_name_is_refused() {
    let (code, mut map) = linked();
    map.marks.remove(3);
    let f = formatted(code);
    let run = Run {
        input: Input {
            link: Some(&map),
            name: "a.js",
            unpack: None,
        },
        ..one_file(&f, None)
    };
    assert!(matches!(
        layout_of(&run),
        Err(LayoutError::LinkerTextUnnamed { .. })
    ));
}

#[test]
fn a_named_text_with_other_lines_is_refused() {
    let f = formatted(CODE);
    let run = Run {
        text: text(&f, "one line"),
        ..one_file(&f, None)
    };
    assert_eq!(
        layout_of(&run),
        Err(LayoutError::LinesDiffer {
            fresh: 4,
            shipped: 1
        })
    );
}

#[test]
fn a_layout_of_another_format_is_refused() {
    let got = Layout::parse(r#"{"format": 2, "files": []}"#);
    assert_eq!(
        got.unwrap_err().to_string(),
        "layout format 2: this binary reads format 1"
    );
}

#[test]
fn the_functions_of_a_file_read_back_in_written_order() {
    let (code, map) = linked();
    let f = formatted(code);
    let run = Run {
        input: Input {
            link: Some(&map),
            name: "a.js",
            unpack: None,
        },
        ..one_file(&f, None)
    };
    let layout = layout_of(&run).unwrap();
    let got: Vec<_> = layout.files["out.js"]
        .functions()
        .map(|f| (f.input, f.id.clone(), f.matched.clone(), f.line))
        .collect();
    let init = || FunctionId::Linker("init+9".into());
    assert_eq!(
        got,
        [(0, init(), Match::New, 1), (1, init(), Match::New, 4)]
    );
}

fn split_ledger() -> SplitLedger {
    let file = || "src/a.js".to_string();
    SplitLedger {
        version: 1,
        files: vec![file()],
        name_to_files: [
            ("alpha", vec![file()]),
            ("b", vec![file()]),
            ("c", vec![file()]),
        ]
        .into_iter()
        .map(|(name, files)| (name.to_string(), files))
        .collect(),
        order: vec![file(), file()],
        hashes: vec!["h0".into(), "h1".into()],
        emit_hashes: vec!["h1".into(), "h0".into()],
        emit_names: vec![Some("b,c".into()), Some("alpha".into())],
        emit_assigns: vec![Some("x,y".into()), None],
        hash_version: 3,
        fossil_modules: Some(vec![FossilLedgerModule {
            file: file(),
            hashes: vec!["h0".into(), "h1".into()],
            mechanical_stem: "alpha".into(),
            ..FossilLedgerModule::default()
        }]),
        emit_indexes: Some(vec![1, 0]),
    }
}

fn split_layout(ledger: Option<&SplitLedger>) -> Layout {
    let f = formatted("(function(){function a(){return()=>1}var b=2})();");
    assert_eq!(
        f.text,
        "(function () {\n  function a() {\n    return () => 1;\n  }\n  var b = 2;\n})();"
    );
    let shipped = f.text.replace("function a", "function alpha");
    let at = |needle: &str| shipped.find(needle).unwrap() as u32;
    let spans = [
        (at("function alpha"), at("  }") + 3),
        (at("var b"), at("var b") + 10),
    ];
    let files = [FileLines {
        path: "src/a.js".into(),
        header_lines: 1,
        statements: vec![(1, 1), (0, 3)],
        lifted: Vec::new(),
        parts: Vec::new(),
    }];
    let run = Run {
        text: text(&f, &shipped),
        named_text: ".humanify/humanified.js",
        split: Some(Split {
            spans: &spans,
            files: &files,
            line_count: &|_| 6,
            ledger,
        }),
        ..one_file(&f, None)
    };
    layout_of(&run).unwrap()
}

#[test]
fn a_split_statement_carries_its_position_fingerprint_and_names() {
    let ledger = split_ledger();
    let got = value(&split_layout(Some(&ledger)));
    assert_eq!(
        got["files"]["src/a.js"],
        json!({"units": [
            {"at": [0, 37], "line": 3, "n": 1, "hash": "h1", "names": ["b", "c"],
             "assigns": ["x", "y"]},
            {"at": [0, 12], "line": 4, "n": 0, "hash": "h0", "names": ["alpha"],
             "rows": [[5, 25]]},
        ]})
    );
    assert_eq!(got["hashVersion"], json!(3));
    assert_eq!(got["modules"][0]["mechanicalStem"], json!("alpha"));
}

#[test]
fn the_ledger_reads_back_from_the_layout() {
    let ledger = split_ledger();
    let layout = Layout::parse(&split_layout(Some(&ledger)).to_json()).unwrap();
    let got = ledger_of(&layout).unwrap().unwrap();
    assert_eq!(got.version, 1);
    assert_eq!(got.files, ledger.files);
    assert_eq!(got.order, ledger.order);
    assert_eq!(got.hashes.as_ref(), Some(&ledger.hashes));
    assert_eq!(got.emit_hashes.as_ref(), Some(&ledger.emit_hashes));
    assert_eq!(got.emit_names.as_ref(), Some(&ledger.emit_names));
    assert_eq!(got.emit_indexes, Some(vec![1, 0]));
    assert_eq!(got.emit_assigns.as_ref(), Some(&ledger.emit_assigns));
    assert_eq!(got.hash_version, 3);
    assert_eq!(got.fossil_modules, ledger.fossil_modules);
    let homes: BTreeMap<_, _> = got.name_to_files.into_iter().collect();
    let want: BTreeMap<_, _> = ledger.name_to_files.0.iter().cloned().collect();
    assert_eq!(homes, want);
}

#[test]
fn a_layout_with_no_split_statements_holds_no_ledger() {
    let f = formatted(CODE);
    let layout = layout_of(&one_file(&f, None)).unwrap();
    assert!(ledger_of(&layout).unwrap().is_none());
}

#[test]
fn a_layout_whose_positions_leave_a_gap_holds_no_readable_ledger() {
    let mut layout = split_layout(Some(&split_ledger()));
    layout.files.get_mut("src/a.js").unwrap().units[0].n = Some(5);
    assert_eq!(
        ledger_of(&layout).unwrap_err(),
        LedgerViewError::Positions { statements: 2 }
    );
}

#[test]
fn an_input_statement_with_a_start_list_keeps_the_rows_after_it() {
    let f = formatted("(function(){var i=e(()=>{p();q();z=1;w=2})})();");
    let at = |needle: &str| f.text.find(needle).unwrap() as u32;
    let spans = [(at("var i"), at("  });") + 5)];
    let files = [FileLines {
        path: "src/a.js".into(),
        header_lines: 1,
        statements: vec![(0, 5)],
        lifted: vec![(0, 1, 2)],
        parts: Vec::new(),
    }];
    let run = Run {
        named_text: ".humanify/humanified.js",
        split: Some(Split {
            spans: &spans,
            files: &files,
            line_count: &|_| 6,
            ledger: None,
        }),
        ..one_file(&f, None)
    };
    let got = value(&layout_of(&run).unwrap());
    assert_eq!(
        got["files"]["src/a.js"]["units"],
        json!([{"at": [0, 12], "line": 2,
                "rows": [[3, 25], [4, 33], [5, 37]]}])
    );
}

#[test]
fn the_input_names_are_read_back_without_the_rest_of_the_layout() {
    let f = formatted(CODE);
    let mut layout = layout_of(&one_file(&f, None)).unwrap();
    assert_eq!(super::input_names_of(&layout.to_json()), None);
    assert!(!layout.to_json().contains("inputNames"));
    let names = super::InputNames {
        leftover: vec!["Ql4".into()],
        kept: vec!["x86".into()],
    };
    layout.input_names = Some(names.clone());
    let text = layout.to_json();
    assert_eq!(super::input_names_of(&text), Some(names));
    assert_eq!(Layout::parse(&text).unwrap(), layout);
    assert_eq!(super::input_names_of("not json"), None);
}

/// Two startup functions: `a.js`'s runs `x()`, `b.js`'s starts it and
/// runs `y()`, `z()` and `v()`.
fn linked_statements() -> (String, LinkMap) {
    let code = "var ia=w(()=>{x()});var ib=w(()=>{ia();y();z();v()});".to_string();
    let at = |needle: &str| code.find(needle).unwrap() as u32;
    let mark = |out: u32, len: usize, chunk, text| LinkMark {
        out,
        len: len as u32,
        chunk,
        text,
    };
    let run = |from: &str, chunk, src| LinkRun {
        out: at(from),
        chunk,
        src,
        len: 3,
        edited: false,
    };
    let map = LinkMap {
        modules: Default::default(),
        module_starts: Vec::new(),
        files: vec!["a.js".into(), "b.js".into()],
        runs: vec![
            run("x()", 0, 7),
            run("y()", 1, 40),
            run("z()", 1, 44),
            run("v()", 1, 48),
        ],
        spans: vec![
            ChunkSpan {
                out: 0,
                end: at("var ib"),
                chunk: 0,
            },
            ChunkSpan {
                out: at("var ib"),
                end: code.len() as u32,
                chunk: 1,
            },
        ],
        marks: vec![
            mark(at("var ia"), "var ia=w(()=>{".len(), 0, LinkerText::Init),
            mark(at("});var ib"), 3, 0, LinkerText::Init),
            mark(at("var ib"), "var ib=w(()=>{".len(), 1, LinkerText::Init),
            mark(at("ia();"), 5, 1, LinkerText::Call { target: 0 }),
            mark(code.rfind("});").unwrap() as u32, 3, 1, LinkerText::Init),
        ],
    };
    (code, map)
}

/// `b.js`'s startup function written in two pieces with `a.js`'s
/// between them: each piece lists the statements it holds at the lines
/// the file has them, the first piece the call of the next.
#[test]
fn a_startup_function_written_in_pieces_lists_each_piece() {
    let (code, map) = linked_statements();
    let f = formatted(&code);
    let second = f.text.find("var ib").unwrap() as u32;
    let spans = [(0, second - 1), (second, f.text.len() as u32)];
    let part = |entry, first, count, name: Option<&str>, nth| PartLines {
        entry,
        first,
        count,
        name: name.map(str::to_string),
        nth,
        calls_next: name.is_none(),
        apart: false,
    };
    let files = [FileLines {
        path: "src/b.js".into(),
        header_lines: 2,
        statements: vec![(1, 5), (0, 3), (1, 4)],
        lifted: vec![(1, 1, 1)],
        parts: vec![part(0, 0, 3, None, 0), part(2, 3, 2, Some("ibPart2"), 1)],
    }];
    let run = Run {
        input: Input {
            link: Some(&map),
            name: "a.js",
            unpack: None,
        },
        named_text: ".humanify/humanified.js",
        split: Some(Split {
            spans: &spans,
            files: &files,
            line_count: &|_| 14,
            ledger: None,
        }),
        ..one_file(&f, None)
    };
    let got = value(&layout_of(&run).unwrap());
    assert_eq!(
        got["files"]["src/b.js"]["units"],
        json!([
            {"at": [1, null], "linker": "init", "line": 3,
             "body": [
                {"at": [1, null], "linker": "startList", "line": 4},
                {"at": [1, 40], "line": 5},
                {"at": [1, null], "linker": "nextPart", "nth": 0, "of": 1, "line": 6},
             ]},
            {"at": [0, null], "linker": "init", "line": 8,
             "body": [{"at": [0, 7], "line": 9}]},
            {"at": [1, null], "linker": "initPart", "nth": 1, "of": 1, "line": 11,
             "names": ["ibPart2"],
             "body": [{"at": [1, 44], "line": 12}, {"at": [1, 48], "line": 13}]},
        ])
    );
}

/// `b.js`'s startup function with its middle statement in `src/a.js`:
/// that file lists the piece under the function's statement (`of`),
/// with the statement it holds and the call of the piece after it, and
/// `src/b.js` lists the function's start and its last piece.
#[test]
fn a_piece_in_another_file_is_listed_in_the_file_that_holds_it() {
    let (code, map) = linked_statements();
    let f = formatted(&code);
    let second = f.text.find("var ib").unwrap() as u32;
    let spans = [(0, second - 1), (second, f.text.len() as u32)];
    let part = |entry, first, count, name: Option<&str>, nth, calls_next| PartLines {
        entry,
        first,
        count,
        name: name.map(str::to_string),
        nth,
        calls_next,
        apart: true,
    };
    let files = [
        FileLines {
            path: "src/a.js".into(),
            header_lines: 2,
            statements: vec![(0, 3), (1, 4)],
            lifted: Vec::new(),
            parts: vec![part(1, 3, 1, Some("ibPart2"), 1, true)],
        },
        FileLines {
            path: "src/b.js".into(),
            header_lines: 2,
            statements: vec![(1, 5), (1, 3)],
            lifted: vec![(1, 1, 1)],
            parts: vec![
                part(0, 0, 3, None, 0, true),
                part(1, 4, 1, Some("ibPart3"), 2, false),
            ],
        },
    ];
    let run = Run {
        input: Input {
            link: Some(&map),
            name: "a.js",
            unpack: None,
        },
        named_text: ".humanify/humanified.js",
        split: Some(Split {
            spans: &spans,
            files: &files,
            line_count: &|path| if path == "src/a.js" { 9 } else { 10 },
            ledger: None,
        }),
        ..one_file(&f, None)
    };
    let got = value(&layout_of(&run).unwrap());
    assert_eq!(
        got["files"]["src/a.js"]["units"],
        json!([
            {"at": [0, null], "linker": "init", "line": 3,
             "body": [{"at": [0, 7], "line": 4}]},
            {"at": [1, null], "linker": "initPart", "nth": 1, "of": 1, "line": 6,
             "names": ["ibPart2"],
             "body": [
                {"at": [1, 44], "line": 7},
                {"at": [1, null], "linker": "nextPart", "nth": 1, "of": 1, "line": 8},
             ]},
        ])
    );
    assert_eq!(
        got["files"]["src/b.js"]["units"],
        json!([
            {"at": [1, null], "linker": "init", "line": 3,
             "body": [
                {"at": [1, null], "linker": "startList", "line": 4},
                {"at": [1, 40], "line": 5},
                {"at": [1, null], "linker": "nextPart", "nth": 0, "of": 1, "line": 6},
             ]},
            {"at": [1, null], "linker": "initPart", "nth": 2, "of": 1, "line": 8,
             "names": ["ibPart3"],
             "body": [{"at": [1, 48], "line": 9}]},
        ])
    );
}

/// Two module inits cut from one chunk, both in `src/m.js`, each with
/// its start list written as one line: each start list names its init's
/// module, so the two lines keep apart.
#[test]
fn start_lists_of_two_modules_of_one_chunk_keep_apart() {
    let code = "var ia=w(()=>{iz();iz();iz();x()});var ib=w(()=>{iz();iz();iz();y()});";
    let at = |needle: &str| code.find(needle).unwrap() as u32;
    let second = at("var ib");
    let mark = |out: u32, len: usize, text| LinkMark {
        out,
        len: len as u32,
        chunk: 0,
        text,
    };
    let mut marks = vec![mark(
        0,
        "var ia=w(()=>{".len(),
        LinkerText::ModuleInit { nth: 0 },
    )];
    for n in 0..3u32 {
        marks.push(mark(at("iz();") + 5 * n, 5, LinkerText::Call { target: n }));
    }
    marks.push(mark(second - 3, 3, LinkerText::ModuleInit { nth: 0 }));
    marks.push(mark(
        second,
        "var ib=w(()=>{".len(),
        LinkerText::ModuleInit { nth: 1 },
    ));
    let calls = second + "var ib=w(()=>{".len() as u32;
    for n in 0..3u32 {
        marks.push(mark(calls + 5 * n, 5, LinkerText::Call { target: n }));
    }
    marks.push(mark(
        code.len() as u32 - 3,
        3,
        LinkerText::ModuleInit { nth: 1 },
    ));
    let run = |from: &str, src| LinkRun {
        out: at(from),
        chunk: 0,
        src,
        len: 3,
        edited: false,
    };
    let map = LinkMap {
        modules: Default::default(),
        module_starts: Vec::new(),
        files: vec!["a.js".into()],
        runs: vec![run("x()", 7), run("y()", 40)],
        spans: vec![ChunkSpan {
            out: 0,
            end: code.len() as u32,
            chunk: 0,
        }],
        marks,
    };
    let f = formatted(code);
    let second = f.text.find("var ib").unwrap() as u32;
    let spans = [(0, second - 1), (second, f.text.len() as u32)];
    let files = [FileLines {
        path: "src/m.js".into(),
        header_lines: 2,
        statements: vec![(0, 4), (1, 4)],
        lifted: vec![(0, 1, 3), (1, 1, 3)],
        parts: Vec::new(),
    }];
    let run = Run {
        input: Input {
            link: Some(&map),
            name: "a.js",
            unpack: None,
        },
        named_text: ".humanify/humanified.js",
        split: Some(Split {
            spans: &spans,
            files: &files,
            line_count: &|_| 10,
            ledger: None,
        }),
        ..one_file(&f, None)
    };
    let got = value(&layout_of(&run).unwrap());
    let lists: Vec<&serde_json::Value> = got["files"]["src/m.js"]["units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| &u["body"][0])
        .collect();
    assert_eq!(
        lists,
        [
            &json!({"at": [0, null], "linker": "startList", "nth": 0, "line": 4}),
            &json!({"at": [0, null], "linker": "startList", "nth": 1, "line": 8}),
        ]
    );
}
