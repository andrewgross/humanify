use super::{ModuleChange, MoveSplit, PriorPair, count_prior_moves};

fn pair(file: &str, module: ModuleChange) -> Option<PriorPair> {
    Some(PriorPair {
        file: file.to_string(),
        module,
    })
}

fn files(list: &[&str]) -> Vec<String> {
    list.iter().map(|f| f.to_string()).collect()
}

#[test]
fn a_statement_in_its_prior_file_is_paired_and_not_moved() {
    let moves = count_prior_moves(
        &[pair("src/a.js", ModuleChange::Same), None],
        &files(&["src/a.js", "src/b.js"]),
    );
    assert_eq!((moves.paired, moves.moved), (1, 0));
    assert!(moves.top.is_empty());
}

#[test]
fn moves_are_split_by_what_changed() {
    let moves = count_prior_moves(
        &[
            pair("vendor/zod/module-aaaaaaaa.js", ModuleChange::Same),
            pair("src/types.js", ModuleChange::Same),
            pair("vendor/lodash-es/module-bbbbbbbb.js", ModuleChange::Unknown),
            pair("src/a.js", ModuleChange::Regrouped),
            pair("vendor/@scope/pkg/module-cccccccc.js", ModuleChange::Same),
        ],
        &files(&[
            "vendor/zod/module-dddddddd.js",
            "vendor/zod/module-dddddddd.js",
            "vendor/lodash/module-bbbbbbbb.js",
            "src/b.js",
            "vendor/@scope/pkg/module-cccccccc.js",
        ]),
    );
    assert_eq!((moves.paired, moves.moved), (5, 4));
    let same = MoveSplit {
        same_module: 1,
        ..MoveSplit::default()
    };
    assert_eq!(moves.vendor_file, same);
    assert_eq!(
        moves.library_claim,
        MoveSplit {
            same_module: 1,
            unknown_module: 1,
            ..MoveSplit::default()
        }
    );
    assert_eq!(
        moves.app_file,
        MoveSplit {
            regrouped: 1,
            ..MoveSplit::default()
        }
    );
}

#[test]
fn the_largest_moves_are_listed_first() {
    let moves = count_prior_moves(
        &[
            pair("src/a.js", ModuleChange::Same),
            pair("src/c.js", ModuleChange::Same),
            pair("src/c.js", ModuleChange::Same),
        ],
        &files(&["src/b.js", "src/d.js", "src/d.js"]),
    );
    let listed: Vec<(&str, &str, u64)> = moves
        .top
        .iter()
        .map(|m| (m.from.as_str(), m.to.as_str(), m.statements))
        .collect();
    assert_eq!(
        listed,
        [("src/c.js", "src/d.js", 2), ("src/a.js", "src/b.js", 1)]
    );
}
