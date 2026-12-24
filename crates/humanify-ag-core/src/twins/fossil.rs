//! The Bun module fossils. The twins' module-scoped tier
//! (`gates::pair_by_module_context`) reads the extraction while the split's
//! assignment half reads the whole `FossilExtract`. The grammar: every
//! lazily-forceable source file compiles to a CONTIGUOUS wrapper segment
//! terminated by its `__esm` init definition; the init's leading zero-arg
//! init calls are that file's imports.
//!
//! Substrate: the statements' ESTree JSON (the inventory's retained
//! values — the same subtrees the statement hashes were computed from);
//! the walk reads node types the JSON carries verbatim.

use crate::hash::binding_code::{binding_code, is_start_up_call};
use crate::ingest::{node_type, unparen_json};
use std::collections::{HashMap, HashSet};

use serde_json::Value;

/// One fossil module.
#[derive(Debug, Clone)]
pub struct FossilModule {
    /// Wrapper index of the init def — the segment terminator.
    pub init_index: usize,
    /// The init's (the lazy-init wrapper's) binding name, as the text
    /// spells it — the module name's record once the naming stage's module
    /// step named it (`place::stems::module_stem_of_wrapper`).
    pub init_name: String,
    /// Wrapper indexes of the segment, contiguous, init included.
    pub statements: Vec<usize>,
    /// The statements of the segment that are the init's own module's,
    /// init included. A module that runs no code has no init, so its
    /// statements stand in the segment of the next module that has one:
    /// they are filed there when nothing better is known, and say nothing
    /// about which module the init's is.
    pub own_statements: Vec<usize>,
    /// Rename-blind statement hashes of the segment, SORTED: which
    /// statements it holds, the init included.
    pub hashes: Vec<String>,
    /// What the module is across versions, SORTED: the hashes of its own
    /// code ([`module_code`]).
    pub code: Vec<String>,
    /// What the init is across versions: one hash of the code its body
    /// runs, start-up calls left out. Empty when it only starts other
    /// modules, unless the module is that init alone.
    pub init_code: String,
    /// The same code, one hash per binding it sets, in order. Unlike
    /// `init_code` it still says something when another init runs the rest.
    pub init_runs: Vec<String>,
    /// Module indexes of leading init calls — the import edges.
    pub imports: Vec<usize>,
    /// Names its own statements declare (post-rename; same-version use only).
    pub declared: Vec<String>,
    /// The module's ORIGINAL source path, when the bundler kept it —
    /// esbuild's unminified form uses it as the init object's key.
    /// Absent for bun and for any minified build, so nothing may depend on
    /// it; recorded metadata, a gift when present.
    pub source_path: Option<String>,
}

#[derive(Debug, Default)]
pub struct FossilExtract {
    pub modules: Vec<FossilModule>,
    /// Wrapper indexes in no segment (statements after the last init).
    pub eager_zone: Vec<usize>,
}

/// The helper's thunk shape: `(fn, res) => () => ...` — a two-parameter
/// arrow whose body is a zero-arg thunk. esbuild >= 0.28 and Bun >=
/// 1.4.1 add a third parameter that keeps the first error and throws it
/// again on every later call — esbuild's `{ if (err) throw err[0]; try {
/// … } catch … }`, Bun's `{ if (fn) try { … } catch (e) { err = [e] } if
/// (err) throw err[0]; return res }`: accepted only with that rethrow
/// among the thunk's own statements, so a three-parameter memoizer is
/// never one.
fn thunk_of(init: &Value) -> Option<&Value> {
    if init.get("type").and_then(Value::as_str) != Some("ArrowFunctionExpression") {
        return None;
    }
    let params = init.get("params")?.as_array()?;
    if params.len() != 2 && params.len() != 3 {
        return None;
    }
    let body = unparen_json(init.get("body")?);
    let body_type = body.get("type").and_then(Value::as_str)?;
    if body_type != "ArrowFunctionExpression" && body_type != "FunctionExpression" {
        return None;
    }
    let inner_params = body.get("params")?.as_array()?;
    if !inner_params.is_empty() {
        return None;
    }
    if params.len() == 3 {
        let err = ident_name(params.get(2))?;
        let stmts = unparen_json(body.get("body")?).get("body")?.as_array()?;
        if !stmts.iter().any(|s| is_stored_error_rethrow(s, err)) {
            return None;
        }
    }
    Some(body)
}

