//! The runnable emit replayed against the frozen spec
//! `test/parity/wp53-cjs.json` (the emit fixtures and the Babel-shape
//! extras): the whole emitted tree byte for byte, the aliases, the
//! emitted layout — or the exact decline reason. A statement is written
//! re-indented to its own depth, so the 9 emitted files whose statements
//! span lines were re-recorded with the leading spaces removed from a
//! statement's continuation lines.
// io: test code reads fixtures and writes scratch trees; it is not the pipeline
#![allow(clippy::disallowed_methods)]

use std::collections::HashMap;

use oxc_allocator::Allocator;
use serde_json::Value;

use super::{RunnableInput, emit_runnable_cjs, wrapper_view};
use crate::emit::align::AlignSwitches;
use crate::emit::import_alias::PriorImportAliases;
use crate::emit::load_order::bundle_load_order_facts;
use crate::ingest::Ingest;
use crate::modules::wrapper::find_wrapper_function;
use crate::rename::validated::scopes::BabelScopes;

const VECTORS: &str = include_str!("../../../../../test/parity/wp53-cjs.json");

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .expect("array")
        .iter()
        .map(|s| s.as_str().expect("string").to_string())
        .collect()
}

/// Run one vector; Err(description) on the first divergence.
fn replay(v: &Value) -> Result<(), String> {
    let code = v["code"].as_str().expect("code");
    let order = strings(&v["order"]);
    let files = strings(&v["files"]);
    let emit_hashes = strings(&v["emitHashes"]);
    let bundle_hashes = strings(&v["bundleHashes"]);
    // The spec's prior aliases are one per module tree-wide, so every
    // importer's prior require line binds that alias.
    let prior_aliases: Option<PriorImportAliases> = v["priorAliases"].as_object().map(|m| {
        let per_module: HashMap<String, String> = m
            .iter()
            .map(|(k, a)| (k.clone(), a.as_str().expect("alias").to_string()))
            .collect();
        files
            .iter()
            .map(|f| (f.clone(), per_module.clone()))
            .collect()
    });
    let allocator = Allocator::default();
    let ingest = Ingest::parse(&allocator, code, "fixture.js");
    assert!(ingest.errors.is_empty(), "{:?}", ingest.errors);
    let wrapper = find_wrapper_function(ingest.program, ingest.semantic()).expect("wrapper");
    let view = wrapper_view(ingest.semantic(), wrapper.span).expect("view");
    let scopes = BabelScopes::build(ingest.semantic());
    let input = crate::place::input::split_input(
        code,
        crate::toolchain::BundleLayout::SingleWrapperFunction,
    )
    .map_err(|e| e.to_string())?;
    let lazy = crate::toolchain::ModuleWrapperGrammar::BunAndEsbuild.lazy_init_helpers(&input.body);
    let facts = bundle_load_order_facts(&view.body.statements, ingest.semantic(), &lazy, false);
    let names = vec![None; order.len()];
    let got = emit_runnable_cjs(&RunnableInput {
        layout: crate::toolchain::BundleLayout::SingleWrapperFunction,
        code,
        semantic: ingest.semantic(),
        scopes: &scopes,
        wrapper: &view,
        files: &files,
        order: &order,
        emit_hashes: &emit_hashes,
        emit_names: &[],
        prior_aliases: prior_aliases.as_ref(),
        prior_entry: None,
        bundle_hashes: &bundle_hashes,
        bundle_names: &names,
        facts: &facts,
        switches: AlignSwitches::default(),
        forced_exports: &[],
    });
    match (got, v["declined"].as_str()) {
        (Err(rust), Some(ts)) if rust.reason.to_string() == ts => {
            // What the decline leaves on the persisted ledger
            // — the emitted layout once the tree is being assembled. (The
            // spec's `aliases` are not recorded on the ledger.)
            let want = &v["declinedLedger"];
            let ts_indexes: Option<Vec<usize>> = want["emitIndexes"].as_array().map(|a| {
                a.iter()
                    .map(|x| x.as_u64().expect("index") as usize)
                    .collect()
            });
            let rust_indexes = rust.layout.as_ref().map(|l| l.emit_indexes.clone());
            if rust_indexes != ts_indexes {
                return Err(format!(
                    "declined ledger emitIndexes: rust {rust_indexes:?}, ts {ts_indexes:?}"
                ));
            }
            Ok(())
        }
        (Err(rust), Some(ts)) => Err(format!("decline reason: rust {:?}, ts {ts:?}", rust.reason)),
        (Err(rust), None) => Err(format!("rust declined ({}), ts emitted", rust.reason)),
        (Ok(_), Some(ts)) => Err(format!("rust emitted, ts declined ({ts})")),
        (Ok(tree), None) => {
            let ts_tree: Vec<(String, String)> = v["tree"]
                .as_array()
                .expect("tree")
                .iter()
                .map(|e| {
                    (
                        e[0].as_str().expect("path").to_string(),
                        e[1].as_str().expect("content").to_string(),
                    )
                })
                .collect();
            if tree.files.len() != ts_tree.len() {
                return Err(format!("{} files, ts {}", tree.files.len(), ts_tree.len()));
            }
            for ((rp, rc), (tp, tc)) in tree.files.iter().zip(&ts_tree) {
                if rp != tp {
                    return Err(format!("file order: rust {rp}, ts {tp}"));
                }
                if rc != tc {
                    return Err(format!("{rp} differs:\n--- rust\n{rc}\n--- ts\n{tc}"));
                }
            }
            let ts_aliases: Vec<(String, String)> = v["aliases"]
                .as_array()
                .expect("aliases")
                .iter()
                .map(|e| {
                    (
                        e[0].as_str().expect("file").to_string(),
                        e[1].as_str().expect("alias").to_string(),
                    )
                })
                .collect();
            // Per importer now: every require the tree
            // writes binds the spec's one-per-module alias — true on
            // every vector, none of which has two importers disagree.
            let ts_alias: HashMap<&str, &str> = ts_aliases
                .iter()
                .map(|(f, a)| (f.as_str(), a.as_str()))
                .collect();
            for (importer, module, alias) in &tree.aliases {
                if ts_alias.get(module.as_str()) != Some(&alias.as_str()) {
                    return Err(format!(
                        "{importer} binds {module} to {alias}, ts {:?}",
                        ts_alias.get(module.as_str())
                    ));
                }
            }
            let ts_indexes: Vec<usize> = v["emitIndexes"]
                .as_array()
                .expect("indexes")
                .iter()
                .map(|x| x.as_u64().expect("index") as usize)
                .collect();
            if tree.emit_indexes != ts_indexes {
                return Err(format!(
                    "emitIndexes: rust {:?}, ts {ts_indexes:?}",
                    &tree.emit_indexes[..8.min(tree.emit_indexes.len())]
                ));
            }
            Ok(())
        }
    }
}

