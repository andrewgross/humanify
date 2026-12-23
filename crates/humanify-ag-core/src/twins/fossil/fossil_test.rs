//! Tests for the Bun fossil-module extraction ([`super`]): module fixtures
//! plus the two observed helper forms (bun's direct function, esbuild's
//! single-key object).
//!
//! The statement JSON + hashes come from the REAL inventory
//! ([`crate::twins::statement_inventory_with_values`]) — the same subtrees
//! whose hashes the gate tiers read.

use super::{extract_fossil_modules, extract_known_modules, module_signature};
use crate::twins::statement_inventory_with_values;

/// Inventory + hashes for a program-body fixture (no wrapper at these
/// sizes).
fn inventory_of(code: &str) -> (Vec<String>, Vec<serde_json::Value>) {
    let (inv, values) = statement_inventory_with_values(
        code,
        "fresh",
        None,
        crate::toolchain::BundleLayout::SingleWrapperFunction,
    )
    .expect("inventory");
    let hashes: Vec<String> = inv.statements.iter().map(|s| s.hash.clone()).collect();
    (hashes, values)
}

/// Bun's `__esm` helper shape: `(fn, res) => () => (fn, res)`.
const ESM_HELPER: &str = "var __esm = (fn, res) => () => (fn, res);";

#[test]
fn extracts_two_segments_with_their_declared_names() {
    let code = format!(
        "\
{helper}
var alphaValue;
var alphaInit = __esm(() => {{ alphaValue = readConfig(1); }});
var betaValue;
var betaSpare;
var betaInit = __esm(() => {{ betaValue = readConfig(2); betaSpare = 7; }});
",
        helper = ESM_HELPER
    );
    let (hashes, values) = inventory_of(&code);
    assert_eq!(values.len(), 6);
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules.len(), 2, "one module per init def");
    assert!(ex.eager_zone.is_empty());

    // Segment A: (prev+1)..=init — the FIRST segment swallows the helper.
    let a = &ex.modules[0];
    assert_eq!(a.statements, vec![0, 1, 2]);
    assert_eq!(a.init_index, 2);
    assert_eq!(a.declared, vec!["__esm", "alphaValue", "alphaInit"]);
    assert!(a.imports.is_empty(), "no leading init calls");
    assert_eq!(a.hashes.len(), 3);

    // Segment B.
    let b = &ex.modules[1];
    assert_eq!(b.statements, vec![3, 4, 5]);
    assert_eq!(b.init_index, 5);
    assert_eq!(b.declared, vec!["betaValue", "betaSpare", "betaInit"]);

    // The signatures are the SORTED hashes joined — and the two modules
    // differ (that uniqueness is what licenses the module tier's pairing).
    assert_ne!(module_signature(a), module_signature(b));
}

#[test]
fn a_later_inits_leading_zero_arg_calls_are_its_import_edges() {
    let code = format!(
        "\
{helper}
var aVal;
var aInit = __esm(() => {{ aVal = 1; }});
var bVal;
var bInit = __esm(() => {{ aInit(); bVal = 2; }});
var eagerThing = 9;
",
        helper = ESM_HELPER
    );
    let (hashes, values) = inventory_of(&code);
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules.len(), 2);
    // Module B imports module A by INDEX (the import edge).
    assert_eq!(ex.modules[1].imports, vec![0]);
    assert_eq!(ex.modules[0].imports, Vec::<usize>::new());
    // The trailing eager statement belongs to no segment.
    assert_eq!(ex.eager_zone, vec![5]);
    assert_eq!(ex.modules[1].statements, vec![3, 4]);
}

