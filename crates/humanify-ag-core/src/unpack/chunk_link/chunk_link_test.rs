//! The chunk linker on hand-written Bun code-split layouts: the shapes
//! `bun build --compile --splitting --format esm` writes (an entry that
//! imports `/$bunfs/root/<chunk>.js` siblings), linked back into one
//! program and RUN by Node where behaviour is the question.
// io: test code reads fixtures and writes scratch trees; it is not the pipeline
#![allow(clippy::disallowed_methods)]

use crate::output_tree::disk_test::Disk;
use std::path::{Path, PathBuf};

use super::{LinkReport, link};
use crate::unpack::input::read_input;

/// Write a layout into a fresh directory; the first file is the entry.
fn layout(files: &[(&str, &str)]) -> PathBuf {
    let dir = humanify_ag_io::scratch::temp_dir("chunk-link").unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir.join(files[0].0)
}

/// Run a linked program the way Bun's CommonJS output is run: strip the
/// pragma line, evaluate the wrapper, call it with the CommonJS bindings.
/// Returns stdout; a failing run fails the test with its stderr.
fn run(text: &str) -> String {
    let dir = humanify_ag_io::scratch::temp_dir("chunk-link-run").unwrap();
    let file = dir.join("linked.js");
    std::fs::write(&file, text).unwrap();
    let loader = "const p=process.argv[1];\
        const t=require('fs').readFileSync(p,'utf8').split('\\n').slice(1).join('\\n');\
        const f=require('vm').runInThisContext(t,{filename:p});\
        f(exports,require,module,p,require('path').dirname(p));";
    let out = std::process::Command::new("node")
        .args(["-e", loader])
        .arg(&file)
        .output()
        .expect("node is on PATH (the gate, cargo dev check, needs it)");
    assert!(
        out.status.success(),
        "the linked program failed under Node:\n{}\n--- program ---\n{text}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn linked(entry: &Path) -> (String, LinkReport) {
    let bundle = read_input(entry, &Disk).unwrap();
    let report = bundle.link.expect("the layout is linked");
    (bundle.text, report)
}

const HEAD: &str = "// @bun\n";

#[test]
fn a_single_file_bundle_is_read_unchanged() {
    let text = "// @bun @bun-cjs\n(function(exports, require, module, __filename, __dirname) {console.log(1)})\n";
    let entry = layout(&[("index.js", text)]);
    let bundle = read_input(&entry, &Disk).unwrap();
    assert!(bundle.link.is_none());
    assert_eq!(bundle.text, text);
}

#[test]
fn an_esm_file_without_bunfs_siblings_is_read_unchanged() {
    // An absolute bunfs specifier whose file is not on disk, and a
    // relative one: neither is this layout.
    let text = format!(
        "{HEAD}import{{a as b}}from\"/$bunfs/root/chunk-missing.js\";import\"./chunk-x.js\";b();\n"
    );
    let entry = layout(&[("index.js", &text), ("chunk-x.js", "export{};")]);
    let bundle = read_input(&entry, &Disk).unwrap();
    assert!(bundle.link.is_none());
    assert_eq!(bundle.text, text);
}

#[test]
fn named_imports_become_the_exporting_chunks_binding() {
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}// Version: 1.0.0\nimport{{xA as a}}from\"/$bunfs/root/chunk-one.js\";console.log(a(2));\n"
            ),
        ),
        (
            "chunk-one.js",
            &format!("{HEAD}function r(n){{return n*21}}\nexport{{r as xA}};\n"),
        ),
    ]);
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "42\n");
    assert!(text.starts_with(
        "// @bun @bun-cjs\n(function(exports, require, module, __filename, __dirname) {"
    ));
    assert!(
        text.contains("// Version: 1.0.0"),
        "the entry's header is kept:\n{text}"
    );
    assert!(
        !text.contains("import{") && !text.contains("export{"),
        "{text}"
    );
    assert_eq!(report.chunks_linked, 2);
}

#[test]
fn colliding_top_level_names_are_renamed_apart() {
    // Both chunks bind `a` and `n` at the top level; the entry's nested
    // scope binds `b`, the name its import alias stands for.
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import{{p as b}}from\"/$bunfs/root/chunk-p.js\";import{{q as c}}from\"/$bunfs/root/chunk-q.js\";\
                 var a=\"entry\";function show(){{let n=b(),q=c();console.log(a,n,q)}}show();\n"
            ),
        ),
        (
            "chunk-p.js",
            &format!("{HEAD}var a=\"P\";function n(){{return a}}export{{n as p}};\n"),
        ),
        (
            "chunk-q.js",
            &format!("{HEAD}var a=\"Q\";function n(){{let q=a;return q}}export{{n as q}};\n"),
        ),
    ]);
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "entry P Q\n");
    assert!(report.renamed > 0);
}

#[test]
fn a_renamed_apart_name_reads_back_as_the_name_the_chunk_declared() {
    use super::declared_name;
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import{{p as b}}from\"/$bunfs/root/chunk-p.js\";var __e=\"entry\";console.log(__e,b());\n"
            ),
        ),
        (
            "chunk-p.js",
            &format!("{HEAD}var __e=\"P\";function n(){{return __e}}export{{n as p}};\n"),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert!(text.contains("__e$1"), "{text}");
    assert_eq!(declared_name("__e$1"), "__e");
    assert_eq!(declared_name("__e$12"), "__e");
    assert_eq!(declared_name("__e"), "__e");
    assert_eq!(declared_name("a$b"), "a$b");
    assert_eq!(declared_name("$1"), "$1");
    assert_eq!(declared_name("a$"), "a$");
}

#[test]
fn a_re_export_chain_resolves_to_the_defining_binding() {
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import{{Y as y}}from\"/$bunfs/root/chunk-facade.js\";console.log(y());\n"
            ),
        ),
        (
            "chunk-facade.js",
            &format!(
                "{HEAD}import{{X as a}}from\"/$bunfs/root/chunk-real.js\";export{{a as Y}};\n"
            ),
        ),
        (
            "chunk-real.js",
            &format!("{HEAD}function f(){{return\"real\"}}export{{f as X}};\n"),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "real\n");
}

#[test]
fn static_imports_evaluate_in_module_order() {
    // ESM order: a module's imports (depth first, in source order) run
    // before its own body, each module once.
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import\"/$bunfs/root/chunk-a.js\";import\"/$bunfs/root/chunk-b.js\";console.log(\"entry\");\n"
            ),
        ),
        (
            "chunk-a.js",
            &format!("{HEAD}import\"/$bunfs/root/chunk-c.js\";console.log(\"a\");\n"),
        ),
        (
            "chunk-b.js",
            &format!("{HEAD}import\"/$bunfs/root/chunk-c.js\";console.log(\"b\");\n"),
        ),
        ("chunk-c.js", &format!("{HEAD}console.log(\"c\");\n")),
    ]);
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "c\na\nb\nentry\n");
    assert_eq!(report.eager, 4);
    assert_eq!(report.lazy, 0);
}

#[test]
fn a_lazily_imported_chunk_runs_only_when_imported_and_once() {
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}async function main(){{console.log(\"start\");\
                 let{{lazy:l}}=await import(\"/$bunfs/root/chunk-l.js\");console.log(l());\
                 let m=await import(\"/$bunfs/root/chunk-l.js\");console.log(m.lazy===l)}}main();\n"
            ),
        ),
        (
            "chunk-l.js",
            &format!(
                "{HEAD}import{{d as e}}from\"/$bunfs/root/chunk-d.js\";var t=[];t.push(e);console.log(\"l ran\");\
                 function f(){{return t.length}}export{{f as lazy}};\n"
            ),
        ),
        (
            "chunk-d.js",
            &format!("{HEAD}console.log(\"d ran\");var x=7;export{{x as d}};\n"),
        ),
    ]);
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "start\nd ran\nl ran\n1\ntrue\n");
    assert_eq!(report.lazy, 2);
    assert_eq!(report.dynamic_imports, 2);
}

#[test]
fn a_lazy_chunks_functions_stay_at_the_top_level() {
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-l.js\").then((m)=>console.log(m.g()));\n"),
        ),
        (
            "chunk-l.js",
            &format!("{HEAD}function pureFn(){{return 5}}var k=pureFn();export{{pureFn as g}};\n"),
        ),
    ]);
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "5\n");
    // The function is a top-level statement; only the call moves into the
    // chunk's init.
    assert!(text.contains("function pureFn(){return 5}var k;"), "{text}");
    assert!(text.contains("k=pureFn();"), "{text}");
    assert_eq!(report.inits, 1);
    // The namespace object is Bun's: `var ns={};__export(ns,{g:()=>…})`,
    // whose arrows are not functions with names to transfer.
    assert!(text.contains("={};__export("), "{text}");
    assert!(text.contains("g:()=>pureFn"), "{text}");
}

