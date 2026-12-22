//! The module step end to end through the naming stage
//! (docs/design/module-naming.md): a helper-first module gets a name for
//! what it does, its wrapper becomes `init<Name>` and the split names its
//! file `<name>.js`; a barrel is left to the waves; a duplicate gets one
//! retry with the taken name listed; a wrapper the prior carried is never
//! asked again.

use humanify_ag_io::diff::compute_normal_diff as gnu_diff;
use std::rc::Rc;
use std::sync::Mutex;

use humanify_ag_model::llm::{BatchRenameResponse, LlmCall, Renames};
use humanify_ag_testkit::fake::ShuffledFake;

use crate::libindex::table::RestorationRow;
use crate::naming::driver::{NamingConfig, NamingInput, NamingOutcome, run_naming};
use crate::naming::waves::processor::DEFAULT_PROMPT_WINDOW;
use crate::place::assign::namer::{MODULE_NAMER_SYSTEM_PROMPT, SplitNamerBudget};

/// Three recorded modules, no entry tail (the markers describe the whole
/// bundle): a helper-first color module (`a1` is a two-line rounding
/// helper), a barrel that only loads it, and a theme module.
const BUNDLE: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function a1(x) {\n  return Math.round(x);\n}\n\
var b1;\n\
function c1(from, to, t) {\n  return a1(from + (to - from) * t) + \"spinner-frames\";\n}\n\
var Gq = W(() => {\n  b1 = c1(0, 1, 0.5);\n});\n\
var Hq = W(() => {\n  Gq();\n});\n\
function d1(y) {\n  return b1 + y + \"theme-name\";\n}\n\
var e1;\n\
var Jq = W(() => {\n  Hq();\n  e1 = d1(2);\n});\n";

/// Answers a module batch per entry by `answer(entry)`; mints a fresh
/// `renamedX` name for every identifier of any other ask, except the
/// identifiers in `decline` (no answer — a sweep whose offers all fail).
/// The answer state of [`ModuleProvider`]'s fake, and what it was asked.
struct ModuleAnswers {
    answer: fn(&str) -> Option<&'static str>,
    decline: &'static [&'static str],
    prompts: Mutex<Vec<String>>,
    module_prompts: Mutex<Vec<String>>,
    minted: Mutex<usize>,
}

/// The seeded-shuffled fake answering from a [`ModuleAnswers`]; reads of
/// the recorded prompts go through to the answers (`Deref`).
struct ModuleProvider {
    answers: Rc<ModuleAnswers>,
    fake: ShuffledFake,
}

impl ModuleProvider {
    fn new(answer: fn(&str) -> Option<&'static str>) -> Self {
        ModuleProvider::declining(answer, &[])
    }

    fn declining(
        answer: fn(&str) -> Option<&'static str>,
        decline: &'static [&'static str],
    ) -> Self {
        let answers = Rc::new(ModuleAnswers {
            answer,
            decline,
            prompts: Mutex::new(Vec::new()),
            module_prompts: Mutex::new(Vec::new()),
            minted: Mutex::new(0),
        });
        let state = answers.clone();
        let fake = ShuffledFake::answering(1, move |c| {
            Ok(BatchRenameResponse {
                renames: state.respond(c),
                ..BatchRenameResponse::default()
            })
        });
        ModuleProvider { answers, fake }
    }
}

impl std::ops::Deref for ModuleProvider {
    type Target = ModuleAnswers;
    fn deref(&self) -> &ModuleAnswers {
        &self.answers
    }
}

impl ModuleAnswers {
    fn mint(&self) -> String {
        let mut n = self.minted.lock().expect("lock");
        let mut k = *n;
        *n += 1;
        let mut word = String::from("renamed");
        loop {
            word.push(char::from(b'A' + (k % 26) as u8));
            k /= 26;
            if k == 0 {
                return word;
            }
        }
    }

    fn respond(&self, call: &LlmCall) -> Renames {
        if call.system_prompt != MODULE_NAMER_SYSTEM_PROMPT {
            self.prompts
                .lock()
                .expect("lock")
                .push(call.user_prompt.clone());
            return Renames::from_entries(call.request.identifiers.iter().map(|i| {
                let answer = (!self.decline.contains(&i.as_str())).then(|| self.mint());
                (i.clone(), answer)
            }));
        }
        self.module_prompts
            .lock()
            .expect("lock")
            .push(call.user_prompt.clone());
        Renames::from_entries(call.request.identifiers.iter().map(|key| {
            let entry = call
                .user_prompt
                .split(&format!("### {key}\n"))
                .nth(1)
                .and_then(|rest| rest.split("\n### ").next())
                .unwrap_or("");
            (key.clone(), (self.answer)(entry).map(str::to_string))
        }))
    }
}

fn config() -> NamingConfig {
    NamingConfig {
        layout: crate::toolchain::BundleLayout::SingleWrapperFunction,
        module_wrappers: crate::toolchain::ModuleWrapperGrammar::BunAndEsbuild,
        name_profile: crate::rename::name_profile::NameProfile::Bun,
        prior_names: Default::default(),
        never_rename: crate::rename::eligibility::NeverRename::UNIVERSAL,
        module_group_size: 10,
        skip_libraries: true,
        reconcile_prior_diff: true,
        naming_floor: true,
        naming_floor_sweep: true,
        family_permute_disabled: false,
        params: humanify_ag_model::llm::CacheKeyParams {
            model: "m".into(),
            temperature: Some(0.0),
            max_tokens: None,
            reasoning_effort: None,
        },
        capture_dump: false,
        tunables: Default::default(),
        shingle_probe: false,
        prompt_window: DEFAULT_PROMPT_WINDOW,
        module_naming: Some(SplitNamerBudget::default()),
    }
}

fn run(fresh: &str, prior: Option<&str>, provider: &ModuleProvider) -> NamingOutcome {
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(config().params);
    run_naming(
        &NamingInput {
            fresh,
            prior,
            library: None,
            claimed_regions: &[],
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config(),
        &provider.fake,
        &gnu_diff,
        &mut log,
    )
    .expect("the stage runs")
}

/// Does any wave prompt ask for `id`?
fn asked_by_waves(provider: &ModuleProvider, id: &str) -> bool {
    let module = format!("Identifier: {id}\n");
    provider.prompts.lock().expect("lock").iter().any(|p| {
        p.contains(&module)
            || p.lines().any(|l| {
                [
                    "Identifiers to rename: ",
                    "Identifiers still needing names: ",
                ]
                .iter()
                .any(|h| {
                    l.strip_prefix(h)
                        .is_some_and(|ids| ids.split(", ").any(|i| i == id))
                })
            })
    })
}

fn by_purpose(entry: &str) -> Option<&'static str> {
    if entry.contains("\"spinner-frames\"") {
        Some("color-utils")
    } else if entry.contains("\"theme-name\"") {
        Some("theme-picker")
    } else {
        None
    }
}

#[test]
fn a_helper_first_module_is_named_for_its_purpose_and_its_wrapper_follows() {
    let provider = ModuleProvider::new(by_purpose);
    let out = run(BUNDLE, None, &provider);
    let code = out.code.expect("shipped");
    assert!(code.contains("var initColorUtils = __esm("), "{code}");
    assert!(code.contains("var initThemePicker = __esm("), "{code}");
    assert!(
        !asked_by_waves(&provider, "Gq"),
        "the step's wrappers are never asked by a wave"
    );
    assert!(!asked_by_waves(&provider, "Jq"));
    let modules = provider.module_prompts.lock().expect("lock");
    assert_eq!(modules.len(), 1, "two modules, one call");
    let prompt = &modules[0];
    assert!(
        prompt.contains("var MODULE_INIT = __esm(() => {"),
        "{prompt}"
    );
    assert!(prompt.contains("Strings: \"spinner-frames\""), "{prompt}");
    assert!(prompt.contains("Its setup code assigns: "), "{prompt}");
    assert!(
        !prompt.contains("var __esm"),
        "the helper is plumbing: {prompt}"
    );
    assert!(
        !prompt.contains("Gq") && !prompt.contains("Jq") && !prompt.contains("Hq"),
        "{prompt}"
    );
    assert_eq!(out.module_names.asked, 2);
    assert_eq!(
        out.module_names.named,
        vec![
            ("Gq".to_string(), "initColorUtils".to_string()),
            ("Jq".to_string(), "initThemePicker".to_string()),
        ]
    );
}

/// Four modules a theme feature might hold, and two barrels: one loads
/// the three theme modules, one loads a theme module and a clock.
const BARREL_BUNDLE: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
var v1;\n\
var Ga = W(() => {\n  v1 = a1(1);\n});\n\
function b1(x) {\n  return x + \"picker-open\";\n}\n\
var v2;\n\
var Gb = W(() => {\n  v2 = b1(2);\n});\n\
function c1(x) {\n  return x + \"store-open\";\n}\n\
var v3;\n\
var Gc = W(() => {\n  v3 = c1(3);\n});\n\
function d1(x) {\n  return x + \"clock-tick\";\n}\n\
var v4;\n\
var Gd = W(() => {\n  v4 = d1(4);\n});\n\
var Hb = W(() => {\n  Ga();\n  Gb();\n  Gc();\n});\n\
var Hc = W(() => {\n  Ga();\n  Gd();\n});\n";

fn theme_parts(entry: &str) -> Option<&'static str> {
    if entry.contains("It is an index file") {
        Some("dashboard-widgets")
    } else if entry.contains("\"modal-open\"") {
        Some("theme-modal")
    } else if entry.contains("\"picker-open\"") {
        Some("theme-picker")
    } else if entry.contains("\"store-open\"") {
        Some("theme-store")
    } else if entry.contains("\"clock-tick\"") {
        Some("clock-face")
    } else {
        None
    }
}

#[test]
fn a_barrel_is_named_from_the_words_its_loaded_modules_share() {
    let provider = ModuleProvider::new(theme_parts);
    let out = run(BARREL_BUNDLE, None, &provider);
    let code = out.code.expect("shipped");
    assert!(code.contains("var initTheme = __esm("), "{code}");
    assert!(
        !asked_by_waves(&provider, "Hb"),
        "a barrel's wrapper is the module step's"
    );
    let prompts = provider.module_prompts.lock().expect("lock");
    assert!(
        prompts
            .iter()
            .all(|p| !p.contains("theme-modal, theme-picker, theme-store")),
        "the rule named it; the model was not asked: {prompts:?}"
    );
    assert_eq!(out.module_names.barrels, 2);
    assert_eq!(
        out.module_names.barrel_rule,
        vec![("Hb".to_string(), "initTheme".to_string())]
    );
}

#[test]
fn a_barrel_whose_modules_share_no_word_is_asked_with_their_names() {
    let provider = ModuleProvider::new(theme_parts);
    let out = run(BARREL_BUNDLE, None, &provider);
    let code = out.code.expect("shipped");
    assert!(code.contains("var initDashboardWidgets = __esm("), "{code}");
    assert!(!asked_by_waves(&provider, "Hc"));
    let prompts = provider.module_prompts.lock().expect("lock");
    let barrel = prompts
        .iter()
        .find(|p| p.contains("It is an index file"))
        .expect("the barrel was asked");
    assert!(
        barrel.contains(
            "It is an index file: its setup code only loads other modules, named: theme-modal, clock-face"
        ),
        "{barrel}"
    );
    assert!(
        barrel.contains(
            "Already taken by other files (pick a DIFFERENT name): theme-modal, clock-face"
        ),
        "{barrel}"
    );
    assert_eq!(out.module_names.barrels_asked, 1);
}