#[test]
fn the_esbuild_object_form_of_the_init_argument_extracts() {
    // esbuild passes an object with a single keyed method whose KEY IS THE
    // ORIGINAL SOURCE PATH; oxc's ESTree merges the method into an
    // ObjectProperty with a function value (the module doc's note).
    let code = format!(
        "\
{helper}
var objVal;
var objInit = __esm({{ \"src/a.ts\": () => {{ objVal = 3; }} }});
",
        helper = ESM_HELPER
    );
    let (hashes, values) = inventory_of(&code);
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules.len(), 1, "the object form is still an init def");
    assert_eq!(ex.modules[0].statements, vec![0, 1, 2]);
    assert_eq!(ex.modules[0].init_index, 2);
    // The object's key IS the original source path — recovered, never
    // load-bearing (absent for bun and for any minified build).
    assert_eq!(ex.modules[0].source_path.as_deref(), Some("src/a.ts"));
}

#[test]
fn the_direct_function_forms_carry_no_source_path() {
    // Both bun-direct inits and esbuild's FUNCTION-EXPRESSION helper thunk
    // leave source_path None — nothing downstream may require it.
    let code = format!(
        "\
{helper}
var arrowInit = __esm(() => {{ arrowVal = 1; }});
var fnExpInit = __esm(function() {{ return (arrowVal = 2, arrowVal), arrowVal; }});
",
        helper = ESM_HELPER
    );
    let (hashes, values) = inventory_of(&code);
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules.len(), 2);
    assert!(ex.modules.iter().all(|m| m.source_path.is_none()));
}

#[test]
fn the_helper_is_recognized_by_shape_not_name() {
    // The helper is whatever DECLARATOR matches the shape — a renamed
    // helper (post-minification) still detects; look-alikes do not.
    let code = "\
var zz = (fn, res) => () => (fn, res);
var notHelperOne = (fn) => fn(1);
var notHelperTwo = (fn, res) => (fn, res);
var notHelperThree = function (fn, res) { return () => (fn, res); };
var v0;
var v1 = zz(() => { v0 = 1; });
";
    let (hashes, values) = inventory_of(code);
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules.len(), 1, "only the zz init def counts");
    // Segments are CONTIGUOUS (prev+1..=init): the look-alike declarators
    // ride along in the segment — extraction doesn't judge them, the
    // signature match does (they'd break a same-version signature).
    assert_eq!(ex.modules[0].statements, vec![0, 1, 2, 3, 4, 5]);
    // The helper declaration itself is segment A's first statement (it was
    // swallowed by the v1 segment).
    assert_eq!(ex.eager_zone, Vec::<usize>::new());
}

#[test]
fn the_beautified_esbuild_helper_shape_extract() {
    // The stage-6 beautifier restructures esbuild's
    // `function __init() { return fn && (res = …), res; }` thunk into an
    // if-guard plus a BARE identifier return — the helper shape must hold
    // for the beautified wrapper body the split reads (verified against a
    // real esbuild 0.27.2 bundle's shipped text; params renamed, as the
    // shipped text always is post-naming).
    let code = "\
var __esmRenamed = (fnRenamed, resRenamed) => function __init() {
  if (fnRenamed) {
    resRenamed = (0, fnRenamed[ObjectRenamed(fnRenamed)[0]])(fnRenamed = 0);
  }
  return resRenamed;
};
var objVal;
var objInit = __esmRenamed({
  \"src/a.ts\"() {
    \"use strict\";
    objVal = 3;
  }
});
";
    let (hashes, values) = inventory_of(code);
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(
        ex.modules.len(),
        1,
        "the beautified helper is still a helper"
    );
    assert_eq!(ex.modules[0].source_path.as_deref(), Some("src/a.ts"));
}

#[test]
fn the_import_edges_survive_a_directive_prologue() {
    // esbuild heads every wrapped module body with `"use strict";` — the
    // leading-init-call scan (the import edges) must read through the
    // directive, in the object form and the direct one alike.
    let code = format!(
        "\
{helper}
var aVal;
var aInit = __esm(() => {{ aVal = 1; }});
var bVal;
var bInit = __esm({{
  \"src/b.ts\"() {{
    \"use strict\";
    aInit();
    bVal = 2;
  }}
}});
",
        helper = ESM_HELPER
    );
    let (hashes, values) = inventory_of(&code);
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules.len(), 2);
    assert_eq!(
        ex.modules[1].imports,
        vec![0],
        "the edge reads past the directive"
    );
}

#[test]
fn a_param_named_return_alone_is_not_a_helper() {
    // The beautified-form guard is TIGHT: a two-param arrow returning a
    // zero-arg function that merely `return res;` (no if-guard on the
    // first param) is NOT an `__esm` helper — ordinary memoizer-shaped
    // code must not mint phantom modules on BUN trees.
    let code = "\
var memo = (fn, res) => function () { return res; };
var seed;
var init_thing = memo(() => { seed = 1; });
";
    let (hashes, values) = inventory_of(code);
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert!(ex.modules.is_empty(), "no phantom modules");
    assert_eq!(ex.eager_zone, vec![0, 1, 2]);
}

#[test]
fn no_inits_means_an_all_eager_zone() {
    let code = "var a = 1;\nvar b = a + 1;\n";
    let (hashes, values) = inventory_of(code);
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert!(ex.modules.is_empty());
    assert_eq!(ex.eager_zone, vec![0, 1]);
}