#[test]
fn a_lazy_chunks_node_built_in_import_is_a_top_level_declaration() {
    let lazy = |import: &str| {
        layout(&[
            (
                "index.js",
                &format!(
                    "{HEAD}import(\"/$bunfs/root/chunk-l.js\").then((m)=>console.log(m.g()));\n"
                ),
            ),
            (
                "chunk-l.js",
                &format!("{HEAD}{import}var k=[g];function g(){{return v}}export{{g}};\n"),
            ),
        ])
    };
    let (text, _) = linked(&lazy("import{sep as v}from\"path\";"));
    assert_eq!(run(&text), "/\n");
    let init = text.split("=__esm(()=>{").nth(1).unwrap();
    assert!(!init.contains("require("), "{text}");
    assert!(text.contains("=require(\"path\");"), "{text}");
    let (text, _) = linked(&lazy("import{pad as v}from\"left-pad\";"));
    let init = text.split("=__esm(()=>{").nth(1).unwrap();
    assert!(init.contains("=require(\"left-pad\");"), "{text}");
}

#[test]
fn a_lazy_chunk_with_only_built_in_imports_has_no_init() {
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-l.js\").then((m)=>console.log(m.g()));\n"),
        ),
        (
            "chunk-l.js",
            &format!("{HEAD}import{{sep as v}}from\"path\";function g(){{return v}}export{{g}};\n"),
        ),
    ]);
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "/\n");
    assert_eq!(report.inits, 0);
}

#[test]
fn a_default_export_expression_is_bound() {
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import(\"/$bunfs/root/chunk-d.js\").then((m)=>console.log(m.default.v));\n"
            ),
        ),
        (
            "chunk-d.js",
            &format!("{HEAD}function mk(){{return{{v:9}}}}export default mk();\n"),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "9\n");
}

#[test]
fn import_meta_becomes_the_commonjs_bindings() {
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import{{m as m}}from\"/$bunfs/root/chunk-m.js\";m();\n"),
        ),
        (
            "chunk-m.js",
            &format!(
                "{HEAD}var r=import.meta.require;function m(){{console.log(import.meta.dirname===__dirname,\
                 import.meta.url===require(\"url\").pathToFileURL(__filename).href,r(\"path\").sep,\
                 import.meta.dir===__dirname,import.meta.path===__filename,import.meta.filename===__filename,\
                 import.meta.file===require(\"path\").basename(__filename),typeof import.meta.main)}}export{{m}};\n"
            ),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert!(!text.contains("import.meta"), "{text}");
    assert_eq!(run(&text), "true true / true true true true boolean\n");
}

#[test]
fn import_meta_require_of_a_chunk_initializes_it_synchronously() {
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}console.log(\"a\");console.log(import.meta.require(\"/$bunfs/root/chunk-s.js\").s());\n"
            ),
        ),
        (
            "chunk-s.js",
            &format!(
                "{HEAD}console.log(\"s ran\");function f(){{return\"sync\"}}export{{f as s}};\n"
            ),
        ),
    ]);
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "a\ns ran\nsync\n");
    assert_eq!(report.sync_requires, 1);
}

#[test]
fn external_imports_become_requires() {
    let entry = layout(&[(
        "index.js",
        &format!(
            "{HEAD}import\"path\";import p from\"path\";import{{join as j}}from\"path\";import*as q from\"path\";console.log(p.sep,j(\"a\",\"b\"),q.sep);\n"
        ),
    )]);
    // A lone entry with only externals is not a chunked layout ...
    assert!(read_input(&entry, &Disk).unwrap().link.is_none());
    // ... but the linker still maps its externals when it links one.
    let (text, _, _) = link(&entry, &Disk, None).unwrap();
    assert_eq!(run(&text), "/ a/b /\n");
}

/// Bun's `__toESM` (the runtime chunk of a `--compile --splitting` build).
const TO_ESM: &str = "var f=Object.create;var{getPrototypeOf:h,defineProperty:d,getOwnPropertyNames:i}=Object;\
var p=Object.prototype.hasOwnProperty;function s(r){return this[r]}var x,b,g=(r,e,t)=>{var u=r!=null&&typeof r===\"object\";\
if(u){var a=e?x??=new WeakMap:b??=new WeakMap,c=a.get(r);if(c)return c}t=r!=null?f(h(r)):{};\
let n=e||!r||!r.__esModule?d(t,\"default\",{value:r,enumerable:!0}):t;for(let o of i(r))if(!p.call(n,o))\
d(n,o,{get:s.bind(r,o),enumerable:!0});if(u)a.set(r,n);return n};";

#[test]
fn external_imports_take_buns_commonjs_shape() {
    // Bun's CommonJS output (the shape the prior release was matched in):
    // a named import reads a member of `require(m)`; a default import
    // reads `.default` of `__toESM(require(m))`.
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import{{t as t}}from\"/$bunfs/root/chunk-rt.js\";import p from\"path\";import{{join as j,sep}}from\"path\";\
                 import*as q from\"path\";function show(){{console.log(p.sep,j(\"a\",\"b\"),{{sep}}.sep,q.sep,typeof t)}}show();\n"
            ),
        ),
        ("chunk-rt.js", &format!("{HEAD}{TO_ESM}export{{g as t}};\n")),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "/ a/b / / function\n");
    let body = text.split("function show()").nth(1).unwrap();
    assert!(body.contains(".default.sep"), "{body}");
    assert!(body.contains(".join(\"a\",\"b\")"), "{body}");
    assert!(body.contains("{sep: "), "{body}");
    assert!(text.contains("=g(require(\"path\"))"), "{text}");
}

#[test]
fn a_shorthand_property_keeps_its_key_when_the_binding_is_renamed() {
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import{{v as w}}from\"/$bunfs/root/chunk-v.js\";var a=1;console.log(JSON.stringify(w()),a);\n"
            ),
        ),
        (
            "chunk-v.js",
            &format!("{HEAD}var a=2;function v(){{return{{a}}}}export{{v}};\n"),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "{\"a\":2} 1\n");
}

#[test]
fn top_level_await_in_a_chunk_is_refused() {
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import{{v as w}}from\"/$bunfs/root/chunk-v.js\";w();\n"),
        ),
        (
            "chunk-v.js",
            &format!("{HEAD}var a=await Promise.resolve(1);function v(){{return a}}export{{v}};\n"),
        ),
    ]);
    let err = read_input(&entry, &Disk).unwrap_err();
    assert!(err.to_string().contains("top-level await"), "{err}");
}

#[test]
fn an_import_of_a_name_the_chunk_does_not_export_is_refused() {
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import{{nope as w}}from\"/$bunfs/root/chunk-v.js\";w();\n"),
        ),
        (
            "chunk-v.js",
            &format!("{HEAD}function v(){{}}export{{v}};\n"),
        ),
    ]);
    let err = read_input(&entry, &Disk).unwrap_err();
    assert!(err.to_string().contains("nope"), "{err}");
}

#[test]
fn linking_is_deterministic() {
    let files = [
        (
            "index.js",
            format!(
                "{HEAD}import{{p as b}}from\"/$bunfs/root/chunk-p.js\";import(\"/$bunfs/root/chunk-q.js\");b();\n"
            ),
        ),
        (
            "chunk-p.js",
            format!("{HEAD}var a=1;function n(){{return a}}export{{n as p}};\n"),
        ),
        (
            "chunk-q.js",
            format!("{HEAD}var a=2;console.log(a);function n(){{return a}}export{{n as q}};\n"),
        ),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let one = linked(&layout(&files)).0;
    let two = linked(&layout(&files)).0;
    assert_eq!(one, two);
}

#[test]
fn a_lazy_chunk_is_written_beside_the_chunk_that_loads_it() {
    // Bun's single-file layout keeps a lazily loaded module near its
    // importer: the entry's static imports A then B, A loads L lazily —
    // written L, A, B, entry (each chunk after what it reaches).
    // Evaluation order is unchanged (L runs only when loaded).
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import\"/$bunfs/root/chunk-a.js\";import\"/$bunfs/root/chunk-b.js\";console.log(\"ENTRY\");\n"
            ),
        ),
        (
            "chunk-a.js",
            &format!(
                "{HEAD}console.log(\"A\");export function la(){{return import(\"/$bunfs/root/chunk-l.js\")}}\n"
            ),
        ),
        ("chunk-b.js", &format!("{HEAD}console.log(\"B\");\n")),
        ("chunk-l.js", &format!("{HEAD}console.log(\"L\");\n")),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "A\nB\nENTRY\n");
    let at = |s: &str| text.find(s).unwrap();
    assert!(
        at("\"L\"") < at("\"A\"") && at("\"A\"") < at("\"B\"") && at("\"B\"") < at("\"ENTRY\""),
        "{text}"
    );
}

#[test]
fn an_alias_of_import_meta_require_becomes_require_itself() {
    // Bun's ESM runtime chunk binds `var k=import.meta.require` and the
    // CommonJS factories call it; Bun's single-file output calls the
    // wrapper's `require` directly — the shape the prior was matched in.
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import{{c as r}}from\"/$bunfs/root/chunk-rt.js\";var a=1,p=r(\"path\");console.log(p.sep,a);\n"
            ),
        ),
        (
            "chunk-rt.js",
            &format!("{HEAD}var x=2,k=import.meta.require,y=3;export{{k as c,x,y}};\n"),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "/ 1\n");
    assert!(text.contains("p=require(\"path\")"), "{text}");
    assert!(
        !text.contains("=require;") && !text.contains("=require,"),
        "{text}"
    );
}