/// Emit `code` with statement `i` in `order[i]` (the ledger files in
/// first-appearance order); the tree, or the decline reason.
fn emit_tree(code: &str, order: &[&str]) -> super::RunnableTree {
    emit_tree_with_prior(code, order, None)
}

fn emit_tree_with_prior(
    code: &str,
    order: &[&str],
    prior: Option<&PriorImportAliases>,
) -> super::RunnableTree {
    emit_tree_with_priors(code, order, prior, None)
}

fn emit_tree_with_priors(
    code: &str,
    order: &[&str],
    prior: Option<&PriorImportAliases>,
    prior_entry: Option<&[String]>,
) -> super::RunnableTree {
    let allocator = Allocator::default();
    let ingest = Ingest::parse(&allocator, code, "fixture.js");
    assert!(ingest.errors.is_empty(), "{:?}", ingest.errors);
    let wrapper = find_wrapper_function(ingest.program, ingest.semantic()).expect("wrapper");
    let view = wrapper_view(ingest.semantic(), wrapper.span).expect("view");
    let scopes = BabelScopes::build(ingest.semantic());
    let input = crate::place::input::split_input(
        code,
        crate::toolchain::BundleLayout::SingleWrapperFunction,
    )
    .expect("split input");
    let lazy = crate::toolchain::ModuleWrapperGrammar::BunAndEsbuild.lazy_init_helpers(&input.body);
    let facts = bundle_load_order_facts(&view.body.statements, ingest.semantic(), &lazy, false);
    let order: Vec<String> = order.iter().map(|s| s.to_string()).collect();
    let mut files: Vec<String> = Vec::new();
    for f in &order {
        if !files.contains(f) {
            files.push(f.clone());
        }
    }
    let names = vec![None; order.len()];
    emit_runnable_cjs(&RunnableInput {
        layout: crate::toolchain::BundleLayout::SingleWrapperFunction,
        code,
        semantic: ingest.semantic(),
        scopes: &scopes,
        wrapper: &view,
        files: &files,
        order: &order,
        emit_hashes: &input.hashes,
        emit_names: &[],
        prior_aliases: prior,
        prior_entry,
        bundle_hashes: &input.hashes,
        bundle_names: &names,
        facts: &facts,
        switches: AlignSwitches::default(),
        forced_exports: &[],
    })
    .unwrap_or_else(|d| panic!("declined: {}", d.reason))
}

