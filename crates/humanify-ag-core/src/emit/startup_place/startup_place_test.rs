use super::{
    PartNames, Piece, Placed, PriorFile, PriorFunction, Startup, place, read_places,
    read_prior_startup, statement_key,
};
use crate::layout_record::Layout;

/// A previous file: each function as `(name, init, statements)`.
fn prior(functions: &[(&str, &str, &[&str])]) -> PriorFile {
    let mut file = PriorFile::default();
    for (name, init, statements) in functions {
        file.functions.push(PriorFunction {
            name: name.to_string(),
            init: init.to_string(),
            head: name == init,
        });
        let at = file.functions.len() - 1;
        for text in *statements {
            file.statements.push((at, text.to_string()));
        }
    }
    file
}

fn inits<'a>(list: &[(&'a str, &[&str])]) -> Vec<Startup<'a>> {
    list.iter()
        .map(|(name, statements)| {
            Startup::whole(name, statements.iter().map(|s| s.to_string()).collect())
        })
        .collect()
}

fn placed(now: &[(&str, &[&str])], before: &PriorFile) -> Option<Vec<Vec<Piece>>> {
    place(&inits(now), before, &|_| false).map(|placed| placed.at)
}

/// Each place's pieces as `name[from..to]`, a part under its own name.
fn shown(now: &[(&str, &[&str])], before: &PriorFile) -> Vec<Vec<String>> {
    let pieces = placed(now, before).expect("a changed layout");
    let show = |p: &Piece| {
        let name = p.name.clone().unwrap_or_else(|| now[p.init].0.to_string());
        let next = p.next.as_ref().map_or(String::new(), |n| format!(">{n}"));
        format!("{name}[{}..{}]{next}", p.from, p.to)
    };
    pieces
        .iter()
        .map(|at| at.iter().map(show).collect())
        .collect()
}

#[test]
fn a_tree_with_the_same_startup_functions_is_left_alone() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "b = 2;"]),
        ("initC", "initC", &["c = 3;"]),
    ]);
    let now: &[(&str, &[&str])] = &[("initA", &["a = 1;", "b = 2;"]), ("initC", &["c = 3;"])];
    assert_eq!(placed(now, &before), None);
}

#[test]
fn statements_that_changed_order_inside_one_function_follow_the_input() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"])]);
    let now: &[(&str, &[&str])] = &[("initA", &["c = 3;", "a = 1;", "b = 2;"])];
    assert_eq!(placed(now, &before), None);
}

#[test]
fn a_function_with_no_statement_of_the_previous_tree_is_left_alone() {
    let before = prior(&[("initA", "initA", &["a = 1;"])]);
    let now: &[(&str, &[&str])] = &[("initN", &["n = 1;"]), ("initA", &["a = 1;"])];
    assert_eq!(placed(now, &before), None);
}

#[test]
fn statements_that_went_to_a_new_function_keep_their_place() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;", "d = 4;"])]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &["b = 2;", "c = 3;"]),
        ("initA", &["a = 1;", "d = 4;"]),
    ];
    assert_eq!(
        shown(now, &before),
        [
            vec![],
            vec![
                "initA[0..1]>initAPart2".to_string(),
                "initN[0..2]".to_string(),
                "initAPart2[1..2]".to_string(),
            ],
        ]
    );
}

#[test]
fn the_first_statements_leaving_put_the_new_function_first() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"])]);
    let now: &[(&str, &[&str])] = &[("initN", &["a = 1;"]), ("initA", &["b = 2;", "c = 3;"])];
    assert_eq!(
        shown(now, &before),
        [
            vec![],
            vec!["initN[0..1]".to_string(), "initA[0..2]".to_string()]
        ]
    );
}

#[test]
fn a_new_function_from_two_places_is_cut_too() {
    let before = prior(&[(
        "initA",
        "initA",
        &["a = 1;", "b = 2;", "c = 3;", "d = 4;", "e = 5;"],
    )]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &["b = 2;", "d = 4;"]),
        ("initA", &["a = 1;", "c = 3;", "e = 5;"]),
    ];
    assert_eq!(
        shown(now, &before)[1],
        [
            "initA[0..1]>initAPart2",
            "initN[0..1]>initNPart2",
            "initAPart2[1..2]>initAPart3",
            "initNPart2[1..2]",
            "initAPart3[2..3]",
        ]
    );
}