#[test]
fn the_declarators_beside_a_dropped_alias_keep_their_own_input_bytes() {
    for list in [
        "x=20,y=30,k=import.meta.require",
        "k=import.meta.require,x=20,y=30",
        "x=20,k=import.meta.require,y=30",
    ] {
        let chunk = format!("{HEAD}var {list};export{{k as c,x,y}};\n");
        let entry = layout(&[
            (
                "index.js",
                &format!(
                    "{HEAD}import{{c as r,x,y}}from\"/$bunfs/root/chunk-r.js\";console.log(r(\"path\").sep,x,y);\n"
                ),
            ),
            ("chunk-r.js", &chunk),
        ]);
        let (text, _, map) = link(&entry, &Disk, None).unwrap();
        assert!(
            !text.contains("=require;") && !text.contains("=require,"),
            "{text}"
        );
        assert_eq!(run(&text), "/ 20 30\n", "{text}");
        for value in ["20", "30"] {
            let at = map.source_of(text.find(value).unwrap() as u32);
            assert_eq!(
                at,
                Some((1, Some(chunk.find(value).unwrap() as u32))),
                "{value} of {list}: {text}"
            );
        }
    }
}

#[test]
fn an_alias_of_import_meta_require_read_under_a_shadowing_require_stays_a_binding() {
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import{{c as r}}from\"/$bunfs/root/chunk-rt.js\";\
                 function f(require){{return r(\"path\").sep+require}}console.log(f(\"!\"));\n"
            ),
        ),
        (
            "chunk-rt.js",
            &format!("{HEAD}var k=import.meta.require;export{{k as c}};\n"),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "/!\n");
}

#[test]
fn a_lazy_chunks_external_imports_load_only_with_the_chunk() {
    // Bun resolves some packages itself (`ws`); under Node an eager
    // `require` of one would fail the whole program at load. As in Bun's
    // single-file output, a lazy chunk's externals load in its init.
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}function never(){{return import(\"/$bunfs/root/chunk-x.js\")}}\
                 import(\"/$bunfs/root/chunk-p.js\").then((m)=>console.log(m.sep()));\n"
            ),
        ),
        (
            "chunk-x.js",
            &format!(
                "{HEAD}import w from\"not-installed-anywhere\";function f(){{return w}}export{{f}};\n"
            ),
        ),
        (
            "chunk-p.js",
            &format!(
                "{HEAD}import{{sep as s}}from\"path\";function sep(){{return s}}export{{sep}};\n"
            ),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "/\n");
}

/// Bun's `__commonJS` helper shape (`(cb, mod) => () => …`).
const CJS: &str = "(e,t)=>()=>(t||e((t={exports:{}}).exports,t),t.exports)";

/// The text of the init the linker wrote for the chunk whose code holds
/// `marker` (the `__esm(()=>{…})` body after it).
fn init_after<'t>(text: &'t str, marker: &str) -> &'t str {
    let from = text
        .find(marker)
        .unwrap_or_else(|| panic!("{marker} in:\n{text}"));
    let rest = &text[from..];
    let open = rest.find("=__esm(()=>{").expect("an init") + "=__esm(()=>{".len();
    let close = rest[open..].find("});").expect("the init's end");
    &rest[open..open + close]
}

#[test]
fn a_default_import_of_a_built_in_runs_after_the_interop_helpers_init() {
    // Claude Code 2.1.248+: Bun's runtime chunk, with
    // its `__toESM`, is itself reached only lazily. A chunk that
    // default-imports a built-in reads it through that helper, whose
    // values (`Object.create`, …) its chunk's init sets: the helper's
    // init must have run before the import is read, as ESM evaluates a
    // module's imports before its body.
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import(\"/$bunfs/root/chunk-l.js\").then((m)=>console.log(m.sep()));\n"
            ),
        ),
        (
            "chunk-l.js",
            &format!(
                "{HEAD}import{{t as g}}from\"/$bunfs/root/chunk-rt.js\";import p from\"path\";\
                 function sep(){{return p.sep+typeof g}}export{{sep}};\n"
            ),
        ),
        ("chunk-rt.js", &format!("{HEAD}{TO_ESM}export{{g as t}};\n")),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "/function\n");
}

#[test]
fn an_eager_default_import_runs_the_lazy_helpers_init_first() {
    // The first `__toESM` written can sit in a lazy chunk the eager code
    // never imports: its init runs before the helper is called.
    let entry = layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import p from\"path\";function never(){{return import(\"/$bunfs/root/chunk-rt.js\")}}\
                 console.log(p.sep,typeof never);\n"
            ),
        ),
        ("chunk-rt.js", &format!("{HEAD}{TO_ESM}export{{g as t}};\n")),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "/ function\n");
}

#[test]
fn a_factory_call_waits_for_a_helper_declared_beside_moved_values() {
    // Claude Code 2.1.269+: a pre-bundled dependency
    // declares its own `__commonJS` helper in ONE `var` with values that
    // read `Object`, and its wrapped modules in a later statement. The
    // helper must exist before any factory call runs.
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-l.js\").then((m)=>console.log(m.v()));\n"),
        ),
        (
            "chunk-l.js",
            &format!(
                "{HEAD}var{{create:c}}=Object,J={CJS};function d(x){{return x}}\
                 var r=J((e,m)=>{{m.exports=d(5)}});function v(){{return r()+typeof c}}export{{v}};\n"
            ),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "5function\n");
}

#[test]
fn a_lazy_chunk_runs_every_statement_in_its_init_but_order_free_ones() {
    // ESM: a lazily loaded chunk's statements run when it is loaded, in
    // order. Only what is order-free stays at the top level: function
    // declarations (hoisted, as ESM instantiation does), values that run
    // no code, and Bun's `__commonJS` / `__esm` helpers and the factories
    // they wrap (building a thunk runs nothing; Bun's single-file bundles
    // keep them there, and the bun adapter extracts them from there).
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-l.js\").then((m)=>console.log(m.v()));\n"),
        ),
        (
            "chunk-l.js",
            &format!(
                "{HEAD}var z=5;class K{{static s=z+1;m(){{return z}}}}var o={{k:z}},q=()=>o.k;var J={CJS};\
                 var r=J((e,m)=>{{m.exports=new K().m()+q()}});function v(){{return r()}}export{{v}};\n"
            ),
        ),
    ]);
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "10\n");
    assert_eq!(report.inits, 1);
    let init = init_after(&text, "var z");
    for moved in ["K=class K", "o={k:z}"] {
        assert!(init.contains(moved), "{moved} runs in the init: {init}");
    }
    assert!(!init.contains("z=5") && !init.contains("q=()=>"), "{init}");
    assert!(!init.contains("J=") && !init.contains("r="), "{init}");
    assert!(text.contains(&format!("var J={CJS};")), "{text}");
    assert!(text.contains("var r=J((e,m)=>"), "{text}");
}

#[test]
fn a_lazy_chunks_values_that_run_no_code_stay_at_the_top_level() {
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-l.js\").then((m)=>console.log(m.v()));\n"),
        ),
        (
            "chunk-l.js",
            &format!(
                "{HEAD}var re=/a+/g,s=new Set([\"a\",\"b\"]),o={{k:1,f(){{return 2}},n:[1,-2]}},\
                 fr=Object.freeze({{a:1}}),sym=Symbol(\"x\");\
                 class K{{static n=3;m(){{return 1}}[Symbol.iterator](){{}}}}class E extends Error{{}}\
                 class S{{static n=console.log(\"static ran\")}}class D extends K{{}}\
                 var u=o.k,w=[console.log(\"w ran\")],sp={{...o}},t=new K,c={{[u]:1}};\
                 function v(){{return[re.test(\"aa\"),s.size,o.f(),new K().m(),new E instanceof Error,\
                 fr.a,typeof sym,u,sp.k,new D().m(),S.n,w.length,t.m(),c[1]].join(\":\")}}export{{v}};\n"
            ),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(
        run(&text),
        "static ran\nw ran\ntrue:2:2:1:true:1:symbol:1:1:1::1:1:1\n"
    );
    let init = init_after(&text, "var re");
    for moved in [
        "S=class S",
        "D=class D",
        "u=o.k",
        "w=[",
        "sp={",
        "t=new K",
        "c={",
    ] {
        assert!(init.contains(moved), "{moved} runs in the init: {init}");
    }
    for kept in ["re=", "s=new Set", "o={", "fr=", "sym=", "K=", "E="] {
        assert!(
            !init.contains(kept),
            "{kept} stays outside the init: {init}"
        );
    }
    assert!(text.contains("class K{static n=3;"), "{text}");
    assert!(text.contains("class E extends Error{}"), "{text}");
}