#[test]
fn a_hash_count_mismatch_fails_loud() {
    let (hashes, values) = inventory_of("var a = 1;\nvar b = 2;\n");
    let err = extract_fossil_modules(&values[..1], &hashes).expect_err("the lengths must agree");
    assert!(
        err.to_string().contains("hashes for"),
        "the error names the mismatch: {err}"
    );
}

#[test]
fn twin_modules_share_a_signature_and_are_left_unpaired_upstream() {
    // Two byte-identical segments (after the seed module absorbs the
    // helper) — the signatures collide on each side, which is what the
    // gate's module_scoped_ambiguous counter reads. The EXTRACTION only
    // reports; the uniqueness decision lives in the gate.
    let twin = |a: &str, b: &str| {
        format!(
            "\
{helper}
var seedValue;
var seedInit = __esm(() => {{ seedValue = boot(9); }});
var {a};
var {a}Init = __esm(() => {{ {a} = readConfig(1); }});
var {b};
var {b}Init = __esm(() => {{ {b} = readConfig(1); }});
",
            helper = ESM_HELPER
        )
    };
    let (hashes, values) = inventory_of(&twin("z0", "z2"));
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules.len(), 3, "seed + the two twins");
    let (seed, t1, t2) = (
        module_signature(&ex.modules[0]),
        module_signature(&ex.modules[1]),
        module_signature(&ex.modules[2]),
    );
    assert_eq!(t1, t2, "the twins are byte-identical in structure");
    assert_ne!(seed, t1, "the seed carries the helper + boot(9)");
}

/// The marker coverage of a program-body fixture: what share of its app
/// code (bytes, module-factory definitions excluded) sits in a recorded
/// module in a shape a lazily loaded module's top level can hold.
fn coverage_of(code: &str, factory_helper: Option<&str>) -> super::MarkerCoverage {
    let (inv, values) = statement_inventory_with_values(
        code,
        "fresh",
        None,
        crate::toolchain::BundleLayout::SingleWrapperFunction,
    )
    .expect("inventory");
    let spans: Vec<(u32, u32)> = inv
        .statements
        .iter()
        .map(|s| (s.span.start, s.span.end))
        .collect();
    super::marker_coverage(&values, &spans, factory_helper)
}

/// Claude Code's shape: every module lazily loaded, so every top-level
/// statement sits in a segment ending at an init, in a shape Bun leaves at
/// a lazy module's top level (hoisted functions and classes, `var`s with
/// no or inert initializers, the export registrar call, the init itself).
/// Only the entry tail is outside — here one call.
#[test]
fn an_all_lazy_bundle_is_covered_by_its_markers() {
    let code = format!(
        "\
{helper}
var exports_alpha = {{}};
register(exports_alpha, {{ alphaRead: () => alphaRead }});
function alphaRead() {{ return alphaValue; }}
class AlphaBox {{ get() {{ return 1; }} }}
var alphaValue, alphaLabel = \"alpha\" + 1;
var alphaInit = __esm(() => {{ alphaValue = readConfig(1); }});
function betaRead() {{ return betaValue + alphaRead(); }}
var betaValue;
var betaInit = __esm(() => {{ alphaInit(); betaValue = readConfig(2); }});
betaInit();
",
        helper = ESM_HELPER
    );
    let c = coverage_of(&code, None);
    assert_eq!(c.modules, 2);
    assert_eq!(c.glued_statements, 0, "nothing eager inside a segment");
    assert_eq!(c.tail_statements, 1, "the entry call after the last init");
    assert!(
        c.share() > 0.9 && c.share() < 1.0,
        "everything but the one-line tail: {}",
        c.share()
    );
}

/// A bundle with no markers at all: nothing is covered.
#[test]
fn a_bundle_without_markers_has_zero_coverage() {
    let code = "\
function pad(n) { return String(n).padStart(2, \"0\"); }
var import_dep = __toESM(require_dep(), 1);
function main() { console.log(pad(3)); }
main();
";
    let c = coverage_of(code, None);
    assert_eq!(c.modules, 0);
    assert_eq!(c.share(), 0.0);
    assert_eq!(c.tail_statements, 4, "all of it is the eager tail");
}