#[test]
fn a_cut_tree_is_written_the_same_again() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;"]),
        ("initN", "initN", &["b = 2;", "c = 3;"]),
        ("initAPart2", "initA", &["d = 4;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initA", &["a = 1;", "d = 4;"]),
        ("initN", &["b = 2;", "c = 3;"]),
    ];
    assert_eq!(
        shown(now, &before),
        [
            vec!["initA[0..1]>initAPart2".to_string()],
            vec!["initN[0..2]".to_string(), "initAPart2[1..2]".to_string()],
        ]
    );
}

/// A part that stands before the text of the statements that run
/// before it (its statements came from a function that is gone, and kept
/// that function's place) is written there again on the next run.
#[test]
fn a_part_that_stands_out_of_running_order_stays_where_it_is() {
    let before = prior(&[
        ("initAPart2", "initA", &["p = 1;", "q = 2;"]),
        ("initA", "initA", &["a = 1;"]),
        ("initAPart3", "initA", &["b = 2;"]),
    ]);
    let now: &[(&str, &[&str])] = &[("initA", &["a = 1;", "p = 1;", "q = 2;", "b = 2;"])];
    assert_eq!(
        shown(now, &before),
        [vec![
            "initAPart2[1..3]>initAPart3".to_string(),
            "initA[0..1]>initAPart2".to_string(),
            "initAPart3[3..4]".to_string(),
        ]]
    );
}

/// A statement the input moved past a cut, to run among another part's
/// statements, keeps its text's place: it becomes a part of its own.
#[test]
fn a_statement_the_input_moved_past_a_cut_keeps_its_place() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "big = 2;"]),
        ("initN", "initN", &["n = 1;"]),
        ("initAPart2", "initA", &["c = 3;", "d = 4;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initA", &["a = 1;", "c = 3;", "big = 2;", "d = 4;"]),
        ("initN", &["n = 1;"]),
    ];
    let got = shown(now, &before);
    assert_eq!(
        got[0],
        ["initA[0..1]>initAPart2", "initAPart3[2..3]>initAPart4"]
    );
    assert_eq!(
        got[1],
        [
            "initN[0..1]",
            "initAPart2[1..2]>initAPart3",
            "initAPart4[3..4]"
        ]
    );
}

#[test]
fn a_part_keeps_its_name_when_another_cut_comes_before_it() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "x = 9;"]),
        ("initN", "initN", &["b = 2;"]),
        ("initAPart2", "initA", &["d = 4;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initM", &["x = 9;"]),
        ("initA", &["a = 1;", "d = 4;"]),
        ("initN", &["b = 2;"]),
    ];
    let got = shown(now, &before);
    assert_eq!(got[0], Vec::<String>::new());
    assert_eq!(got[1], ["initA[0..1]>initAPart2", "initM[0..1]"]);
    assert_eq!(got[2], ["initN[0..1]", "initAPart2[1..2]"]);
    let now: &[(&str, &[&str])] = &[
        ("initM", &["a = 1;"]),
        ("initA", &["x = 9;", "d = 4;"]),
        ("initN", &["b = 2;"]),
    ];
    let got = shown(now, &before);
    assert_eq!(got[1], ["initM[0..1]", "initA[0..1]>initAPart2"]);
    assert_eq!(got[2], ["initN[0..1]", "initAPart2[1..2]"]);
}

/// A piece that starts with a statement of the function itself and
/// goes on with the statements of a previous part takes that part's
/// name when no other piece has it.
#[test]
fn a_part_name_left_free_goes_to_the_piece_that_holds_its_statements() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "x = 9;", "h = 7;"]),
        ("initN", "initN", &["n = 1;"]),
        ("initAPart2", "initA", &["c = 3;", "d = 4;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initM", &["x = 9;"]),
        ("initA", &["a = 1;", "h = 7;", "c = 3;", "d = 4;"]),
    ];
    assert_eq!(
        shown(now, &before)[1],
        ["initA[0..1]>initAPart2", "initM[0..1]", "initAPart2[1..4]"]
    );
}