#[test]
fn a_value_built_by_a_name_the_chunk_binds_runs_in_the_init() {
    // `Map` here is the chunk's own function, not the built-in.
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-l.js\").then((m)=>console.log(m.v()));\n"),
        ),
        (
            "chunk-l.js",
            &format!(
                "{HEAD}function Map(){{console.log(\"own map\")}}var m=new Map();\
                 function v(){{return typeof m}}export{{v}};\n"
            ),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "own map\nobject\n");
    assert!(init_after(&text, "var m").contains("m=new Map()"), "{text}");
}

#[test]
fn a_lazy_chunks_var_declared_in_a_nested_block_is_refused() {
    // Moved into the init, `var y` would become the init's own binding.
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-l.js\").then((m)=>console.log(m.g()));\n"),
        ),
        (
            "chunk-l.js",
            &format!("{HEAD}if(globalThis){{var y=1}}function g(){{return y}}export{{g}};\n"),
        ),
    ]);
    let err = link(&entry, &Disk, None).unwrap_err();
    assert!(err.to_string().contains("nested block"), "{err}");
}

#[test]
fn a_lazy_chunks_side_effect_import_declares_no_empty_name() {
    // `import "m"` loads with no binding: the hoisted `var` must not list
    // an empty name beside the chunk's other external bindings.
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-l.js\").then((m)=>console.log(m.s()));\n"),
        ),
        (
            "chunk-l.js",
            &format!(
                "{HEAD}import\"path\";import{{sep as p}}from\"path\";function s(){{return p}}export{{s}};\n"
            ),
        ),
    ]);
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "/\n");
}

/// The name of the init the linker wrote around the chunk whose code
/// holds `marker` (`var <name>=__esm(()=>{…marker…})`).
fn init_name_of(text: &str, marker: &str) -> String {
    let at = text
        .find(marker)
        .unwrap_or_else(|| panic!("{marker} in:\n{text}"));
    let open = text[..at].rfind("=__esm(()=>{").expect("an init");
    let var = text[..open].rfind("var ").expect("the init's var") + "var ".len();
    text[var..open].to_string()
}

/// The namespace object `import()` of the chunk with init `init` reads
/// (`(init(), ns)`).
fn ns_name_of(text: &str, init: &str) -> String {
    let call = format!("({init}(), ");
    let at = text
        .find(&call)
        .unwrap_or_else(|| panic!("{call} in:\n{text}"))
        + call.len();
    let end = text[at..].find(')').expect("the pair's end");
    text[at..at + end].to_string()
}

/// A layout whose entry loads `chunk-x.js` lazily, after loading each of
/// `before` lazily first; `before` holds (chunk name, chunk code).
fn x_after(before: &[(&str, &str)]) -> String {
    let mut loads = String::new();
    let mut files = Vec::new();
    for (name, code) in before {
        loads.push_str(&format!("await import(\"/$bunfs/root/chunk-{name}.js\");"));
        files.push((format!("chunk-{name}.js"), format!("{HEAD}{code}\n")));
    }
    let entry = format!(
        "{HEAD}(async()=>{{{loads}let m=await import(\"/$bunfs/root/chunk-x.js\");console.log(m.xv())}})();\n"
    );
    files.insert(0, ("index.js".to_string(), entry));
    files.push((
        "chunk-x.js".to_string(),
        format!(
            "{HEAD}console.log(\"x ran\");var q=3;function w(){{return q}}export{{w as xv}};\n"
        ),
    ));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    linked(&layout(&files)).0
}

const NEW: (&str, &str) = ("new", "console.log(\"new ran\");var v=1;export{v};");
const OTHER: (&str, &str) = ("other", "console.log(\"other ran\");var v=2;export{v};");

#[test]
fn a_chunks_init_and_namespace_keep_their_names_when_a_chunk_is_added_before_it() {
    // The init and namespace names were the chunk's position in
    // the written order (`__chunkInit<k>`), so one chunk added earlier
    // renamed every later one, in every file that calls it.
    let alone = x_after(&[]);
    let after_one = x_after(&[NEW]);
    let after_two = x_after(&[NEW, OTHER]);
    assert_eq!(run(&alone), "x ran\n3\n");
    assert_eq!(run(&after_two), "new ran\nother ran\nx ran\n3\n");
    let init = init_name_of(&alone, "\"x ran\"");
    assert_eq!(init, init_name_of(&after_one, "\"x ran\""), "{after_one}");
    assert_eq!(init, init_name_of(&after_two, "\"x ran\""), "{after_two}");
    let ns = ns_name_of(&alone, &init);
    assert_eq!(ns, ns_name_of(&after_two, &init), "{after_two}");
}

#[test]
fn the_linkers_init_and_namespace_names_are_left_to_the_naming_stage() {
    // A name the naming stage treats as a bundler helper
    // (`__word…`) is never renamed nor carried from the prior version;
    // the linker's names must be ordinary (eligible) bindings, as Bun's
    // own per-module inits were before the split.
    use crate::rename::eligibility::{NeverRename, is_eligible};
    let text = x_after(&[NEW]);
    for marker in ["\"x ran\"", "\"new ran\""] {
        let init = init_name_of(&text, marker);
        let ns = ns_name_of(&text, &init);
        for name in [&init, &ns] {
            assert!(
                is_eligible(name, NeverRename::default()),
                "{name} in:\n{text}"
            );
        }
    }
}

#[test]
fn chunks_with_the_same_code_up_to_names_get_distinct_inits() {
    // Two lazily loaded chunks that differ only in their minified names
    // share a content key; the linked program still needs two inits, and
    // which gets which does not depend on the written order alone.
    let a = (
        "a",
        "var alphaOnly=[];alphaOnly.push(1);export{alphaOnly as v};",
    );
    let b = (
        "b",
        "var betaOnly=[];betaOnly.push(1);export{betaOnly as v};",
    );
    let text = x_after(&[a, b]);
    assert_eq!(run(&text), "x ran\n3\n");
    let ia = init_name_of(&text, "alphaOnly.push");
    let ib = init_name_of(&text, "betaOnly.push");
    assert_ne!(ia, ib, "{text}");
}

#[test]
fn a_chunks_init_name_ignores_comments_and_minified_names() {
    // Every chunk of a release carries the release in a header comment,
    // and Bun re-minifies names per build: neither is a change to the
    // module, so neither may rename its init.
    let one = |header: &str, q: &str, w: &str| {
        let entry = layout(&[
            (
                "index.js",
                &format!(
                    "{HEAD}import(\"/$bunfs/root/chunk-x.js\").then((m)=>console.log(m.xv()));\n"
                ),
            ),
            (
                "chunk-x.js",
                &format!(
                    "{HEAD}// Version: {header}\nconsole.log(\"x ran\");var {q}=3;function {w}(){{return {q}}}export{{{w} as xv}};\n"
                ),
            ),
        ]);
        let text = linked(&entry).0;
        init_name_of(&text, "\"x ran\"")
    };
    assert_eq!(one("1.0.0", "q", "w"), one("1.0.1", "Kz", "Ab"));
}

#[test]
fn a_chunks_init_name_ignores_its_import_and_export_lists() {
    // A chunk lists a side-effect import of every chunk it needs and
    // exports what other chunks use: both change when the chunks around
    // it change, while its own code does not.
    let one = |imports: &str, exports: &str| {
        let entry = layout(&[
            (
                "index.js",
                &format!(
                    "{HEAD}import(\"/$bunfs/root/chunk-x.js\").then((m)=>console.log(m.xv()));\n"
                ),
            ),
            (
                "chunk-x.js",
                &format!(
                    "{HEAD}{imports}console.log(\"x ran\");var q=3;function w(){{return q}}{exports}\n"
                ),
            ),
            ("chunk-s.js", &format!("{HEAD}var s=1;export{{s}};\n")),
        ]);
        let text = linked(&entry).0;
        init_name_of(&text, "\"x ran\"")
    };
    assert_eq!(
        one("", "export{w as xv};"),
        one(
            "import\"/$bunfs/root/chunk-s.js\";",
            "export{w as xv,q as qq};"
        )
    );
}