/// Emit `code` with statement `i` in `order[i]`, write the tree to a temp
/// dir and run its entry under Node: (exit status, stdout, stderr), plus
/// the tree.
fn emit_and_run(code: &str, order: &[&str]) -> (bool, String, String, Vec<(String, String)>) {
    let tree = emit_tree(code, order);
    let mut key = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(&(code, order), &mut key);
    let dir = std::env::temp_dir().join(format!(
        "humanify-load-order-{}-{:x}",
        std::process::id(),
        std::hash::Hasher::finish(&key)
    ));
    std::fs::remove_dir_all(&dir).ok();
    for (path, content) in &tree.files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().expect("parent")).unwrap();
        std::fs::write(p, content).unwrap();
    }
    let out = std::process::Command::new("node")
        .arg(dir.join("index.js"))
        .output()
        .expect("node is on PATH (the gate, cargo dev check, needs it)");
    std::fs::remove_dir_all(&dir).ok();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        tree.files,
    )
}

/// Node runs a CommonJS file's requires BEFORE its body. a.js needs c.js
/// only inside a function, but its header requires c.js first; c.js
/// requires b.js, and b.js reads a.js's helper AT LOAD — while a.js is
/// still in its header, its helper unassigned. The load-time-cycle check
/// never saw it (no cycle of load-time reads), and the tree crashed at
/// load (the fresh grouping on the esbuild-kept-factory fixture, main
/// with `--disable fossil-split`). The emit now simulates Node's load
/// order and has a.js load its lazily used files on FIRST USE.
#[test]
fn a_file_read_at_load_while_mid_load_loads_its_lazy_deps_on_first_use() {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  var helperH = function () { return 41; };\n");
    code.push_str("  function useC() { return valueC; }\n");
    code.push_str("  var valueB = helperH();\n");
    code.push_str("  var valueC = valueB + 1;\n");
    code.push_str("  console.log(\"value \" + useC());\n");
    let mut order = vec!["a.js", "a.js", "b.js", "c.js", "d.js"];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("a.js");
    }
    code.push_str("});\n");
    let (ok, stdout, stderr, files) = emit_and_run(&code, &order);
    assert!(ok, "the tree crashed at load:\n{stderr}");
    assert_eq!(stdout, "value 42\n");
    let a = &files.iter().find(|(p, _)| p == "a.js").expect("a.js").1;
    assert!(
        a.contains("= new Proxy({}, { get: (_, k) => require(\"./c.js\")[k]"),
        "a.js loads c.js on first use:\n{a}"
    );
}

/// Three files that need each other only inside functions, and a main
/// file: hex-id.js is first in the entry and requires session.js in its
/// header, which requires `reader` the same way. `reader` holds
/// `identity_statement` and so runs it while both are still in their
/// headers. Returns Node's result for the emitted tree.
fn run_mid_load_reader(
    reader: &str,
    identity_statement: &str,
) -> (bool, String, String, Vec<(String, String)>) {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  var fsModule = { real: 1 };\n");
    code.push_str("  function isSafeId(id) { return idPattern.test(id); }\n");
    code.push_str("  var idPattern = /a/;\n");
    code.push_str("  function getIdentity() { return fsModule.real; }\n");
    code.push_str("  function nextValue() { return agentValue; }\n");
    code.push_str(&format!("  {identity_statement}\n"));
    code.push_str("  var agentValue = 2;\n");
    code.push_str("  console.log(\"value \" + nextValue() + isSafeId(\"a\") + identity);\n");
    let mut order = vec![
        "hex-id.js",
        "hex-id.js",
        "session.js",
        "session.js",
        "session.js",
        reader,
        reader,
        "main.js",
    ];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("main.js");
    }
    code.push_str("});\n");
    emit_and_run(&code, &order)
}