/// `if (err) throw err[0];` — the consequent bare or the only statement
/// of a block.
fn is_stored_error_rethrow(stmt: &Value, err: &str) -> bool {
    if node_type(stmt) != "IfStatement" || ident_name(stmt.get("test")) != Some(err) {
        return false;
    }
    let Some(mut thrower) = stmt.get("consequent") else {
        return false;
    };
    if node_type(thrower) == "BlockStatement" {
        match thrower
            .get("body")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
        {
            Some([only]) => thrower = only,
            _ => return false,
        }
    }
    let Some(thrown) = thrower.get("argument").map(unparen_json) else {
        return false;
    };
    node_type(thrower) == "ThrowStatement"
        && node_type(thrown) == "MemberExpression"
        && ident_name(thrown.get("object")) == Some(err)
        && thrown
            .get("property")
            .and_then(|p| p.get("value"))
            .and_then(Value::as_u64)
            == Some(0)
}

/// The statement lists a block-bodied thunk runs its work in: its own
/// body, and the protected block of each `try` in it (esbuild >= 0.28
/// wraps the init call in one). Empty for an expression-bodied thunk.
fn thunk_statement_lists(thunk: &Value) -> Vec<&Vec<Value>> {
    let Some(body) = thunk.get("body").map(unparen_json) else {
        return Vec::new();
    };
    if body.get("type").and_then(Value::as_str) != Some("BlockStatement") {
        return Vec::new();
    }
    let Some(stmts) = body.get("body").and_then(Value::as_array) else {
        return Vec::new();
    };
    let tried = stmts
        .iter()
        .filter(|s| s.get("type").and_then(Value::as_str) == Some("TryStatement"))
        .filter_map(|s| s.get("block")?.get("body")?.as_array());
    std::iter::once(stmts).chain(tried).collect()
}

/// The `(…, ident)` a helper thunk yields, whichever form it takes:
/// a SEQUENCE — the raw text's form, expression-bodied (bun) or returned
/// (esbuild, inside a `try` from 0.28) — or esbuild's BEAUTIFIED restructing
/// of the returned one (the stage-6 formatter unrolls `return fn && (…),
/// res;` into `if (fn) { … } return res;`).
fn thunk_result_sequence(thunk: &Value) -> Option<&Value> {
    let body = unparen_json(thunk.get("body")?);
    if body.get("type").and_then(Value::as_str) == Some("SequenceExpression") {
        return Some(body);
    }
    thunk_statement_lists(thunk).into_iter().find_map(|stmts| {
        let ret = stmts
            .iter()
            .find(|s| s.get("type").and_then(Value::as_str) == Some("ReturnStatement"))?;
        let arg = ret.get("argument")?;
        (arg.get("type").and_then(Value::as_str) == Some("SequenceExpression")).then_some(arg)
    })
}

/// An ESTree Identifier's name (None for anything else).
fn ident_name(v: Option<&Value>) -> Option<&str> {
    let v = v?;
    (v.get("type").and_then(Value::as_str) == Some("Identifier"))
        .then(|| v.get("name")?.as_str())
        .flatten()
}

/// The `__esm` helper SHAPE: a two-parameter arrow whose body is a
/// zero-arg thunk ending in an identifier — the RAW form's sequence
/// (bun's and esbuild's, verified against real esbuild 0.27.2 output), or
/// the statement form (esbuild's beautified on the SHIPPED text the split
/// reads; Bun's error-keeping helper, raw and formatted): an
/// if-guard on the FIRST parameter and a bare `return <second parameter>`.
/// The beautified recognition is deliberately TIGHT (both parameter names
/// must appear in exactly those roles) so ordinary memoizer-shaped code
/// on a BUN tree cannot mint phantom modules.
fn is_esm_helper(d: &Value) -> bool {
    if d.get("id")
        .and_then(|i| i.get("type"))
        .and_then(Value::as_str)
        != Some("Identifier")
    {
        return false;
    }
    let Some(init) = d.get("init") else {
        return false;
    };
    let Some(thunk) = thunk_of(init) else {
        return false;
    };
    if let Some(seq) = thunk_result_sequence(thunk) {
        let Some(exprs) = seq.get("expressions").and_then(Value::as_array) else {
            return false;
        };
        let Some(last) = exprs.last() else {
            return false;
        };
        return last.get("type").and_then(Value::as_str) == Some("Identifier");
    }
    // The beautified esbuild form: every statement is examined only for
    // its role, so the `(0, fn[…](fn = 0))` call inside the if survives
    // any formatting.
    let Some(params) = init.get("params").and_then(Value::as_array) else {
        return false;
    };
    let (Some(fn_name), Some(res_name)) = (ident_name(params.first()), ident_name(params.get(1)))
    else {
        return false;
    };
    // The final return must name the second parameter, and SOME preceding
    // statement must be an if-guard naming the first — in the thunk's own
    // body, or inside its `try` (esbuild >= 0.28).
    thunk_statement_lists(thunk).into_iter().any(|stmts| {
        let Some((last, head)) = stmts.split_last() else {
            return false;
        };
        last.get("type").and_then(Value::as_str) == Some("ReturnStatement")
            && ident_name(last.get("argument")) == Some(res_name)
            && head.iter().any(|s| {
                s.get("type").and_then(Value::as_str) == Some("IfStatement")
                    && ident_name(s.get("test")) == Some(fn_name)
            })
    })
}