#[test]
fn chunks_with_no_code_are_named_by_what_they_load_not_where_they_are_written() {
    // A chunk with no code of its own (its init only runs the inits of the
    // chunks it imports) has the same content as every other such chunk;
    // what tells two apart is what they load, never the written order.
    let link_in = |first: &str, second: &str| {
        let entry = layout(&[
            (
                "index.js",
                &format!(
                    "{HEAD}(async()=>{{await import(\"/$bunfs/root/chunk-{first}.js\");await import(\"/$bunfs/root/chunk-{second}.js\")}})();\n"
                ),
            ),
            (
                "chunk-ba.js",
                &format!("{HEAD}import\"/$bunfs/root/chunk-pa.js\";\n"),
            ),
            (
                "chunk-bb.js",
                &format!("{HEAD}import\"/$bunfs/root/chunk-pb.js\";\n"),
            ),
            ("chunk-pa.js", &format!("{HEAD}console.log(\"pa ran\");\n")),
            ("chunk-pb.js", &format!("{HEAD}console.log(\"pb ran\");\n")),
        ]);
        let text = linked(&entry).0;
        assert_eq!(
            run(&text),
            format!("p{} ran\np{} ran\n", &first[1..], &second[1..])
        );
        // A barrel's init calls the init of the chunk it loads.
        let pa = init_name_of(&text, "\"pa ran\"");
        let pb = init_name_of(&text, "\"pb ran\"");
        let barrel_of = |inner: &str| {
            let call = format!("{inner}();");
            let at = text
                .find(&format!("=__esm(()=>{{{call}"))
                .unwrap_or_else(|| panic!("{call} in:\n{text}"));
            let var = text[..at].rfind("var ").unwrap() + "var ".len();
            text[var..at].to_string()
        };
        (barrel_of(&pa), barrel_of(&pb))
    };
    let (a1, b1) = link_in("ba", "bb");
    let (a2, b2) = link_in("bb", "ba");
    assert_ne!(a1, b1);
    assert_eq!((a1, b1), (a2, b2));
}

#[test]
fn the_link_map_points_every_copied_run_at_its_chunk_bytes() {
    let files = [
        (
            "index.js",
            format!(
                "{HEAD}import{{a as x}}from\"/$bunfs/root/chunk-a.js\";function main(){{return x()+1}}\
console.log(main());import(\"/$bunfs/root/chunk-b.js\").then((m)=>console.log(m.b()));\n"
            ),
        ),
        (
            "chunk-a.js",
            format!("{HEAD}function a(){{return 41}}export{{a}};\n"),
        ),
        (
            "chunk-b.js",
            format!(
                "{HEAD}var k=7;class C{{static s=k;v(){{return k}}}}function b(){{return new C().v()}}export{{b}};\n"
            ),
        ),
    ];
    let refs: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let entry = layout(&refs);
    let (text, _, map) = link(&entry, &Disk, None).unwrap();
    assert_eq!(run(&text), "42\n7\n");
    assert_eq!(map.files, ["index.js", "chunk-a.js", "chunk-b.js"]);
    for r in map.runs.iter().filter(|r| !r.edited) {
        let chunk = &files[r.chunk as usize].1;
        let (out, src, len) = (r.out as usize, r.src as usize, r.len as usize);
        assert_eq!(text[out..out + len], chunk[src..src + len]);
    }
    let at = |needle: &str| map.source_of(text.find(needle).unwrap() as u32);
    let in_chunk = |file: usize, needle: &str| {
        Some((
            file as u32,
            Some(files[file].1.find(needle).unwrap() as u32),
        ))
    };
    assert_eq!(at("return 41"), in_chunk(1, "return 41"));
    assert_eq!(at("return k"), in_chunk(2, "return k"));
    assert_eq!(at("return new C"), in_chunk(2, "return new C"));
    assert_eq!(at("console.log(main"), in_chunk(0, "console.log(main"));
    let renamed = map.source_of(text.find("()+1").unwrap() as u32 - 1);
    assert_eq!(renamed, in_chunk(0, "x()+1"));
    assert_eq!(at("=class"), in_chunk(2, "class C"));
    assert_eq!(at("// @bun"), None);
    let init = text.find("=7").unwrap() as u32;
    assert_eq!(map.source_of(init - 1).map(|s| s.0), Some(2));
}

/// A lazy chunk `x` importing `s`, `d`, `t` in the given order, where `s`
/// imports `d`; `x_body` is the rest of `x`, `y` a chunk importing `x`.
fn shuffled(order: [&str; 3], x_body: &str) -> String {
    shuffled_with(order, x_body, "")
}

/// [`shuffled`], with `s_body` as the rest of `s`.
fn shuffled_with(order: [&str; 3], x_body: &str, s_body: &str) -> String {
    let import = |name: &str| format!("import\"/$bunfs/root/chunk-{name}.js\";");
    let imports: String = order.iter().map(|n| import(n)).collect();
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-x.js\");\n"),
        ),
        (
            "chunk-x.js",
            &format!("{HEAD}{imports}console.log(\"x\");{x_body}\n"),
        ),
        (
            "chunk-s.js",
            &format!("{HEAD}{}console.log(\"s\");{s_body}\n", import("d")),
        ),
        ("chunk-d.js", &format!("{HEAD}console.log(\"d\");\n")),
        ("chunk-t.js", &format!("{HEAD}console.log(\"t\");\n")),
        (
            "chunk-y.js",
            &format!("{HEAD}{}console.log(\"y\");\n", import("x")),
        ),
    ]);
    linked(&entry).0
}

#[test]
fn an_init_call_that_runs_nothing_is_not_written() {
    // `d` has run by the time `s` returns, so `x` calling it does nothing
    // wherever the call stands: both import orders link to one program.
    let (first, second) = (shuffled(["s", "d", "t"], ""), shuffled(["s", "t", "d"], ""));
    assert_eq!(run(&first), "d\ns\nt\nx\n");
    assert_eq!(first, second);
    let x_init = first.lines().find(|l| l.contains("log(\"x\")")).unwrap();
    let calls = x_init.split_once("=>{").unwrap().1.matches("();").count();
    assert_eq!(calls, 2, "{x_init}");
}

const LOADS_Y: &str = "function later(){return import.meta.require(\"/$bunfs/root/chunk-y.js\")}";

#[test]
fn a_chunk_in_a_load_cycle_leaves_out_a_call_covered_from_outside_the_cycle() {
    // `x` is on a cycle with `y`, but `s` is not: nothing `s` runs can
    // be part-way through its init, so `d` has run when `s` returns.
    let (first, second) = (
        shuffled(["s", "d", "t"], LOADS_Y),
        shuffled(["s", "t", "d"], LOADS_Y),
    );
    assert_eq!(run(&first), "d\ns\nt\nx\n");
    assert_eq!(first, second);
}

#[test]
fn a_chunk_in_a_load_cycle_keeps_a_call_covered_only_from_inside_the_cycle() {
    // `s` can load `x` while its own init is still running, so `s` may
    // return to `x` without having run `d`.
    let s_loads_x = "function back(){return import.meta.require(\"/$bunfs/root/chunk-x.js\")}";
    let (first, second) = (
        shuffled_with(["s", "d", "t"], "", s_loads_x),
        shuffled_with(["s", "t", "d"], "", s_loads_x),
    );
    assert_eq!(run(&first), "d\ns\nt\nx\n");
    assert_ne!(first, second);
}

/// `x` importing `s`, `d`, `t` in the given order (`s` imports `d`),
/// imported by one synchronous load cycle (`u`, `v`) and importing
/// another (`w`, `z`), on neither.
fn between_cycles(order: [&str; 3]) -> String {
    let import = |name: &str| format!("import\"/$bunfs/root/chunk-{name}.js\";");
    let later = |name: &str| {
        format!("function later(){{return import.meta.require(\"/$bunfs/root/chunk-{name}.js\")}}")
    };
    let imports: String = order.iter().map(|n| import(n)).collect();
    let chunk = |text: String| format!("{HEAD}{text}\n");
    let files = [
        (
            "index.js",
            chunk("import(\"/$bunfs/root/chunk-u.js\");".into()),
        ),
        (
            "chunk-u.js",
            chunk(format!("{}console.log(\"u\");{}", import("x"), later("v"))),
        ),
        (
            "chunk-v.js",
            chunk(format!("{}console.log(\"v\");", import("u"))),
        ),
        (
            "chunk-x.js",
            chunk(format!("{imports}{}console.log(\"x\");", import("w"))),
        ),
        (
            "chunk-s.js",
            chunk(format!("{}console.log(\"s\");", import("d"))),
        ),
        ("chunk-d.js", chunk("console.log(\"d\");".into())),
        ("chunk-t.js", chunk("console.log(\"t\");".into())),
        (
            "chunk-w.js",
            chunk(format!("console.log(\"w\");{}", later("z"))),
        ),
        (
            "chunk-z.js",
            chunk(format!("{}console.log(\"z\");", import("w"))),
        ),
    ];
    let refs: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    linked(&layout(&refs)).0
}

#[test]
fn a_chunk_between_two_load_cycles_leaves_out_a_call_that_runs_nothing() {
    // No chunk `x` imports can be part-way through its init while `x`
    // runs: that would put `x` on a cycle.
    let (first, second) = (
        between_cycles(["s", "d", "t"]),
        between_cycles(["s", "t", "d"]),
    );
    assert_eq!(run(&first), "d\ns\nt\nw\nx\nu\n");
    assert_eq!(first, second);
}