#[test]
fn a_single_module_barrel_is_its_modules_index() {
    let provider = ModuleProvider::new(by_purpose);
    let out = run(BUNDLE, None, &provider);
    let code = out.code.expect("shipped");
    assert!(code.contains("var initColorUtilsIndex = __esm("), "{code}");
    assert!(!asked_by_waves(&provider, "Hq"));
    let modules = provider.module_prompts.lock().expect("lock");
    assert_eq!(
        modules[0].matches("### m").count(),
        2,
        "the barrel is not an entry"
    );
}

fn always_color(entry: &str) -> Option<&'static str> {
    if entry.contains("Already taken by other files") {
        Some("theme-picker")
    } else {
        Some("color-utils")
    }
}

#[test]
fn a_duplicate_name_gets_one_retry_with_the_taken_name_listed() {
    let provider = ModuleProvider::new(always_color);
    let out = run(BUNDLE, None, &provider);
    let code = out.code.expect("shipped");
    assert!(code.contains("var initColorUtils = __esm("), "{code}");
    assert!(code.contains("var initThemePicker = __esm("), "{code}");
    assert_eq!(out.module_names.retried, 1);
    let modules = provider.module_prompts.lock().expect("lock");
    assert_eq!(modules.len(), 2);
    assert!(
        modules[1].contains("Already taken by other files (pick a DIFFERENT name): color-utils"),
        "{}",
        modules[1]
    );
}

#[test]
fn a_module_whose_answers_all_collide_gets_its_first_function_name_never_a_minified_one() {
    // Every module answer is `color-utils`, and the sweep declines the
    // wrapper (its offers all fail): on main `Jq` stays minified.
    let provider = ModuleProvider::declining(|_| Some("color-utils"), &["Jq"]);
    let out = run(BUNDLE, None, &provider);
    assert_eq!(out.module_names.retried, 1);
    assert_eq!(out.module_names.disclosed, 1);
    assert_eq!(out.module_names.named.len(), 1);
    let code = out.code.expect("shipped");
    assert!(!code.contains("Jq"), "never left minified: {code}");
    let (old, new) = out.module_names.fallback[0].clone();
    assert_eq!(old, "Jq");
    assert!(
        new.starts_with("initRenamed"),
        "init + the first function's name (`d1`, renamed by the waves): {new}"
    );
    assert!(code.contains(&format!("var {new} = __esm(")), "{code}");
    let modules = provider.module_prompts.lock().expect("lock");
    let disclosed = modules.last().expect("the disclosed retry");
    assert!(
        disclosed.contains(
            "Your earlier answers for this file were refused: \"color-utils\" (another file already has that name)."
        ),
        "{disclosed}"
    );
    assert!(
        disclosed.contains("Already taken by other files (pick a DIFFERENT name): color-utils"),
        "{disclosed}"
    );
}

#[test]
fn a_wrapper_the_prior_carried_is_never_asked_again() {
    let first = run(BUNDLE, None, &ModuleProvider::new(by_purpose));
    let prior = first.code.expect("shipped");
    let provider = ModuleProvider::new(|_| Some("other-name"));
    let out = run(BUNDLE, Some(&prior), &provider);
    assert_eq!(out.module_names.asked, 0);
    assert_eq!(out.module_names.carried, 3, "the barrel's too");
    assert!(provider.module_prompts.lock().expect("lock").is_empty());
    let code = out.code.expect("shipped");
    assert!(code.contains("var initColorUtils = __esm("), "{code}");
}

#[test]
fn the_split_names_each_file_by_its_module_name() {
    use crate::place::assign::fossil::{FossilOptions, assign_fossil};
    let out = run(BUNDLE, None, &ModuleProvider::new(by_purpose));
    let code = out.code.expect("shipped");
    let (inv, values) = crate::twins::statement_inventory_with_values(
        &code,
        "shipped",
        None,
        crate::toolchain::BundleLayout::SingleWrapperFunction,
    )
    .expect("inventory");
    let spans: Vec<(u32, u32)> = inv
        .statements
        .iter()
        .map(|s| (s.span.start, s.span.end))
        .collect();
    let hashes: Vec<String> = inv.statements.iter().map(|s| s.hash.clone()).collect();
    let placed =
        assign_fossil(&values, &spans, &hashes, None, FossilOptions::default()).expect("assign");
    let file_of = |needle: &str| {
        let i = inv
            .statements
            .iter()
            .position(|s| code[s.span.start as usize..s.span.end as usize].contains(needle))
            .unwrap_or_else(|| panic!("{needle} in {code}"));
        placed.assignment[i].clone()
    };
    assert!(
        file_of("var initColorUtils").ends_with("/color-utils.js"),
        "{}",
        file_of("var initColorUtils")
    );
    assert!(file_of("var initThemePicker").ends_with("/theme-picker.js"));
}

// ---- names mode: library placement ----------------------------------

use crate::naming::module_names::{ClaimedRegion, EraBridge, LibraryLayout};

/// `BUNDLE`'s modules as the era extracts them: m0 = statements 0..=4
/// (`var W` through `var Gq`), m1 = statement 5 (`var Hq`), m2 = 6..=8.
/// A claimed region for m1 — the whole-claimed one — and one for m2 with
/// unclaimed holes (partial: it must stay).
fn lazy_regions() -> Vec<ClaimedRegion> {
    vec![
        ClaimedRegion {
            statements: vec![5],
            claims: vec![Some("ms".to_string())],
            raw_spans: Vec::new(),
        },
        ClaimedRegion {
            statements: vec![6, 7, 8],
            claims: vec![None, None, Some("ms".to_string())],
            raw_spans: Vec::new(),
        },
    ]
}