/// The piece whose first kept statement stood in a part has that
/// part's name before a piece that holds a later statement of it.
#[test]
fn a_part_name_stays_with_the_piece_its_first_kept_statement_leads() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "x = 9;", "h = 7;"]),
        ("initN", "initN", &["n = 1;"]),
        ("initAPart2", "initA", &["c = 3;", "y = 8;", "d = 4;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initM", &["x = 9;", "y = 8;"]),
        ("initA", &["a = 1;", "h = 7;", "c = 3;", "d = 4;"]),
    ];
    assert_eq!(
        shown(now, &before)[1],
        [
            "initA[0..1]>initAPart3",
            "initM[0..1]>initMPart2",
            "initAPart3[1..3]>initAPart2",
            "initMPart2[1..2]",
            "initAPart2[3..4]",
        ]
    );
}

#[test]
fn a_new_part_takes_a_number_no_previous_part_had() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "x = 9;", "y = 8;"]),
        ("initN", "initN", &["b = 2;"]),
        ("initAPart2", "initA", &["d = 4;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initM", &["x = 9;"]),
        ("initA", &["a = 1;", "y = 8;", "d = 4;"]),
        ("initN", &["b = 2;"]),
    ];
    let got = shown(now, &before);
    assert_eq!(
        got[1],
        [
            "initA[0..1]>initAPart3",
            "initM[0..1]",
            "initAPart3[1..2]>initAPart2"
        ]
    );
    assert_eq!(got[2], ["initN[0..1]", "initAPart2[2..3]"]);
}

#[test]
fn a_part_name_the_program_uses_is_not_taken() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"])]);
    let now = inits(&[("initN", &["b = 2;"]), ("initA", &["a = 1;", "c = 3;"])]);
    let pieces = place(&now, &before, &|name| name == "initAPart2").expect("cut");
    assert_eq!(pieces.at[1][0].next.as_deref(), Some("initAPart3"));
}

#[test]
fn statements_a_function_took_from_another_stay_where_they_were() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"]),
        ("initB", "initB", &["p = 1;", "q = 2;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initA", &["a = 1;", "c = 3;"]),
        ("initB", &["b = 2;", "p = 1;", "q = 2;"]),
    ];
    assert_eq!(
        shown(now, &before),
        [
            vec![
                "initA[0..1]>initAPart2".to_string(),
                "initB[0..1]>initBPart2".to_string(),
                "initAPart2[1..2]".to_string(),
            ],
            vec!["initBPart2[1..3]".to_string()],
        ]
    );
}

#[test]
fn a_function_that_took_in_another_keeps_both_places() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "b = 2;"]),
        ("initB", "initB", &["p = 1;", "q = 2;"]),
    ]);
    let now: &[(&str, &[&str])] = &[("initA", &["p = 1;", "q = 2;", "a = 1;", "b = 2;"])];
    assert_eq!(
        shown(now, &before),
        [vec![
            "initAPart2[2..4]".to_string(),
            "initA[0..2]>initAPart2".to_string()
        ]]
    );
}

#[test]
fn a_new_statement_stays_with_the_statement_before_it() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"])]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &["b = 2;", "fresh();"]),
        ("initA", &["a = 1;", "also();", "c = 3;"]),
    ];
    assert_eq!(
        shown(now, &before)[1],
        ["initA[0..2]>initAPart2", "initN[0..2]", "initAPart2[2..3]"]
    );
}

#[test]
fn an_edited_statement_is_known_by_the_name_it_sets() {
    let before = prior(&[("initA", "initA", &["a = 1;", "other.b = old();", "c = 3;"])]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &["b = fresh();"]),
        ("initA", &["a = 1;", "c = 3;"]),
    ];
    assert_eq!(
        shown(now, &before)[1],
        ["initA[0..1]>initAPart2", "initN[0..1]", "initAPart2[1..2]"]
    );
}

#[test]
fn a_repeated_statement_claims_no_place() {
    let before = prior(&[("initA", "initA", &["a = 1;", "run();", "c = 3;", "run();"])]);
    let now: &[(&str, &[&str])] = &[("initN", &["run();"]), ("initA", &["a = 1;", "c = 3;"])];
    assert_eq!(placed(now, &before), None);
}