#[test]
fn the_link_map_names_every_piece_of_text_the_linker_writes() {
    use super::LinkerText::{Call, Decl, Exports, ExternalNames, Init, Load, Namespace};
    let files = [
        (
            "index.js",
            format!("{HEAD}import(\"/$bunfs/root/chunk-b.js\").then((m)=>console.log(m.b()));\n"),
        ),
        (
            "chunk-b.js",
            format!(
                "{HEAD}import{{c}}from\"/$bunfs/root/chunk-c.js\";import{{sep}}from\"path\";import{{serialize as z}}from\"v8\";\
var k=7;class C{{static s=k;v(){{return k+c()+sep.length}}}}function b(){{return new C().v()}}export{{b}};\n"
            ),
        ),
        (
            "chunk-c.js",
            format!("{HEAD}var n=[1+c.length];function c(){{return n[0]}}export{{c}};\n"),
        ),
    ];
    let refs: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let (text, _, map) = link(&layout(&refs), &Disk, None).unwrap();
    assert_eq!(run(&text), "9\n");
    let b = &files[1].1;
    let mark = |needle: &str| {
        let at = text
            .find(needle)
            .unwrap_or_else(|| panic!("{needle} in:\n{text}"));
        map.linker_text_at(at as u32).map(|(c, t, _)| (c, t))
    };
    let init_b = text
        .find("return new C")
        .map(|at| text[..at].len())
        .unwrap();
    let in_b = |needle: &str| {
        let at = text[init_b..]
            .find(needle)
            .unwrap_or_else(|| panic!("{needle} in:\n{text}"));
        map.linker_text_at((init_b + at) as u32)
            .map(|(c, t, _)| (c, t))
    };
    assert_eq!(mark("var z$1;"), Some((1, ExternalNames)));
    assert_eq!(mark("={};"), Some((1, Namespace)));
    assert_eq!(mark(",{b:()=>"), Some((1, Exports)));
    let c = &files[2].1;
    assert_eq!(
        mark("var n;"),
        Some((
            2,
            Decl {
                src: c.find("var n=[1+c.length]").unwrap() as u32
            }
        ))
    );
    assert_eq!(
        mark("var C;"),
        Some((
            1,
            Decl {
                src: b.find("class C").unwrap() as u32
            }
        ))
    );
    assert_eq!(in_b("=__esm(()=>{"), Some((1, Init)));
    assert_eq!(in_b("();"), Some((1, Call { target: 2 })));
    assert_eq!(in_b("=require(\"v8\")"), Some((1, Load { nth: 1 })));
    assert_eq!(mark("return k+"), None);
    // An init is two pieces, its opening and its close; every other
    // piece of linker text is written once per chunk.
    let mut seen = std::collections::BTreeMap::new();
    for m in &map.marks {
        *seen.entry((m.chunk, m.text)).or_insert(0) += 1;
    }
    for ((chunk, kind), n) in seen {
        assert_eq!(
            n,
            if kind == Init { 2 } else { 1 },
            "chunk {chunk} {kind:?}"
        );
    }
}

#[test]
fn the_link_map_says_where_a_span_of_the_program_came_from() {
    let chunk =
        format!("{HEAD}function pureFn(){{return 5}}var k=pureFn();export{{pureFn as g}};\n");
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-l.js\").then((m)=>console.log(m.g()));\n"),
        ),
        ("chunk-l.js", &chunk),
    ]);
    let bundle = read_input(&entry, &Disk).unwrap();
    let map = bundle.link_map.expect("the layout is linked");
    let text = bundle.text;
    let span_of = |needle: &str| {
        let at = text
            .find(needle)
            .unwrap_or_else(|| panic!("{needle} in {text}")) as u32;
        (at, at + needle.len() as u32)
    };
    let in_chunk = |needle: &str| chunk.find(needle).unwrap() as u32;
    // A copied statement: its chunk and its offset there.
    let (start, end) = span_of("function pureFn(){return 5}");
    assert_eq!(
        map.first_source_in(start, end),
        Some((1, in_chunk("function pureFn")))
    );
    // The declaration the linker wrote for a statement it moved into the
    // init holds no input byte.
    let (start, end) = span_of("var k;");
    assert_eq!(map.first_source_in(start, end), None);
    // The moved statement itself does, wherever its copied part begins.
    let (start, end) = span_of("k=pureFn();");
    let (file, offset) = map.first_source_in(start, end).expect("copied");
    assert_eq!(file, 1);
    assert!(
        (in_chunk("var k=pureFn()")..in_chunk("export{")).contains(&offset),
        "{offset}"
    );
}

/// A lazy chunk `chunk-l.js` with `body`, loaded by the entry, which then
/// calls its export `go` when it has one.
fn lazy_chunk(body: &str) -> PathBuf {
    layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}console.log(\"start\");import(\"/$bunfs/root/chunk-l.js\").then((m)=>m.go&&m.go());\n"
            ),
        ),
        ("chunk-l.js", &format!("{HEAD}{body}")),
    ])
}

/// The names of the inits the linker wrote, in written order.
fn init_names(text: &str) -> Vec<String> {
    text.match_indices("=__esm(()=>{")
        .map(|(at, _)| {
            let var = text[..at].rfind("var ").expect("the init's var") + "var ".len();
            text[var..at].to_string()
        })
        .collect()
}

#[test]
fn a_lazy_chunk_is_cut_into_modules_at_a_built_in_import() {
    // Bun 2.1.248+ writes a chunk as whole source modules in a row; a
    // module that imports a Node built-in keeps that import where the
    // module starts.
    let entry = lazy_chunk(
        "console.log(\"m1\");import{sep as s}from\"path\";console.log(\"m2\",s);\
         function go(){console.log(\"go\")}export{go};\n",
    );
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "start\nm1\nm2 /\ngo\n");
    assert_eq!(report.module_inits, 2, "{text}");
    let inits = init_names(&text);
    assert_eq!(inits.len(), 2, "two module inits, no chunk init: {text}");
    assert!(init_after(&text, &format!("var {}=", inits[0])).contains("\"m1\""));
    let second = init_after(&text, &format!("var {}=", inits[1]));
    assert!(
        second.starts_with(&format!("{}();", inits[0])),
        "each module init runs the one before it: {text}"
    );
    assert!(second.contains("\"m2\""));
    assert!(
        text.contains(&format!("({}(),", inits[1])),
        "the chunk's loaders run its last module init: {text}"
    );
}

#[test]
fn a_modules_own_code_is_written_just_before_its_init() {
    // The fossil reader takes a module as the statements up to its init,
    // so a module's functions belong before its own init, not another's.
    let entry = lazy_chunk(
        "function one(){return 1}console.log(\"m1\",one());import{sep as s}from\"path\";\
         function two(){return s}console.log(\"m2\",two());\
         function go(){console.log(\"go\")}export{go};\n",
    );
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "start\nm1 1\nm2 /\ngo\n");
    let inits = init_names(&text);
    let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s} in {text}"));
    let first_init = at(&format!("var {}=", inits[0]));
    let second_init = at(&format!("var {}=", inits[1]));
    assert!(at("function one") < first_init, "{text}");
    assert!(first_init < at("function two"), "{text}");
    assert!(at("function two") < second_init, "{text}");
}

#[test]
fn a_chunk_of_several_modules_gets_module_inits_when_only_one_runs_code() {
    // Whether a chunk is written per module depends on its modules, not on
    // how many of them run code: a second module gaining init code
    // upstream would otherwise re-lay out the whole chunk.
    let entry = lazy_chunk(
        "function one(){return 1}import{sep as s}from\"path\";\
         console.log(\"m2\",one(),s);\
         function go(){console.log(\"go\")}export{go};\n",
    );
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "start\nm2 1 /\ngo\n");
    assert_eq!(report.module_inits, 1, "{text}");
    let inits = init_names(&text);
    assert_eq!(inits.len(), 1, "one module init, no chunk init: {text}");
    assert!(init_after(&text, &format!("var {}=", inits[0])).contains("\"m2\""));
}

#[test]
fn an_export_table_starts_a_module() {
    // A module whose namespace is used keeps its `__export` table at its
    // start; the module's built-in import, when it has one, follows it.
    let entry = lazy_chunk(
        "var X=(t,a)=>{for(var n in a)Object.defineProperty(t,n,{get:a[n],enumerable:!0})};\
         console.log(\"m1\");var N={};X(N,{f:()=>f});import{sep as s}from\"path\";\
         function f(){return s}console.log(\"m2\",N.f());\
         function go(){console.log(\"go\")}export{go};\n",
    );
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "start\nm1\nm2 /\ngo\n");
    assert_eq!(report.module_inits, 2, "{text}");
    let inits = init_names(&text);
    let second = init_after(&text, &format!("var {}=", inits[1]));
    assert!(
        second.starts_with(&format!("{}();X(N,", inits[0])),
        "the table starts the module, after the chain's call: {second}"
    );
}

/// A lazy chunk that imports `X` from the chunk of Bun's helpers, which
/// the entry loads before anything else.
fn lazy_chunk_beside_helpers(helpers: &str, body: &str) -> PathBuf {
    layout(&[
        (
            "index.js",
            &format!(
                "{HEAD}import{{X as x}}from\"/$bunfs/root/chunk-r.js\";console.log(\"start\",typeof x);\
                 import(\"/$bunfs/root/chunk-l.js\").then((m)=>m.go());\n"
            ),
        ),
        ("chunk-r.js", &format!("{HEAD}{helpers}export{{X,E}};\n")),
        (
            "chunk-l.js",
            &format!("{HEAD}import{{X,E}}from\"/$bunfs/root/chunk-r.js\";{body}"),
        ),
    ])
}

