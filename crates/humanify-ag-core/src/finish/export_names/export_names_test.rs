use std::collections::BTreeMap;

use super::follow_export_renames;
use crate::finish::reconcile::PostSplitRename;

fn rename(file: &str, from: &str, to: &str, top_level: bool) -> PostSplitRename {
    PostSplitRename {
        file: file.to_string(),
        from_name: from.to_string(),
        to_name: to.to_string(),
        kind: "test",
        votes: 1,
        top_level,
        key: crate::finish::reconcile::ExportKey::NotExported,
        per_file: false,
        locator: None,
    }
}

fn tree(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    files
        .iter()
        .map(|(f, t)| (f.to_string(), t.to_string()))
        .collect()
}

const HOME: &str = "Object.defineProperty(module.exports, \"initNew\", { get: () => initOld, enumerable: true, configurable: true });\nvar initOld = 1;\n";

#[test]
fn an_export_key_and_its_uses_follow_the_renamed_binding() {
    let files = tree(&[
        ("src/a.js", HOME),
        (
            "src/sub/b.js",
            "const a = require(\"../a.js\");\nconst s = \"a.initNew\";\n(0, a.initNew)();\nfunction f(a) {\n  return a.initNew;\n}\n",
        ),
        (
            "src/c.js",
            "const other = require(\"./d.js\");\nother.initNew();\n",
        ),
    ]);
    let followed = follow_export_renames(&[rename("src/a.js", "initNew", "initOld", true)], &files);
    assert_eq!(
        followed.moved.into_iter().collect::<Vec<_>>(),
        vec![("src/a.js".to_string(), "initNew".to_string())]
    );
    assert_eq!(
        followed.changed,
        vec![
            (
                "src/a.js".to_string(),
                HOME.replace("\"initNew\"", "\"initOld\"")
            ),
            (
                "src/sub/b.js".to_string(),
                "const a = require(\"../a.js\");\nconst s = \"a.initNew\";\n(0, a.initOld)();\nfunction f(a) {\n  return a.initNew;\n}\n"
                    .to_string()
            ),
        ]
    );
}

#[test]
fn a_rename_inside_a_function_moves_no_export_key() {
    let files = tree(&[("src/a.js", HOME)]);
    let changed = follow_export_renames(&[rename("src/a.js", "initNew", "initOld", false)], &files);
    assert_eq!(changed, super::Followed::default());
}

#[test]
fn a_key_the_file_already_exports_is_left_alone() {
    let home = format!(
        "Object.defineProperty(module.exports, \"initOld\", {{ get: () => other, enumerable: true, configurable: true }});\n{HOME}"
    );
    let files = tree(&[
        ("src/a.js", home.as_str()),
        ("src/b.js", "const a = require(\"./a.js\");\na.initNew();\n"),
    ]);
    let changed = follow_export_renames(&[rename("src/a.js", "initNew", "initOld", true)], &files);
    assert_eq!(changed, super::Followed::default());
}

const LISTS: &str = "\"use strict\";\n\nmodule.exports = {\n  beforeMain() {\n    require(\"../src/a.js\").initNew();\n    require(\"../src/c.js\").initNew();\n  },\n  beforeNew() {\n    require(\"../src/c.js\").initOther();\n  },\n};\n";

#[test]
fn the_load_order_file_follows_a_renamed_init() {
    let home =
        format!("{HOME}var x = (0, loadOrder.beforeNew)();\n").replace("initOld", "initAlpha");
    let files = tree(&[
        ("src/a.js", home.as_str()),
        (".humanify/load-order.js", LISTS),
    ]);
    let followed_alpha =
        follow_export_renames(&[rename("src/a.js", "initNew", "initAlpha", true)], &files);
    assert_eq!(
        followed_alpha.changed,
        vec![
            (
                ".humanify/load-order.js".to_string(),
                "\"use strict\";\n\nmodule.exports = {\n  beforeAlpha() {\n    require(\"../src/c.js\").initOther();\n  },\n  beforeMain() {\n    require(\"../src/a.js\").initAlpha();\n    require(\"../src/c.js\").initNew();\n  },\n};\n"
                    .to_string()
            ),
            (
                "src/a.js".to_string(),
                home.replace("\"initNew\"", "\"initAlpha\"")
                    .replace("beforeNew", "beforeAlpha")
            ),
        ]
    );
}

#[test]
fn a_rename_in_a_file_that_does_not_use_the_list_leaves_the_list_alone() {
    let files = tree(&[
        ("src/a.js", "var x = (0, loadOrder.beforeNew)();\n"),
        ("src/b.js", "var initAlpha = 1;\n"),
        (".humanify/load-order.js", LISTS),
    ]);
    let followed =
        follow_export_renames(&[rename("src/b.js", "initNew", "initAlpha", true)], &files);
    assert_eq!(followed, super::Followed::default());
}

#[test]
fn a_key_that_did_not_follow_its_binding_is_seen() {
    use super::exports_under_old_key;
    assert!(exports_under_old_key(HOME, "initNew", "initOld"));
    assert!(!exports_under_old_key(HOME, "initOld", "initOld"));
    assert!(!exports_under_old_key(
        "function f(initOld) {}\n",
        "initNew",
        "initOld"
    ));
}

fn accessor(key: &str, binding: &str) -> String {
    format!(
        "Object.defineProperty(module.exports, \"{key}\", {{ get: () => {binding}, enumerable: true, configurable: true }});\n"
    )
}

#[test]
fn a_moved_key_stands_where_the_emit_sorts_it() {
    // The emit sorted the block under the name the binding had then.
    let block = |keys: &[(&str, &str)]| -> String {
        let lines: Vec<String> = keys.iter().map(|(k, b)| accessor(k, b)).collect();
        format!(
            "\"use strict\";\n{}const d = require(\"./d.js\");\nvar zeta = 1;\n",
            lines.concat()
        )
    };
    let home = block(&[
        ("Beta", "Beta"),
        ("alpha", "alpha"),
        ("mid", "zeta"),
        ("omega", "omega"),
    ]);
    let files = tree(&[("src/a.js", home.as_str())]);
    let followed = follow_export_renames(&[rename("src/a.js", "mid", "zeta", true)], &files);
    assert_eq!(
        followed.changed,
        vec![(
            "src/a.js".to_string(),
            block(&[
                ("Beta", "Beta"),
                ("alpha", "alpha"),
                ("omega", "omega"),
                ("zeta", "zeta")
            ])
        )]
    );
}