#[test]
fn a_renamed_function_with_its_statements_keeps_its_place() {
    let before = prior(&[
        ("initOld", "initOld", &["a = 1;", "b = 2;"]),
        ("initC", "initC", &["c = 3;"]),
    ]);
    let now: &[(&str, &[&str])] = &[("initNew", &["a = 1;", "b = 2;"]), ("initC", &["c = 3;"])];
    assert_eq!(placed(now, &before), None);
}

/// The input split a function in two and the name went to the half
/// with fewer statements: that half stands at the previous place (the
/// order of the file's statements is by name), so both halves are
/// written there.
#[test]
fn a_split_function_stays_at_the_place_of_the_half_that_kept_the_name() {
    let before = prior(&[(
        "initA",
        "initA",
        &["a = 1;", "b = 2;", "c = 3;", "d = 4;", "e = 5;"],
    )]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &["a = 1;", "b = 2;", "c = 3;"]),
        ("initA", &["d = 4;", "e = 5;"]),
    ];
    assert_eq!(
        shown(now, &before),
        [
            vec![],
            vec!["initN[0..3]".to_string(), "initA[0..2]".to_string()]
        ]
    );
}

/// Two functions each keep their name, and one took most of the other's
/// statements: each previous function's place is still the place of the
/// function that has its name.
#[test]
fn a_function_that_kept_its_name_is_the_previous_function_of_that_name() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"]),
        ("initB", "initB", &["p = 1;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initA", &["a = 1;"]),
        ("initB", &["p = 1;", "b = 2;", "c = 3;"]),
    ];
    assert_eq!(
        shown(now, &before),
        [
            vec!["initA[0..1]".to_string(), "initBPart2[1..3]".to_string()],
            vec!["initB[0..1]>initBPart2".to_string()],
        ]
    );
}

/// A statement of five lines.
const LONG: &str = "p = {\none: 1,\ntwo: 2,\nthree: 3\n};";

/// Statements the input moved to another function, where one now runs
/// before the others though its text stood after them: with five lines
/// it keeps its place as a piece of its own.
#[test]
fn a_long_statement_moved_in_another_order_keeps_its_place() {
    let before = prior(&[(
        "initA",
        "initA",
        &["a = 1;", "s = 1;", "t = 2;", "b = 2;", LONG, "c = 3;"],
    )]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &[LONG, "s = 1;", "t = 2;"]),
        ("initA", &["a = 1;", "b = 2;", "c = 3;"]),
    ];
    assert_eq!(
        shown(now, &before)[1],
        [
            "initA[0..1]>initAPart2",
            "initNPart2[1..3]",
            "initAPart2[1..2]>initAPart3",
            "initN[0..1]>initNPart2",
            "initAPart3[2..3]",
        ]
    );
    let places = read_places(&inits(now), &before);
    assert_eq!(places.kept_out_of_order(), 1);
}

/// A long one whose two previous neighbours both left their place has
/// no place to keep: it follows the order its function runs in.
#[test]
fn a_long_moved_statement_with_no_neighbour_left_follows_its_function() {
    let before = prior(&[(
        "initA",
        "initA",
        &[
            "a = 1;", "s = 1;", "t = 2;", "m = 5;", LONG, "n = 6;", "b = 2;", "c = 3;", "d = 4;",
        ],
    )]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &[LONG, "s = 1;", "t = 2;"]),
        (
            "initA",
            &["b = 2;", "c = 3;", "d = 4;", "n = 6;", "m = 5;", "a = 1;"],
        ),
    ];
    let places = read_places(&inits(now), &before);
    assert_eq!(places.kept_out_of_order(), 0);
    let pieces = shown(now, &before);
    assert!(pieces[1].contains(&"initN[0..3]".to_string()), "{pieces:?}");
}

/// A short one follows the order its function runs in: a piece of its
/// own would cost more lines than it keeps.
#[test]
fn a_short_statement_moved_in_another_order_follows_its_function() {
    let before = prior(&[(
        "initA",
        "initA",
        &["a = 1;", "s = 1;", "t = 2;", "b = 2;", "p = 0;", "c = 3;"],
    )]);
    let now: &[(&str, &[&str])] = &[
        ("initN", &["p = 0;", "s = 1;", "t = 2;"]),
        ("initA", &["a = 1;", "b = 2;", "c = 3;"]),
    ];
    assert_eq!(
        shown(now, &before)[1],
        ["initA[0..1]>initAPart2", "initN[0..3]", "initAPart2[1..3]"]
    );
}