/// A function CALLED at load runs its body at load. agent.js calls
/// session.js's `getIdentity` while session.js is still in its header.
/// The function is hoisted, so the call itself works, but its body reads
/// hex-id.js through session.js's require binding, which is not bound
/// yet: `Cannot access 'hexId' before initialization`. The simulated
/// load counts what a load-time call's body needs, and the files on that
/// load stack load their lazily used files on first use.
#[test]
fn a_function_called_at_load_in_a_file_mid_load_finds_its_require_binding() {
    let (ok, stdout, stderr, _) = run_mid_load_reader("agent.js", "var identity = getIdentity();");
    assert!(ok, "the tree crashed at load:\n{stderr}");
    assert_eq!(stdout, "value 2true1\n");
}

/// The same call from path.js, which session.js requires AFTER hex-id.js:
/// the require binding is bound, but hex-id.js's body has not run, so
/// the value the function reads there is still `undefined`.
#[test]
fn a_function_called_at_load_finds_the_values_its_body_reads() {
    let (ok, stdout, stderr, _) = run_mid_load_reader("path.js", "var identity = getIdentity();");
    assert!(ok, "the tree crashed at load:\n{stderr}");
    assert_eq!(stdout, "value 2true1\n");
}

/// What a called function needs counts through the functions it calls.
#[test]
fn a_function_called_at_load_is_followed_through_its_own_calls() {
    let statement = "var identity = (function viaIsSafe() { return isSafeId(\"a\") ? 1 : 0; })();";
    let (ok, stdout, stderr, _) = run_mid_load_reader("agent.js", statement);
    assert!(ok, "the tree crashed at load:\n{stderr}");
    assert_eq!(stdout, "value 2true1\n");
}

/// A function only READ at load (stored, not called) runs nothing: the
/// requires stay in the header.
#[test]
fn a_function_only_stored_at_load_defers_nothing() {
    let statement = "var identity = [getIdentity].length;";
    let (ok, stdout, stderr, files) = run_mid_load_reader("agent.js", statement);
    assert!(ok, "{stderr}");
    assert_eq!(stdout, "value 2true1\n");
    assert!(
        files.iter().all(|(_, text)| !text.contains("new Proxy")),
        "nothing loads on first use"
    );
}

/// No load-order hazard: the requires stay in the header, byte for byte
/// as before (the frozen vectors above hold every other shape).
#[test]
fn without_a_load_order_hazard_requires_stay_in_the_header() {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  var helperH = function () { return 41; };\n");
    code.push_str("  var valueB = helperH();\n");
    code.push_str("  console.log(\"value \" + (valueB + 1));\n");
    let mut order = vec!["a.js", "b.js", "b.js"];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("a.js");
    }
    code.push_str("});\n");
    let (ok, stdout, stderr, files) = emit_and_run(&code, &order);
    assert!(ok, "{stderr}");
    assert_eq!(stdout, "value 42\n");
    let b = &files.iter().find(|(p, _)| p == "b.js").expect("b.js").1;
    assert!(
        b.find("require(\"./a.js\")") < b.find("var valueB"),
        "header require:\n{b}"
    );
}