/// The identifier nodes a top-level statement DECLARES: a function or
/// class id, and each `var` declarator whose id is a plain identifier.
pub fn declared_idents(stmt: &Value) -> Vec<&Value> {
    fn ident(holder: &Value) -> Option<&Value> {
        holder.get("id").filter(|id| node_type(id) == "Identifier")
    }
    match node_type(stmt) {
        "FunctionDeclaration" | "ClassDeclaration" => ident(stmt).into_iter().collect(),
        "VariableDeclaration" => stmt
            .get("declarations")
            .and_then(Value::as_array)
            .map(|ds| ds.iter().filter_map(ident).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// What a top-level statement DECLARES — the names the placement trail is
/// searched by, and the per-segment `declared` export list.
pub fn declared_names(stmt: &Value) -> Vec<String> {
    declared_idents(stmt)
        .into_iter()
        .filter_map(|id| id.get("name").and_then(Value::as_str))
        .map(str::to_string)
        .collect()
}

/// The init function inside an `__esm(...)` argument, in either observed
/// form: bun passes the function directly; esbuild passes an OBJECT
/// with a single keyed method whose KEY IS THE ORIGINAL SOURCE PATH.
/// Returns the init's zero-arg-call-terminated shape marker plus the
/// source path when present.
fn init_function_of(arg: Option<&Value>) -> (Option<&Value>, Option<String>) {
    let Some(arg) = arg else {
        return (None, None);
    };
    let arg = unparen_json(arg);
    let arg_type = node_type(arg);
    if arg_type == "ArrowFunctionExpression" || arg_type == "FunctionExpression" {
        return (Some(arg), None);
    }
    if arg_type != "ObjectExpression" {
        return (None, None);
    }
    let Some(properties) = arg.get("properties").and_then(Value::as_array) else {
        return (None, None);
    };
    if properties.len() != 1 {
        return (None, None);
    }
    let prop = &properties[0];
    let prop_type = node_type(prop);
    // The ESTree JSON's spelling is `Property`; Babel's spellings
    // `ObjectProperty`/`ObjectMethod` are accepted too.
    let key = if matches!(prop_type, "Property" | "ObjectProperty" | "ObjectMethod") {
        prop.get("key")
    } else {
        None
    };
    let source_path = match key.map(|k| (k.get("type").and_then(Value::as_str), k.get("value"))) {
        Some((Some("StringLiteral" | "Literal"), Some(Value::String(v)))) => Some(v.clone()),
        Some((Some("Identifier"), _)) => key
            .and_then(|k| k.get("name"))
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    };
    let value_type = prop
        .get("value")
        .and_then(|v| v.get("type"))
        .and_then(Value::as_str);
    let prop_value = prop.get("value");
    match (prop_type, value_type) {
        ("ObjectMethod", _) => (prop_value, source_path),
        ("Property" | "ObjectProperty", Some("ArrowFunctionExpression" | "FunctionExpression")) => {
            (prop_value.map(unparen_json), source_path)
        }
        _ => (None, None),
    }
}

/// A start-up call as a statement.
pub fn is_init_call_statement(s: &Value) -> bool {
    node_type(s) == "ExpressionStatement" && s.get("expression").is_some_and(is_start_up_call)
}

/// Leading zero-arg identifier calls of an init body — the import edges.
/// esbuild heads every wrapped module body with `"use strict";`
/// (the Directive Prologue), which the scan reads through — the init
/// calls start after it.
/// The statements of an init function's block body (none for an
/// expression body).
fn init_body(init_fn: Option<&Value>) -> &[Value] {
    init_fn
        .and_then(|f| f.get("body"))
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("BlockStatement"))
        .and_then(|b| b.get("body"))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn leading_init_calls(init_fn: Option<&Value>) -> Vec<String> {
    let mut leading: Vec<String> = Vec::new();
    let mut stmts = init_body(init_fn);
    // The Directive Prologue: leading string-literal expression statements.
    while matches!(
        stmts.first().map(|s| (s.get("type").and_then(Value::as_str), s.get("expression"))),
        Some((Some("ExpressionStatement"), Some(expr)))
            if expr.get("type").and_then(Value::as_str) == Some("Literal")
                && expr.get("value").is_some_and(Value::is_string)
    ) {
        stmts = &stmts[1..];
    }
    for s in stmts {
        let is_call = s.get("type").and_then(Value::as_str) == Some("ExpressionStatement")
            && s.get("expression")
                .and_then(|e| e.get("type"))
                .and_then(Value::as_str)
                == Some("CallExpression")
            && s.get("expression")
                .and_then(|e| e.get("arguments"))
                .and_then(Value::as_array)
                .is_some_and(|a| a.is_empty())
            && s.get("expression")
                .and_then(|e| e.get("callee"))
                .and_then(|c| c.get("type"))
                .and_then(Value::as_str)
                == Some("Identifier");
        if is_call {
            leading.push(
                s.get("expression")
                    .and_then(|e| e.get("callee"))
                    .and_then(|c| c.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            );
            continue;
        }
        break;
    }
    leading
}

struct RawInit<'a> {
    index: usize,
    /// The statements of the init function's body.
    body: &'a [Value],
    name: String,
    leading: Vec<String>,
    /// esbuild only: the original source path, from the object key.
    source_path: Option<String>,
}

fn find_init_defs<'a>(body: &'a [Value], esm_helpers: &HashSet<String>) -> Vec<RawInit<'a>> {
    let mut raw: Vec<RawInit> = Vec::new();
    for (i, stmt) in body.iter().enumerate() {
        if stmt.get("type").and_then(Value::as_str) != Some("VariableDeclaration") {
            continue;
        }
        let Some(declarations) = stmt.get("declarations").and_then(Value::as_array) else {
            continue;
        };
        for d in declarations {
            let name = d
                .get("id")
                .and_then(|id| id.get("name"))
                .and_then(Value::as_str);
            let callee = d
                .get("init")
                .and_then(|init| init.get("callee"))
                .and_then(|c| c.get("name"))
                .and_then(Value::as_str);
            let arguments = d
                .get("init")
                .and_then(|init| init.get("arguments"))
                .and_then(Value::as_array);
            let is_call = d
                .get("init")
                .and_then(|init| init.get("type"))
                .and_then(Value::as_str)
                == Some("CallExpression");
            if name.is_none()
                || !is_call
                || callee.is_none_or(|c| !esm_helpers.contains(c))
                || arguments.is_none_or(|a| a.is_empty())
            {
                continue;
            }
            let (init_fn, source_path) = init_function_of(arguments.and_then(|a| a.first()));
            if init_fn.is_none() {
                continue;
            }
            raw.push(RawInit {
                index: i,
                body: init_body(init_fn),
                name: name.unwrap_or_default().to_string(),
                leading: leading_init_calls(init_fn),
                source_path,
            });
        }
    }
    raw
}

/// The lazy-init (`__esm`) helper NAMES among a wrapper body's top-level
/// statements: every declarator matching the helper SHAPE
/// ([`is_esm_helper`] — Bun's and esbuild's forms, raw and formatted).
pub fn lazy_init_helper_names(body: &[Value]) -> HashSet<String> {
    let mut helpers: HashSet<String> = HashSet::new();
    for stmt in body {
        if stmt.get("type").and_then(Value::as_str) != Some("VariableDeclaration") {
            continue;
        }
        for d in stmt
            .get("declarations")
            .and_then(Value::as_array)
            .unwrap_or(&vec![])
        {
            if is_esm_helper(d)
                && let Some(name) = d
                    .get("id")
                    .and_then(|i| i.get("name"))
                    .and_then(Value::as_str)
            {
                helpers.insert(name.to_string());
            }
        }
    }
    helpers
}

/// The fossil map was handed a different number of statement hashes
/// than statements.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("fossil map: {hashes} hashes for {statements} statements")]
pub struct FossilMapError {
    pub hashes: usize,
    pub statements: usize,
}

/// The statements of an init's body that are its module's code: not its
/// directives and not its start-up calls.
fn own_statements(body: &[Value]) -> impl Iterator<Item = &Value> {
    (body.iter()).filter(|s| s.get("directive").is_none() && !is_init_call_statement(s))
}

/// What an init's body runs ([`FossilModule::init_runs`]). None when the
/// caller asked for no hashes (`init_hash` empty).
fn init_runs(init: &RawInit<'_>, init_hash: &str) -> Vec<String> {
    if init_hash.is_empty() {
        return Vec::new();
    }
    own_statements(init.body).flat_map(binding_code).collect()
}

/// A module's own code: what each binding holds
/// ([`crate::hash::binding_code`]) in its statements outside the init and
/// in the statements inside the init's body, sorted. The init's wrapper
/// and its start-up calls are how a build orders its modules, and one
/// build writes them where the next writes none, so they are left out. A
/// module with nothing else (a barrel) is its init statement.
fn module_code(
    body: &[Value],
    statements: &[usize],
    init: &RawInit<'_>,
    init_runs: &[String],
    hashes: &[String],
) -> Vec<String> {
    // The caller asked for no hashes.
    if hashes[init.index].is_empty() {
        return Vec::new();
    }
    let mut code: Vec<String> = (statements.iter())
        .filter(|&&i| i != init.index)
        .flat_map(|&i| binding_code(&body[i]))
        .chain(init_runs.iter().cloned())
        .collect();
    if code.is_empty() {
        code.push(hashes[init.index].clone());
    }
    code.sort();
    code
}

/// The init's own code ([`FossilModule::init_code`]). `code` is the
/// module's, `init_hash` the init statement's, `runs` the hashes of what
/// its body runs.
fn init_code(runs: &[String], code: &[String], init_hash: &str) -> String {
    if init_hash.is_empty() {
        return String::new();
    }
    if matches!(code, [only] if only == init_hash) {
        return init_hash.to_string();
    }
    if runs.is_empty() {
        return String::new();
    }
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(runs.join("|"));
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Per fresh module, the prior module whose init runs the same code, when
/// that code stands once on both sides.
pub fn pair_inits_by_code<'a>(
    fresh: impl Iterator<Item = &'a str>,
    prior: impl Iterator<Item = &'a str>,
) -> Vec<Option<usize>> {
    fn once<'a>(codes: &[&'a str]) -> HashMap<&'a str, Option<usize>> {
        let mut at: HashMap<&str, Option<usize>> = HashMap::new();
        for (i, code) in codes.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
            at.entry(code)
                .and_modify(|held| *held = None)
                .or_insert(Some(i));
        }
        at
    }
    let fresh: Vec<&str> = fresh.collect();
    let (here, there) = (once(&fresh), once(&prior.collect::<Vec<_>>()));
    (fresh.iter())
        .map(|code| {
            here.get(code).copied().flatten()?;
            there.get(code).copied().flatten()
        })
        .collect()
}