/// The mixed app (finding C2): eager modules emitted BEFORE a lazy one
/// fall inside its segment. Their top-level side effects (an import's
/// `__toESM(require_…())`, a call statement) cannot sit at a lazy
/// module's top level — Bun moves those into the init — so they count as
/// glued, not covered; the eager tail counts against the markers too.
#[test]
fn eager_code_inside_a_segment_and_the_tail_are_not_covered() {
    let code = format!(
        "\
{helper}
var import_dep = __toESM(require_dep(), 1);
var eagerTable = buildTable(4);
setupEager();
var lateValue;
var lateInit = __esm(() => {{ lateValue = readConfig(1); }});
function main() {{ console.log(lateValue); }}
main();
",
        helper = ESM_HELPER
    );
    let c = coverage_of(&code, None);
    assert_eq!(c.modules, 1);
    assert_eq!(c.glued_statements, 3, "the import, the table, the call");
    assert_eq!(c.tail_statements, 2);
    assert!(c.share() < 0.6, "{}", c.share());
}

/// Module-factory definitions (`var require_x = __commonJS(…)`) are vendor
/// code: the split sends them to vendor/ under every method, so they are
/// out of the app mass entirely — a bundle whose vendor half dominates
/// reads the coverage of its APP half.
#[test]
fn module_factory_definitions_are_outside_the_app_mass() {
    let factory = "var require_big = __commonJS((exports, module) => { module.exports = 1; });\n";
    let code = format!(
        "\
{helper}
{factories}var lateValue;
var lateInit = __esm(() => {{ lateValue = readConfig(1); }});
function main() {{ console.log(lateValue); }}
main();
",
        helper = ESM_HELPER,
        factories = factory.repeat(20)
    );
    let with_vendor = coverage_of(&code, Some("__commonJS"));
    let without = coverage_of(&code.replace(factory, ""), Some("__commonJS"));
    assert_eq!(with_vendor.app_bytes, without.app_bytes);
    assert_eq!(with_vendor.covered_bytes, without.covered_bytes);
}

/// esbuild >= 0.28 guards its lazy-init helper: a THIRD parameter keeps
/// the first error, and the call sits in a `try` (real 0.28.2 `--minify`
/// output). Its CommonJS helper, guarded the same way, ends in
/// `e.exports` — never an init helper.
const ESBUILD_028_HELPERS: &str = "var g=(n,e,o)=>()=>{if(o)throw o[0];try{return n&&(e=n(n=0)),e}catch(l){throw o=[l],l}};var a=(n,e)=>()=>{try{return e||n((e={exports:{}}).exports,e),e.exports}catch(o){throw e=0,o}};";

#[test]
fn the_guarded_esbuild_0_28_helper_is_an_init_helper() {
    let code =
        format!("{ESBUILD_028_HELPERS}var v;var i=g(()=>{{v=1}});var w;var j=g(()=>{{i();w=2}});");
    let (hashes, values) = inventory_of(&code);
    let helpers = super::lazy_init_helper_names(&values);
    assert_eq!(
        helpers.into_iter().collect::<Vec<_>>(),
        vec!["g".to_string()]
    );
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules.len(), 2);
    assert_eq!(ex.modules[1].imports, vec![0]);
}

#[test]
fn the_beautified_guarded_helper_is_an_init_helper() {
    // Stage 6's rendering of the 0.28 helpers (the formatter's real output):
    // the guard and the call unrolled INSIDE the `try`.
    let code = "\
var g = (n, e, o) => () => {
  if (o) {
    throw o[0];
  }
  try {
    if (n) {
      e = n(n = 0);
    }
    return e;
  } catch (l) {
    o = [l];
    throw l;
  }
};
var a = (n, e) => () => {
  try {
    if (!e) {
      n((e = {
        exports: {}
      }).exports, e);
    }
    return e.exports;
  } catch (o) {
    e = 0;
    throw o;
  }
};
var v;
var i = g(() => {
  v = 1;
});
";
    let (hashes, values) = inventory_of(code);
    let helpers = super::lazy_init_helper_names(&values);
    assert_eq!(
        helpers.into_iter().collect::<Vec<_>>(),
        vec!["g".to_string()]
    );
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules.len(), 1);
}

/// Bun >= 1.4.1 keeps an init's error: a THIRD parameter holds it and
/// every later call throws it again (Claude Code 2.1.287's prelude,
/// minified, with its CommonJS helper beside it).
const BUN_141_HELPERS: &str = "var v=(a,c)=>()=>(c||a((c={exports:{}}).exports,c),c.exports);var vi=(a,c,d)=>()=>{if(a)try{c=a(a=0)}catch(e){d=[e]}if(d)throw d[0];return c};";