const REGISTRAR: &str = "var p=Object.defineProperty;\
     var X=(t,a)=>{for(var n in a)p(t,n,{get:a[n],enumerable:!0})};\
     var E=(fn,res)=>()=>(fn&&(res=fn(fn=0)),res);";

#[test]
fn a_table_of_exports_is_filled_at_the_top_level() {
    // Filling it runs no code of the program, and Bun's single-file
    // bundles write it there. Bun wrapped the module in its own init: a
    // table in another init would make two modules of it.
    let entry = lazy_chunk_beside_helpers(
        REGISTRAR,
        "var N={};X(N,{f:()=>f});var i=E(()=>{v=1});var v;\
         function f(){return v}console.log(\"m2\");\
         function go(){i();console.log(\"go\",N.f())}export{go};\n",
    );
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "start function\nm2\ngo 1\n");
    assert!(text.contains("var N={};X(N,{f:()=>f});"), "{text}");
    assert_eq!(report.module_inits, 1, "{text}");
}

#[test]
fn a_table_filled_by_another_function_runs_in_the_init() {
    let entry = lazy_chunk_beside_helpers(
        "var X=(t,a)=>{console.log(\"fill\",Object.keys(a).length)};var E=0;",
        "console.log(\"m1\");var N={};X(N,{f:()=>f});function f(){return N}\
         function go(){console.log(\"go\",E)}export{go};\n",
    );
    let (text, _) = linked(&entry);
    assert_eq!(run(&text), "start function\nm1\nfill 1\ngo 0\n");
}

#[test]
fn a_bun_module_wrapper_ends_a_module() {
    // Bun up to 2.1.247 wraps each module in its own `__esm` init; the
    // code after a wrapper is another module.
    let entry = lazy_chunk(
        "var E=(fn,res)=>()=>(fn&&(res=fn(fn=0)),res);\
         console.log(\"m1\");var a;var i=E(()=>{a=1});console.log(\"m2\",(i(),a));\
         function go(){console.log(\"go\")}export{go};\n",
    );
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "start\nm1\nm2 1\ngo\n");
    assert_eq!(report.module_inits, 2, "{text}");
    assert_eq!(report.bun_esm_wrappers, 1, "{text}");
}

#[test]
fn a_module_bun_wrapped_gets_no_second_init() {
    // Bun declares a wrapped module's bindings beside its init
    // (`var a;var i=E(()=>{a=1})`): nothing of it runs in the chunk.
    let entry = lazy_chunk(
        "var E=(fn,res)=>()=>(fn&&(res=fn(fn=0)),res);\
         var a;var i=E(()=>{a=1});var b,c;var j=E(()=>{i();b=a+1});\
         console.log(\"m3\",(j(),b),c);\
         function go(){console.log(\"go\")}export{go};\n",
    );
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "start\nm3 2 undefined\ngo\n");
    assert_eq!(report.module_inits, 1, "{text}");
    let inits = init_names(&text);
    assert_eq!(inits.len(), 1, "{text}");
    assert!(init_after(&text, &format!("var {}=", inits[0])).starts_with("console.log"));
}

#[test]
fn a_chunk_of_one_module_keeps_one_init() {
    let entry = lazy_chunk(
        "console.log(\"m1\");console.log(\"m1 again\");function go(){console.log(\"go\")}export{go};\n",
    );
    let (text, report) = linked(&entry);
    assert_eq!(run(&text), "start\nm1\nm1 again\ngo\n");
    assert_eq!(report.module_inits, 0, "{text}");
    assert_eq!(report.bun_esm_wrappers, 0, "{text}");
    assert_eq!(init_names(&text).len(), 1, "{text}");
}

#[test]
fn a_modules_init_name_follows_its_code_not_its_chunk() {
    // The same module, moved to another chunk next to other code, keeps
    // its init's name: the name comes from the module's code, names and
    // chunk paths masked.
    let m2 = "import{sep as s}from\"path\";console.log(\"m2\",s);";
    let one = lazy_chunk(&format!(
        "console.log(\"m1\");{m2}function go(){{}}export{{go}};\n"
    ));
    let two = lazy_chunk(&format!(
        "var q=[1];console.log(\"other\",q);{m2}function go(){{}}export{{go}};\n"
    ));
    let (a, _) = linked(&one);
    let (b, _) = linked(&two);
    assert_eq!(init_names(&a)[1], init_names(&b)[1], "{a}\n{b}");
    assert_ne!(init_names(&a)[0], init_names(&b)[0], "{a}\n{b}");
}

#[test]
fn the_bun_build_record_beside_the_entry_is_reported() {
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-l.js\");\n"),
        ),
        ("chunk-l.js", &format!("{HEAD}console.log(1);\n")),
        (
            "bun-build.json",
            "{\"bun\": {\"version\": \"1.4.1\", \"revision\": \"392624bed\"}}\n",
        ),
    ]);
    let (_, report) = linked(&entry);
    assert_eq!(
        report.bun_build,
        Some(super::BunBuild {
            version: "1.4.1".into(),
            revision: "392624bed".into()
        })
    );
    assert_eq!(
        report.to_json()["bunBuild"],
        serde_json::json!({"version": "1.4.1", "revision": "392624bed"})
    );
}

#[test]
fn without_a_bun_build_record_none_is_reported() {
    let entry = lazy_chunk("console.log(1);\n");
    let (_, report) = linked(&entry);
    assert_eq!(report.bun_build, None);
    assert_eq!(report.to_json()["bunBuild"], serde_json::Value::Null);
}

#[test]
fn an_unreadable_bun_build_record_is_refused() {
    let entry = layout(&[
        (
            "index.js",
            &format!("{HEAD}import(\"/$bunfs/root/chunk-l.js\");\n"),
        ),
        ("chunk-l.js", &format!("{HEAD}console.log(1);\n")),
        ("bun-build.json", "{\"bun\": 7}\n"),
    ]);
    let err = read_input(&entry, &Disk).unwrap_err().to_string();
    assert!(err.contains("bun-build.json"), "{err}");
}

/// The Claude Code inputs on this host (not in the repository).
const CC_INPUTS: &str = "/Users/andrewgross/Development/claude-code-versions/inputs";

/// What the Claude Code release says about its input: from 2.1.242 its
/// app is split into chunks; up to 2.1.247 Bun wraps each source module in
/// its own init, from 2.1.248 it does not. The release number is only the
/// oracle here: the linker reads the shape from the input itself.
#[test]
#[ignore = "reads the Claude Code inputs on the host: cargo test -p humanify-ag-core -- --ignored claude_code"]
fn claude_code_releases_link_with_the_shape_their_release_predicts() {
    let mut checked = 0;
    for patch in 242..=322 {
        let dir = Path::new(CC_INPUTS).join(format!("claude-code-2.1.{patch}/binary-decompiled"));
        let entry = dir.join("index.js");
        if !entry.is_file() {
            continue;
        }
        let (_, report) = linked(&entry);
        let build = report
            .bun_build
            .clone()
            .expect("a bun-build.json beside every input");
        assert!(build.version.starts_with("1.4."), "2.1.{patch}: {build:?}");
        if patch <= 247 {
            assert!(report.bun_esm_wrappers > 3000, "2.1.{patch}: {report:?}");
        } else {
            assert!(report.bun_esm_wrappers < 200, "2.1.{patch}: {report:?}");
        }
        assert!(report.module_inits > 500, "2.1.{patch}: {report:?}");
        checked += 1;
    }
    assert!(checked > 50, "only {checked} releases on this host");
}

#[test]
fn each_module_init_of_a_chunk_has_its_own_mark() {
    // The layout record names linker text by its mark: two module inits of
    // one chunk marked alike would be one unit twice.
    let entry = lazy_chunk(
        "console.log(\"m1\");import{sep as s}from\"path\";console.log(\"m2\",s);\
         function go(){}export{go};\n",
    );
    let bundle = read_input(&entry, &Disk).unwrap();
    let map = bundle.link_map.expect("the layout is linked");
    let module_marks: Vec<super::LinkerText> = map
        .marks
        .iter()
        .map(|m| m.text)
        .filter(|t| {
            matches!(
                t,
                super::LinkerText::ModuleInit { .. } | super::LinkerText::ModuleCall { .. }
            )
        })
        .collect();
    use super::LinkerText::{ModuleCall, ModuleInit};
    assert_eq!(
        module_marks,
        vec![
            ModuleInit { nth: 0 },
            ModuleInit { nth: 0 },
            ModuleInit { nth: 1 },
            ModuleCall { nth: 0 },
            ModuleInit { nth: 1 },
        ]
    );
}