fn run_with_regions(
    fresh: &str,
    prior: Option<&str>,
    provider: &ModuleProvider,
    regions: &[ClaimedRegion],
) -> NamingOutcome {
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(config().params);
    run_naming(
        &NamingInput {
            fresh,
            prior,
            library: None,
            claimed_regions: regions,
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config(),
        &provider.fake,
        &gnu_diff,
        &mut log,
    )
    .expect("the stage runs")
}

/// `run_with_regions` with captured restoration answers.
fn run_with_restorations(
    fresh: &str,
    prior: Option<&str>,
    provider: &ModuleProvider,
    regions: &[ClaimedRegion],
    restorations: &std::collections::BTreeMap<String, RestorationRow>,
) -> NamingOutcome {
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(config().params);
    run_naming(
        &NamingInput {
            fresh,
            prior,
            library: None,
            claimed_regions: regions,
            prior_modules: &Default::default(),
            era_bridge: None,
            restorations,
            statement_holds: &[],
        },
        &config(),
        &provider.fake,
        &gnu_diff,
        &mut log,
    )
    .expect("the stage runs")
}

/// The era's canonical facts for the program body's `statement`: its
/// whole-print hash and the slot of the mapping entry spelled `declares`
/// — the same walk the era's restoration runs, so the key the test
/// plants is the key the era looks up.
fn era_print_facts(fresh: &str, statement: usize, declares: &str) -> (String, u32) {
    let allocator = oxc_allocator::Allocator::default();
    let ingest = crate::ingest::Ingest::parse(&allocator, fresh, "input.js");
    assert!(ingest.errors.is_empty(), "fixture must parse");
    let tables = crate::hash::serialize::SymbolTables::build(ingest.semantic());
    let json = crate::ingest::program_estree_json(ingest.program);
    let body = crate::cut::container_statement_values(&json, None).expect("program body");
    let prints = crate::libindex::units::statement_named_prints(&body[statement], &tables);
    let slot = prints
        .whole
        .mapping
        .iter()
        .position(|(_, _, name)| name == declares)
        .unwrap_or_else(|| panic!("{declares} is not a slot of statement {statement}"))
        as u32;
    (prints.whole.print.hash, slot)
}

/// A claimed statement whose index answer is a single name list is
/// named by the INDEX, before the model is ever asked — the restored
/// identifier never appears in a wave prompt, its name ships, and a slot
/// the answer does NOT cover falls back to the era's own naming (the
/// model mints it, exactly as before).
#[test]
fn restoration_names_a_claimed_statement_before_the_model_is_ever_asked() {
    use crate::libindex::names::{NameKind, RestoredName};
    use crate::libindex::table::{RestorationRow, RestoreAnswer};
    // Statement 1 is `function a1(x) { return Math.round(x); }` — m0's
    // second statement, claimed here but NOT moved (lazy_regions leaves
    // m0's statements to the waves).
    let (hash, a1_slot) = era_print_facts(BUNDLE, 1, "a1");
    let _ = era_print_facts(BUNDLE, 1, "x");
    let n = |slot: u32, name: &str| RestoredName {
        slot,
        name: name.into(),
        kind: NameKind::Local,
    };
    let mut restorations = std::collections::BTreeMap::new();
    restorations.insert(
        hash,
        RestorationRow {
            package: "dep".into(),
            // The answer covers a1's slot only: x's slot is missing —
            // the model still names it.
            answer: RestoreAnswer::Single(vec![n(a1_slot, "roundTo")]),
        },
    );
    let regions = [ClaimedRegion {
        statements: vec![1],
        claims: vec![None],
        raw_spans: Vec::new(),
    }];
    let provider = ModuleProvider::new(by_purpose);
    let out = run_with_restorations(BUNDLE, None, &provider, &regions, &restorations);
    let code = out.code.expect("shipped");
    assert!(
        code.contains("function roundTo("),
        "the index's name ships: {code}"
    );
    assert!(!code.contains("a1"), "no crawl name left: {code}");
    assert!(
        !asked_by_waves(&provider, "a1"),
        "the restored identifier is never asked"
    );
    assert!(
        asked_by_waves(&provider, "x"),
        "the missing slot falls back to the model"
    );
}

// ---- "restore or ask, never freeze" — names mode keeps the model
// off ONLY what the index restored; every other identifier of a moved
// module takes the normal flow (the prior's carry, then the model). And
// the claimed regions reach the era through the exact raw-to-era bridge,
// never through ordinal arithmetic the formatter's splits break. -------------

#[test]
fn a_moved_modules_unrestored_identifiers_are_asked_not_frozen() {
    let provider = ModuleProvider::new(by_purpose);
    let out = run_with_regions(BUNDLE, None, &provider, &lazy_regions());
    assert_eq!(
        out.library_layout.moved,
        vec![(1usize, "vendor/ms/module-55da5bd8.js".to_string())],
        "only the wholly claimed module moves; the partial one stays: {:?}",
        out.library_layout.moved
    );
    // Nothing of it was restored, so nothing of it is frozen: its wrapper
    // takes the module step like every other module (the file path stays
    // the placement's).
    assert_eq!(
        out.module_names.barrels, 1,
        "the moved barrel takes the module step's barrel rule too"
    );
    assert!(
        named_by_module_step(&out, "Hq"),
        "the moved module's wrapper is named: {:?}",
        out.module_names.barrel_rule
    );
    let code = out.code.expect("shipped");
    assert!(
        !code.contains("var Hq = "),
        "an unrestored slot never ships its minified name: {code}"
    );
}

#[test]
fn a_moved_modules_unrestored_identifiers_carry_from_the_prior() {
    // The prior is the same bundle fully named: the moved module's
    // unrestored wrapper takes the prior's name (the default pipeline's
    // carry for unchanged code), not its minified one.
    let first = run(BUNDLE, None, &ModuleProvider::new(by_purpose));
    let prior = first.code.expect("shipped");
    let provider = ModuleProvider::new(|_| Some("other-name"));
    let out = run_with_regions(BUNDLE, Some(&prior), &provider, &lazy_regions());
    assert_eq!(
        out.library_layout.moved,
        vec![(1usize, "vendor/ms/module-55da5bd8.js".to_string())]
    );
    let code = out.code.expect("shipped");
    assert!(!code.contains("var Hq = "), "{code}");
    let wrapper_of = |text: &str| -> String {
        let at = text
            .find("__esm(() => {\n  initColorUtils();")
            .expect("the barrel");
        text[..at].rsplit('\n').next().unwrap().to_string()
    };
    assert_eq!(
        wrapper_of(&code),
        wrapper_of(&prior),
        "the moved module's wrapper carries the prior's name"
    );
}

/// `raw` as the bridge sees it with no unpack edits (runtime = raw): the
/// formatter's output with its statement provenance, every raw program
/// statement as one container statement, and Site B's restored names
/// given as (needle in `raw`, name inside the needle).
fn bridged(raw: &str, restored: &[(&str, &str)]) -> (String, EraBridge, Vec<(u32, u32)>) {
    let formatted =
        crate::format::format_file_with_origins(raw, &crate::format::FormatOptions::default(), &[])
            .expect("formats");
    let spans = raw_statements(raw);
    let restored = restored
        .iter()
        .map(|(needle, name)| {
            let at = raw.find(needle).expect("needle") + needle.find(name).expect("name");
            (at as u32, name.to_string())
        })
        .collect();
    let bridge = EraBridge {
        container: spans.iter().map(|&s| (s, s)).collect(),
        factories: Vec::new(),
        runtime_file: "runtime.js".into(),
        restored,
        runs: Vec::new(),
    };
    (formatted.text, bridge, formatted.statement_origins)
}

fn raw_statements(raw: &str) -> Vec<(u32, u32)> {
    let allocator = oxc_allocator::Allocator::default();
    let ingest = crate::ingest::Ingest::parse(&allocator, raw, "raw.js");
    ingest
        .program
        .body
        .iter()
        .map(|s| {
            let span = oxc_span::GetSpan::span(s);
            (span.start, span.end)
        })
        .collect()
}

fn run_bridged(
    fresh: &str,
    provider: &ModuleProvider,
    regions: &[ClaimedRegion],
    bridge: &EraBridge,
    origins: &[(u32, u32)],
) -> NamingOutcome {
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(config().params);
    run_naming(
        &NamingInput {
            fresh,
            prior: None,
            library: None,
            claimed_regions: regions,
            prior_modules: &Default::default(),
            era_bridge: Some(crate::naming::driver::EraBridgeInput { bridge, origins }),
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config(),
        &provider.fake,
        &gnu_diff,
        &mut log,
    )
    .expect("the stage runs")
}

#[test]
fn a_restored_slot_is_never_asked() {
    // Site B restored the moved module's wrapper to its original name (the
    // bridge carries the name it wrote at its raw offset): that one binding
    // is held — never asked by a wave or the module step, its name ships —
    // while the module's other identifiers stay in the normal flow.
    let raw_text = BUNDLE.replace("Hq", "loadColorTheme");
    let (fresh, bridge, origins) =
        bridged(&raw_text, &[("var loadColorTheme = W", "loadColorTheme")]);
    let raw = raw_statements(&raw_text);
    let regions = [ClaimedRegion {
        statements: Vec::new(),
        claims: vec![Some("ms".to_string())],
        raw_spans: vec![raw[5]],
    }];
    let provider = ModuleProvider::new(by_purpose);
    let out = run_bridged(&fresh, &provider, &regions, &bridge, &origins);
    assert_eq!(
        out.library_layout.moved.len(),
        1,
        "{:?}",
        out.library_layout.moved
    );
    assert!(
        !asked_by_waves(&provider, "loadColorTheme"),
        "the restored slot is never asked"
    );
    assert!(
        !named_by_module_step(&out, "loadColorTheme"),
        "the restored wrapper is settled, never renamed by the module step"
    );
    assert_eq!(out.module_names.carried, 1, "it counts as carried");
    let code = out.code.expect("shipped");
    assert!(
        code.contains("var loadColorTheme = __esm("),
        "the restored name ships: {code}"
    );
}

#[test]
fn a_minifier_shaped_restoration_is_not_a_hold() {
    // The index's original name is itself a minifier-shaped token (`Hq`;
    // on cc: `i`, `k`, `_a` from the package's own source): it says
    // nothing the minified name did not, the mint census counts it, and a
    // short name inside a statement can coincide with an unrelated
    // minifier name. It takes the normal flow like an unrestored slot.
    let (fresh, bridge, origins) = bridged(BUNDLE, &[("var Hq = W", "Hq")]);
    let raw = raw_statements(BUNDLE);
    let regions = [ClaimedRegion {
        statements: Vec::new(),
        claims: vec![Some("ms".to_string())],
        raw_spans: vec![raw[5]],
    }];
    let provider = ModuleProvider::new(by_purpose);
    let out = run_bridged(&fresh, &provider, &regions, &bridge, &origins);
    assert_eq!(out.library_layout.moved.len(), 1);
    assert!(
        named_by_module_step(&out, "Hq"),
        "the minifier-shaped restoration is asked like any slot"
    );
    let code = out.code.expect("shipped");
    assert!(!code.contains("var Hq = "), "{code}");
}

/// The cc 2.1.215 shape: a raw statement the formatter
/// splits (`var p = 1, q = 2, r = 3;` → three statements) sits BEFORE an
/// app module and a claimed library module. Ordinal arithmetic put the
/// library's claims on the app module two statements earlier (the plugin
/// installer filed under `vendor/jose/`); the bridge puts them on the
/// library's own statements.
const DRIFT_BUNDLE: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
var p = 1, q = 2, r = 3;\n\
var A = W(() => {\n  p = q + r;\n});\n\
function app1(y) {\n  return y + \"plugin-installer\";\n}\n\
var P = W(() => {\n  app1(2);\n});\n\
function lib1(x) {\n  return x + \"jose-1\";\n}\n\
var J = W(() => {\n  lib1(1);\n});\n";

#[test]
fn a_library_region_after_a_split_statement_moves_its_own_module_not_the_app_one() {
    let (fresh, bridge, origins) = bridged(DRIFT_BUNDLE, &[]);
    let raw = raw_statements(DRIFT_BUNDLE);
    // The region as the unpack reports it: raw statements 5 and 6 (lib1,
    // J) claimed jose — and the ordinals the old arithmetic gave them.
    let regions = [ClaimedRegion {
        statements: vec![5, 6],
        claims: vec![Some("jose".to_string()), Some("jose".to_string())],
        raw_spans: vec![raw[5], raw[6]],
    }];
    let provider = ModuleProvider::new(by_purpose);
    let out = run_bridged(&fresh, &provider, &regions, &bridge, &origins);
    let moved = &out.library_layout.moved;
    assert_eq!(moved.len(), 1, "{moved:?}");
    assert!(moved[0].1.starts_with("vendor/jose/"), "{moved:?}");
    let code = out.code.expect("shipped");
    assert!(
        !code.contains("function app1(") && !code.contains("var P = "),
        "the app module is named like app code: {code}"
    );
    let conversion = out.library_layout.conversion.expect("converted");
    assert_eq!((conversion.converted, conversion.dropped), (1, 0));
    // The moved module is the library's: its statements are the raw
    // statements the region claimed, no other.
    let moved_raw: Vec<(u32, u32)> = out
        .library_layout
        .moved_spans
        .iter()
        .map(|span| {
            let i = out
                .library_layout
                .era_raw
                .iter()
                .zip(era_spans(&fresh))
                .position(|(_, s)| s == *span)
                .expect("an era statement");
            out.library_layout.era_raw[i].expect("bridged")
        })
        .collect();
    assert_eq!(moved_raw, vec![raw[5], raw[6]]);
    // The diagnostics' baseline: the retired ordinal arithmetic, run over
    // the same groups, moves the APP module (the trace's bug, reproduced).
    let ordinal = &out.library_layout.ordinal_moved_files;
    assert_eq!(ordinal.len(), 1, "{ordinal:?}");
    let app_spans: Vec<(u32, u32)> = era_spans(&fresh)
        .into_iter()
        .zip(&out.library_layout.era_raw)
        .filter(|(_, r)| **r == Some(raw[3]) || **r == Some(raw[4]))
        .map(|(s, _)| s)
        .collect();
    assert!(ordinal[0].0.starts_with("vendor/jose/"), "{ordinal:?}");
    assert_eq!(
        ordinal[0].1, app_spans,
        "the ordinal plan moved the app module"
    );
}

fn named_by_module_step(out: &NamingOutcome, wrapper: &str) -> bool {
    let m = &out.module_names;
    m.named
        .iter()
        .chain(&m.named_on_disclosure)
        .chain(&m.barrel_rule)
        .chain(&m.fallback)
        .any(|(old, _)| old == wrapper)
}

fn era_spans(fresh: &str) -> Vec<(u32, u32)> {
    raw_statements(fresh)
}

#[test]
fn an_unjoinable_region_moves_nothing() {
    // A region whose statements are no module's segment (here: the
    // barrel module's head alone, missing its pendings) is ignored, not
    // force-fitted: conservative is the policy.
    let provider = ModuleProvider::new(by_purpose);
    let regions = vec![ClaimedRegion {
        statements: vec![5, 7],
        claims: vec![Some("ms".to_string()), Some("ms".to_string())],
        raw_spans: Vec::new(),
    }];
    let out = run_with_regions(BUNDLE, None, &provider, &regions);
    assert!(
        out.library_layout.moved.is_empty(),
        "an unjoinable region moves nothing"
    );
}

// ---- the synthetic name is the module's own statement-set hash,
// the join stays strict (the drift-tolerant relaxation was measured and
// refuted — see plan_library_modules), and a module two packages claim
// never moves -------------------------------------------------------------------

use crate::naming::module_names::{ModuleSource, plan_library_modules};

/// The naming era, purely: parse `source`, take the program body (no
/// wrapper), and plan the claimed regions against the era's extraction.
fn era_layout(source: &str, regions: &[ClaimedRegion]) -> LibraryLayout {
    era_layout_with_prior(source, regions, &Default::default())
}

/// The program body's statements as the era sees them.
fn era_body(source: &str) -> Vec<serde_json::Value> {
    let allocator = oxc_allocator::Allocator::default();
    let ingest = crate::ingest::Ingest::parse(&allocator, source, "test.js");
    let json = crate::ingest::program_estree_json(ingest.program);
    crate::cut::container_statement_values(&json, None)
        .expect("program body")
        .clone()
}

/// [`era_layout`] with the prior release's placement carry.
fn era_layout_with_prior(
    source: &str,
    regions: &[ClaimedRegion],
    prior: &std::collections::BTreeMap<String, String>,
) -> LibraryLayout {
    let allocator = oxc_allocator::Allocator::default();
    let ingest = crate::ingest::Ingest::parse(&allocator, source, "test.js");
    let json = crate::ingest::program_estree_json(ingest.program);
    let body = crate::cut::container_statement_values(&json, None)
        .expect("program body")
        .clone();
    plan_library_modules(
        &ModuleSource {
            body: &body,
            text: source,
            grammar: crate::toolchain::ModuleWrapperGrammar::BunAndEsbuild,
        },
        regions,
        &[],
        prior,
    )
}

fn claimed_all(statements: &[usize], package: &str) -> ClaimedRegion {
    ClaimedRegion {
        statements: statements.to_vec(),
        claims: statements
            .iter()
            .map(|_| Some(package.to_string()))
            .collect(),
        raw_spans: Vec::new(),
    }
}

/// Three modules whose wrapper statements are the same blurred shape
/// (`var mX = W(() => { gY(); })` — the identifiers the hash masks), each
/// preceded by its own helper whose literal differs: m0 = 0..=2 (with the
/// W helper), m1 = 3..=4, m2 = 5..=6. The wrappers' head hashes TIE; the
/// modules' contents differ.
const TIE_BUNDLE: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function hc(x) {\n  return x + \"c-one\";\n}\n\
var mc = W(() => {\n  gA();\n});\n\
function ha(x) {\n  return x + \"a-two\";\n}\n\
var ma = W(() => {\n  gB();\n});\n\
function hb(x) {\n  return x + \"b-three\";\n}\n\
var mb = W(() => {\n  gC();\n});\n";

// The composition fixture: the same library module
// discovered with a sibling added elsewhere in the package must land the
// SAME vendor path. Under the head-hash scheme the tied wrappers fell to
// arrival order (`-2`, `-3`), so the sibling — sorting first — renamed
// every survivor.
#[test]
fn a_composition_change_elsewhere_in_the_package_leaves_the_shared_names_alone() {
    let two = era_layout(
        TIE_BUNDLE,
        &[claimed_all(&[3, 4], "ms"), claimed_all(&[5, 6], "ms")],
    );
    // The next version discovers m0's region too.
    let three = era_layout(
        TIE_BUNDLE,
        &[
            claimed_all(&[0, 1, 2], "ms"),
            claimed_all(&[3, 4], "ms"),
            claimed_all(&[5, 6], "ms"),
        ],
    );
    assert_eq!(two.moved.len(), 2, "{:?}", two.moved);
    assert_eq!(three.moved.len(), 3, "{:?}", three.moved);
    assert_eq!(
        two.moved[0], three.moved[1],
        "the shared module keeps its name whatever else joins the package"
    );
    assert_eq!(
        two.moved[1], three.moved[2],
        "the shared module keeps its name whatever else joins the package"
    );
}

#[test]
fn tied_head_hashes_get_distinct_names_when_the_statement_sets_differ() {
    let out = era_layout(
        TIE_BUNDLE,
        &[
            claimed_all(&[0, 1, 2], "ms"),
            claimed_all(&[3, 4], "ms"),
            claimed_all(&[5, 6], "ms"),
        ],
    );
    assert_eq!(out.moved.len(), 3, "{:?}", out.moved);
    let (_, path_a) = &out.moved[0];
    let (_, path_b) = &out.moved[1];
    let (_, path_c) = &out.moved[2];
    assert_ne!(path_a, path_b, "distinct contents, distinct names");
    assert_ne!(path_b, path_c, "distinct contents, distinct names");
    assert_ne!(path_a, path_c, "distinct contents, distinct names");
    for (i, (_, path)) in out.moved.iter().enumerate() {
        assert!(
            path.starts_with("vendor/ms/module-") && path.ends_with(".js"),
            "module {i} takes the planner's synthetic spelling: {path}"
        );
        assert!(
            !path.contains("-2"),
            "the members are distinguished by content, not arrival: {path}"
        );
    }
}

#[test]
fn a_content_tie_keeps_its_members_distinct_by_arrival_order() {
    // Two modules whose STATEMENT SETS hash identically (same helper, same
    // wrapper shape) cannot share a path: the first by (sort key, arrival)
    // keeps the plain name, the next takes -2 — bundle order decides ONLY
    // inside a content tie.
    let bundle = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function ha(x) {\n  return x + \"same\";\n}\n\
var ma = W(() => {\n  g();\n});\n\
function hb(x) {\n  return x + \"same\";\n}\n\
var mb = W(() => {\n  g();\n});\n\
function hcm(x) {\n  return x + \"same\";\n}\n\
var mc2 = W(() => {\n  g();\n});\n";
    let out = era_layout(
        bundle,
        &[claimed_all(&[3, 4], "ms"), claimed_all(&[5, 6], "ms")],
    );
    assert_eq!(out.moved.len(), 2, "{:?}", out.moved);
    assert_eq!(out.moved[0].0, 1);
    assert_eq!(out.moved[1].0, 2);
    let plain = out.moved[0].1.clone();
    let second = out.moved[1].1.clone();
    assert!(plain.starts_with("vendor/ms/module-"), "{plain}");
    assert!(!plain.contains("-2"), "{plain}");
    assert_eq!(
        second,
        format!("{}-2.js", plain.strip_suffix(".js").expect("a .js path")),
        "the exact content tie falls back to arrival order"
    );
}

// The join stays STRICT (the drift-tolerant relaxation was
// measured and refuted on the 2.1.85→2.1.86 pair — every overlap bar from
// 0.5 to 0.95, in all three forms, INCREASED the era's one-sided placed
// paths instead of collapsing the trulyAdded files it targeted: the
// near-miss relationships do not replicate across versions): a region
// whose statement set has drifted off its module's segment does not join,
// whatever the overlap.
#[test]
fn a_region_drifted_off_its_module_does_not_join() {
    // m2 = statements 6..=8; the region reports 6,7 — two thirds of both
    // sides, and still no join: only an exact statement set joins.
    let out = era_layout(BUNDLE, &[claimed_all(&[6, 7], "ms")]);
    assert!(
        out.moved.is_empty(),
        "a drifted region does not join: {:?}",
        out.moved
    );
}

#[test]
fn a_region_the_module_mostly_does_not_hold_does_not_join() {
    // Statement 7 alone sits in m2 = 6..=8.
    let out = era_layout(BUNDLE, &[claimed_all(&[7], "ms")]);
    assert!(
        out.moved.is_empty(),
        "a one-of-three region does not join: {:?}",
        out.moved
    );
}

// The package guard: a module two packages claim (here the region
// covers m2 exactly, but statement 8 — its own wrapper — is claimed by
// zod) is never moved, whoever agrees: moving it would merge two
// packages' code into one vendor file.
#[test]
fn a_module_two_packages_claim_is_never_moved() {
    let regions = vec![claimed_all(&[6, 7, 8], "ms"), claimed_all(&[8], "zod")];
    let out = era_layout(BUNDLE, &regions);
    assert!(
        out.moved.is_empty(),
        "a contested module never moves: {:?}",
        out.moved
    );
}

// The prior release's library placement, by module CONTENT key —
// the same key the era names a synthetic vendor file by — read from the
// prior's split ledger (`fossilModules`: each module's file and sorted
// statement hashes).
fn ledger_module(file: &str, hashes: &[&str]) -> crate::place::ledger::FossilLedgerModule {
    crate::place::ledger::FossilLedgerModule {
        file: file.to_string(),
        hashes: hashes.iter().map(|h| h.to_string()).collect(),
        ..Default::default()
    }
}

fn ledger_of(
    modules: Vec<crate::place::ledger::FossilLedgerModule>,
) -> crate::place::ledger::StableSplitLedger {
    crate::place::ledger::StableSplitLedger {
        hash_version: crate::hash::forms::STATEMENT.version,
        fossil_modules: Some(modules),
        ..Default::default()
    }
}

fn key(hashes: &[&str]) -> String {
    let hashes: Vec<String> = hashes.iter().map(|h| h.to_string()).collect();
    crate::naming::module_names::content_key_of_hashes(&hashes)
}

#[test]
fn the_prior_s_vendor_modules_carry_their_package_by_content() {
    let ledger = ledger_of(vec![
        ledger_module("vendor/lodash-es/module-0581b523.js", &["h1", "h2"]),
        ledger_module("vendor/@aws-sdk/core/dist-cjs/index.js", &["h3"]),
        ledger_module("src/app/main.js", &["h4"]),
        ledger_module("vendor/lib_abcdef12.js", &["h5"]),
    ]);
    let carry = crate::naming::module_names::prior_library_packages(&ledger);
    assert_eq!(
        carry,
        std::collections::BTreeMap::from([
            (key(&["h1", "h2"]), "lodash-es".to_string()),
            (key(&["h3"]), "@aws-sdk/core".to_string()),
        ]),
        "a vendor module under a package folder carries that package; app \
         modules and files at the vendor root name no package"
    );
    assert_eq!(
        key(&["h2", "h1"]),
        key(&["h1", "h2"]),
        "the key is the SORTED statement hashes, in either order"
    );
}

#[test]
fn content_the_prior_filed_under_two_packages_carries_nothing() {
    let ledger = ledger_of(vec![
        ledger_module("vendor/lodash/module-171a8dac.js", &["h1"]),
        ledger_module("vendor/lodash-es/module-171a8dac.js", &["h1"]),
        ledger_module("vendor/lodash-es/module-d45aa709.js", &["h2"]),
        ledger_module("vendor/lodash-es/module-d45aa709-2.js", &["h2"]),
    ]);
    let carry = crate::naming::module_names::prior_library_packages(&ledger);
    assert_eq!(
        carry,
        std::collections::BTreeMap::from([(key(&["h2"]), "lodash-es".to_string())]),
        "two copies under one package carry it; copies under two packages \
         are no choice at all"
    );
}

#[test]
fn a_stale_era_ledger_carries_nothing() {
    let mut ledger = ledger_of(vec![ledger_module("vendor/ms/index.js", &["h1"])]);
    ledger.hash_version = 1;
    assert!(
        crate::naming::module_names::prior_library_packages(&ledger).is_empty(),
        "another hash era's statement hashes are not this run's keys"
    );
}

// End to end through the era: the prior filed module m1 (statements
// 3..=4) under `lodash-es`; this version's discovery claims it for
// `lodash`, its family twin. The prior's package is kept, by the module's
// own content key — the key the ledger carry computes the same way.
#[test]
fn the_era_keeps_the_prior_s_package_for_a_family_twin_claim() {
    let body = era_body(TIE_BUNDLE);
    let hashes: Vec<String> = [3usize, 4]
        .iter()
        .map(|&i| crate::hash::statement_hash::statement_hash(&body[i]))
        .collect();
    let key = crate::naming::module_names::content_key_of_hashes(&hashes);
    let fresh = era_layout(TIE_BUNDLE, &[claimed_all(&[3, 4], "lodash")]);
    assert_eq!(fresh.moved.len(), 1, "{:?}", fresh.moved);
    assert_eq!(
        fresh.moved[0].1,
        format!("vendor/lodash/module-{}.js", &key[..8]),
        "without a prior the claim decides, and the synthetic name is the \
         content key the carry reads"
    );
    let carried = era_layout_with_prior(
        TIE_BUNDLE,
        &[claimed_all(&[3, 4], "lodash")],
        &std::collections::BTreeMap::from([(key.clone(), "lodash-es".to_string())]),
    );
    assert_eq!(
        carried.moved[0].1,
        format!("vendor/lodash-es/module-{}.js", &key[..8]),
        "the prior's package for the same content wins within the family"
    );
    let foreign = era_layout_with_prior(
        TIE_BUNDLE,
        &[claimed_all(&[3, 4], "lodash")],
        &std::collections::BTreeMap::from([(key, "ms".to_string())]),
    );
    assert_eq!(
        foreign.moved, fresh.moved,
        "a prior package of another family changes nothing"
    );
}

// An init's name follows its module. The prior's modules come from
// its split ledger; here they are read off the prior text the same way the
// split records them (statement hashes, the init's own name).
fn prior_inits_of(prior: &str) -> crate::naming::module_names::PriorModuleCarry {
    let body = era_body(prior);
    let hashes = crate::naming::module_names::init_identity::body_hashes(&body);
    let extract =
        crate::twins::fossil::extract_fossil_modules(&body, &hashes).expect("recorded modules");
    let file_of = |m: &crate::twins::fossil::FossilModule| format!("src/{}.js", m.init_name);
    // Statement hash to its one prior file, as the split's ledger has it.
    let mut statement_files: std::collections::HashMap<String, Option<String>> =
        std::collections::HashMap::new();
    for m in &extract.modules {
        for &s in &m.statements {
            statement_files
                .entry(hashes[s].clone())
                .and_modify(|held| *held = held.take().filter(|f| *f == file_of(m)))
                .or_insert(Some(file_of(m)));
        }
    }
    crate::naming::module_names::PriorModuleCarry {
        inits: extract
            .modules
            .iter()
            .map(
                |m| crate::naming::module_names::init_identity::PriorModuleInit {
                    hashes: m.hashes.clone(),
                    code: m.code.clone(),
                    init_name: m.init_name.clone(),
                    app: true,
                    file: file_of(m),
                    declared: m.declared[..m.declared.len() - 1].to_vec(),
                    loads: {
                        let mut loads: Vec<String> = (m.imports.iter())
                            .map(|&k| extract.modules[k].init_name.clone())
                            .collect();
                        loads.sort();
                        loads
                    },
                },
            )
            .collect(),
        statement_files,
        declared: (extract.modules.iter())
            .flat_map(|m| m.statements.iter().map(move |&s| (m, s)))
            .flat_map(|(m, s)| {
                let at = (file_of(m), hashes[s].clone());
                crate::twins::fossil::declared_names(&body[s])
                    .into_iter()
                    .map(move |name| (name, at.clone()))
            })
            .collect(),
        ..Default::default()
    }
}

fn run_with_prior_modules(
    fresh: &str,
    prior: &str,
    provider: &ModuleProvider,
    prior_modules: &crate::naming::module_names::PriorModuleCarry,
) -> NamingOutcome {
    let mut log = crate::artifact_dump::DispatchLog::retain_for_tests(config().params);
    run_naming(
        &NamingInput {
            fresh,
            prior: Some(prior),
            library: None,
            claimed_regions: &[],
            prior_modules,
            era_bridge: None,
            restorations: crate::naming::driver::no_restorations(),
            statement_holds: &[],
        },
        &config(),
        &provider.fake,
        &gnu_diff,
        &mut log,
    )
    .expect("the stage runs")
}

/// Two recorded modules nothing else loads: a color module and a theme
/// module.
const TWO_MODULES: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function a1(x) {\n  return Math.round(x);\n}\n\
var b1;\n\
function c1(from, to, t) {\n  return a1(from + (to - from) * t) + \"spinner-frames\";\n}\n\
var Gq = W(() => {\n  b1 = c1(0, 1, 0.5);\n});\n\
function d1(y) {\n  return y + \"theme-name\";\n}\n\
var e1;\n\
var Jq = W(() => {\n  e1 = d1(2);\n});\n";

/// [`TWO_MODULES`] with the color module's setup code rewritten, so its
/// wrapper's body matches nothing in the prior; every other statement of
/// the module is unchanged.
const EDITED_SETUP_BUNDLE: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function a1(x) {\n  return Math.round(x);\n}\n\
var b1;\n\
function c1(from, to, t) {\n  return a1(from + (to - from) * t) + \"spinner-frames\";\n}\n\
var Gq = W(() => {\n  try {\n    b1 = [c1(1, 2, 0.25), c1(3, 4, 0.75)].join(\",\");\n  } catch {\n    b1 = null;\n  }\n});\n\
function d1(y) {\n  return y + \"theme-name\";\n}\n\
var e1;\n\
var Jq = W(() => {\n  e1 = d1(2);\n});\n";

#[test]
fn an_edited_modules_wrapper_keeps_its_prior_init_name_by_content() {
    let prior = run(TWO_MODULES, None, &ModuleProvider::new(by_purpose))
        .code
        .expect("shipped");
    assert!(prior.contains("var initColorUtils = __esm("), "{prior}");
    let provider = ModuleProvider::new(|_| Some("other-name"));
    let out = run_with_prior_modules(
        EDITED_SETUP_BUNDLE,
        &prior,
        &provider,
        &prior_inits_of(&prior),
    );
    let code = out.code.expect("shipped");
    assert!(
        code.contains("var initColorUtils = __esm("),
        "the module's statements are the prior's color module: its name, not a new one\n{code}"
    );
    assert!(!code.contains("initOtherName"), "{code}");
    assert_eq!(out.module_names.asked, 0, "nothing left to ask");
    assert_eq!(
        out.module_names.identity.carried,
        vec![("Gq".to_string(), "initColorUtils".to_string())],
        "named by its module's content, before the plan"
    );
}

/// Three modules whose setup code has one shape (`v = f(n)`, every name
/// masked), each with its own helper.
const SAME_SETUP: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
var v1;\n\
var Ga = W(() => {\n  v1 = a1(1);\n});\n\
function b1(x) {\n  return x * 2 + \"picker-open\";\n}\n\
var v2;\n\
var Gb = W(() => {\n  v2 = b1(2);\n});\n\
function c1(x) {\n  return [x, \"store-open\"];\n}\n\
var v3;\n\
var Gc = W(() => {\n  v3 = c1(3);\n});\n";

/// [`SAME_SETUP`] in another order, plus a new module of the same setup
/// shape first.
const SAME_SETUP_MOVED: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function n1(x) {\n  return { x, kind: \"brand-new\" };\n}\n\
var v0;\n\
var Gn = W(() => {\n  v0 = n1(0);\n});\n\
function c1(x) {\n  return [x, \"store-open\"];\n}\n\
var v3;\n\
var Gc = W(() => {\n  v3 = c1(3);\n});\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
var v1;\n\
var Ga = W(() => {\n  v1 = a1(1);\n});\n\
function b1(x) {\n  return x * 2 + \"picker-open\";\n}\n\
var v2;\n\
var Gb = W(() => {\n  v2 = b1(2);\n});\n";

fn setup_purpose(entry: &str) -> Option<&'static str> {
    [
        ("modal-open", "modal-state"),
        ("picker-open", "picker-state"),
        ("store-open", "store-state"),
        ("brand-new", "brand-new-thing"),
    ]
    .iter()
    .find(|(s, _)| entry.contains(s))
    .map(|(_, n)| *n)
}

/// The prior carry with two modules' init names traded: what the ledger
/// says when the transfer's pairing of setup bodies disagrees with the
/// modules' content.
fn traded(
    mut carry: crate::naming::module_names::PriorModuleCarry,
    a: &str,
    b: &str,
) -> crate::naming::module_names::PriorModuleCarry {
    for m in &mut carry.inits {
        if m.init_name == a {
            m.init_name = b.to_string();
        } else if m.init_name == b {
            m.init_name = a.to_string();
        }
    }
    carry
}

#[test]
fn wrappers_wearing_each_others_names_take_their_own_modules_names() {
    let prior = run(SAME_SETUP, None, &ModuleProvider::new(setup_purpose))
        .code
        .expect("shipped");
    assert!(prior.contains("var initModalState = __esm("), "{prior}");
    // The transfer pairs each setup body with its own prior; the ledger
    // says the modal module's init was `initPickerState` and the
    // picker module's `initModalState`. The module's content decides:
    // the transfer's names are refused, and each wrapper takes its
    // module's.
    let carry = traded(prior_inits_of(&prior), "initModalState", "initPickerState");
    let out = run_with_prior_modules(
        SAME_SETUP_MOVED,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &carry,
    );
    assert_eq!(
        out.module_names.identity.carried,
        vec![
            ("Ga".to_string(), "initPickerState".to_string()),
            ("Gb".to_string(), "initModalState".to_string()),
        ],
        "{:?}",
        out.module_names.identity
    );
    // The reconcile against the prior text is refused the same two names.
    assert_eq!(
        out.module_names.init_names.refused[..2],
        [
            ("Ga".to_string(), "initModalState".to_string()),
            ("Gb".to_string(), "initPickerState".to_string()),
        ]
    );
    assert!(out.module_names.identity.refused.is_empty());
    assert_eq!(out.module_names.identity.agreed, 1, "the store module");
    let code = out.code.expect("shipped");
    let modal = code.find("modal-open").expect("modal module");
    let picker = code.find("picker-open").expect("picker module");
    let wrapper_after = |at: usize| {
        code[at..]
            .lines()
            .find_map(|l| {
                l.strip_prefix("var ")
                    .and_then(|l| l.strip_suffix(" = __esm(() => {"))
            })
            .expect("a wrapper")
            .to_string()
    };
    assert_eq!(wrapper_after(modal), "initPickerState", "{code}");
    assert_eq!(wrapper_after(picker), "initModalState", "{code}");
}

#[test]
fn a_target_another_binding_holds_is_refused() {
    let prior = run(SAME_SETUP, None, &ModuleProvider::new(setup_purpose))
        .code
        .expect("shipped");
    // The ledger names the modal module's init after the store module's,
    // whose own pairing keeps it: precision over recall, nothing moves.
    let mut carry = prior_inits_of(&prior);
    for m in &mut carry.inits {
        if m.init_name == "initModalState" {
            m.init_name = "initStoreState".to_string();
        }
    }
    let out = run_with_prior_modules(
        SAME_SETUP_MOVED,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &carry,
    );
    assert!(out.module_names.identity.carried.is_empty());
    assert_eq!(
        out.module_names.identity.refused,
        vec![(
            "initModalState".to_string(),
            "initStoreState".to_string(),
            "target-held".to_string()
        )]
    );
    let code = out.code.expect("shipped");
    assert!(code.contains("var initModalState = __esm("), "{code}");
}

/// Two modules whose setup bodies are both empty, each with its own
/// helper.
const EMPTY_SETUPS: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
var Ga = W(() => {});\n\
function b1(x) {\n  return x * 2 + \"picker-open\";\n}\n\
var Gb = W(() => {});\n";

/// [`EMPTY_SETUPS`] with the picker module gone and a new module, of the
/// same empty setup body, in front of the modal module.
const EMPTY_SETUPS_ONE_DEPARTED: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function n1(x) {\n  return { x, kind: \"brand-new\" };\n}\n\
var Gn = W(() => {});\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
var Ga = W(() => {});\n";

/// The wrapper declared after the first `marker` in `code`.
fn wrapper_after(code: &str, marker: &str) -> String {
    let at = code.find(marker).expect("the module's marker");
    code[at..]
        .lines()
        .find_map(|l| l.strip_prefix("var ")?.split(" = __esm(").next())
        .expect("a wrapper")
        .to_string()
}

#[test]
fn a_departed_modules_init_name_is_not_handed_to_a_look_alike() {
    let prior = run(EMPTY_SETUPS, None, &ModuleProvider::new(setup_purpose))
        .code
        .expect("shipped");
    assert_eq!(wrapper_after(&prior, "modal-open"), "initModalState");
    assert_eq!(wrapper_after(&prior, "picker-open"), "initPickerState");
    let out = run_with_prior_modules(
        EMPTY_SETUPS_ONE_DEPARTED,
        &prior,
        &ModuleProvider::new(setup_purpose),
        &prior_inits_of(&prior),
    );
    let names = out.module_names.init_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(
        wrapper_after(&code, "modal-open"),
        "initModalState",
        "the survivor keeps its own name\n{code}"
    );
    assert_eq!(
        wrapper_after(&code, "brand-new"),
        "initBrandNewThing",
        "the new module is asked about; it is neither prior module\n{code}"
    );
    assert!(!code.contains("initPickerState"), "{code}");
    assert!(
        names.after_module_step.name_only.is_empty(),
        "no wrapper wears a prior init name by the name alone: {names:?}"
    );
    assert_eq!(
        names.after_module_step.unique_hash + names.after_module_step.module_agrees(),
        1,
        "the modal module: {names:?}"
    );
}

/// A lead module that holds the helper, then two modules of two functions
/// and an empty setup body each, the picker module first: the family
/// permute offers a bucket's prior names in declaration order.
const PICKER_THEN_MODAL: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function z1() {\n  return \"lead-in\";\n}\n\
var Gy = W(() => {\n  z1();\n});\n\
function b1(x) {\n  return x * 2 + \"picker-open\";\n}\n\
function b2(x) {\n  return [b1(x), \"picker-shut\"];\n}\n\
var Gb = W(() => {});\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
function a2(x) {\n  return a1(x) || \"modal-shut\";\n}\n\
var Ga = W(() => {});\n";

/// [`PICKER_THEN_MODAL`] with the picker module gone and a new module of
/// the same empty setup body in its place.
const NEW_THEN_MODAL: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function z1() {\n  return \"lead-in\";\n}\n\
var Gy = W(() => {\n  z1();\n});\n\
function n1(x) {\n  return { x, kind: \"brand-new\" };\n}\n\
function n2(x) {\n  return n1(x).kind.length > 3;\n}\n\
var Gn = W(() => {});\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
function a2(x) {\n  return a1(x) || \"modal-shut\";\n}\n\
var Ga = W(() => {});\n";

/// A bundle with a third module whose function starts the two modules:
/// the two calls are one line once the init's own name is masked.
fn with_caller(bundle: &str, first: &str, second: &str) -> String {
    format!(
        "{bundle}function go() {{\n  {first}();\n  {second}();\n  return \"start-all\";\n}}\n\
var Gz = W(() => {{\n  go();\n}});\n"
    )
}

fn setup_or_start(entry: &str) -> Option<&'static str> {
    // The caller's text is shown with each module it starts.
    let other = [("lead-in", "lead-in"), ("start-all", "start-all")];
    setup_purpose(entry).or_else(|| {
        let (_, name) = other.iter().find(|(marker, _)| entry.contains(marker))?;
        Some(*name)
    })
}

#[test]
fn a_look_alike_takes_no_departed_name_from_the_later_passes_either() {
    let prior = run(
        &with_caller(PICKER_THEN_MODAL, "Gb", "Ga"),
        None,
        &ModuleProvider::new(setup_or_start),
    )
    .code
    .expect("shipped");
    assert_eq!(wrapper_after(&prior, "picker-open"), "initPickerState");
    let out = run_with_prior_modules(
        &with_caller(NEW_THEN_MODAL, "Gn", "Ga"),
        &prior,
        &ModuleProvider::new(setup_or_start),
        &prior_inits_of(&prior),
    );
    let names = out.module_names.init_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(
        wrapper_after(&code, "brand-new"),
        "initBrandNewThing",
        "neither the prior's diff nor the family permute hands it the departed name\n{code}"
    );
    assert_eq!(
        wrapper_after(&code, "modal-open"),
        "initModalState",
        "{code}"
    );
    assert!(names.shipped.name_only.is_empty(), "{names:?}");
    assert_eq!(
        names.shipped.unique_hash + names.shipped.module_agrees(),
        3,
        "the lead, modal and caller modules: {names:?}"
    );
}

/// A module of one function and an empty setup body, behind a lead
/// module that holds the helper and a look-alike module.
const SMALL_MODULE: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function z1() {\n  return \"lead-in\";\n}\n\
var Gy = W(() => {\n  z1();\n});\n\
function b1(x) {\n  return x * 2 + \"picker-open\";\n}\n\
var Gb = W(() => {});\n\
function a1(x) {\n  let y = x + \"modal-open\";\n  if (y.length > 3) {\n    return y.slice(1);\n  }\n  return [y, x];\n}\n\
var Ga = W(() => {});\n";

/// [`SMALL_MODULE`] with the modal module's one function edited: the
/// module shares one statement of two with its prior self, and that one
/// is the empty setup body.
const SMALL_MODULE_EDITED: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function z1() {\n  return \"lead-in\";\n}\n\
var Gy = W(() => {\n  z1();\n});\n\
function b1(x) {\n  return x * 2 + \"picker-open\";\n}\n\
var Gb = W(() => {});\n\
function a1(x) {\n  let y = x + \"modal-open\";\n  if (y.length > 4) {\n    return y.slice(2);\n  }\n  return [y, x];\n}\n\
var Ga = W(() => {});\n";

#[test]
fn a_small_edited_module_keeps_its_init_name_by_the_name_its_function_kept() {
    let prior = run(SMALL_MODULE, None, &ModuleProvider::new(setup_or_start))
        .code
        .expect("shipped");
    assert_eq!(wrapper_after(&prior, "modal-open"), "initModalState");
    let out = run_with_prior_modules(
        SMALL_MODULE_EDITED,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &prior_inits_of(&prior),
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(
        wrapper_after(&code, "modal-open"),
        "initModalState",
        "the edited function kept its prior name, and the prior declared that name in the \
         modal module's file\n{code}\n{report:?}"
    );
    assert_eq!(wrapper_after(&code, "picker-open"), "initPickerState");
    assert_eq!(report.identity.by_statement_names.len(), 1, "{report:?}");
    assert!(report.init_names.shipped.name_only.is_empty(), "{report:?}");
}

/// [`SMALL_MODULE`]'s picker module gone and, in its place, a new module
/// of four functions and an empty setup body. One of the four is, to the
/// function matcher, the prior modal function with an edit: a look-alike.
const BIG_NEW_MODULE: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function z1() {\n  return \"lead-in\";\n}\n\
var Gy = W(() => {\n  z1();\n});\n\
function n1(x) {\n  return { x, kind: \"brand-new\" };\n}\n\
function n2(x) {\n  return n1(x).kind.length > 3;\n}\n\
function n3(x) {\n  return [n2(x), \"brand-newer\"];\n}\n\
function a1(x) {\n  let y = x + \"modal-open\";\n  if (y.length > 4) {\n    return y.slice(2);\n  }\n  return [y, x];\n}\n\
var Gn = W(() => {});\n";

#[test]
fn one_carried_name_in_a_large_module_does_not_name_its_init() {
    let prior = run(SMALL_MODULE, None, &ModuleProvider::new(setup_or_start))
        .code
        .expect("shipped");
    let out = run_with_prior_modules(
        BIG_NEW_MODULE,
        &prior,
        &ModuleProvider::new(|entry| entry.contains("brand-new").then_some("brand-new-thing")),
        &prior_inits_of(&prior),
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(
        wrapper_after(&code, "brand-newer"),
        "initBrandNewThing",
        "one statement of four kept a prior name: that is one look-alike, not the module\n{code}\n{report:?}"
    );
    assert!(report.identity.by_statement_names.is_empty(), "{report:?}");
}

/// Three modules and two barrels that each start two of them. The two
/// barrels are one statement of one shape; only what they start tells
/// them apart.
const TWO_BARRELS: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
var v1;\n\
var Ga = W(() => {\n  v1 = a1(1);\n});\n\
function b1(x) {\n  return x * 2 + \"picker-open\";\n}\n\
var v2;\n\
var Gb = W(() => {\n  v2 = [b1(2)];\n});\n\
function c1(x) {\n  return [x, \"store-open\"];\n}\n\
var v3;\n\
var Gc = W(() => {\n  v3 = { c: c1(3) };\n});\n\
var Gx = W(() => {\n  Ga();\n  Gb();\n});\n\
var Gy = W(() => {\n  Gb();\n  Gc();\n});\n";

#[test]
fn a_barrel_keeps_its_init_name_by_the_modules_it_starts() {
    let barrel = |entry: &str| {
        setup_purpose(entry).or_else(|| {
            let first = entry.contains("initModalState").then_some("dialog-loader");
            first.or(entry.contains("initStoreState").then_some("store-loader"))
        })
    };
    let prior = run(TWO_BARRELS, None, &ModuleProvider::new(barrel))
        .code
        .expect("shipped");
    let x = wrapper_after(
        &prior[prior.find("store-open").expect("store")..],
        "});\nvar ",
    );
    assert!(prior.contains("var initModalState = __esm("), "{prior}");
    let out = run_with_prior_modules(
        TWO_BARRELS,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &prior_inits_of(&prior),
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(report.identity.by_loads.len(), 2, "{report:?}\n{code}");
    assert_eq!(report.asked + report.barrels, 0, "{report:?}");
    assert!(!code.contains("OtherName"), "{code}");
    assert!(code.contains(&format!("var {x} = __esm(")), "{x}\n{code}");
}

/// A lead module, two modules that are each an empty object, an empty list,
/// a list and an empty setup body, and a module whose three functions start them. `picker` and
/// `store` are the lists' own texts.
fn export_tables(picker: &str, store: &str) -> String {
    format!(
        "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function z1() {{\n  return \"lead-in\";\n}}\n\
var Gy = W(() => {{\n  z1();\n}});\n\
var p1 = {{}};\nvar p0 = [];\nvar p2 = [{picker}];\nvar Gp = W(() => {{}});\n\
var q1 = {{}};\nvar q0 = [];\nvar q2 = [{store}];\nvar Gq = W(() => {{}});\n\
function go1() {{\n  Gp();\n  return \"start-all\";\n}}\n\
function go2(x) {{\n  Gp();\n  Gq();\n  return x ? 1 : 2;\n}}\n\
function go3(x) {{\n  Gq();\n  return [x, x];\n}}\n\
var Gz = W(() => {{\n  go1();\n  go2(1);\n  go3(2);\n}});\n"
    )
}

#[test]
fn a_changed_look_alike_module_keeps_its_init_name_by_its_callers() {
    let prior = run(
        &export_tables("\"picker-open\"", "\"store-open\""),
        None,
        &ModuleProvider::new(setup_or_start),
    )
    .code
    .expect("shipped");
    let before = wrappers_of(&prior);
    assert_eq!(
        &before[1..3],
        ["initPickerState", "initStoreState"],
        "{prior}"
    );
    // Both lists changed: each module shares two statements of four with
    // BOTH prior modules, so its statements name neither.
    let out = run_with_prior_modules(
        &export_tables("\"picker-shut\", 2", "\"store-shut\", 3, 4"),
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &prior_inits_of(&prior),
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(wrappers_of(&code), before, "{report:?}\n{code}");
    assert_eq!(report.identity.by_callers.len(), 2, "{report:?}");
    assert_eq!(report.init_names.after_module_step.same_callers, 2);
    assert!(report.init_names.after_module_step.name_only.is_empty());
}

#[test]
fn callers_that_agree_outweigh_a_record_that_names_the_content_otherwise() {
    let bundle = export_tables("\"picker-open\"", "\"store-open\"");
    let prior = run(&bundle, None, &ModuleProvider::new(setup_or_start))
        .code
        .expect("shipped");
    let before = wrappers_of(&prior);
    // The record says the picker module's statements closed with
    // `initStoreState` and the store module's with `initPickerState`. Two
    // unchanged functions start each wrapper under the name the text has.
    let carry = traded(prior_inits_of(&prior), "initPickerState", "initStoreState");
    let out = run_with_prior_modules(
        &bundle,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &carry,
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(wrappers_of(&code), before, "{report:?}\n{code}");
    assert_eq!(report.identity.by_callers.len(), 2, "{report:?}");
}

#[test]
fn callers_do_not_hand_a_departed_modules_name_to_a_module_of_other_statements() {
    let prior = run(
        &export_tables("\"picker-open\"", "\"store-open\""),
        None,
        &ModuleProvider::new(setup_or_start),
    )
    .code
    .expect("shipped");
    // The picker module is gone; the module the same functions now start
    // is two functions and a setup body with code.
    let fresh = export_tables("\"picker-open\"", "\"store-open\"").replace(
        "var p1 = {};\nvar p0 = [];\nvar p2 = [\"picker-open\"];\nvar Gp = W(() => {});\n",
        "function p1(x) {\n  return { x, kind: \"brand-new\" };\n}\n\
function p2(x) {\n  return p1(x).kind.length > 3;\n}\nvar Gp = W(() => {\n  p2(p1);\n});\n",
    );
    assert!(fresh.contains("brand-new"));
    let out = run_with_prior_modules(
        &fresh,
        &prior,
        &ModuleProvider::new(setup_or_start),
        &prior_inits_of(&prior),
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(
        wrapper_after(&code, "brand-new"),
        "initBrandNewThing",
        "{report:?}\n{code}"
    );
    assert!(!code.contains("initPickerState"), "{code}");
}

/// A modal module, three barrels that each start it and nothing else,
/// and a picker module. The three barrels are one statement of one shape
/// and start the same module: only their place tells them apart.
const LOOK_ALIKE_BARRELS: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
var v1;\n\
var Ga = W(() => {\n  v1 = a1(1);\n});\n\
var Gp = W(() => {\n  Ga();\n});\n\
var Gq = W(() => {\n  Ga();\n});\n\
var Gr = W(() => {\n  Ga();\n});\n\
function b1(x) {\n  return x * 2 + \"picker-open\";\n}\n\
var v2;\n\
var Gb = W(() => {\n  v2 = [b1(2)];\n});\n";

/// Every wrapper of `code`, in order.
fn wrappers_of(code: &str) -> Vec<String> {
    code.lines()
        .filter_map(|l| l.strip_prefix("var ")?.split_once(" = __esm("))
        .map(|(name, _)| name.to_string())
        .collect()
}

/// Names a barrel by the one module it starts and how many barrels the
/// model was asked about before it.
fn numbered_barrels(entry: &str) -> Option<&'static str> {
    setup_purpose(entry).or_else(|| {
        let names = ["modal-entry", "modal-facade", "modal-gateway"];
        names.iter().copied().find(|n| !entry.contains(n))
    })
}

#[test]
fn look_alike_barrels_keep_their_init_names_by_their_place() {
    let prior = run(
        LOOK_ALIKE_BARRELS,
        None,
        &ModuleProvider::new(numbered_barrels),
    )
    .code
    .expect("shipped");
    let before = wrappers_of(&prior);
    assert_eq!(before.len(), 5, "{prior}");
    let distinct: std::collections::BTreeSet<&String> = before.iter().collect();
    assert_eq!(distinct.len(), 5, "{prior}");
    let out = run_with_prior_modules(
        LOOK_ALIKE_BARRELS,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &prior_inits_of(&prior),
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(wrappers_of(&code), before, "{report:?}\n{code}");
    assert_eq!(report.identity.by_place.len(), 3, "{report:?}");
    assert_eq!(report.asked + report.barrels, 0, "{report:?}");
    let names = &report.init_names.after_module_step;
    assert!(names.name_only.is_empty(), "{names:?}");
    assert_eq!(names.same_place, 3, "{names:?}");
}

/// A modal module, two modules that are each a bare variable and an empty
/// setup body, and a picker module.
const LOOK_ALIKE_MODULES: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
var v1;\n\
var Ga = W(() => {\n  v1 = a1(1);\n});\n\
var p1;\n\
var Gp = W(() => {});\n\
var q1;\n\
var Gq = W(() => {});\n\
function b1(x) {\n  return x * 2 + \"picker-open\";\n}\n\
var v2;\n\
var Gb = W(() => {\n  v2 = [b1(2)];\n});\n";

#[test]
fn look_alike_modules_that_start_nothing_keep_their_init_names_by_their_place() {
    let first = |entry: &str| setup_purpose(entry).or(Some("empty-slot"));
    let prior = run(LOOK_ALIKE_MODULES, None, &ModuleProvider::new(first))
        .code
        .expect("shipped");
    let before = wrappers_of(&prior);
    let distinct: std::collections::BTreeSet<&String> = before.iter().collect();
    assert_eq!(distinct.len(), 4, "{prior}");
    let out = run_with_prior_modules(
        LOOK_ALIKE_MODULES,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &prior_inits_of(&prior),
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(wrappers_of(&code), before, "{report:?}\n{code}");
    assert_eq!(report.identity.by_place.len(), 2, "{report:?}");
    assert_eq!(report.asked + report.barrels, 0, "{report:?}");
}

/// [`LOOK_ALIKE_BARRELS`] with the middle barrel gone.
const LOOK_ALIKE_BARRELS_ONE_GONE: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
var v1;\n\
var Ga = W(() => {\n  v1 = a1(1);\n});\n\
var Gp = W(() => {\n  Ga();\n});\n\
var Gr = W(() => {\n  Ga();\n});\n\
function b1(x) {\n  return x * 2 + \"picker-open\";\n}\n\
var v2;\n\
var Gb = W(() => {\n  v2 = [b1(2)];\n});\n";

#[test]
fn a_stretch_of_look_alikes_that_lost_a_module_carries_no_name_by_place() {
    let prior = run(
        LOOK_ALIKE_BARRELS,
        None,
        &ModuleProvider::new(numbered_barrels),
    )
    .code
    .expect("shipped");
    let out = run_with_prior_modules(
        LOOK_ALIKE_BARRELS_ONE_GONE,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &prior_inits_of(&prior),
    );
    let report = out.module_names;
    assert!(report.identity.by_place.is_empty(), "{report:?}");
    assert_eq!(
        report.barrels, 2,
        "which two stayed is not known: {report:?}"
    );
    assert!(report.init_names.after_identity.name_only.is_empty());
}

/// [`LOOK_ALIKE_BARRELS`] with the middle barrel starting the picker
/// module (moved in front of the barrels so that it can be started).
const MIDDLE_BARREL_STARTS_ANOTHER: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function b1(x) {\n  return x * 2 + \"picker-open\";\n}\n\
var v2;\n\
var Gb = W(() => {\n  v2 = [b1(2)];\n});\n\
function a1(x) {\n  return x + \"modal-open\";\n}\n\
var v1;\n\
var Ga = W(() => {\n  v1 = a1(1);\n});\n\
var Gp = W(() => {\n  Ga();\n});\n\
var Gq = W(() => {\n  Gb();\n});\n\
var Gr = W(() => {\n  Ga();\n});\n\
function c1(x) {\n  return [x, \"store-open\"];\n}\n\
var v3;\n\
var Gc = W(() => {\n  v3 = { c: c1(3) };\n});\n";

#[test]
fn a_module_at_the_same_place_that_starts_another_module_is_not_the_prior_one() {
    let all_modal =
        MIDDLE_BARREL_STARTS_ANOTHER.replace("Gb();\n});\nvar Gr", "Ga();\n});\nvar Gr");
    assert_ne!(all_modal, MIDDLE_BARREL_STARTS_ANOTHER);
    let prior = run(&all_modal, None, &ModuleProvider::new(numbered_barrels))
        .code
        .expect("shipped");
    let before = wrappers_of(&prior);
    let out = run_with_prior_modules(
        MIDDLE_BARREL_STARTS_ANOTHER,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &prior_inits_of(&prior),
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    let after = wrappers_of(&code);
    assert_eq!(report.identity.by_place.len(), 2, "{report:?}\n{code}");
    assert_eq!((&after[2], &after[4]), (&before[2], &before[4]), "{code}");
    assert_ne!(after[3], before[3], "{code}");
    assert!(!after.contains(&before[3]), "{code}");
}

#[test]
fn an_init_that_is_the_priors_statement_takes_that_statements_name() {
    // The prior TEXT is the edited-setup build, so the transfer cannot
    // pair the color module's setup body; the ledger says the prior held
    // this very init statement, in a module whose other statements are
    // all different.
    let prior = run(EDITED_SETUP_BUNDLE, None, &ModuleProvider::new(by_purpose))
        .code
        .expect("shipped");
    let ledger_of = run(TWO_MODULES, None, &ModuleProvider::new(by_purpose))
        .code
        .expect("shipped");
    let mut carry = prior_inits_of(&ledger_of);
    let body = era_body(TWO_MODULES);
    let hashes = crate::naming::module_names::init_identity::body_hashes(&body);
    let init_hash = hashes[4].clone();
    let color = (carry.inits.iter_mut())
        .find(|m| m.init_name == "initColorUtils")
        .expect("the color module");
    color.hashes = vec![
        init_hash,
        "x1".into(),
        "x2".into(),
        "x3".into(),
        "x4".into(),
    ];
    color.hashes.sort();
    color.code = color.hashes.clone();
    carry.declared.clear();
    let out = run_with_prior_modules(
        TWO_MODULES,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &carry,
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(
        wrapper_after(&code, "spinner-frames"),
        "initColorUtils",
        "{code}\n{report:?}"
    );
    assert_eq!(
        report.identity.by_init_hash,
        vec![("Gq".to_string(), "initColorUtils".to_string())],
        "{report:?}"
    );
}

#[test]
fn an_edited_setup_body_is_still_its_modules_init() {
    let prior = run(TWO_MODULES, None, &ModuleProvider::new(by_purpose))
        .code
        .expect("shipped");
    let out = run_with_prior_modules(
        EDITED_SETUP_BUNDLE,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &prior_inits_of(&prior),
    );
    let names = &out.module_names.init_names;
    assert!(names.refused.is_empty(), "{names:?}");
    assert!(names.after_module_step.name_only.is_empty(), "{names:?}");
    assert_eq!(
        names.after_module_step.unique_hash + names.after_module_step.module_agrees(),
        2,
        "both modules wear their prior init names with evidence: {names:?}"
    );
    let code = out.code.as_deref().expect("shipped");
    assert_eq!(wrapper_after(code, "spinner-frames"), "initColorUtils");
}

// ---- neighbour runs: part of a module moves ----------------------------------

use crate::naming::module_names::ClaimedRun;

/// One module that mixes a library with app code: the helper (0), five
/// library functions (1..=5), an app function (6), the module's init (7);
/// then a module that is all library (8, 9).
const MIXED_BUNDLE: &str = "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function l1(x) {\n  return x + \"lib-one\";\n}\n\
function l2(x) {\n  return l1(x) + \"lib-two\";\n}\n\
function l3(x) {\n  return l2(x) + \"lib-three\";\n}\n\
function l4(x) {\n  return l3(x) + \"lib-four\";\n}\n\
function l5(x) {\n  return l4(x) + \"lib-five\";\n}\n\
function app(x) {\n  return l5(x) + \"the-app\";\n}\n\
var mApp = W(() => {\n  app(1);\n});\n\
function o1(x) {\n  return x + \"other-one\";\n}\n\
var mOther = W(() => {\n  o1(2);\n});\n";

fn run_of(package: &str, statements: &[usize]) -> ClaimedRun {
    ClaimedRun {
        package: package.to_string(),
        statements: statements.to_vec(),
        raw_spans: Vec::new(),
    }
}

fn era_layout_with_runs(
    source: &str,
    regions: &[ClaimedRegion],
    runs: &[ClaimedRun],
) -> LibraryLayout {
    let body = era_body(source);
    plan_library_modules(
        &ModuleSource {
            body: &body,
            text: source,
            grammar: crate::toolchain::ModuleWrapperGrammar::BunAndEsbuild,
        },
        regions,
        runs,
        &Default::default(),
    )
}

fn run_paths(layout: &LibraryLayout) -> Vec<String> {
    let mut paths: Vec<String> = layout
        .moved_statements
        .iter()
        .map(|(_, path)| path.clone())
        .collect();
    paths.dedup();
    paths
}

#[test]
fn a_run_inside_a_mixed_module_moves_its_statements_and_nothing_else() {
    let layout = era_layout_with_runs(MIXED_BUNDLE, &[], &[run_of("zod", &[1, 2, 3, 4, 5])]);
    assert!(layout.moved.is_empty(), "no whole module moves");
    let statements: Vec<usize> = layout.moved_statements.iter().map(|(s, _)| *s).collect();
    assert_eq!(statements, vec![1, 2, 3, 4, 5]);
    let paths = run_paths(&layout);
    assert_eq!(paths.len(), 1, "one run, one file: {paths:?}");
    assert!(
        paths[0].starts_with("vendor/zod/module-") && paths[0].ends_with(".js"),
        "{paths:?}"
    );
    assert!(crate::place::library_layout::is_synthetic_vendor_path(
        &paths[0]
    ));
}

#[test]
fn a_run_s_file_is_named_by_its_own_content() {
    let first = era_layout_with_runs(MIXED_BUNDLE, &[], &[run_of("zod", &[1, 2, 3, 4, 5])]);
    // The same statements with other code before them: the same name.
    let shifted = format!("function early(x) {{\n  return x + \"early\";\n}}\n{MIXED_BUNDLE}");
    let second = era_layout_with_runs(&shifted, &[], &[run_of("zod", &[2, 3, 4, 5, 6])]);
    assert_eq!(run_paths(&first), run_paths(&second));
    // Other statements: another name.
    let other = era_layout_with_runs(MIXED_BUNDLE, &[], &[run_of("zod", &[1, 2, 3, 4])]);
    assert_ne!(run_paths(&first), run_paths(&other));
}

#[test]
fn two_runs_of_two_packages_land_in_their_own_folders() {
    let layout = era_layout_with_runs(
        MIXED_BUNDLE,
        &[],
        &[run_of("zod", &[1, 2, 3]), run_of("jose", &[4, 5])],
    );
    let paths = run_paths(&layout);
    assert_eq!(paths.len(), 2, "{paths:?}");
    assert!(paths[0].starts_with("vendor/zod/") && paths[1].starts_with("vendor/jose/"));
}

#[test]
fn a_run_inside_a_module_that_moves_whole_is_left_to_the_module() {
    // The second module (statements 8 and 9) is wholly claimed and moves;
    // a run over its function adds nothing.
    let layout = era_layout_with_runs(
        MIXED_BUNDLE,
        &[claimed_all(&[8, 9], "ms")],
        &[run_of("ms", &[8]), run_of("zod", &[1, 2, 3, 4, 5])],
    );
    assert_eq!(layout.moved.len(), 1, "{:?}", layout.moved);
    let statements: Vec<usize> = layout.moved_statements.iter().map(|(s, _)| *s).collect();
    assert_eq!(statements, vec![1, 2, 3, 4, 5]);
}

#[test]
fn a_run_never_takes_a_module_s_init() {
    // Statement 7 is the mixed module's init: the module's other
    // statements may leave, the init stays with the module's file.
    let layout = era_layout_with_runs(MIXED_BUNDLE, &[], &[run_of("zod", &[5, 6, 7])]);
    let statements: Vec<usize> = layout.moved_statements.iter().map(|(s, _)| *s).collect();
    assert_eq!(statements, vec![5, 6]);
}

#[test]
fn runs_move_nothing_when_the_markers_do_not_describe_the_bundle() {
    let plain =
        "function l1(x) {\n  return x + \"lib-one\";\n}\nfunction l2(x) {\n  return l1(x);\n}\n";
    let layout = era_layout_with_runs(plain, &[], &[run_of("zod", &[0, 1])]);
    assert!(layout.moved_statements.is_empty());
}

#[test]
fn a_run_on_the_bridge_reaches_the_layout_by_its_raw_statements() {
    // The naming stage is handed the run by raw spans, on the bridge: the
    // five library functions of the mixed module move, the app's function
    // and every module's init stay.
    let (fresh, mut bridge, origins) = bridged(MIXED_BUNDLE, &[]);
    let raw = raw_statements(MIXED_BUNDLE);
    bridge.runs = vec![ClaimedRun {
        package: "zod".to_string(),
        statements: Vec::new(),
        raw_spans: raw[1..=5].to_vec(),
    }];
    let provider = ModuleProvider::new(by_purpose);
    let out = run_bridged(&fresh, &provider, &[], &bridge, &origins);
    assert!(out.library_layout.moved.is_empty());
    let statements: Vec<usize> = out
        .library_layout
        .moved_statements
        .iter()
        .map(|(s, _)| *s)
        .collect();
    assert_eq!(statements, vec![1, 2, 3, 4, 5]);
    assert!(
        out.library_layout
            .moved_statements
            .iter()
            .all(|(_, path)| path.starts_with("vendor/zod/module-")),
        "{:?}",
        out.library_layout.moved_statements
    );
    assert_eq!(out.library_layout.runs.len(), 1);
    assert_eq!(out.library_layout.runs[0].statements, vec![1, 2, 3, 4, 5]);
}

/// A modal module and two modules that are each a namespace, its export
/// table and a setup body that starts the modal module. `first` and
/// `second` are the tables' own texts, in bundle order.
fn two_tables(first: &str, second: &str) -> String {
    format!(
        "var W = (fn, res) => () => (fn && (res = fn(fn = 0)), res);\n\
function ex(target, all) {{\n  for (var key in all) target[key] = all[key];\n}}\n\
function a1(x) {{\n  return x + \"modal-open\";\n}}\n\
var v1;\n\
var Ga = W(() => {{\n  v1 = a1(1);\n}});\n\
var n1 = {{}};\nex(n1, {{\n{first}\n}});\nvar Gx = W(() => {{\n  Ga();\n}});\n\
var n2 = {{}};\nex(n2, {{\n{second}\n}});\nvar Gy = W(() => {{\n  Ga();\n}});\n"
    )
}

const SHOW_TABLE: &str = "  showModal: () => a1,\n  modalState: () => v1";
const HIDE_TABLE: &str = "  hideModal: () => a1,\n  modalDepth: () => v1";

fn table_purpose(entry: &str) -> Option<&'static str> {
    let table = [("showModal", "modal-show"), ("hideModal", "modal-hide")];
    let named = table.iter().find(|(key, _)| entry.contains(key));
    named
        .map(|(_, name)| *name)
        .or_else(|| setup_purpose(entry))
}

/// The namespace and the wrapper of the module whose table has `key`.
fn table_owner(code: &str, key: &str) -> (String, String) {
    let at = code.find(&format!("  {key}: () =>")).expect("the key");
    let head = code[..at].rfind(", {\n").expect("a table's first line");
    let open = code[..head].rfind('(').expect("the registrar's call");
    (
        code[open + 1..head].to_string(),
        wrapper_after(&code[at..], "});\n"),
    )
}

#[test]
fn a_module_keeps_its_namespace_and_init_names_by_its_export_table() {
    let prior = run(
        &two_tables(SHOW_TABLE, HIDE_TABLE),
        None,
        &ModuleProvider::new(table_purpose),
    )
    .code
    .expect("shipped");
    let (show, hide) = (
        table_owner(&prior, "showModal"),
        table_owner(&prior, "hideModal"),
    );
    assert_eq!(show.1, "initModalShow", "{prior}");
    assert_eq!(hide.1, "initModalHide", "{prior}");
    // Both tables gained an entry and the two modules changed places:
    // each shares two statements of three with both prior modules, starts
    // the same module and stands where the other stood.
    let fresh = two_tables(
        &format!("{HIDE_TABLE},\n  hideAll: () => Ga"),
        &format!("{SHOW_TABLE},\n  showAll: () => Ga"),
    );
    let out = run_with_prior_modules(
        &fresh,
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &prior_inits_of(&prior),
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(table_owner(&code, "showModal"), show, "{report:?}\n{code}");
    assert_eq!(table_owner(&code, "hideModal"), hide, "{report:?}\n{code}");
    assert_eq!(report.identity.by_exports.len(), 4, "{report:?}");
    assert_eq!(report.asked + report.barrels, 0, "{report:?}");
}

#[test]
fn two_modules_with_one_export_table_keep_what_the_other_rules_gave() {
    let prior = run(
        &two_tables(SHOW_TABLE, SHOW_TABLE),
        None,
        &ModuleProvider::new(numbered_barrels),
    )
    .code
    .expect("shipped");
    let out = run_with_prior_modules(
        &two_tables(SHOW_TABLE, SHOW_TABLE),
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &prior_inits_of(&prior),
    );
    let report = out.module_names.clone();
    assert!(report.identity.by_exports.is_empty(), "{report:?}");
}

/// [`two_tables`] with a statement of no module before the first of the
/// two table modules: the recorded module counts it to whichever stands
/// there.
fn two_tables_after_a_loose_statement(first: &str, second: &str) -> String {
    let loose = "var k1 = \"loose-constant\";\nvar k2 = [k1, \"loose-list\"];\nvar n1 = {};";
    two_tables(first, second).replacen("var n1 = {};", loose, 1)
}

#[test]
fn a_wrapper_follows_its_table_past_statements_recorded_with_another_module() {
    let prior = run(
        &two_tables_after_a_loose_statement(SHOW_TABLE, HIDE_TABLE),
        None,
        &ModuleProvider::new(table_purpose),
    )
    .code
    .expect("shipped");
    let (show, hide) = (
        table_owner(&prior, "showModal"),
        table_owner(&prior, "hideModal"),
    );
    assert_ne!(show.1, hide.1, "{prior}");
    // The two table modules changed places; the loose statements did
    // not, so the hide module is now recorded with them and shares more
    // statements with the prior show module than with its prior self.
    let out = run_with_prior_modules(
        &two_tables_after_a_loose_statement(HIDE_TABLE, SHOW_TABLE),
        &prior,
        &ModuleProvider::new(|_| Some("other-name")),
        &prior_inits_of(&prior),
    );
    let report = out.module_names.clone();
    let code = out.code.expect("shipped");
    assert_eq!(table_owner(&code, "showModal"), show, "{report:?}\n{code}");
    assert_eq!(table_owner(&code, "hideModal"), hide, "{report:?}\n{code}");
}