#[test]
fn the_rethrowing_bun_helper_is_an_init_helper() {
    let code = format!(
        "{BUN_141_HELPERS}var p;var W=vi(()=>{{p=crypto}});var q;var X=vi(()=>{{W();q=2}});"
    );
    let (hashes, values) = inventory_of(&code);
    let helpers = super::lazy_init_helper_names(&values);
    assert_eq!(
        helpers.into_iter().collect::<Vec<_>>(),
        vec!["vi".to_string()]
    );
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules.len(), 2);
    assert_eq!(ex.modules[1].imports, vec![0]);
}

#[test]
fn the_formatted_rethrowing_bun_helper_is_an_init_helper() {
    // The formatter's rendering of the helper, under names a model gave.
    let code = "\
var lazyInitializer = (initialValue, result, errorArray) => () => {
  if (initialValue) {
    try {
      result = initialValue(initialValue = 0);
    } catch (caughtError) {
      errorArray = [caughtError];
    }
  }
  if (errorArray) {
    throw errorArray[0];
  }
  return result;
};
var p;
var W = lazyInitializer(() => {
  p = crypto;
});
";
    let (hashes, values) = inventory_of(code);
    let helpers = super::lazy_init_helper_names(&values);
    assert_eq!(
        helpers.into_iter().collect::<Vec<_>>(),
        vec!["lazyInitializer".to_string()]
    );
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules.len(), 1);
}

#[test]
fn a_three_parameter_memoizer_is_not_an_init_helper() {
    // Each has the helper's outline and lacks one of its roles: no stored
    // error thrown again, a guard that returns, a guard on another name,
    // a throw of something else.
    for memo in [
        "(fn, res, arg) => () => { if (fn) { res = fn(arg); } return res; }",
        "(fn, res, alt) => () => { if (fn) { res = fn(fn = 0); } if (alt) { return alt[0]; } return res; }",
        "(fn, res, err) => () => { if (fn) { res = fn(fn = 0); } if (res) { throw err[0]; } return res; }",
        "(fn, res, err) => () => { if (fn) { res = fn(fn = 0); } if (err) { throw res; } return res; }",
        "(fn, res, err) => () => { if (err) { throw err[0]; } return fn; }",
    ] {
        let code = format!(
            "var memo = {memo};\nvar seed;\nvar init_thing = memo(() => {{ seed = 1; }});\n"
        );
        let (hashes, values) = inventory_of(&code);
        assert!(
            super::lazy_init_helper_names(&values).is_empty(),
            "not a helper: {memo}"
        );
        let ex = extract_fossil_modules(&values, &hashes).expect("extract");
        assert!(ex.modules.is_empty(), "no phantom modules: {memo}");
    }
}

