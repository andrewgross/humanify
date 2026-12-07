use super::{Link, Placed, Runs, Seat, crossings, placed};

/// Seats of one input file pair: `(from line, to line, from start, to start)`.
fn seats(rows: &[(u32, u32, u32, u32)]) -> Vec<Seat> {
    let seat = |row: &(u32, u32, u32, u32)| Seat {
        line: (row.0, row.1),
        input: (0, 0),
        start: (row.2, row.3),
    };
    rows.iter().map(seat).collect()
}

fn of(seats: &[Seat]) -> Vec<Placed> {
    placed(seats)
}

#[test]
fn a_value_counts_the_larger_before_it_and_the_smaller_after_it() {
    assert_eq!(crossings(&[10, 20, 30]), [0, 0, 0]);
    assert_eq!(crossings(&[30, 10, 20]), [2, 1, 1]);
}

#[test]
fn units_in_the_same_order_on_both_sides_kept_their_place() {
    let kept = seats(&[(1, 5, 0, 0), (10, 90, 50, 70), (20, 95, 60, 80)]);
    assert_eq!(of(&kept), [Placed::Kept; 3]);
}

#[test]
fn a_unit_the_input_moved_and_the_output_followed_is_the_inputs_doing() {
    // The second unit is first in the to input and in the to output.
    let moved = seats(&[(1, 10, 0, 50), (10, 1, 50, 0), (20, 20, 90, 90)]);
    assert_eq!(
        of(&moved),
        [Placed::InputMoved, Placed::InputMoved, Placed::Kept]
    );
}

#[test]
fn a_unit_the_output_moved_while_the_input_kept_its_order_is_the_pipelines_doing() {
    let moved = seats(&[(1, 10, 0, 0), (10, 1, 50, 50), (20, 20, 90, 90)]);
    assert_eq!(
        of(&moved),
        [Placed::PipelineMoved, Placed::PipelineMoved, Placed::Kept]
    );
}

#[test]
fn a_unit_that_changed_order_with_a_unit_of_another_input_file_is_not_the_inputs_doing() {
    let mut moved = seats(&[(1, 10, 0, 50), (10, 1, 50, 0)]);
    moved[1].input = (1, 1);
    assert_eq!(of(&moved), [Placed::PipelineMoved; 2]);
}

#[test]
fn a_unit_that_changed_order_with_a_unit_the_input_kept_it_in_order_with_is_not_the_inputs_doing() {
    // The first unit is last in the to output; the input moved it past
    // the second unit only.
    let moved = seats(&[(1, 30, 0, 60), (10, 1, 50, 0), (20, 10, 90, 90)]);
    assert_eq!(
        of(&moved),
        [
            Placed::PipelineMoved,
            Placed::InputMoved,
            Placed::PipelineMoved
        ]
    );
}

#[test]
fn an_output_that_prints_against_input_order_on_both_sides_still_follows_the_input() {
    let moved = seats(&[(10, 1, 0, 50), (1, 10, 50, 0)]);
    assert_eq!(of(&moved), [Placed::InputMoved; 2]);
}

#[test]
fn the_parts_of_one_unit_that_stand_apart_are_placed_each_on_its_own() {
    // Unit 0 has a line at the top and two lines further down; unit 1
    // stands between them in the from tree and after them in the to
    // tree, as in the to input.
    let link = |line: (u32, u32), byte: (u32, u32), pair: u32| Link { line, byte, pair };
    let links = vec![
        link((1, 1), (0, 0), 0),
        link((10, 20), (50, 50), 1),
        link((20, 10), (90, 30), 0),
        link((21, 11), (95, 35), 0),
    ];
    let runs = Runs::of(links, &|_| Some((0, 0)));
    assert_eq!(runs.at(false, 1), Some(Placed::Kept));
    assert_eq!(runs.at(false, 21), Some(Placed::InputMoved));
    assert_eq!(runs.at(true, 11), Some(Placed::InputMoved));
    assert_eq!(runs.at(true, 20), Some(Placed::InputMoved));
    assert_eq!(runs.at(true, 12), None);
}