#[test]
fn modules_the_prior_kept_apart_stay_apart_when_the_module_between_them_is_deleted() {
    // The prior release: `m1`, then a module marked by its built-in import
    // (`h`), then an unmarked module (`t`) glued behind it.
    let v1 = lazy_chunk(
        "console.log(\"m1\");import{sep as s}from\"path\";console.log(\"h\",s);\
         console.log(\"t\");function go(){console.log(\"go\")}export{go};\n",
    );
    let prior = crate::unpack::input::read_input_after(&v1, &Disk, None)
        .unwrap()
        .link_map
        .expect("linked")
        .modules;
    // The next release deleted `h`: with nothing to mark it, `t` would
    // join `m1`.
    let v2 = lazy_chunk(
        "console.log(\"m1\");console.log(\"t\");function go(){console.log(\"go\")}export{go};\n",
    );
    let (_, alone) = linked(&v2);
    assert_eq!(alone.module_inits, 0, "no prior: one module");
    let bundle = crate::unpack::input::read_input_after(&v2, &Disk, Some(&prior)).unwrap();
    let report = bundle.link.expect("linked");
    assert_eq!(run(&bundle.text), "start\nm1\nt\ngo\n");
    assert_eq!(report.module_inits, 2, "{}", bundle.text);
    assert_eq!(report.carried_cuts, 1);
    let inits = init_names(&bundle.text);
    assert!(init_after(&bundle.text, &format!("var {}=", inits[0])).contains("\"m1\""));
    assert!(!init_after(&bundle.text, &format!("var {}=", inits[0])).contains("\"t\""));
    assert!(init_after(&bundle.text, &format!("var {}=", inits[1])).contains("\"t\""));
}

#[test]
fn modules_bun_wrapped_stay_apart_when_the_next_build_writes_no_wrappers() {
    // The prior build wrapped each module in its own init; this one
    // writes the same statements bare, with nothing between the modules.
    let v1 = lazy_chunk(
        "var esm=(f,r)=>()=>(f&&(r=f(f=0)),r);\
         function one(){return\"one\"}var i1=esm(()=>{console.log(\"m1\",one())});\
         function two(){return\"two\"}var i2=esm(()=>{i1();console.log(\"m2\",two())});\
         i2();function go(){console.log(\"go\")}export{go};\n",
    );
    let prior = crate::unpack::input::read_input_after(&v1, &Disk, None)
        .unwrap()
        .link_map
        .expect("linked")
        .modules;
    let v2 = lazy_chunk(
        "console.log(\"m1\",one());function one(){return\"one\"}\
         console.log(\"m2\",two());function two(){return\"two\"}\
         function go(){console.log(\"go\")}export{go};\n",
    );
    let bundle = crate::unpack::input::read_input_after(&v2, &Disk, Some(&prior)).unwrap();
    assert_eq!(run(&bundle.text), "start\nm1 one\nm2 two\ngo\n");
    let report = bundle.link.expect("linked");
    assert_eq!(report.module_inits, 2, "{}", bundle.text);
}

#[test]
fn modules_stay_apart_when_the_next_build_declares_what_the_prior_assigned() {
    // The prior build declared the names first and assigned the class and
    // the values inside each module's wrapper; this one declares them in
    // place, with no wrapper.
    let v1 = lazy_chunk(
        "var esm=(f,r)=>()=>(f&&(r=f(f=0)),r);\
         var A,limit;var i1=esm(()=>{A=class A extends Error{one(){}};limit=String(2000)});\
         var B,tool;var i2=esm(()=>{i1();B=class B extends Error{two(){}},tool=String(\"tool\")});\
         i2();function go(){console.log(\"go\",new A().one,new B().two,limit,tool)}export{go};\n",
    );
    let prior = crate::unpack::input::read_input_after(&v1, &Disk, None)
        .unwrap()
        .link_map
        .expect("linked")
        .modules;
    let v2 = lazy_chunk(
        "class A extends Error{one(){}}var limit=String(2000);\
         class B extends Error{two(){}}var tool=String(\"tool\");\
         function go(){console.log(\"go\",limit,tool)}export{go};\n",
    );
    let bundle = crate::unpack::input::read_input_after(&v2, &Disk, Some(&prior)).unwrap();
    assert_eq!(run(&bundle.text), "start\ngo 2000 tool\n");
    let report = bundle.link.expect("linked");
    assert_eq!(report.module_inits, 2, "{}", bundle.text);
}

/// The modules one release is cut into, given to the next as its prior.
fn modules_of(entry: &Path) -> crate::unpack::chunk_link::InputModules {
    (read_input(entry, &Disk).unwrap().link_map)
        .expect("linked")
        .modules
}

#[test]
fn modules_that_each_load_one_document_stay_apart_by_the_documents_name() {
    // Each document was a wrapped module; the next build writes the loads
    // in a row. One document was edited, so its file has another hash.
    let docs = [
        ("alpha-11112222.md", "a"),
        ("beta-33334444.md", "b"),
        ("beta-55556666.md", "b2"),
        ("gamma-77778888.md", "c"),
    ];
    let release = |chunk: &str| {
        let index = format!(
            "{HEAD}console.log(\"start\");import(\"/$bunfs/root/chunk-m.js\").then((m)=>m.go());\n"
        );
        let chunk = format!("{HEAD}{chunk}");
        let mut files = vec![("index.js", index.as_str()), ("chunk-m.js", &chunk)];
        files.extend(docs);
        layout(&files)
    };
    let load = |name: &str| format!("r(\"/$bunfs/root/{name}\")");
    let v1 = release(&format!(
        "var r=import.meta.require;var E=(f,s)=>()=>(f&&(s=f(f=0)),s);\
         var a;var i=E(()=>{{a={}}});var b;var j=E(()=>{{b={}}});var c;var k=E(()=>{{c={}}});\
         function go(){{i();j();k();console.log(a,b,c)}}export{{go}};\n",
        load(docs[0].0),
        load(docs[1].0),
        load(docs[3].0),
    ));
    let v2 = release(&format!(
        "var r=import.meta.require;var a={};var b={};var c={};\
         function go(){{console.log(a,b,c)}}export{{go}};\n",
        load(docs[0].0),
        load(docs[2].0),
        load(docs[3].0),
    ));
    let bundle =
        crate::unpack::input::read_input_after(&v2, &Disk, Some(&modules_of(&v1))).unwrap();
    assert_eq!(run(&bundle.text), "start\na b2 c\n");
    let report = bundle.link.expect("linked");
    assert_eq!(report.carried_cuts, 2, "{}", bundle.text);
}

#[test]
fn a_statement_that_repeats_belongs_to_the_module_between_its_neighbours() {
    // Two copies of one package: the class is in both, so it names no
    // module alone. The statements around each copy do.
    let v1 = lazy_chunk(
        "var E=(f,r)=>()=>(f&&(r=f(f=0)),r);\
         var i1=E(()=>{console.log(\"m1\")});\
         var A;var i2=E(()=>{A=class A extends Error{twin(){}}});\
         var i3=E(()=>{console.log(\"m3\")});var i4=E(()=>{console.log(\"m4\")});\
         var B;var i5=E(()=>{B=class B extends Error{twin(){}}});\
         var i6=E(()=>{console.log(\"m6\")});\
         i1();i2();i3();i4();i5();i6();function go(){console.log(\"go\")}export{go};\n",
    );
    let v2 = lazy_chunk(
        "console.log(\"m1\");class A extends Error{twin(){}}console.log(\"m3\");\
         console.log(\"m4\");class B extends Error{twin(){}}console.log(\"m6\");\
         function go(){console.log(\"go\")}export{go};\n",
    );
    let bundle =
        crate::unpack::input::read_input_after(&v2, &Disk, Some(&modules_of(&v1))).unwrap();
    assert_eq!(run(&bundle.text), "start\nm1\nm3\nm4\nm6\ngo\n");
    // Seven modules: the six and the one of `go`.
    let report = bundle.link.expect("linked");
    assert_eq!(report.carried_cuts, 6, "{}", bundle.text);
}

#[test]
fn the_link_map_says_where_each_written_module_starts() {
    // The second module runs nothing, so it gets no init: only the map
    // says that its code is not the third module's.
    let entry = lazy_chunk(
        "console.log(\"m1\");import{sep as s}from\"path\";function two(){return s}\
         import{EOL as e}from\"os\";console.log(\"m3\",e.length);\
         function go(){console.log(\"go\",two())}export{go};\n",
    );
    let bundle = read_input(&entry, &Disk).unwrap();
    let (text, starts) = (&bundle.text, bundle.link_map.unwrap().module_starts);
    let module_at = |needle: &str| {
        let at = text.find(needle).expect("in the text") as u32;
        starts.partition_point(|s| *s <= at)
    };
    let inits = init_names(text);
    assert_eq!(inits.len(), 2, "{text}");
    let first = module_at(&format!("var {}=", inits[0]));
    assert_eq!(module_at("function two"), first + 1, "{text}");
    assert_eq!(module_at(&format!("var {}=", inits[1])), first + 2);
    assert_eq!(module_at("function go"), first + 2);
    assert!(module_at("console.log(\"start\"") != first + 2);
    assert!(starts.is_sorted());
}