/// Short statements that stood together and still run together are
/// one run: with five lines between them they keep their place.
#[test]
fn short_statements_moved_together_count_as_one_run() {
    let five: &[&str] = &["p1 = 0;", "p2 = 0;", "p3 = 0;", "p4 = 0;", "p5 = 0;"];
    let mut stood = vec![
        "a = 1;", "s = 1;", "t = 2;", "u = 3;", "v = 4;", "w = 5;", "x = 6;", "b = 2;",
    ];
    stood.extend(five);
    let before = prior(&[("initA", "initA", &stood)]);
    let mut moved = five.to_vec();
    moved.extend(["s = 1;", "t = 2;", "u = 3;", "v = 4;", "w = 5;", "x = 6;"]);
    let now: &[(&str, &[&str])] = &[("initN", &moved), ("initA", &["a = 1;", "b = 2;"])];
    assert_eq!(
        shown(now, &before)[1],
        [
            "initA[0..1]>initAPart2",
            "initNPart2[5..11]",
            "initAPart2[1..2]",
            "initN[0..5]>initNPart2",
        ]
    );
}

/// A long statement that changed order inside its own function still
/// follows the input: the function is not cut for it.
#[test]
fn a_long_statement_that_changed_order_in_its_own_function_follows_the_input() {
    let before = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;", LONG])]);
    let now: &[(&str, &[&str])] = &[("initA", &[LONG, "a = 1;", "b = 2;", "c = 3;"])];
    assert_eq!(placed(now, &before), None);
}

/// The tree a long moved statement was cut into is written the same
/// again.
#[test]
fn a_statement_kept_out_of_running_order_stays_on_the_next_run() {
    let before = prior(&[
        ("initA", "initA", &["a = 1;"]),
        ("initNPart2", "initN", &["s = 1;", "t = 2;"]),
        ("initAPart2", "initA", &["b = 2;"]),
        ("initN", "initN", &[LONG]),
        ("initAPart3", "initA", &["c = 3;"]),
    ]);
    let now: &[(&str, &[&str])] = &[
        ("initA", &["a = 1;", "b = 2;", "c = 3;"]),
        ("initN", &[LONG, "s = 1;", "t = 2;"]),
    ];
    let got = shown(now, &before);
    assert_eq!(
        got[0],
        [
            "initA[0..1]>initAPart2",
            "initNPart2[1..3]",
            "initAPart2[1..2]>initAPart3"
        ]
    );
    assert_eq!(got[1], ["initN[0..1]>initNPart2", "initAPart3[2..3]"]);
}

/// A function as one file holds it: `(name, home, count, statements)`,
/// each statement with its number among the function's statements.
type Held<'a> = (&'a str, bool, usize, &'a [(usize, &'a str)]);

fn held<'a>(list: &[Held<'a>]) -> Vec<Startup<'a>> {
    let one = |(name, home, count, statements): &Held<'a>| Startup {
        name,
        statements: statements.iter().map(|s| (s.0, s.1.to_string())).collect(),
        count: *count,
        home: *home,
    };
    list.iter().map(one).collect()
}