/// Extract the fossil modules of a wrapper body. `hashes` is the
/// rename-blind statement hash per statement, SAME ORDER AS `body` — the
/// caller computes them once for everything (the inventory's own).
pub fn extract_fossil_modules(
    body: &[Value],
    hashes: &[String],
) -> Result<FossilExtract, FossilMapError> {
    extract_known_modules(body, hashes, &[])
}

/// [`extract_fossil_modules`] of a text whose source modules are known:
/// `module_of` is each statement's, a number of the caller's own (empty:
/// none is known, and a segment is its init's module).
pub fn extract_known_modules(
    body: &[Value],
    hashes: &[String],
    module_of: &[usize],
) -> Result<FossilExtract, FossilMapError> {
    if hashes.len() != body.len() {
        return Err(FossilMapError {
            hashes: hashes.len(),
            statements: body.len(),
        });
    }
    let helpers = lazy_init_helper_names(body);
    let mut raw = find_init_defs(body, &helpers);
    raw.sort_by_key(|r| r.index);
    let name_to_module: HashMap<String, usize> = raw
        .iter()
        .enumerate()
        .map(|(k, r)| (r.name.clone(), k))
        .collect();

    let mut modules: Vec<FossilModule> = Vec::new();
    let mut prev: isize = -1;
    for r in &raw {
        let statements: Vec<usize> = ((prev + 1) as usize..=r.index).collect();
        let own_statements: Vec<usize> = (statements.iter().copied())
            .filter(|&i| module_of.get(i) == module_of.get(r.index))
            .collect();
        let declared: Vec<String> = own_statements
            .iter()
            .flat_map(|&i| declared_names(&body[i]))
            .collect();
        let mut hashes_of: Vec<String> = statements.iter().map(|&i| hashes[i].clone()).collect();
        hashes_of.sort();
        let init_runs = init_runs(r, &hashes[r.index]);
        let code = module_code(body, &own_statements, r, &init_runs, hashes);
        let init_code = init_code(&init_runs, &code, &hashes[r.index]);
        modules.push(FossilModule {
            init_index: r.index,
            init_name: r.name.clone(),
            statements,
            own_statements,
            hashes: hashes_of,
            code,
            init_code,
            init_runs,
            imports: r
                .leading
                .iter()
                .filter_map(|n| name_to_module.get(n).copied())
                .collect(),
            declared,
            source_path: r.source_path.clone(),
        });
        prev = r.index as isize;
    }
    let eager_zone: Vec<usize> = if prev >= 0 {
        ((prev as usize + 1)..body.len()).collect()
    } else {
        (0..body.len()).collect()
    };
    Ok(FossilExtract {
        modules,
        eager_zone,
    })
}

