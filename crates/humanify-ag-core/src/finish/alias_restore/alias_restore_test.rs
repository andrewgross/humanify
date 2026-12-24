//! The import alias a file's previous copy used comes back when the
//! file's final text has room for it.

use super::{Written, WrittenStatement, restore_aliases_in_file};
use crate::rename::eligibility::{Eligibility, NeverRename};
use crate::rename::name_profile::NameProfile;

fn file(alias: &str, rest: &str) -> String {
    format!(
        "const {alias} = require(\"./plugin-cache.js\");\n\
         function load(key) {{\n  return (0, {alias}.read)(key);\n}}\n{rest}"
    )
}

fn run_written(text: &str, prior: &str, written: Option<Written<'_>>) -> Option<super::Restored> {
    let eligible = Eligibility::new(NeverRename::default());
    let rules = (&eligible, NameProfile::Bun);
    restore_aliases_in_file("src/a.js", text, prior, rules, written)
}

/// The file with `make_way` ledger statements, none of them in pieces.
fn run_with(text: &str, prior: &str, make_way: Option<usize>) -> Option<super::Restored> {
    let whole = |ledger_statements| Written {
        ledger_statements,
        pieces: None,
    };
    run_written(text, prior, make_way.map(whole))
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
fn a_binding_that_made_way_is_located_past_a_startup_function_written_in_pieces() {
    // Three ledger statements (load, size, init); init is written as two.
    let rest = "function size(pluginCache) {\n  return (0, srcPluginCache.read)(pluginCache);\n}\n\
        var init = () => {\n  initPart2();\n};\nfunction initPart2() {}\n";
    let text = file("srcPluginCache", rest);
    let piece = |statement, piece| WrittenStatement::of(statement, piece);
    let pieces = [piece(0, 0), piece(1, 0), piece(2, 0), piece(2, 1)];
    let written = Written {
        ledger_statements: 3,
        pieces: Some(&pieces),
    };
    let restored = run_written(&text, &file("pluginCache", ""), Some(written)).expect("restored");
    assert_eq!(restored.made_way[0].locator, Some((1, 0)));
}

/// A file may hold a piece of a startup function another file starts.
/// A binding of one of the file's own statements is located as before;
/// one inside that piece has no place, because the file does not hold
/// the pieces that run before it.
#[test]
fn a_binding_inside_a_piece_of_another_files_function_has_no_place() {
    let own = "function size(pluginCache) {\n  return (0, srcPluginCache.read)(pluginCache);\n}\n";
    let part = |body: &str| format!("function initOtherPart2() {{\n{body}}}\n");
    let pieces = [
        WrittenStatement::of(0, 0),
        WrittenStatement::of(1, 0),
        WrittenStatement::APART,
    ];
    let written = Written {
        ledger_statements: 2,
        pieces: Some(&pieces),
    };
    let text = file("srcPluginCache", &[own, &part("")].concat());
    let restored = run_written(&text, &file("pluginCache", ""), Some(written)).expect("restored");
    assert_eq!(restored.made_way[0].locator, Some((1, 0)));
    let inside = "  shared = pluginCache => (0, srcPluginCache.read)(pluginCache);\n";
    let plain = "function size(key) {\n  return key;\n}\n";
    let text = file("srcPluginCache", &[plain, &part(inside)].concat());
    let restored = run_written(&text, &file("pluginCache", ""), Some(written)).expect("restored");
    assert_eq!(restored.made_way.len(), 1);
    assert_eq!(restored.made_way[0].locator, None);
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

/// What a scratch tree holds beside `src/a.js`'s require line, `load`
/// and the function with the shadowing local.
#[derive(Default)]
struct Extra {
    /// More lines in the body of the bundle's `size`.
    in_size: &'static str,
    /// The file's later statements and the bundle's.
    after: (&'static str, &'static str),
    /// Their names in the ledger, one entry per statement.
    names: &'static [&'static str],
}

/// A scratch tree: `src/a.js` whose alias moved away from a local, the
/// bundle and the ledger of its statements.
// io: test code writes a scratch tree; it is not the pipeline
#[allow(clippy::disallowed_methods)]
fn tree_with_a_shadowing_local(tag: &str, extra: &Extra) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("alias-restore-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join(".humanify")).unwrap();
    let local =
        "function size(pluginCache) {\n  return (0, srcPluginCache.read)(pluginCache);\n}\n";
    let text = file("srcPluginCache", &format!("{local}{}", extra.after.0));
    std::fs::write(root.join("src/a.js"), text).unwrap();
    let bundle = format!(
        "(function () {{\n  function load(key) {{\n    return read(key);\n  }}\n  function size(pluginCache) {{{}\n    return read(pluginCache);\n  }}\n{}}})();\n",
        extra.in_size, extra.after.1
    );
    std::fs::write(root.join(".humanify/humanified.js"), bundle).unwrap();
    let mut names = vec!["key,load", "pluginCache,size"];
    names.extend(extra.names);
    let ledger = serde_json::json!({
        "version": 1, "files": ["src/a.js"], "nameToFiles": {},
        "order": vec!["src/a.js"; names.len()], "hashes": [], "emitHashes": [],
        "emitNames": names, "hashVersion": 3,
        "emitIndexes": (0..names.len()).collect::<Vec<_>>(),
    });
    std::fs::write(root.join(".humanify/split-ledger.json"), ledger.to_string()).unwrap();
    root
}

type Pieces = std::collections::HashMap<String, Vec<WrittenStatement>>;

fn restored_tree(root: &std::path::Path, pieces: &Pieces) -> (String, String, String) {
    let (texts, _) = restored_tree_and_counts(root, pieces);
    texts
}

// io: test code reads a scratch tree back; it is not the pipeline
#[allow(clippy::disallowed_methods)]
fn restored_tree_and_counts(
    root: &std::path::Path,
    pieces: &Pieces,
) -> ((String, String, String), super::AliasesRestored) {
    let prior = crate::prior_tree::PriorFiles::new(
        [("src/a.js".to_string(), file("pluginCache", "").into_bytes())]
            .into_iter()
            .collect(),
    );
    let mut tree = crate::output_tree::disk_test::tree_on_disk(root);
    // Another text than the tree's bundle: its signature is not taken.
    let stale = super::SignedText::new("(function () {})();".to_string());
    let counts = super::restore_import_aliases(
        &mut tree,
        &["src/a.js"],
        &prior,
        (NeverRename::default(), NameProfile::Bun),
        (
            crate::toolchain::BundleLayout::SingleWrapperFunction,
            Some(&stale),
        ),
        pieces,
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
    (out, counts)
}

/// The local that makes way for the alias gets its new name in the
/// bundle and the ledger too.
#[test]
fn a_local_that_made_way_has_its_new_name_in_the_bundle_and_the_ledger() {
    let (text, bundle, ledger) = restored_tree(
        &tree_with_a_shadowing_local("carried", &Extra::default()),
        &Pieces::new(),
    );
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
    let taken = Extra {
        in_size: "\n    var pluginCacheVal = 1;",
        ..Extra::default()
    };
    let root = tree_with_a_shadowing_local("refused", &taken);
    let local =
        "function size(pluginCache) {\n  return (0, srcPluginCache.read)(pluginCache);\n}\n";
    let ((text, bundle, _), counts) = restored_tree_and_counts(&root, &Pieces::new());
    let (files, made_way, refused) = (0, 0, 1);
    let want = super::AliasesRestored {
        files,
        made_way,
        refused,
    };
    assert_eq!(counts, want);
    assert_eq!(text, file("srcPluginCache", local));
    assert!(bundle.contains("function size(pluginCache) {"), "{bundle}");
}

/// In a file that holds a startup function in two pieces, the local
/// that makes way is found in its own statement of the bundle.
#[test]
fn a_local_makes_way_in_a_file_that_holds_a_startup_function_in_pieces() {
    let startup = Extra {
        after: (
            "var init = () => {\n  initPart2();\n};\nfunction initPart2() {}\n",
            "  var init = () => {};\n",
        ),
        names: &["init"],
        ..Extra::default()
    };
    let piece = |statement, piece| WrittenStatement::of(statement, piece);
    let written = vec![piece(0, 0), piece(1, 0), piece(2, 0), piece(2, 1)];
    let pieces: Pieces = [("src/a.js".to_string(), written)].into_iter().collect();
    let root = tree_with_a_shadowing_local("pieces", &startup);
    let ((text, bundle, ledger), counts) = restored_tree_and_counts(&root, &pieces);
    assert_eq!((counts.files, counts.made_way, counts.refused), (1, 1, 0));
    assert!(
        text.contains("const pluginCache = require(\"./plugin-cache.js\");"),
        "{text}"
    );
    assert!(
        bundle.contains("function size(pluginCacheVal) {\n    return read(pluginCacheVal);"),
        "{bundle}"
    );
    assert!(ledger.contains("\"pluginCacheVal,size\""), "{ledger}");
}