/// Several files placed and named one after the other: each file's
/// pieces as `name[from..to]>next`, at each function's place and last.
fn files(list: &[(&[Held<'_>], &PriorFile)]) -> Vec<(Vec<Vec<String>>, Vec<String>)> {
    let now: Vec<Vec<Startup<'_>>> = list.iter().map(|(now, _)| held(now)).collect();
    let places: Vec<_> = now
        .iter()
        .zip(list)
        .map(|(now, (_, before))| read_places(now, before))
        .collect();
    let mut names = PartNames::default();
    for (places, now) in places.iter().zip(&now) {
        places.name(now, &|_| false, &mut names);
    }
    let mut out = Vec::new();
    for (places, now) in places.iter().zip(&now) {
        let show = |p: &Piece| {
            let name = p
                .name
                .clone()
                .unwrap_or_else(|| now[p.init].name.to_string());
            let next = p.next.as_ref().map_or(String::new(), |n| format!(">{n}"));
            format!("{name}[{}..{}]{next}", p.from, p.to)
        };
        let placed = places.pieces(now, &names).unwrap_or_else(Placed::default);
        let at = placed.at.iter().map(|at| at.iter().map(show).collect());
        out.push((at.collect(), placed.last.iter().map(show).collect()));
    }
    out
}

/// `b = 2;` now runs in `initB`, which another file starts. The file
/// that had it keeps it: `initA` is cut around it, and the statement is
/// a part of `initB` that the piece of `initB` before it calls and that
/// calls the piece after it.
#[test]
fn a_statement_of_a_function_another_file_starts_keeps_its_place() {
    let before_a = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"])]);
    let before_b = prior(&[("initB", "initB", &["p = 1;", "q = 2;"])]);
    let in_a: &[Held<'_>] = &[
        ("initA", true, 2, &[(0, "a = 1;"), (1, "c = 3;")]),
        ("initB", false, 3, &[(1, "b = 2;")]),
    ];
    let in_b: &[Held<'_>] = &[("initB", true, 3, &[(0, "p = 1;"), (2, "q = 2;")])];
    let got = files(&[(in_a, &before_a), (in_b, &before_b)]);
    assert_eq!(
        got[0].0,
        [
            vec![
                "initA[0..1]>initAPart2".to_string(),
                "initBPart2[1..2]>initBPart3".to_string(),
                "initAPart2[1..2]".to_string(),
            ],
            vec![],
        ]
    );
    assert_eq!(got[0].1, Vec::<String>::new());
    assert_eq!(
        got[1].0,
        [vec![
            "initB[0..1]>initBPart2".to_string(),
            "initBPart3[2..3]".to_string(),
        ]]
    );
}

/// The next run reads both files with their parts and writes the same
/// pieces under the same names.
#[test]
fn parts_in_another_file_keep_their_names_on_the_next_run() {
    let before_a = prior(&[
        ("initA", "initA", &["a = 1;"]),
        ("initBPart2", "initB", &["b = 2;"]),
        ("initAPart2", "initA", &["c = 3;"]),
    ]);
    let before_b = prior(&[
        ("initB", "initB", &["p = 1;"]),
        ("initBPart3", "initB", &["q = 2;"]),
    ]);
    let in_a: &[Held<'_>] = &[
        ("initA", true, 2, &[(0, "a = 1;"), (1, "c = 3;")]),
        ("initB", false, 4, &[(2, "b = 2;")]),
    ];
    let in_b: &[Held<'_>] = &[(
        "initB",
        true,
        4,
        &[(0, "p = 1;"), (1, "new();"), (3, "q = 2;")],
    )];
    let got = files(&[(in_a, &before_a), (in_b, &before_b)]);
    assert_eq!(
        got[0].0[0],
        [
            "initA[0..1]>initAPart2",
            "initBPart2[2..3]>initBPart3",
            "initAPart2[1..2]"
        ]
    );
    assert_eq!(got[1].0[0], ["initB[0..2]>initBPart2", "initBPart3[3..4]"]);
}

/// The first statement of `initB` stands in another file: the startup
/// function itself holds none and starts by calling that part.
#[test]
fn a_function_whose_first_statement_is_elsewhere_starts_with_the_call() {
    let before_a = prior(&[("initA", "initA", &["b = 2;", "a = 1;"])]);
    let in_a: &[Held<'_>] = &[
        ("initA", true, 1, &[(0, "a = 1;")]),
        ("initB", false, 2, &[(0, "b = 2;")]),
    ];
    let in_b: &[Held<'_>] = &[("initB", true, 2, &[(1, "q = 2;")])];
    let none = PriorFile::default();
    let got = files(&[(in_a, &before_a), (in_b, &none)]);
    assert_eq!(got[0].0[0], ["initBPart2[0..1]>initBPart3", "initA[0..1]"]);
    assert_eq!(got[1].0[0], ["initB[0..0]>initBPart2", "initBPart3[1..2]"]);
}

/// Statements of a function another file starts that follow no
/// statement of this file's previous text are written last.
#[test]
fn a_part_with_no_place_in_the_file_is_written_last() {
    let before_a = prior(&[("initGone", "initGone", &["b = 2;", "c = 3;"])]);
    let in_a: &[Held<'_>] = &[("initB", false, 3, &[(0, "b = 2;"), (1, "c = 3;")])];
    let in_b: &[Held<'_>] = &[("initB", true, 3, &[(2, "q = 2;")])];
    let none = PriorFile::default();
    let got = files(&[(in_a, &before_a), (in_b, &none)]);
    assert_eq!(got[0].0, [Vec::<String>::new()]);
    assert_eq!(got[0].1, ["initBPart2[0..2]>initBPart3"]);
}

/// No name stands for two pieces, whichever files hold them.
#[test]
fn a_new_part_takes_no_name_another_file_gave() {
    let before_a = prior(&[("initA", "initA", &["a = 1;", "b = 2;", "c = 3;"])]);
    let in_a: &[Held<'_>] = &[
        ("initA", true, 2, &[(0, "a = 1;"), (1, "c = 3;")]),
        ("initB", false, 3, &[(1, "b = 2;")]),
    ];
    let before_b = prior(&[
        ("initB", "initB", &["p = 1;", "q = 2;"]),
        ("initN", "initN", &["n = 0;"]),
    ]);
    let in_b: &[Held<'_>] = &[
        ("initB", true, 3, &[(0, "p = 1;"), (2, "q = 2;")]),
        ("initN", true, 2, &[(0, "n = 0;"), (1, "s = 4;")]),
    ];
    let got = files(&[(in_a, &before_a), (in_b, &before_b)]);
    let mut names: Vec<&str> = Vec::new();
    for file in &got {
        for piece in file.0.iter().flatten().chain(&file.1) {
            let name = piece.split('[').next().unwrap();
            if name.contains("Part") {
                names.push(name);
            }
        }
    }
    let mut once = names.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(names.len(), once.len(), "{names:?}");
    assert_eq!(names.len(), 3, "{got:?}");
}

/// A part of a function another file starts is read with that
/// function's name.
#[test]
fn a_part_of_a_function_another_file_starts_is_read_from_the_record() {
    let layout = serde_json::json!({
        "format": 1,
        "inputs": ["a.js", "b.js"],
        "priorLayout": null,
        "namedText": ".humanify/humanified.js",
        "files": {
            ".humanify/humanified.js": {"units": []},
            "src/a.js": {"units": [
                {"at": [1, null], "linker": "initPart", "nth": 1, "of": 2, "line": 1,
                 "names": ["initBPart2"],
                 "body": [{"at": [1, 44], "line": 2},
                          {"at": [1, null], "linker": "nextPart", "nth": 1, "line": 3}]},
            ]},
            "src/b.js": {"units": [
                {"at": [1, null], "linker": "init", "line": 1, "n": 2, "hash": "h2",
                 "names": ["initB"], "body": [
                    {"at": [1, 40], "line": 2},
                    {"at": [1, null], "linker": "nextPart", "nth": 0, "line": 3},
                 ]},
            ]},
        },
        "priorAmbiguous": [],
    });
    let layout = Layout::parse(&layout.to_string()).unwrap();
    let a = "function initBPart2() {\n  z();\n  (0, b.initBPart3)();\n}\n";
    let b = "var initB = w(() => {\n  y();\n  (0, a.initBPart2)();\n});\n";
    let read = read_prior_startup(&layout, |path| match path {
        "src/a.js" => Some(a.to_string()),
        "src/b.js" => Some(b.to_string()),
        _ => None,
    });
    let part = PriorFunction {
        name: "initBPart2".to_string(),
        init: "initB".to_string(),
        head: false,
    };
    assert_eq!(read["src/a.js"].functions, [part]);
    assert_eq!(read["src/a.js"].statements, [(0, "z();".to_string())]);
}

#[test]
fn the_key_of_a_statement_ignores_indentation() {
    assert_eq!(statement_key("  a = {\n    b: 1\n  };"), "a = {\nb: 1\n};");
}

/// A tree's startup statements are read from its layout record and its
/// files: each startup function and each later part with the text of
/// its statements, without its start list and the call of its next part.
#[test]
fn the_startup_statements_of_a_tree_are_read_from_its_record() {
    let layout = serde_json::json!({
        "format": 1,
        "inputs": ["a.js", "b.js"],
        "priorLayout": null,
        "namedText": ".humanify/humanified.js",
        "files": {
            ".humanify/humanified.js": {"units": [
                {"at": [1, null], "linker": "init", "line": 1, "names": ["initB"],
                 "body": [{"at": [1, 4], "line": 2}]},
            ]},
            "src/b.js": {"units": [
                {"at": [1, 0], "line": 2, "n": 0, "hash": "h0", "names": ["value"]},
                {"at": [1, null], "linker": "init", "line": 3, "n": 2, "hash": "h2",
                 "names": ["initB"], "body": [
                    {"at": [1, null], "linker": "startList", "line": 4},
                    {"at": [1, 40], "line": 5},
                    {"at": [1, null], "linker": "nextPart", "nth": 0, "line": 8},
                 ]},
                {"at": [0, null], "linker": "init", "line": 10, "n": 1, "hash": "h1",
                 "names": ["initA"], "body": [{"at": [0, 7], "line": 11}]},
                {"at": [1, null], "linker": "initPart", "nth": 1, "of": 2, "line": 13,
                 "names": ["initBPart2"],
                 "body": [{"at": [1, 44], "line": 14}, {"at": [1, 48], "line": 15}]},
            ]},
        },
        "priorAmbiguous": [],
    });
    let layout = Layout::parse(&layout.to_string()).unwrap();
    let text = "const loadOrder = require(\"x\");\nvar value = 1;\nvar initB = w(() => {\n  (0, loadOrder.beforeB)();\n  y = {\n    a: 1\n  };\n  initBPart2();\n});\nvar initA = w(() => {\n  x();\n});\nfunction initBPart2() {\n  z();\n  v();\n}\n";
    let read = read_prior_startup(&layout, |path| {
        (path == "src/b.js").then(|| text.to_string())
    });
    let function = |name: &str, init: &str| PriorFunction {
        name: name.to_string(),
        init: init.to_string(),
        head: name == init,
    };
    let want = PriorFile {
        functions: vec![
            function("initB", "initB"),
            function("initA", "initA"),
            function("initBPart2", "initB"),
        ],
        statements: vec![
            (0, "y = {\na: 1\n};".to_string()),
            (1, "x();".to_string()),
            (2, "z();".to_string()),
            (2, "v();".to_string()),
        ],
    };
    assert_eq!(read.len(), 1, "{read:?}");
    assert_eq!(read["src/b.js"], want);
}

/// A chunk of several modules has several startup functions: a later
/// part belongs to the one whose statement it is a piece of.
#[test]
fn a_part_belongs_to_its_own_startup_function_in_a_chunk_of_several() {
    let layout = serde_json::json!({
        "format": 1,
        "inputs": ["a.js"],
        "priorLayout": null,
        "namedText": ".humanify/humanified.js",
        "files": {
            ".humanify/humanified.js": {"units": []},
            "src/b.js": {"units": [
                {"at": [1, null], "linker": "init", "line": 1, "n": 2, "hash": "h2",
                 "names": ["initB"], "body": [{"at": [1, 40], "line": 2}]},
                {"at": [1, null], "linker": "initPart", "nth": 1, "of": 2, "line": 4,
                 "names": ["initBPart2"], "body": [{"at": [1, 44], "line": 5}]},
            ]},
            "src/c.js": {"units": [
                {"at": [1, null], "linker": "init", "line": 1, "n": 5, "hash": "h5",
                 "names": ["initC"], "body": [{"at": [1, 60], "line": 2}]},
            ]},
        },
        "priorAmbiguous": [],
    });
    let layout = Layout::parse(&layout.to_string()).unwrap();
    let b = "var initB = w(() => {\n  y();\n});\nfunction initBPart2() {\n  z();\n}\n";
    let c = "var initC = w(() => {\n  x();\n});\n";
    let read = read_prior_startup(&layout, |path| match path {
        "src/b.js" => Some(b.to_string()),
        "src/c.js" => Some(c.to_string()),
        _ => None,
    });
    let inits: Vec<&str> = (read["src/b.js"].functions.iter())
        .map(|f| f.init.as_str())
        .collect();
    assert_eq!(inits, ["initB", "initB"]);
}