#[test]
fn every_ts_vector_replays_byte_for_byte() {
    let vectors: Vec<Value> = serde_json::from_str(VECTORS).expect("vectors");
    assert!(vectors.len() >= 40, "the probe's fixture set shrank");
    let mut failures = Vec::new();
    for v in &vectors {
        if let Err(e) = replay(v) {
            failures.push(format!("[{}] {e}", v["name"].as_str().unwrap_or("?")));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The require line `importer` writes for `module` in an emitted tree.
fn require_line_of(files: &[(String, String)], importer: &str, module_rel: &str) -> String {
    let text = &files
        .iter()
        .find(|(p, _)| p == importer)
        .expect("importer")
        .1;
    text.lines()
        .find(|l| l.contains(&format!("require(\"{module_rel}\")")))
        .unwrap_or_else(|| panic!("{importer} has no require of {module_rel}:\n{text}"))
        .to_string()
}

/// The validatePathVal case (2.1.216): ONE
/// importer gained a local named like the module's alias, and the alias
/// widened in all 91 importers. Each importer now chooses its own alias:
/// only the importer holding the clashing name widens.
fn validate_path_val_fixture() -> (String, Vec<&'static str>) {
    shadowing_fixture(
        "",
        "var validatePathVal = checkPath(r); return validatePathVal;",
    )
}

/// The fixture with `a_local` in a.js's function body and `rule_body` in
/// parse-tool-rule.js's.
fn shadowing_fixture(a_local: &str, rule_body: &str) -> (String, Vec<&'static str>) {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  var checkPath = function (p) { return p.length > 0; };\n");
    code.push_str(&format!(
        "  function useA() {{ {a_local} return checkPath(\"a\"); }}\n"
    ));
    code.push_str("  var useB = checkPath(\"b\");\n");
    code.push_str(&format!("  function parseRule(r) {{ {rule_body} }}\n"));
    let mut order = vec![
        "src/validatePathVal.js",
        "src/a.js",
        "src/b.js",
        "src/parse-tool-rule.js",
    ];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("pad/fill.js");
    }
    code.push_str("});\n");
    (code, order)
}

#[test]
fn a_clash_in_one_importer_widens_only_that_importers_alias() {
    let (code, order) = validate_path_val_fixture();
    let tree = emit_tree(&code, &order);
    assert_eq!(
        require_line_of(&tree.files, "src/a.js", "./validatePathVal.js"),
        "const validatePathVal = require(\"./validatePathVal.js\");"
    );
    assert_eq!(
        require_line_of(&tree.files, "src/b.js", "./validatePathVal.js"),
        "const validatePathVal = require(\"./validatePathVal.js\");"
    );
    assert_eq!(
        require_line_of(
            &tree.files,
            "src/parse-tool-rule.js",
            "./validatePathVal.js"
        ),
        "const srcValidatePathVal = require(\"./validatePathVal.js\");"
    );
}

/// A local with the alias's name blocks the alias only where the module
/// is read inside that local's scope.
#[test]
fn a_local_outside_every_read_of_the_module_leaves_the_alias_alone() {
    let (code, order) = shadowing_fixture(
        "",
        "return [r].map(function (validatePathVal) { return validatePathVal; }).concat(checkPath(r));",
    );
    let tree = emit_tree(&code, &order);
    assert_eq!(
        require_line_of(
            &tree.files,
            "src/parse-tool-rule.js",
            "./validatePathVal.js"
        ),
        "const validatePathVal = require(\"./validatePathVal.js\");"
    );
    let (code, order) = shadowing_fixture(
        "",
        "return [r].map(function (validatePathVal) { return checkPath(validatePathVal); });",
    );
    let tree = emit_tree(&code, &order);
    assert_eq!(
        require_line_of(
            &tree.files,
            "src/parse-tool-rule.js",
            "./validatePathVal.js"
        ),
        "const srcValidatePathVal = require(\"./validatePathVal.js\");"
    );
}

/// A warm hop carries each importer's OWN prior alias, read from its own
/// require line in the prior tree: parse-tool-rule.js keeps its widened
/// alias after the shadowing local is gone (stable per file), and when
/// a.js gains the clashing local next, only a.js's alias moves.
#[test]
fn each_importer_carries_its_own_prior_alias() {
    let (code, order) = validate_path_val_fixture();
    let v1 = emit_tree(&code, &order);
    let read = |tree: &super::RunnableTree| {
        let files: Vec<String> = tree.files.iter().map(|(p, _)| p.clone()).collect();
        crate::emit::import_alias::read_prior_import_aliases(&files, |f| {
            tree.files
                .iter()
                .find(|(p, _)| p == f)
                .map(|(_, t)| t.clone())
        })
    };
    let (code2, order2) = shadowing_fixture("", "return checkPath(r);");
    let v2 = emit_tree_with_prior(&code2, &order2, Some(&read(&v1)));
    let rule = "src/parse-tool-rule.js";
    let m = "./validatePathVal.js";
    assert_eq!(
        require_line_of(&v2.files, rule, m),
        "const srcValidatePathVal = require(\"./validatePathVal.js\");"
    );
    assert_eq!(
        require_line_of(&v2.files, "src/a.js", m),
        "const validatePathVal = require(\"./validatePathVal.js\");"
    );
    let (code3, order3) = shadowing_fixture("var validatePathVal = 0;", "return checkPath(r);");
    let v3 = emit_tree_with_prior(&code3, &order3, Some(&read(&v2)));
    assert_eq!(
        require_line_of(&v3.files, "src/a.js", m),
        "const srcValidatePathVal = require(\"./validatePathVal.js\");"
    );
    assert_eq!(
        require_line_of(&v3.files, "src/b.js", m),
        "const validatePathVal = require(\"./validatePathVal.js\");"
    );
    assert_eq!(
        require_line_of(&v3.files, rule, m),
        "const srcValidatePathVal = require(\"./validatePathVal.js\");"
    );
}

/// A top-level statement is written as if printed at its own depth
/// in its file — column 0, its body one level in — never with the
/// indentation it had nested in the bundle's wrapper (`function f() {` at
/// column 0, the body at 4, the closing `}` at 2). A template literal's
/// lines and a string's continuation lines are content and stay byte for
/// byte; a rewritten (cross-file) statement is re-indented the same way.
#[test]
fn statements_are_written_at_their_own_depth_with_literal_lines_kept() {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  function helperH(a) {\n");
    code.push_str("    if (a) {\n");
    code.push_str("      return `line one\n    kept as is\n${a}\n        too`;\n");
    code.push_str("    }\n");
    code.push_str("    return \"x\\\n    continued\";\n");
    code.push_str("  }\n");
    code.push_str("  var valueB = {\n");
    code.push_str("    run: function () {\n");
    code.push_str("      return helperH(1);\n");
    code.push_str("    }\n");
    code.push_str("  };\n");
    let mut order = vec!["a.js", "b.js"];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("a.js");
    }
    code.push_str("});\n");
    let tree = emit_tree(&code, &order);
    let file = |p: &str| tree.files.iter().find(|(f, _)| f == p).expect(p).1.clone();
    let a = file("a.js");
    let want_a = "function helperH(a) {\n  if (a) {\n    return `line one\n    kept as is\n${a}\n        too`;\n  }\n  return \"x\\\n    continued\";\n}\n";
    assert!(a.contains(want_a), "a.js:\n{a}");
    let b = file("b.js");
    let want_b = "var valueB = {\n  run: function () {\n    return (0, a.helperH)(1);\n  }\n};\n";
    assert!(b.contains(want_b), "b.js:\n{b}");
}

/// The entry's require lines, in order.
fn entry_modules(files: &[(String, String)]) -> Vec<String> {
    let entry = &files
        .iter()
        .find(|(p, _)| p == "index.js")
        .expect("entry")
        .1;
    crate::emit::entry_order::parse_entry_modules(entry).expect("an emitted entry")
}

/// The entry keeps the prior tree's order for files whose load is
/// effect-free — the bundle moving a module is not a source change — while
/// files with load-time effects keep their bundle order relative to each
/// other (their effects run in the same order as without a prior).
#[test]
fn the_entry_keeps_the_prior_order_except_for_load_time_effects() {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  var valueA = 1;\n");
    code.push_str("  console.log(\"first\");\n");
    code.push_str("  var valueC = 3;\n");
    code.push_str("  console.log(\"second\");\n");
    code.push_str("  var valueE = 5;\n");
    let mut order = vec!["a.js", "b.js", "c.js", "d.js", "e.js"];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("e.js");
    }
    code.push_str("});\n");
    let fresh = emit_tree(&code, &order);
    assert_eq!(
        entry_modules(&fresh.files),
        ["a.js", "b.js", "c.js", "d.js", "e.js"],
        "no prior: bundle order"
    );
    let prior: Vec<String> = ["e.js", "d.js", "c.js", "b.js", "a.js"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let tree = emit_tree_with_priors(&code, &order, None, Some(&prior));
    // a, c, e are effect-free and take the prior's order (e, c, a); each
    // effect file follows its bundle predecessor's slot (d after c, b after
    // a), and the two fill those slots in bundle order (b before d).
    assert_eq!(
        entry_modules(&tree.files),
        ["e.js", "c.js", "b.js", "a.js", "d.js"]
    );
}

#[test]
fn every_emitted_file_records_the_lines_of_each_statement() {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  var helperH = function () {\n    return 41;\n  };\n");
    code.push_str("  var valueB = helperH();\n");
    code.push_str("  console.log(\"value \" + (valueB + 1));\n");
    let mut order = vec!["a.js", "b.js", "b.js"];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("a.js");
    }
    code.push_str("});\n");
    let tree = emit_tree(&code, &order);
    assert_eq!(tree.lines.len(), 2);
    for lines in &tree.lines {
        let text = &tree.files.iter().find(|(p, _)| *p == lines.path).unwrap().1;
        assert_eq!(
            lines.total() as usize,
            text.lines().count(),
            "{}",
            lines.path
        );
    }
    let a = tree.lines.iter().find(|l| l.path == "a.js").unwrap();
    assert_eq!(a.statements[0], (0, 3));
    let b = tree.lines.iter().find(|l| l.path == "b.js").unwrap();
    let text = &tree.files.iter().find(|(p, _)| p == "b.js").unwrap().1;
    let first = text.lines().nth(b.header_lines as usize).unwrap();
    assert_eq!(first, "var valueB = (0, a.helperH)();", "{text}");
}

/// Three lazy modules, `c` starting `a` and `b` before its own code.
fn three_inits(c_calls: &str) -> (String, Vec<&'static str>) {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  var once = fn => {\n    var done;\n    return () => {\n      if (!done) {\n        done = 1;\n        fn();\n      }\n    };\n  };\n");
    code.push_str("  var initA = once(() => {\n    console.log(\"a\");\n  });\n");
    code.push_str("  var initB = once(() => {\n    console.log(\"b\");\n  });\n");
    code.push_str(&format!(
        "  var initC = once(() => {{\n{c_calls}    console.log(\"c\");\n  }});\n"
    ));
    code.push_str("  initC();\n");
    let mut order = vec!["h.js", "a.js", "b.js", "c.js", "c.js"];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("h.js");
    }
    code.push_str("});\n");
    (code, order)
}

