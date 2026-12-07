use humanify_ag_io::diff::compute_normal_diff as gnu_diff;
use humanify_ag_testkit::fake::{ShuffledFake, names};
use std::collections::BTreeSet;

use super::{VendorBody, join_bodies, name_vendor_bodies, split_bodies};

/// Names every asked identifier `<prefix><Id>`; the fake records what
/// it was asked.
fn namer(prefix: &'static str) -> ShuffledFake {
    ShuffledFake::answering(1, move |c| {
        names(c, |i| {
            let mut cap = i.trim_start_matches('$').to_string();
            cap[..1].make_ascii_uppercase();
            format!("{prefix}{cap}")
        })
    })
}

/// Every identifier `fake` was asked, in answer order.
fn asked(fake: &ShuffledFake) -> Vec<String> {
    fake.calls()
        .into_iter()
        .flat_map(|c| c.request.identifiers)
        .collect()
}

fn config() -> crate::naming::driver::NamingConfig {
    crate::naming::driver::NamingConfig {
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
        emit_rename_ledger: false,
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
        prompt_window: crate::naming::waves::processor::DEFAULT_PROMPT_WINDOW,
        module_naming: None,
    }
}

fn log() -> crate::artifact_dump::DispatchLog {
    crate::artifact_dump::DispatchLog::off(config().params)
}

fn body(path: &str, text: &str, restored: &[&str]) -> VendorBody {
    VendorBody {
        path: path.into(),
        text: text.into(),
        restored: restored
            .iter()
            .map(|s| s.to_string())
            .collect::<BTreeSet<_>>(),
    }
}

const SEMVER_LIKE: &str = "function(e,t){var r=require(\"./x.js\"),n=(i,o)=>{if(i instanceof r.f)return i;return new r.f(i,o)};t.exports=n}";

#[test]
fn the_joined_text_splits_back_into_its_bodies() {
    let bodies = ["function(e,t){t.exports=1}", "(e,t)=>{t.exports=e}"];
    let joined = join_bodies(bodies);
    assert_eq!(split_bodies(&joined, 2).expect("split"), bodies);
    assert!(
        split_bodies(&joined, 3).is_err(),
        "a count mismatch is refused"
    );
}

#[test]
fn an_unrestored_factory_bodys_identifiers_are_asked_of_the_model() {
    let namer = namer("asked");
    let out = name_vendor_bodies(
        &[body("vendor/semver/functions/coerce.js", SEMVER_LIKE, &[])],
        None,
        &config(),
        &namer,
        &gnu_diff,
        &mut log(),
    )
    .expect("runs")
    .expect("named");
    let asked = asked(&namer);
    for id in ["r", "n", "i", "o"] {
        assert!(asked.iter().any(|a| a == id), "{id} asked: {asked:?}");
    }
    let text = &out.texts[0];
    assert!(text.contains("askedN"), "{text}");
    assert!(
        text.contains("require(\"./x.js\")"),
        "free identifiers stay: {text}"
    );
    assert!(text.trim_start().starts_with("function"), "{text}");
}

#[test]
fn a_restored_name_is_held_not_asked() {
    let namer = namer("asked");
    let text = "function(e,t){var parseVersion=function(i){return i.split(\".\")},r=parseVersion(e);t.exports=r}";
    let out = name_vendor_bodies(
        &[body("vendor/a/b.js", text, &["parseVersion"])],
        None,
        &config(),
        &namer,
        &gnu_diff,
        &mut log(),
    )
    .expect("runs")
    .expect("named");
    let asked = asked(&namer);
    assert!(!asked.iter().any(|a| a == "parseVersion"), "{asked:?}");
    assert!(asked.iter().any(|a| a == "r"), "{asked:?}");
    assert!(out.texts[0].contains("parseVersion"), "{}", out.texts[0]);
}

#[test]
fn an_unchanged_body_carries_its_names_from_the_prior() {
    let first = name_vendor_bodies(
        &[body("vendor/semver/functions/coerce.js", SEMVER_LIKE, &[])],
        None,
        &config(),
        &namer("prior"),
        &gnu_diff,
        &mut log(),
    )
    .expect("runs")
    .expect("named");
    // The next release: the same body under different minifier letters.
    let next = SEMVER_LIKE
        .replace("(e,t)", "(a,b)")
        .replace("t.exports", "b.exports")
        .replace("var r=", "var s=")
        .replace("r.f", "s.f")
        .replace(",n=", ",u=")
        .replace("=n}", "=u}");
    let namer = namer("fresh");
    let out = name_vendor_bodies(
        &[body("vendor/semver/functions/coerce.js", &next, &[])],
        Some(&first.joined),
        &config(),
        &namer,
        &gnu_diff,
        &mut log(),
    )
    .expect("runs")
    .expect("named");
    assert!(out.prior_used);
    assert!(asked(&namer).is_empty(), "asked {:?}", asked(&namer));
    assert_eq!(out.texts[0], first.texts[0]);
}