/// How much of a bundle's top-level APP code the module markers describe
/// — the measure the split method is chosen by
/// ([`crate::place::method`]).
///
/// The marker grammar ([`extract_fossil_modules`]) reads every statement
/// up to an init as that init's module and everything after the last init
/// as the entry. That is TRUE only when every source file was loaded
/// lazily (Claude Code's shape: Bun writes a lazy init only for an ES
/// module that is `require()`d or loaded by `import()`). In a bundle with
/// eagerly loaded modules, the eager ones emitted before a lazy one are
/// glued into its file and the rest piles into the entry file.
///
/// A statement is COVERED when it sits inside a segment AND is something
/// a lazy module's top level can hold: a hoisted function or class, a
/// `var` whose initializers are inert (no call runs at load — literals,
/// functions, plain property reads, a call that only DEFINES a thunk), the
/// export registrar call (`__export(ns, { name: () => name })`), or the
/// init definition itself. Bun moves every other top-level statement of a
/// lazy module INTO its init, so anything else inside a segment is eager
/// code glued in (`glued_statements`). The eager tail after the last init
/// is uncovered too: it all lands in one entry file.
///
/// A LOWER bound on the eager code: an eager module holding only
/// functions and constants has a lazy module's shape and counts as
/// covered — which is why the method threshold is strict.
///
/// Mass is source bytes. Module-factory definitions (calls of the
/// bundle's module helper, `var require_x = __commonJS(…)`) are vendor
/// code under every split method and are outside the app mass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarkerCoverage {
    /// Recorded modules (init definitions).
    pub modules: usize,
    /// App-code bytes: every top-level statement but module factories.
    pub app_bytes: u64,
    /// Bytes of covered statements.
    pub covered_bytes: u64,
    /// Statements inside a segment that no lazy module's top level holds.
    pub glued_statements: usize,
    /// App statements after the last init (the entry tail).
    pub tail_statements: usize,
}

