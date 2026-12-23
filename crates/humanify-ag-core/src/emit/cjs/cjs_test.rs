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
use crate::emit::startup_place::{PriorFile, PriorFunction, PriorStartup, statement_key};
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
        prior_startup: None,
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
    emit_tree_after(code, order, prior, prior_entry, None)
}

/// A previous tree: where its files hold their startup statements, and
/// the statements each file holds, in written order.
type After<'a> = (&'a PriorStartup, &'a [(String, Vec<usize>)]);

/// The tree written after a tree whose files hold their startup
/// statements as `prior_startup` says and their statements in the order
/// `written` (per file, statement indexes).
fn emit_tree_after(
    code: &str,
    order: &[&str],
    prior: Option<&PriorImportAliases>,
    prior_entry: Option<&[String]>,
    after: Option<After<'_>>,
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
    let mut emit_hashes = input.hashes.clone();
    for (path, written) in after.map_or(&[][..], |a| a.1) {
        let slots = (0..order.len()).filter(|slot| &order[*slot] == path);
        for (slot, statement) in slots.zip(written) {
            emit_hashes[slot].clone_from(&input.hashes[*statement]);
        }
    }
    emit_runnable_cjs(&RunnableInput {
        layout: crate::toolchain::BundleLayout::SingleWrapperFunction,
        code,
        semantic: ingest.semantic(),
        scopes: &scopes,
        wrapper: &view,
        files: &files,
        order: &order,
        emit_hashes: &emit_hashes,
        emit_names: &[],
        prior_aliases: prior,
        prior_entry,
        prior_startup: after.map(|a| a.0),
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

/// The files of `files` that load a file on first use.
fn files_loading_on_first_use(files: &[(String, String)]) -> Vec<&str> {
    (files.iter())
        .filter(|(_, text)| text.contains("new Proxy"))
        .map(|(path, _)| path.as_str())
        .collect()
}

/// a.js, c.js, d.js and b.js each need the next one only inside a
/// function, and b.js runs a.js's helper at load. Once a.js loads c.js on
/// first use its body has run before b.js loads, so c.js and d.js keep
/// their requires in the header.
#[test]
fn only_the_file_read_mid_load_loads_its_lazy_deps_on_first_use() {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  var helperH = function () { return 41; };\n");
    code.push_str("  function useC() { return valueC + useD(); }\n");
    code.push_str("  var valueC = 1;\n");
    code.push_str("  function useD() { return valueD + useB(); }\n");
    code.push_str("  var valueD = 0;\n");
    code.push_str("  function useB() { return valueB; }\n");
    code.push_str("  var valueB = helperH();\n");
    code.push_str("  console.log(\"value \" + useC());\n");
    let mut order = vec![
        "a.js", "a.js", "c.js", "c.js", "d.js", "d.js", "b.js", "main.js",
    ];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("main.js");
    }
    code.push_str("});\n");
    let (ok, stdout, stderr, files) = emit_and_run(&code, &order);
    assert!(ok, "the tree crashed at load:\n{stderr}");
    assert_eq!(stdout, "value 42\n");
    assert_eq!(files_loading_on_first_use(&files), ["a.js"]);
}

/// a.js reads c.js at load, so it has to load c.js in its header; c.js
/// needs b.js only inside a function, and b.js runs a.js's helper at
/// load. The load of b.js is the one that can wait, and it is c.js's.
#[test]
fn a_file_that_must_load_the_next_one_first_passes_the_wait_on() {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  var helperH = function () { return 40; };\n");
    code.push_str("  var valueC = 1;\n");
    code.push_str("  var valueA = valueC + 1;\n");
    code.push_str("  function useD() { return valueD; }\n");
    code.push_str("  function useB() { return valueB; }\n");
    code.push_str("  var valueB = helperH();\n");
    code.push_str("  var valueD = 0;\n");
    code.push_str("  console.log(\"value \" + (useB() + valueA + useD()));\n");
    let mut order = vec![
        "a.js", "c.js", "a.js", "a.js", "c.js", "b.js", "d.js", "main.js",
    ];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("main.js");
    }
    code.push_str("});\n");
    let (ok, stdout, stderr, files) = emit_and_run(&code, &order);
    assert!(ok, "the tree crashed at load:\n{stderr}");
    assert_eq!(stdout, "value 42\n");
    assert_eq!(files_loading_on_first_use(&files), ["c.js"]);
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

/// Two lazy modules and a caller: `a` holds three statements, or two
/// when `n` took the middle one.
fn startup_modules(a: &str, n: &str) -> (String, Vec<&'static str>) {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  var once = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n");
    code.push_str("  var first, second, third;\n");
    code.push_str(&format!("  var initN = once(() => {{\n{n}  }});\n"));
    code.push_str(&format!("  var initA = once(() => {{\n{a}  }});\n"));
    code.push_str("  initA();\n");
    code.push_str("  console.log(first, second, third);\n");
    let mut order = vec!["h.js", "h.js", "m.js", "m.js", "z.js", "z.js"];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("h.js");
    }
    code.push_str("});\n");
    (code, order)
}

const FIRST: &str = "    first = [\n      \"one\"\n    ];\n";
const SECOND: &str = "    second = `two\n  lines`;\n";
const THIRD: &str = "    third = second + \"three\";\n";

/// What `m.js` of a tree records about its startup statements.
fn startup_record(text: &str, functions: &[(&str, &str)]) -> PriorStartup {
    let file = startup_file(text, functions);
    [("m.js".to_string(), file)].into_iter().collect()
}

/// What a file's text holds of startup statements: each function of
/// `functions` (its name and its startup function's) with its statements.
fn startup_file(text: &str, functions: &[(&str, &str)]) -> PriorFile {
    let mut file = PriorFile::default();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((name, init)) = functions.iter().find(|(name, _)| line.contains(*name)) else {
            continue;
        };
        if !(line.starts_with("var ") || line.starts_with("function ")) {
            continue;
        }
        file.functions.push(PriorFunction {
            name: name.to_string(),
            init: init.to_string(),
            head: name == init,
        });
        let at = file.functions.len() - 1;
        let mut statement = String::new();
        while let Some(inner) = lines.next_if(|l| !l.starts_with('}')) {
            statement.push_str(inner);
            statement.push('\n');
            if inner.ends_with(';') && !inner.contains("Part") && !inner.contains("loadOrder") {
                file.statements
                    .push((at, statement_key(statement.trim_end())));
            }
            if inner.ends_with(';') {
                statement.clear();
            }
        }
    }
    file
}