#[test]
fn bodies_are_joined_in_path_order_and_returned_in_input_order() {
    let out = name_vendor_bodies(
        &[
            body("vendor/z/z.js", "function(e,t){var r=1;t.exports=r}", &[]),
            body("vendor/a/a.js", "function(e,t){var q=2;t.exports=q}", &[]),
        ],
        None,
        &config(),
        &namer("asked"),
        &gnu_diff,
        &mut log(),
    )
    .expect("runs")
    .expect("named");
    assert!(out.texts[0].contains("askedR"), "{}", out.texts[0]);
    assert!(out.texts[1].contains("askedQ"), "{}", out.texts[1]);
    let a = out.joined.find("askedQ").expect("a");
    let z = out.joined.find("askedR").expect("z");
    assert!(a < z, "path order: {}", out.joined);
}

#[test]
fn a_body_with_lone_surrogates_is_named_and_carries_like_any_other() {
    // Every literal form a lone surrogate reaches the ESTree JSON through:
    // a string, a template (cooked text), a regex class and a tagged
    // template, beside a well-formed pair.
    let surrogate = "function(e,t){var r=\"\\uD800-\\uDFFF\",n=`\\uDC00`,i=/[\\uD800-\\uDBFF](?![\\uDC00-\\uDFFF])/,o=\"\\uD83D\\uDE00\",a=String.raw`\\uD800`;t.exports=[r,n,i,o,a]}";
    let bodies = [
        body("vendor/semver/functions/coerce.js", SEMVER_LIKE, &[]),
        body("vendor/xml/chars.js", surrogate, &[]),
    ];
    let first = name_vendor_bodies(
        &bodies,
        None,
        &config(),
        &namer("prior"),
        &gnu_diff,
        &mut log(),
    )
    .expect("runs")
    .expect("named");
    assert!(first.skipped.is_empty(), "{:?}", first.skipped);
    assert!(first.outcome.output_valid);
    let named = &first.texts[1];
    assert!(
        named.contains("var priorR = \"\\uD800-\\uDFFF\""),
        "{named}"
    );
    assert!(named.contains("priorN = `\\uDC00`"), "{named}");
    assert!(
        named.contains("/[\\uD800-\\uDBFF](?![\\uDC00-\\uDFFF])/"),
        "{named}"
    );
    assert!(named.contains("String.raw`\\uD800`"), "{named}");
    let namer = namer("fresh");
    let out = name_vendor_bodies(
        &bodies,
        Some(&first.joined),
        &config(),
        &namer,
        &gnu_diff,
        &mut log(),
    )
    .expect("runs")
    .expect("named");
    assert!(out.prior_used, "the prior is read");
    assert!(asked(&namer).is_empty(), "asked {:?}", asked(&namer));
    assert_eq!(out.texts, first.texts);
}

#[test]
fn a_body_with_a_line_too_long_for_a_prompt_is_formatted_and_named_from_a_cut_line() {
    use crate::naming::code_window::MAX_PROMPT_LINE_CHARS;
    let long = format!(
        "function(e,t){{var r=\"{}\";t.exports=r}}",
        "x".repeat(MAX_PROMPT_LINE_CHARS + 1)
    );
    let namer = namer("asked");
    let out = name_vendor_bodies(
        &[
            body("vendor/hl/lang.js", &long, &[]),
            body("vendor/a/a.js", "function(e,t){var q=2;t.exports=q}", &[]),
        ],
        None,
        &config(),
        &namer,
        &gnu_diff,
        &mut log(),
    )
    .expect("runs")
    .expect("named");
    assert!(out.skipped.is_empty(), "{:?}", out.skipped);
    assert!(
        out.texts[0].starts_with("function (askedE, askedT) {\n  var askedR = \"xxx"),
        "{}",
        &out.texts[0][..80]
    );
    assert!(
        out.texts[0].contains(&"x".repeat(MAX_PROMPT_LINE_CHARS + 1)),
        "the code keeps the whole line"
    );
    assert!(out.texts[1].contains("askedQ"), "{}", out.texts[1]);
    let calls = namer.calls();
    let about_r: Vec<_> = calls
        .iter()
        .filter(|c| c.request.identifiers.iter().any(|i| i == "r"))
        .collect();
    assert!(!about_r.is_empty(), "r is asked");
    for call in &calls {
        let longest = call
            .user_prompt
            .lines()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0);
        assert!(
            longest <= MAX_PROMPT_LINE_CHARS,
            "a prompt line of {longest} characters"
        );
    }
    assert!(
        about_r[0].user_prompt.contains("var r = \"xxx"),
        "the declaration is shown"
    );
    assert!(about_r[0].user_prompt.contains("characters omitted"));
}
