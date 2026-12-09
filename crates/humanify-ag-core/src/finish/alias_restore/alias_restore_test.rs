//! The import alias a file's previous copy used comes back when the
//! file's final text has room for it.

use super::restore_aliases_in_file;
use crate::rename::eligibility::{Eligibility, NeverRename};
use crate::rename::name_profile::NameProfile;

fn file(alias: &str, rest: &str) -> String {
    format!(
        "const {alias} = require(\"./plugin-cache.js\");\n\
         function load(key) {{\n  return (0, {alias}.read)(key);\n}}\n{rest}"
    )
}

fn run_with(text: &str, prior: &str, make_way: Option<usize>) -> Option<super::Restored> {
    let eligible = Eligibility::new(NeverRename::default());
    let rules = (&eligible, NameProfile::Bun);
    restore_aliases_in_file("src/a.js", text, prior, rules, make_way)
}

/// The file's text when its statements under the require line are the
/// ledger's two.
fn run(text: &str, prior: &str) -> Option<String> {
    run_with(text, prior, Some(2)).map(|restored| restored.text)
}

#[test]
fn the_previous_alias_comes_back_beside_a_local_that_cannot_see_the_module() {
    let local = "function size(pluginCache) {\n  return pluginCache.length;\n}\n";
    let out = run(&file("srcPluginCache", local), &file("pluginCache", ""));
    assert_eq!(out, Some(file("pluginCache", local)));
}

#[test]
fn a_local_that_can_see_the_module_makes_way_for_the_alias() {
    let local = |alias: &str, name: &str| {
        format!("function size({name}) {{\n  return (0, {alias}.read)({name});\n}}\n")
    };
    let out = run(
        &file("srcPluginCache", &local("srcPluginCache", "pluginCache")),
        &file("pluginCache", ""),
    );
    let want = file("pluginCache", &local("pluginCache", "pluginCacheVal"));
    assert_eq!(out, Some(want));
}

#[test]
fn a_binding_that_made_way_is_a_rename_located_in_its_statement() {
    let local =
        "function size(pluginCache) {\n  return (0, srcPluginCache.read)(pluginCache);\n}\n";
    let text = file("srcPluginCache", local);
    let restored = run_with(&text, &file("pluginCache", ""), Some(2)).expect("restored");
    let made: Vec<_> = restored.made_way.iter().collect();
    assert_eq!(made.len(), 1);
    let names = (made[0].from_name.as_str(), made[0].to_name.as_str());
    assert_eq!(names, ("pluginCache", "pluginCacheVal"));
    assert_eq!((made[0].locator, made[0].top_level), (Some((1, 0)), false));
    // With no binding allowed to make way, the alias stays.
    assert_eq!(run_with(&text, &file("pluginCache", ""), None), None);
}

#[test]
fn a_new_top_level_binding_of_that_name_makes_way_for_the_alias() {
    let top = |name: &str| {
        format!("var {name} = new Map();\nfunction has(k) {{\n  return {name}.has(k);\n}}\n")
    };
    let out = run(
        &file("srcPluginCache", &top("pluginCache")),
        &file("pluginCache", ""),
    );
    assert_eq!(out, Some(file("pluginCache", &top("pluginCacheVal"))));
}

#[test]
fn an_exported_binding_of_that_name_keeps_the_alias_away() {
    let top = "var pluginCache = new Map();\n\
        Object.defineProperty(module.exports, \"pluginCache\", { get: () => pluginCache, enumerable: true, configurable: true });\n";
    assert_eq!(
        run(&file("srcPluginCache", top), &file("pluginCache", "")),
        None
    );
}

#[test]
fn an_alias_the_previous_copy_also_used_is_left_alone() {
    assert_eq!(
        run(&file("pluginCache", ""), &file("pluginCache", "")),
        None
    );
}

/// A scratch tree: `src/a.js` whose alias moved away from a local, the
/// bundle and the ledger of its two statements.
// io: test code writes a scratch tree; it is not the pipeline
#[allow(clippy::disallowed_methods)]
fn tree_with_a_shadowing_local(tag: &str, bundle_extra: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("alias-restore-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join(".humanify")).unwrap();
    let local =
        "function size(pluginCache) {\n  return (0, srcPluginCache.read)(pluginCache);\n}\n";
    std::fs::write(root.join("src/a.js"), file("srcPluginCache", local)).unwrap();
    let bundle = format!(
        "(function () {{\n  function load(key) {{\n    return read(key);\n  }}\n  function size(pluginCache) {{{bundle_extra}\n    return read(pluginCache);\n  }}\n}})();\n"
    );
    std::fs::write(root.join(".humanify/humanified.js"), bundle).unwrap();
    let ledger = "{\"version\":1,\"files\":[\"src/a.js\"],\"nameToFiles\":{},\"order\":[\"src/a.js\",\"src/a.js\"],\"hashes\":[],\"emitHashes\":[],\"emitNames\":[\"key,load\",\"pluginCache,size\"],\"hashVersion\":3,\"emitIndexes\":[0,1]}";
    std::fs::write(root.join(".humanify/split-ledger.json"), ledger).unwrap();
    root
}

// io: test code reads a scratch tree back; it is not the pipeline
#[allow(clippy::disallowed_methods)]
fn restored_tree(root: &std::path::Path) -> (String, String, String) {
    let prior = crate::prior_tree::PriorFiles::new(
        [("src/a.js".to_string(), file("pluginCache", "").into_bytes())]
            .into_iter()
            .collect(),
    );
    let mut tree = crate::output_tree::disk_test::tree_on_disk(root);
    super::restore_import_aliases(
        &mut tree,
        &["src/a.js"],
        &prior,
        (NeverRename::default(), NameProfile::Bun),
        crate::toolchain::BundleLayout::SingleWrapperFunction,
    )
    .unwrap();
    crate::output_tree::disk_test::write(&tree);
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    let out = (
        read("src/a.js"),
        read(".humanify/humanified.js"),
        read(".humanify/split-ledger.json"),
    );
    std::fs::remove_dir_all(root).ok();
    out
}

/// The local that makes way for the alias gets its new name in the
/// bundle and the ledger too.
#[test]
fn a_local_that_made_way_has_its_new_name_in_the_bundle_and_the_ledger() {
    let (text, bundle, ledger) = restored_tree(&tree_with_a_shadowing_local("carried", ""));
    assert!(
        text.contains(
            "function size(pluginCacheVal) {\n  return (0, pluginCache.read)(pluginCacheVal);"
        ),
        "{text}"
    );
    assert!(
        bundle.contains("function size(pluginCacheVal) {\n    return read(pluginCacheVal);"),
        "{bundle}"
    );
    assert!(
        ledger.contains("\"emitNames\":[\"key,load\",\"pluginCacheVal,size\"]"),
        "{ledger}"
    );
}

/// When the bundle cannot take the local's new name, the local keeps
/// its name and the alias stays where the emit put it.
#[test]
fn a_local_the_bundle_cannot_rename_keeps_its_name_and_the_alias_stays() {
    let taken = "\n    var pluginCacheVal = 1;";
    let root = tree_with_a_shadowing_local("refused", taken);
    let local =
        "function size(pluginCache) {\n  return (0, srcPluginCache.read)(pluginCache);\n}\n";
    let (text, bundle, _) = restored_tree(&root);
    assert_eq!(text, file("srcPluginCache", local));
    assert!(bundle.contains("function size(pluginCache) {"), "{bundle}");
}