fn file<'t>(files: &'t [(String, String)], path: &str) -> &'t str {
    &files.iter().find(|(p, _)| p == path).expect(path).1
}

#[test]
fn the_inits_a_module_starts_first_are_listed_in_the_load_order_file() {
    let (code, order) = three_inits("    initB();\n    initA();\n");
    let (ok, stdout, stderr, files) = emit_and_run(&code, &order);
    assert!(ok, "{stderr}");
    assert_eq!(stdout, "b\na\nc\n");
    let c = file(&files, "c.js");
    assert!(!c.contains("initA") && !c.contains("a.js"), "{c}");
    assert!(c.contains("  (0, loadOrder.beforeC)();\n"), "{c}");
    let list = file(&files, ".humanify/load-order.js");
    let (b, a) = (
        list.find("    require(\"../b.js\").initB();\n"),
        list.find("    require(\"../a.js\").initA();\n"),
    );
    assert!(b.is_some() && b < a, "{list}");
}

#[test]
fn a_module_that_starts_nothing_first_reads_no_load_order() {
    let (code, order) = three_inits("");
    let (ok, stdout, _, files) = emit_and_run(&code, &order);
    assert!(ok);
    assert_eq!(stdout, "c\n");
    assert!(!file(&files, "c.js").contains("loadOrder"));
    assert!(files.iter().all(|(p, _)| !p.ends_with("load-order.js")));
}

#[test]
fn a_file_records_the_lines_its_start_list_gave_up() {
    let (code, order) = three_inits("    initB();\n    initA();\n");
    let tree = emit_tree(&code, &order);
    let c = tree.lines.iter().find(|l| l.path == "c.js").unwrap();
    assert_eq!(
        c.total() as usize,
        file(&tree.files, "c.js").lines().count()
    );
    assert_eq!(c.lifted, [(3, 1, 2)]);
}