#[test]
fn a_module_whose_code_is_all_in_its_init_matches_itself_after_one_edit() {
    let module = |version: &str| {
        format!(
            "\
{ESM_HELPER}
var config, cache, limits, banner, theme, queue;
var firstInit = __esm(() => {{}});
var setupInit = __esm(() => {{
  config = {{ VERSION: \"{version}\", retries: 3 }};
  cache = new Map();
  limits = {{ files: 10, depth: 4 }};
  banner = makeBanner(config);
  theme = {{ dark: true }};
  queue = [];
}});
"
        )
    };
    let extract = |code: &str| {
        let (hashes, values) = inventory_of(code);
        extract_fossil_modules(&values, &hashes).expect("extract")
    };
    let before = extract(&module("2.1.275"));
    let after = extract(&module("2.1.276"));
    assert_eq!(
        before.modules[1].statements.len(),
        1,
        "the module is its init alone"
    );
    assert!(
        crate::twins::init_pair::same_module(&before.modules[1].code, &after.modules[1].code),
        "a module changed in one statement of its init is still the same module: {:?} vs {:?}",
        before.modules[1].code,
        after.modules[1].code
    );
}

#[test]
fn an_inits_assigned_bindings_are_read_per_statement() {
    let code = format!(
        "\
{helper}
var alphaValue, alphaSpare;
var alphaInit = __esm(() => {{ readConfig(0); (alphaValue = readConfig(1)), (alphaSpare = 2); alphaValue = 3; }});
var plain = 4;
",
        helper = ESM_HELPER
    );
    let (_, values) = inventory_of(&code);
    assert_eq!(
        super::init_assigns(&values),
        vec![None, None, Some("alphaSpare,alphaValue".to_string()), None]
    );
}

#[test]
fn a_module_that_lost_its_start_up_calls_is_the_same_module() {
    // One build starts a module's dependencies from its init, the next
    // orders them by chunk imports and writes no call.
    let module = |calls: &str| {
        let code = format!(
            "\
{ESM_HELPER}
var depInit = __esm(() => {{ readConfig(0); }});
function joinNames(names) {{ return names.join(\", \") || \"none\"; }}
var schema, tool;
var spawnInit = __esm(() => {{ {calls} schema = makeSchema(\"agent\"); tool = makeTool(schema, 2); }});
"
        );
        let (hashes, values) = inventory_of(&code);
        let mut ex = extract_fossil_modules(&values, &hashes).expect("extract");
        ex.modules.pop().expect("the module")
    };
    let before = module("depInit(); depInit(); depInit();");
    let after = module("");
    assert_eq!(before.code, after.code);
    assert_eq!(before.code.len(), 3, "a function, two values");
    assert_ne!(before.hashes, after.hashes, "the init statement changed");
}

#[test]
fn a_barrels_code_is_its_init_statement() {
    let code = format!(
        "\
{ESM_HELPER}
var depInit = __esm(() => {{ readConfig(0); }});
var barrelInit = __esm(() => {{ depInit(); }});
"
    );
    let (hashes, values) = inventory_of(&code);
    let ex = extract_fossil_modules(&values, &hashes).expect("extract");
    assert_eq!(ex.modules[1].code, vec![hashes[2].clone()]);
}

#[test]
fn an_init_is_the_code_it_runs_not_the_modules_it_starts() {
    let inits = |calls: &str| {
        let code = format!(
            "\
{ESM_HELPER}
var depInit = __esm(() => {{ readConfig(0); }});
function joinNames(names) {{ return names.join(\", \"); }}
var tool;
var toolInit = __esm(() => {{ {calls} tool = makeTool(\"agent\", 2); }});
function keepOne(list) {{ return list[0]; }}
var keepInit = __esm(() => {{ {calls} }});
"
        );
        let (hashes, values) = inventory_of(&code);
        let ex = extract_fossil_modules(&values, &hashes).expect("extract");
        ex.modules
            .into_iter()
            .map(|m| m.init_code)
            .collect::<Vec<_>>()
    };
    let (before, after) = (inits("depInit(); depInit();"), inits(""));
    assert_eq!(before, after);
    assert_eq!(
        before[2], "",
        "an init that only starts modules runs no code"
    );
    let paired = super::pair_inits_by_code(
        after.iter().map(String::as_str),
        before.iter().map(String::as_str),
    );
    assert_eq!(paired, vec![Some(0), Some(1), None]);
}

#[test]
fn init_code_two_modules_share_pairs_neither() {
    let paired =
        super::pair_inits_by_code(["a", "b", "b"].into_iter(), ["b", "a", "c"].into_iter());
    assert_eq!(paired, vec![Some(1), None, None]);
}

#[test]
fn a_module_without_an_init_is_no_part_of_the_next_ones_identity() {
    let code = format!(
        "\
{ESM_HELPER}
function formatRow(row) {{ return row.join(); }}
const limits = [1, 2];
var schema;
function readPart(part) {{ return part.trim(); }}
var readInit = __esm(() => {{ schema = readPart(\"a\"); }});
"
    );
    let (hashes, values) = inventory_of(&code);
    let known = extract_known_modules(&values, &hashes, &[0, 1, 1, 2, 2, 2]).expect("extract");
    let [module] = known.modules.as_slice() else {
        panic!("one init, one recorded module");
    };
    // Every statement is still in the segment, for the split to file.
    assert_eq!(module.statements, vec![0, 1, 2, 3, 4, 5]);
    assert_eq!(module.own_statements, vec![3, 4, 5]);
    assert_eq!(module.declared, vec!["schema", "readPart", "readInit"]);
    // Its code is that of the same module standing alone.
    let alone = format!(
        "\
{ESM_HELPER}
var schema;
function readPart(part) {{ return part.trim(); }}
var readInit = __esm(() => {{ schema = readPart(\"a\"); }});
"
    );
    let (hashes, values) = inventory_of(&alone);
    let alone = extract_known_modules(&values, &hashes, &[0, 1, 1, 1]).expect("extract");
    assert_eq!(module.code, alone.modules[0].code);
}