fn write_and_run(files: &[(String, String)], tag: &str) -> (bool, String, String) {
    let dir = std::env::temp_dir().join(format!("humanify-startup-{}-{tag}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    for (path, content) in files {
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
    )
}

/// A release in which `a`'s startup function holds `first`, `second`
/// and `third`, and the next one, in which `n` took `second` and `a`
/// starts `n` first: the first tree, what it records about `m.js`, and
/// the next release's code and files.
fn second_moved(third: &str) -> (super::RunnableTree, PriorStartup, String, Vec<&'static str>) {
    let whole = [FIRST, SECOND, third].concat();
    let (code, order) = startup_modules(&whole, "");
    let before = emit_tree(&code, &order);
    let record = startup_record(
        file(&before.files, "m.js"),
        &[("initA", "initA"), ("initN", "initN")],
    );
    let moved = ["    initN();\n", FIRST, third].concat();
    let (code, order) = startup_modules(&moved, SECOND);
    (before, record, code, order)
}

/// The input moved `second` from `a`'s startup function to `n`'s, which
/// `a` starts first. Its text stays where it stood: `a` is cut there
/// and goes on in a part it calls last, so each function still runs its
/// statements in the input's order.
#[test]
fn a_statement_moved_to_another_startup_function_keeps_its_place() {
    let (before, record, code, order) = second_moved(THIRD);
    let before_m = file(&before.files, "m.js").to_string();
    let plain = emit_tree(&code, &order);
    let n_at = file(&plain.files, "m.js")
        .find("second = `two")
        .expect("second");
    let a_at = file(&plain.files, "m.js").find("first = [").expect("first");
    assert!(
        n_at < a_at,
        "without a previous tree the text follows the input"
    );
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let m = file(&tree.files, "m.js");
    let want = "var initA = (0, h.once)(() => {\n  (0, loadOrder.beforeA)();\n  h.first = [\n    \"one\"\n  ];\n  initAPart2();\n});\nvar initN = (0, h.once)(() => {\n  h.second = `two\n  lines`;\n});\nfunction initAPart2() {\n  h.third = h.second + \"three\";\n}\n";
    assert!(m.ends_with(want), "m.js:\n{m}");
    let kept: Vec<&str> = before_m.lines().filter(|l| l.starts_with("  h.")).collect();
    let now: Vec<&str> = m.lines().filter(|l| l.starts_with("  h.")).collect();
    assert_eq!(kept, now, "every statement line is where it was");
    let (ok, stdout, stderr) = write_and_run(&tree.files, "moved");
    assert!(ok, "{stderr}");
    assert_eq!(stdout, "[ 'one' ] two\n  lines two\n  linesthree\n");
    let (_, plain_out, _) = write_and_run(&plain.files, "plain");
    assert_eq!(stdout, plain_out);
}

/// The next run reads the cut tree and writes the same file.
#[test]
fn a_cut_startup_function_is_written_the_same_on_the_next_run() {
    let (before, record, code, order) = second_moved(THIRD);
    let cut = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let cut_m = file(&cut.files, "m.js");
    let record = startup_record(
        cut_m,
        &[
            ("initAPart2", "initA"),
            ("initA", "initA"),
            ("initN", "initN"),
        ],
    );
    assert_eq!(record["m.js"].functions.len(), 3, "{record:?}");
    let again = emit_tree_after(&code, &order, None, None, Some((&record, &cut.layout)));
    assert_eq!(file(&again.files, "m.js"), cut_m);
}

/// The record of a cut file says which lines of the function each piece
/// holds, and the lines add up to the file.
#[test]
fn a_cut_startup_function_records_the_lines_of_each_piece() {
    let (before, record, code, order) = second_moved(THIRD);
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let m = tree.lines.iter().find(|l| l.path == "m.js").unwrap();
    assert_eq!(
        m.total() as usize,
        file(&tree.files, "m.js").lines().count()
    );
    assert_eq!(m.statements, [(3, 7), (2, 4), (3, 3)]);
    let parts: Vec<_> = m
        .parts
        .iter()
        .map(|p| (p.entry, p.first, p.count, p.name.as_deref(), p.calls_next))
        .collect();
    assert_eq!(
        parts,
        [(0, 0, 5, None, true), (2, 5, 1, Some("initAPart2"), false)]
    );
    assert_eq!(m.lifted, [(3, 1, 1)]);
    // `a` is the first statement the file starts and `n` the second;
    // the last entry is the second piece of `a`.
    assert_eq!(
        m.pieces(),
        Some(vec![Some((0, 0)), Some((1, 0)), Some((0, 1))])
    );
    let whole = tree.lines.iter().find(|l| l.path == "h.js").unwrap();
    assert_eq!(whole.pieces(), None);
    assert_eq!(
        tree.layout.iter().find(|l| l.0 == "m.js").unwrap().1,
        [3, 2]
    );
    let counts = tree.startup;
    assert_eq!(
        (counts.files, counts.functions_in_pieces, counts.pieces),
        (1, 1, 2)
    );
    assert_eq!(counts.files_held_by_load_order, 0);
}

/// A startup function is written whole when a plain function would
/// change what its body means: it reads `this` or `arguments` (through
/// an inner arrow too), returns from its own body, or declares a
/// variable there that a later statement of the body may read.
#[test]
fn a_startup_function_a_plain_function_would_change_is_not_cut() {
    let thirds = [
        "    third = this;\n",
        "    third = () => arguments;\n",
        "    if (first) {\n      return;\n    }\n",
        "    var local = first;\n",
    ];
    for third in thirds {
        let (before, record, code, order) = second_moved(third);
        let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
        let plain = emit_tree(&code, &order);
        assert_eq!(
            file(&tree.files, "m.js"),
            file(&plain.files, "m.js"),
            "{third}"
        );
    }
    // The same statements with one a plain function leaves alone: cut.
    let third = "    third = function () {\n      return this;\n    };\n";
    let (before, record, code, order) = second_moved(third);
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    assert!(file(&tree.files, "m.js").contains("function initAPart2() {"));
}

/// The file starts `n` itself while it loads, so `n`'s startup function
/// has to stand before that line and cannot follow `a`'s first piece.
/// The file is then written as without a previous tree.
#[test]
fn a_file_whose_load_needs_another_order_is_written_as_it_is() {
    let whole = [FIRST, SECOND, THIRD].concat();
    let (code, order) = startup_modules(&whole, "");
    let before = emit_tree(&code, &order);
    let record = startup_record(
        file(&before.files, "m.js"),
        &[("initA", "initA"), ("initN", "initN")],
    );
    let moved = [FIRST, THIRD].concat();
    let (code, mut order) = startup_modules(&moved, SECOND);
    let code = code.replace("  var initA = ", "  initN();\n  var initA = ");
    order.insert(3, "m.js");
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let plain = emit_tree(&code, &order);
    assert_eq!(file(&tree.files, "m.js"), file(&plain.files, "m.js"));
    assert_eq!(tree.startup.files_held_by_load_order, 1);
    assert_eq!(tree.startup.files, 0);
}

/// Two lazy modules in two files and a caller. `a.js` declares `first`,
/// `second` and `third` and holds `a`'s startup function; `n.js` holds
/// `n`'s. The bodies are given.
fn two_file_modules(a: &str, n: &str) -> (String, Vec<&'static str>) {
    let mut code = String::from("(function (exports, require, module) {\n");
    code.push_str("  var once = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n");
    code.push_str("  var first, second, third;\n");
    code.push_str("  var other;\n");
    code.push_str(&format!("  var initN = once(() => {{\n{n}  }});\n"));
    code.push_str(&format!("  var initA = once(() => {{\n{a}  }});\n"));
    code.push_str("  initA();\n");
    code.push_str("  console.log(first, second, third, other);\n");
    let mut order = vec!["h.js", "a.js", "n.js", "n.js", "a.js", "z.js", "z.js"];
    for i in 0..55 {
        code.push_str(&format!("  var pad{i:02} = {i};\n"));
        order.push("h.js");
    }
    code.push_str("});\n");
    (code, order)
}

const OTHER: &str = "    other = \"n\";\n";
/// A statement long enough to be kept in another file.
const LONG: &str = "    second = [\n      \"two\",\n      \"lines\",\n      \"of\",\n      \"text\"\n    ].join(\" \");\n";
/// [`LONG`] as a file holds it.
const LONG_WRITTEN: &str =
    "  second = [\n    \"two\",\n    \"lines\",\n    \"of\",\n    \"text\"\n  ].join(\" \");\n";

/// The first release (`a` sets `first`, `second` and `third`; `n` sets
/// `other`), what its tree records, and the next release, in which the
/// input moved `second` into `n`, which `a` starts first.
fn second_moved_to_another_file(
    n_after: &str,
) -> (super::RunnableTree, PriorStartup, String, Vec<&'static str>) {
    moved_to_another_file(LONG, n_after)
}

/// [`second_moved_to_another_file`] with the statement that sets
/// `second` given.
fn moved_to_another_file(
    second: &str,
    n_after: &str,
) -> (super::RunnableTree, PriorStartup, String, Vec<&'static str>) {
    let whole = ["    initN();\n", FIRST, second, THIRD].concat();
    let (code, order) = two_file_modules(&whole, OTHER);
    let before = emit_tree(&code, &order);
    let record: PriorStartup = [
        (
            "a.js".to_string(),
            startup_file(file(&before.files, "a.js"), &[("initA", "initA")]),
        ),
        (
            "n.js".to_string(),
            startup_file(file(&before.files, "n.js"), &[("initN", "initN")]),
        ),
    ]
    .into_iter()
    .collect();
    let moved = ["    initN();\n", FIRST, THIRD].concat();
    let (code, order) = two_file_modules(&moved, n_after);
    (before, record, code, order)
}

fn statement_lines(text: &str) -> Vec<&str> {
    let set = |l: &&str| {
        ["  first", "  second", "  third", "    \"", "  ]"]
            .iter()
            .any(|s| l.starts_with(s))
    };
    text.lines().filter(set).collect()
}

/// The input moved `second` to `n`'s startup function, which stands in
/// another file. Its text stays in `a.js`, where it stood and where
/// `second` is declared: `n` calls a part of itself that `a.js` exports,
/// and `a` is cut around that part. Every startup function still runs
/// its statements in the input's order.
#[test]
fn a_statement_moved_to_a_startup_function_of_another_file_keeps_its_file() {
    let (before, record, code, order) = second_moved_to_another_file(&[OTHER, LONG].concat());
    let before_a = file(&before.files, "a.js").to_string();
    let plain = emit_tree(&code, &order);
    assert!(
        file(&plain.files, "n.js").contains("a.second = ["),
        "without a previous tree the statement is written in n.js:\n{}",
        file(&plain.files, "n.js")
    );
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let a = file(&tree.files, "a.js");
    let n = file(&tree.files, "n.js");
    let want_a = format!(
        "var first, second, third;\nvar initA = (0, h.once)(() => {{\n  (0, loadOrder.beforeA)();\n  first = [\n    \"one\"\n  ];\n  initAPart2();\n}});\nfunction initNPart2() {{\n{LONG_WRITTEN}}}\nfunction initAPart2() {{\n  third = second + \"three\";\n}}\n"
    );
    assert!(a.ends_with(&want_a), "a.js:\n{a}");
    assert!(
        a.contains("Object.defineProperty(module.exports, \"initNPart2\", { get: () => initNPart2, enumerable: true, configurable: true });"),
        "a.js:\n{a}"
    );
    let want_n = "var other;\nvar initN = (0, h.once)(() => {\n  other = \"n\";\n  (0, a.initNPart2)();\n});\n";
    assert!(n.ends_with(want_n), "n.js:\n{n}");
    assert_eq!(statement_lines(&before_a), statement_lines(a));
    let (ok, stdout, stderr) = write_and_run(&tree.files, "other-file");
    assert!(ok, "{stderr}");
    assert_eq!(
        stdout,
        "[ 'one' ] two lines of text two lines of textthree n\n"
    );
    let (_, plain_out, _) = write_and_run(&plain.files, "other-file-plain");
    assert_eq!(stdout, plain_out);
    let counts = tree.startup;
    assert_eq!(counts.statements_kept_in_another_file, 1);
    assert_eq!(counts.pieces_in_another_file, 1);
    assert_eq!(counts.functions_with_pieces_elsewhere, 1);
    assert_eq!(counts.statements_held_by_load_order, 0);
}

/// A statement that runs after the moved one in `n` is in `n.js`
/// again: the part in `a.js` calls the part of `n` that holds it, and
/// the order `n` runs its statements in is the input's.
#[test]
fn a_part_in_another_file_calls_the_part_that_follows_it() {
    let after = "    other = other + second;\n";
    let (before, record, code, order) =
        second_moved_to_another_file(&[OTHER, LONG, after].concat());
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let a = file(&tree.files, "a.js");
    let n = file(&tree.files, "n.js");
    assert!(
        a.contains(&format!(
            "function initNPart2() {{\n{LONG_WRITTEN}  (0, n.initNPart3)();\n}}\n"
        )),
        "a.js:\n{a}"
    );
    assert!(
        n.ends_with(
            "  (0, a.initNPart2)();\n});\nfunction initNPart3() {\n  other = other + a.second;\n}\n"
        ),
        "n.js:\n{n}"
    );
    let (ok, stdout, stderr) = write_and_run(&tree.files, "calls-next");
    assert!(ok, "{stderr}");
    let plain = emit_tree(&code, &order);
    let (_, plain_out, _) = write_and_run(&plain.files, "calls-next-plain");
    assert_eq!(stdout, plain_out);
    assert_eq!(
        stdout,
        "[ 'one' ] two lines of text two lines of textthree ntwo lines of text\n"
    );
}

/// What the two files of a tree with a part in another file record.
fn record_with_part(tree: &super::RunnableTree) -> PriorStartup {
    let a = startup_file(
        file(&tree.files, "a.js"),
        &[
            ("initAPart2", "initA"),
            ("initNPart2", "initN"),
            ("initA", "initA"),
        ],
    );
    let n = startup_file(
        file(&tree.files, "n.js"),
        &[("initNPart3", "initN"), ("initN", "initN")],
    );
    [("a.js".to_string(), a), ("n.js".to_string(), n)]
        .into_iter()
        .collect()
}

/// The next run reads the tree with the part in `a.js` and writes the
/// same two files.
#[test]
fn a_part_in_another_file_is_written_the_same_on_the_next_run() {
    let after = "    other = other + second;\n";
    let (before, record, code, order) =
        second_moved_to_another_file(&[OTHER, LONG, after].concat());
    let cut = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let record = record_with_part(&cut);
    assert_eq!(record["a.js"].functions.len(), 3, "{record:?}");
    let again = emit_tree_after(&code, &order, None, None, Some((&record, &cut.layout)));
    assert_eq!(file(&again.files, "a.js"), file(&cut.files, "a.js"));
    assert_eq!(file(&again.files, "n.js"), file(&cut.files, "n.js"));
}

/// When the input moves the statement back into `a`, the part in
/// `a.js` goes and the statement line stays where it is.
#[test]
fn a_statement_that_comes_back_to_its_file_stays_in_place() {
    let (before, record, code, order) = second_moved_to_another_file(&[OTHER, LONG].concat());
    let cut = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let record = record_with_part(&cut);
    let whole = ["    initN();\n", FIRST, LONG, THIRD].concat();
    let (code, order) = two_file_modules(&whole, OTHER);
    let back = emit_tree_after(&code, &order, None, None, Some((&record, &cut.layout)));
    assert_eq!(
        statement_lines(file(&cut.files, "a.js")),
        statement_lines(file(&back.files, "a.js"))
    );
    assert!(!file(&back.files, "a.js").contains("initNPart2"));
    assert!(!file(&back.files, "n.js").contains("Part"));
    let (ok, stdout, stderr) = write_and_run(&back.files, "back");
    assert!(ok, "{stderr}");
    assert_eq!(
        stdout,
        "[ 'one' ] two lines of text two lines of textthree n\n"
    );
}

/// The files record each piece: the part in `a.js` is an entry of
/// `n`'s statement with the lines it holds, and a file with a piece of
/// a function another file holds too says so for the rename carry.
#[test]
fn a_part_in_another_file_is_recorded_with_its_lines() {
    let after = "    other = other + second;\n";
    let (before, record, code, order) =
        second_moved_to_another_file(&[OTHER, LONG, after].concat());
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    for path in ["a.js", "n.js"] {
        let lines = tree.lines.iter().find(|l| l.path == path).unwrap();
        let text = file(&tree.files, path);
        assert_eq!(lines.total() as usize, text.lines().count(), "{path}");
    }
    let a = tree.lines.iter().find(|l| l.path == "a.js").unwrap();
    let parts: Vec<_> = a
        .parts
        .iter()
        .map(|p| {
            (
                p.entry,
                p.first,
                p.count,
                p.name.as_deref(),
                p.nth,
                p.calls_next,
            )
        })
        .collect();
    // `var first…`, `a` (cut), the part of `n` (statement 3), `a`'s part.
    assert_eq!(
        a.statements.iter().map(|s| s.0).collect::<Vec<_>>(),
        [1, 4, 3, 4]
    );
    assert_eq!(
        parts,
        [
            (1, 0, 5, None, 0, true),
            (2, 2, 6, Some("initNPart2"), 1, true),
            (3, 5, 1, Some("initAPart2"), 1, false),
        ]
    );
    let n = tree.lines.iter().find(|l| l.path == "n.js").unwrap();
    let parts: Vec<_> = n
        .parts
        .iter()
        .map(|p| {
            (
                p.entry,
                p.first,
                p.count,
                p.name.as_deref(),
                p.nth,
                p.calls_next,
            )
        })
        .collect();
    assert_eq!(
        parts,
        [
            (1, 0, 2, None, 0, true),
            (2, 8, 1, Some("initNPart3"), 2, false)
        ]
    );
    // `a` is whole in a.js; the entries of `n` name no place for a
    // rename, in either file.
    assert_eq!(
        a.pieces(),
        Some(vec![Some((0, 0)), Some((1, 0)), None, Some((1, 1))])
    );
    assert_eq!(n.pieces(), Some(vec![Some((0, 0)), None, None]));
}

/// A startup function a plain function would change keeps every
/// statement in its own file.
#[test]
fn a_startup_function_that_is_not_cut_keeps_its_statements() {
    let (before, record, code, order) =
        second_moved_to_another_file(&[OTHER, LONG, "    other = this;\n"].concat());
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    assert!(file(&tree.files, "n.js").contains("a.second = ["));
    assert_eq!(tree.startup.statements_kept_in_another_file, 0);
}

/// `a.js` reads `n.js` while it loads and `n.js` starts `n` while it
/// loads: with the part in `a.js`, `n` would call into a file that is
/// still loading its requires, and the part reads one of them. The tree
/// is then written with every statement in its startup function's file,
/// and the statement counted.
#[test]
fn a_part_the_load_does_not_allow_is_not_made() {
    let second =
        "    second = [\n      once,\n      once,\n      once,\n      once\n    ].length;\n";
    let (before, record, code, order) = moved_to_another_file(second, &[OTHER, second].concat());
    let code = code.replace(
        "  var initA = ",
        "  initN();\n  var probe = other;\n  var initA = ",
    );
    let mut order = order;
    order.insert(4, "n.js");
    order.insert(5, "a.js");
    let plain = emit_tree(&code, &order);
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    assert_eq!(file(&tree.files, "n.js"), file(&plain.files, "n.js"));
    assert!(file(&tree.files, "n.js").contains("a.second = [\n    h.once,"));
    assert_eq!(tree.startup.statements_kept_in_another_file, 0);
    assert_eq!(tree.startup.statements_held_by_load_order, 1);
    let (ok, stdout, stderr) = write_and_run(&tree.files, "held");
    assert!(ok, "{stderr}");
    let (_, plain_out, _) = write_and_run(&plain.files, "held-plain");
    assert_eq!(stdout, plain_out);
}

/// A moved statement that sets no name goes with the statement beside
/// it when the previous tree's file holds its text as it is: here it
/// reads only names `a.js` declares.
#[test]
fn a_statement_that_sets_no_name_stays_with_the_statement_beside_it() {
    let extra = "    console.log(second.length);\n";
    let moved = [LONG, extra].concat();
    let (before, record, code, order) = moved_to_another_file(&moved, &[OTHER, &moved].concat());
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let a = file(&tree.files, "a.js");
    assert!(
        a.contains(&format!(
            "function initNPart2() {{\n{LONG_WRITTEN}  console.log(second.length);\n}}\n"
        )),
        "a.js:\n{a}"
    );
    assert_eq!(tree.startup.statements_kept_in_another_file, 2);
    let (ok, stdout, stderr) = write_and_run(&tree.files, "beside");
    assert!(ok, "{stderr}");
    let plain = emit_tree(&code, &order);
    let (_, plain_out, _) = write_and_run(&plain.files, "beside-plain");
    assert_eq!(stdout, plain_out);
}

/// The next release of [`moved_to_another_file`] when the binding
/// `third` also took a new name, `fourth`, and its statement changed:
/// `n` runs `n_after`, and `a` what is left.
fn third_renamed(n_after: &str, a_after: &str) -> (String, Vec<&'static str>) {
    let (code, order) = two_file_modules(&["    initN();\n", FIRST, a_after].concat(), n_after);
    let code = code
        .replace("var first, second, third;", "var first, second, fourth;")
        .replace("second, third, other);", "second, fourth, other);");
    (code, order)
}

const FOURTH: &str = "    fourth = second + \"four\";\n";

/// A moved statement that sets a name its file declares and no startup
/// statement of the previous tree sets (the binding took a new name
/// because its statement changed) goes with the kept statement beside
/// it: the file that declares the name is where its text stood.
#[test]
fn a_statement_that_sets_a_new_name_of_the_file_stays_with_the_statement_beside_it() {
    let (before, record, _, _) = second_moved_to_another_file(&[OTHER, LONG].concat());
    let (code, order) = third_renamed(&[OTHER, LONG, FOURTH].concat(), "");
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let a = file(&tree.files, "a.js");
    assert!(
        a.contains(&format!(
            "function initNPart2() {{\n{LONG_WRITTEN}  fourth = second + \"four\";\n}}\n"
        )),
        "a.js:\n{a}"
    );
    assert_eq!(tree.startup.statements_kept_in_another_file, 2);
    let (ok, stdout, stderr) = write_and_run(&tree.files, "new-name");
    assert!(ok, "{stderr}");
    let plain = emit_tree(&code, &order);
    let (_, plain_out, _) = write_and_run(&plain.files, "new-name-plain");
    assert_eq!(stdout, plain_out);
}

/// Such a statement is kept only beside a kept one, and only when the
/// name is new: a name some startup statement of the previous tree set,
/// in any file, had its text there.
#[test]
fn a_statement_that_sets_a_new_name_goes_with_its_function_without_more() {
    let (before, record, _, _) = second_moved_to_another_file(&[OTHER, LONG].concat());
    // Not beside a kept statement: `second` stayed in `a`.
    let (code, order) = third_renamed(&[OTHER, FOURTH].concat(), LONG);
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let n = file(&tree.files, "n.js");
    assert!(n.contains("a.fourth = a.second + \"four\";"), "n.js:\n{n}");
    assert_eq!(tree.startup.statements_kept_in_another_file, 0);
    // The previous tree set the name through the file's require.
    let (code, order) = third_renamed(&[OTHER, LONG, FOURTH].concat(), "");
    let mut through = record.clone();
    let in_n = through.get_mut("n.js").unwrap();
    in_n.statements
        .push((0, "a.fourth = a.second + \"four\";".to_string()));
    let tree = emit_tree_after(&code, &order, None, None, Some((&through, &before.layout)));
    let n = file(&tree.files, "n.js");
    assert!(n.contains("a.fourth = a.second + \"four\";"), "n.js:\n{n}");
    assert_eq!(tree.startup.statements_kept_in_another_file, 1);
}

/// One that reads a name of another file does not: the previous tree's
/// file holds it under another text, and nothing says it is the same.
#[test]
fn a_statement_whose_text_the_previous_file_does_not_hold_stays() {
    let extra = "    console.log(second.length, other);\n";
    let moved = [LONG, extra].concat();
    let (before, record, code, order) = moved_to_another_file(&moved, &[OTHER, &moved].concat());
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    assert!(
        file(&tree.files, "n.js").contains("console.log(a.second.length, other);"),
        "n.js:\n{}",
        file(&tree.files, "n.js")
    );
    assert_eq!(tree.startup.statements_kept_in_another_file, 1);
}

/// The statement is kept only on the previous tree's word: when the
/// previous `a.js` does not set `second` in a startup statement, or
/// sets it in two, nothing says where the statement stood, and it is
/// written in its startup function's file.
#[test]
fn a_statement_the_previous_file_does_not_hold_once_goes_with_its_function() {
    let (before, record, code, order) = second_moved_to_another_file(&[OTHER, LONG].concat());
    let sets_second = |s: &(usize, String)| s.1.starts_with("second = ");
    let mut without = record.clone();
    without
        .get_mut("a.js")
        .unwrap()
        .statements
        .retain(|s| !sets_second(s));
    let mut twice = record.clone();
    let again = record["a.js"]
        .statements
        .iter()
        .find(|s| sets_second(s))
        .unwrap()
        .clone();
    twice.get_mut("a.js").unwrap().statements.push(again);
    for record in [without, twice] {
        let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
        assert!(file(&tree.files, "n.js").contains("a.second = ["));
        assert_eq!(tree.startup.statements_kept_in_another_file, 0);
        assert_eq!(tree.startup.statements_held_by_load_order, 0);
    }
}

/// A part costs lines of its own: the function around it, its export,
/// the call, and the cut of each function it stands in. A run of
/// statements shorter than that is written with its startup function.
#[test]
fn a_short_statement_goes_with_its_function() {
    let (before, record, code, order) = moved_to_another_file(SECOND, &[OTHER, SECOND].concat());
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    assert!(
        file(&tree.files, "n.js").contains("a.second = `two"),
        "n.js:\n{}",
        file(&tree.files, "n.js")
    );
    assert_eq!(tree.startup.statements_kept_in_another_file, 0);
    assert_eq!(tree.startup.statements_held_by_load_order, 0);
}

/// A short part the previous tree already has is not taken back: the
/// lines it costs are paid.
#[test]
fn a_short_part_the_previous_tree_has_stays() {
    let (before, mut record, code, order) =
        moved_to_another_file(SECOND, &[OTHER, SECOND].concat());
    let in_a = record.get_mut("a.js").unwrap();
    let second = in_a
        .statements
        .iter()
        .position(|s| s.1.starts_with("second = "));
    in_a.functions.push(PriorFunction {
        name: "initNPart2".to_string(),
        init: "initN".to_string(),
        head: false,
    });
    in_a.statements[second.unwrap()].0 = in_a.functions.len() - 1;
    let tree = emit_tree_after(&code, &order, None, None, Some((&record, &before.layout)));
    let a = file(&tree.files, "a.js");
    let want = "function initNPart2() {\n  second = `two\n  lines`;\n}\n";
    assert!(a.contains(want), "a.js:\n{a}");
    assert_eq!(tree.startup.statements_kept_in_another_file, 1);
}