impl MarkerCoverage {
    /// Covered share of the app code, 0 for no app code.
    pub fn share(&self) -> f64 {
        if self.app_bytes == 0 {
            0.0
        } else {
            self.covered_bytes as f64 / self.app_bytes as f64
        }
    }
}

/// An expression that runs no code of the program when evaluated at load:
/// literals, functions and classes (defined, not called), plain property
/// reads, operators over those, object/array literals of those, and a
/// call whose every argument is a function (or an object of functions) —
/// the bundler's thunk-defining helpers (`__esm(…)`, `__commonJS(…)`,
/// `__lazy(…)`), which store the function and return.
fn is_inert(e: &Value) -> bool {
    let e = unparen_json(e);
    match node_type(e) {
        "Literal"
        | "Identifier"
        | "ArrowFunctionExpression"
        | "FunctionExpression"
        | "ClassExpression" => true,
        "TemplateLiteral" => all_of(e.get("expressions"), is_inert),
        "UnaryExpression" => {
            e.get("operator").and_then(Value::as_str) != Some("delete")
                && e.get("argument").is_some_and(is_inert)
        }
        "BinaryExpression" | "LogicalExpression" => {
            e.get("left").is_some_and(is_inert) && e.get("right").is_some_and(is_inert)
        }
        "ArrayExpression" => all_of(e.get("elements"), |x| {
            x.is_null()
                || (x.get("type").and_then(Value::as_str) != Some("SpreadElement") && is_inert(x))
        }),
        "ObjectExpression" => all_of(e.get("properties"), |p| {
            p.get("type").and_then(Value::as_str) == Some("Property")
                && (p.get("computed") != Some(&Value::Bool(true))
                    || p.get("key").is_some_and(is_inert))
                && p.get("value").is_some_and(is_inert)
        }),
        "MemberExpression" => {
            e.get("computed") != Some(&Value::Bool(true)) && e.get("object").is_some_and(is_inert)
        }
        "CallExpression" => is_thunk_definition(e),
        _ => false,
    }
}

fn all_of(list: Option<&Value>, test: impl Fn(&Value) -> bool) -> bool {
    list.and_then(Value::as_array)
        .is_some_and(|items| items.iter().all(test))
}

fn is_function(v: &Value) -> bool {
    matches!(
        unparen_json(v).get("type").and_then(Value::as_str),
        Some("ArrowFunctionExpression" | "FunctionExpression")
    )
}

/// `helper(fn…)` / `helper({ "path"() {…} })`: an identifier call whose
/// arguments are all functions or objects of functions.
fn is_thunk_definition(call: &Value) -> bool {
    ident_name(call.get("callee")).is_some()
        && call
            .get("arguments")
            .and_then(Value::as_array)
            .is_some_and(|args| {
                !args.is_empty()
                    && args.iter().all(|a| {
                        is_function(a)
                            || (a.get("type").and_then(Value::as_str) == Some("ObjectExpression")
                                && all_of(a.get("properties"), |p| {
                                    p.get("value").is_some_and(is_function)
                                }))
                    })
            })
}

/// The export registrar call a lazy module keeps at its top level:
/// `register(namespace, { name: () => binding, … })`.
pub(crate) fn is_export_registration(stmt: &Value) -> bool {
    if stmt.get("type").and_then(Value::as_str) != Some("ExpressionStatement") {
        return false;
    }
    let Some(call) = stmt.get("expression").map(unparen_json) else {
        return false;
    };
    if call.get("type").and_then(Value::as_str) != Some("CallExpression")
        || ident_name(call.get("callee")).is_none()
    {
        return false;
    }
    let Some([target, getters]) = call
        .get("arguments")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    else {
        return false;
    };
    ident_name(Some(target)).is_some()
        && getters.get("type").and_then(Value::as_str) == Some("ObjectExpression")
        && all_of(getters.get("properties"), |p| {
            p.get("value").map(unparen_json).is_some_and(|v| {
                v.get("type").and_then(Value::as_str) == Some("ArrowFunctionExpression")
                    && v.get("params")
                        .and_then(Value::as_array)
                        .is_some_and(Vec::is_empty)
            })
        })
}

/// The namespace an export registration registers into (`ns` in
/// `register(ns, { … })`), or None for any other statement.
pub(crate) fn export_registration_target(stmt: &Value) -> Option<&str> {
    if !is_export_registration(stmt) {
        return None;
    }
    let call = stmt.get("expression").map(unparen_json)?;
    ident_name(call.get("arguments")?.as_array()?.first())
}

/// The registrar an export registration calls, or None for any other
/// statement.
pub(crate) fn export_registrar(stmt: &Value) -> Option<&str> {
    if !is_export_registration(stmt) {
        return None;
    }
    let call = stmt.get("expression").map(unparen_json)?;
    ident_name(call.get("callee"))
}

/// The getters of an export registration's table; none for any other
/// statement.
pub(crate) fn export_registration_getters(stmt: &Value) -> Vec<&Value> {
    if !is_export_registration(stmt) {
        return Vec::new();
    }
    let call = stmt.get("expression").map(unparen_json);
    (call.and_then(|c| c.get("arguments")?.get(1)?.get("properties")?.as_array()))
        .map(|properties| properties.iter().filter_map(|p| p.get("value")).collect())
        .unwrap_or_default()
}

/// An export registration's namespace identifier and the keys of its
/// table, sorted; `None` for any other statement or a table with a key
/// that is not a plain name or string.
pub(crate) fn export_registration(stmt: &Value) -> Option<(&Value, Vec<String>)> {
    if !is_export_registration(stmt) {
        return None;
    }
    let call = stmt.get("expression").map(unparen_json)?;
    let [target, getters] = call.get("arguments")?.as_array()?.as_slice() else {
        return None;
    };
    let key_of = |property: &Value| -> Option<String> {
        let key = property.get("key")?;
        let name = ident_name(Some(key)).or_else(|| key.get("value")?.as_str())?;
        Some(name.to_string())
    };
    let properties = getters.get("properties")?.as_array()?;
    let mut keys: Vec<String> = properties.iter().map(key_of).collect::<Option<_>>()?;
    keys.sort();
    Some((target, keys))
}

/// Can a lazily loaded module's top level hold this statement?
fn is_lazy_module_shaped(stmt: &Value) -> bool {
    match node_type(stmt) {
        "FunctionDeclaration" | "ClassDeclaration" => true,
        "VariableDeclaration" => all_of(stmt.get("declarations"), |d| {
            d.get("init").is_none_or(|i| i.is_null() || is_inert(i))
        }),
        _ => is_export_registration(stmt),
    }
}

/// `var x = <factory_helper>(…)` for every declarator: a bundled module's
/// factory (vendor code under every split method).
fn is_module_factory_definition(stmt: &Value, factory_helper: Option<&str>) -> bool {
    let Some(helper) = factory_helper else {
        return false;
    };
    stmt.get("type").and_then(Value::as_str) == Some("VariableDeclaration")
        && all_of(stmt.get("declarations"), |d| {
            d.get("init").map(unparen_json).is_some_and(|i| {
                i.get("type").and_then(Value::as_str) == Some("CallExpression")
                    && ident_name(i.get("callee")) == Some(helper)
            })
        })
}

/// The module bindings setup code assigns (`x = …` at the top level of
/// `stmts`, sequences included), each once, named by `name`.
pub fn assigned_names(stmts: &[Value], name: impl Fn(&Value) -> Option<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |e: &Value| {
        let e = unparen_json(e);
        if node_type(e) == "AssignmentExpression"
            && e.get("operator").and_then(Value::as_str) == Some("=")
            && let Some(left) = e.get("left").filter(|l| node_type(l) == "Identifier")
            && let Some(n) = name(left)
            && !out.contains(&n)
        {
            out.push(n);
        }
    };
    for s in stmts {
        let Some(e) = s
            .get("expression")
            .filter(|_| node_type(s) == "ExpressionStatement")
            .map(unparen_json)
        else {
            continue;
        };
        match node_type(e) {
            "SequenceExpression" => e
                .get("expressions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .for_each(&mut push),
            _ => push(e),
        }
    }
    out
}

/// Per statement of a wrapper body, the module bindings its lazy init
/// assigns, sorted and comma-joined; `None` for a statement that is no
/// init or assigns nothing.
pub fn init_assigns(body: &[Value]) -> Vec<Option<String>> {
    let mut out = vec![None; body.len()];
    for init in find_init_defs(body, &lazy_init_helper_names(body)) {
        let mut names = assigned_names(init.body, |id| {
            id.get("name").and_then(Value::as_str).map(str::to_string)
        });
        names.sort();
        if !names.is_empty() {
            out[init.index] = Some(names.join(","));
        }
    }
    out
}

/// The wrapper indexes of the lazy-init definitions — each recorded
/// module's last statement — in bundle order.
pub fn lazy_init_indices(body: &[Value]) -> Vec<usize> {
    let mut indices: Vec<usize> = find_init_defs(body, &lazy_init_helper_names(body))
        .into_iter()
        .map(|r| r.index)
        .collect();
    indices.sort_unstable();
    indices.dedup();
    indices
}

/// [`MarkerCoverage`] of a wrapper body: `spans` parallel to `body` (the
/// byte mass), `factory_helper` the module helper the run's module wrapper
/// grammar recognised (None: no factories to set aside).
pub fn marker_coverage(
    body: &[Value],
    spans: &[(u32, u32)],
    factory_helper: Option<&str>,
) -> MarkerCoverage {
    let inits: HashSet<usize> = lazy_init_indices(body).into_iter().collect();
    let last_init = inits.iter().copied().max();
    let mut c = MarkerCoverage {
        modules: inits.len(),
        ..MarkerCoverage::default()
    };
    for (i, stmt) in body.iter().enumerate() {
        if is_module_factory_definition(stmt, factory_helper) && !inits.contains(&i) {
            continue;
        }
        let bytes = spans
            .get(i)
            .map_or(0, |&(s, e)| u64::from(e.saturating_sub(s)));
        c.app_bytes += bytes;
        if last_init.is_none_or(|last| i > last) {
            c.tail_statements += 1;
        } else if inits.contains(&i) || is_lazy_module_shaped(stmt) {
            c.covered_bytes += bytes;
        } else {
            c.glued_statements += 1;
        }
    }
    c
}

/// A module's cross-version signature: the
/// segment's hashes joined in the SORTED order the extraction produced.
pub fn module_signature(m: &FossilModule) -> String {
    m.hashes.join("|")
}

#[cfg(test)]
mod fossil_test;
