use super::{Link, Placed, Runs, Seat, crossings, placed};

/// Seats of one input file pair: `(from line, to line, from start, to start)`.
fn seats(rows: &[(u32, u32, u32, u32)]) -> Vec<Seat> {
    let seat = |row: &(u32, u32, u32, u32)| Seat {
        line: (row.0, row.1),
        input: (0, 0),
        start: (row.2, row.3),
        left_chunk: false,
        charged: false,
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
    let runs = Runs::of(links, &|_| Some(((0, 0), false)), &|_, _| false);
    assert_eq!(runs.at(false, 1), Some(Placed::Kept));
    assert_eq!(runs.at(false, 21), Some(Placed::InputMoved));
    assert_eq!(runs.at(true, 11), Some(Placed::InputMoved));
    assert_eq!(runs.at(true, 20), Some(Placed::InputMoved));
    assert_eq!(runs.at(true, 12), None);
}

/// The first two seats are of one chunk and the input swapped them; the
/// third is code the input moved to another chunk, printed in the same
/// output file below both and now above both.
fn swapped_pair_and_one_that_left(input_swapped: bool) -> Vec<Seat> {
    let starts = if input_swapped { (50, 0) } else { (0, 50) };
    let mut all = seats(&[(1, 20, 0, starts.0), (10, 10, 50, starts.1), (20, 1, 90, 5)]);
    all[2].input = (0, 1);
    all[2].left_chunk = true;
    all
}

#[test]
fn a_unit_the_input_moved_that_also_crossed_code_that_left_its_chunk_is_the_inputs_doing() {
    let placed = of(&swapped_pair_and_one_that_left(true));
    assert_eq!(placed[..2], [Placed::InputMoved; 2]);
}

#[test]
fn code_that_left_its_chunk_and_changed_order_with_code_that_stayed_is_the_pipelines_doing() {
    let placed = of(&swapped_pair_and_one_that_left(true));
    assert_eq!(placed[2], Placed::PipelineMoved);
}

#[test]
fn a_unit_that_only_changed_order_with_code_that_left_its_chunk_is_not_the_inputs_doing() {
    let mut moved = seats(&[(1, 10, 0, 0), (10, 1, 50, 5)]);
    moved[1].input = (0, 1);
    moved[1].left_chunk = true;
    assert_eq!(of(&moved), [Placed::PipelineMoved; 2]);
}

#[test]
fn a_unit_the_input_kept_in_order_is_not_excused_by_code_that_left_its_chunk() {
    let placed = of(&swapped_pair_and_one_that_left(false));
    assert_eq!(placed, [Placed::PipelineMoved; 3]);
}

#[test]
fn a_crossing_with_code_of_another_chunk_that_stayed_in_its_chunk_is_not_excused() {
    let mut all = swapped_pair_and_one_that_left(true);
    all[2].left_chunk = false;
    assert_eq!(of(&all), [Placed::PipelineMoved; 3]);
}

/// The first two seats are of one chunk and the input swapped them. The
/// third went from below both to above both and the input kept it after
/// both.
fn swapped_pair_and_one_the_output_moved(charged: bool) -> Vec<Seat> {
    let mut all = seats(&[(5, 20, 0, 60), (10, 10, 50, 0), (30, 1, 90, 90)]);
    all[2].charged = charged;
    all
}

#[test]
fn a_crossing_with_a_stretch_the_diff_charges_whole_is_not_why_a_stretch_is_charged() {
    let placed = of(&swapped_pair_and_one_the_output_moved(true));
    assert_eq!(
        placed,
        [
            Placed::InputMoved,
            Placed::InputMoved,
            Placed::PipelineMoved
        ]
    );
}

#[test]
fn a_crossing_with_a_stretch_the_diff_keeps_still_counts() {
    let placed = of(&swapped_pair_and_one_the_output_moved(false));
    assert_eq!(placed, [Placed::PipelineMoved; 3]);
}

#[test]
fn a_stretch_that_only_crossed_stretches_the_diff_charges_is_judged_by_them() {
    let mut moved = seats(&[(5, 20, 0, 0), (30, 1, 90, 90)]);
    moved[1].charged = true;
    assert_eq!(of(&moved), [Placed::PipelineMoved; 2]);
}

#[test]
fn a_stretch_the_diff_charges_whole_does_not_excuse_code_that_left_its_chunk() {
    // The second seat left its chunk and crossed the first, which the
    // diff keeps; the third is charged whole.
    let mut all = seats(&[(5, 20, 0, 0), (10, 10, 50, 5), (30, 1, 90, 90)]);
    all[1].input = (0, 1);
    all[1].left_chunk = true;
    all[2].charged = true;
    assert_eq!(of(&all), [Placed::PipelineMoved; 3]);
}

#[test]
fn a_run_is_charged_when_the_diff_holds_every_line_of_it() {
    let link = |line: (u32, u32), byte: (u32, u32), pair: u32| Link { line, byte, pair };
    let links = vec![
        link((5, 20), (0, 60), 0),
        link((10, 10), (50, 0), 1),
        link((30, 1), (90, 90), 2),
        link((31, 2), (95, 95), 2),
    ];
    let home = |_| Some(((0, 0), false));
    let whole = Runs::of(links.clone(), &home, &|line, length| {
        line == (30, 1) && length == 2
    });
    assert_eq!(whole.at(false, 5), Some(Placed::InputMoved));
    let kept = Runs::of(links, &home, &|_, _| false);
    assert_eq!(kept.at(false, 5), Some(Placed::PipelineMoved));
}

/// A seat and a seat of its own chunk that the input swapped, with a
/// seat of another chunk that stayed in its chunk: `(from line, to line)`
/// of that third seat.
fn swapped_pair_around(other: (u32, u32)) -> Vec<Seat> {
    let mut all = seats(&[(1, 30, 0, 60), (20, 10, 50, 0), (other.0, other.1, 7, 7)]);
    all[2].input = (1, 1);
    all
}

#[test]
fn a_crossing_with_another_chunk_that_follows_from_a_swap_the_input_made_is_the_inputs_doing() {
    // The other chunk's seat stands between the two in the from tree and
    // is still before the seat the input moved the first one past.
    let placed = of(&swapped_pair_around((10, 5)));
    assert_eq!(placed[..2], [Placed::InputMoved; 2]);
}

#[test]
fn a_stretch_that_code_the_input_moved_had_to_pass_stood_where_it_was() {
    // The third seat is before the second in both trees; the first went
    // past the second, as in the input, and so past the third.
    assert_eq!(of(&swapped_pair_around((10, 5)))[2], Placed::Passed);
    let mut left = swapped_pair_around((10, 5));
    left[2].input = (1, 2);
    left[2].left_chunk = true;
    assert_eq!(of(&left)[2], Placed::Passed);
}

#[test]
fn a_stretch_the_output_put_on_the_other_side_of_the_swap_is_the_pipelines_doing() {
    // The third seat left its chunk, so the two that the input swapped
    // are the input's doing whatever it crossed. It stood after both and
    // stands before both: neither had to pass it.
    let mut all = swapped_pair_around((25, 5));
    all[2].input = (1, 2);
    all[2].left_chunk = true;
    let placed = of(&all);
    assert_eq!(placed[..2], [Placed::InputMoved; 2]);
    assert_eq!(placed[2], Placed::PipelineMoved);
}

#[test]
fn a_stretch_that_changed_sides_of_the_stretch_it_stood_before_is_the_pipelines_doing() {
    // The third seat stood between the two and is now after both.
    let mut all = swapped_pair_around((10, 15));
    all[2].input = (1, 2);
    all[2].left_chunk = true;
    let placed = of(&all);
    assert_eq!(placed[1], Placed::InputMoved);
    assert_eq!(placed[2], Placed::PipelineMoved);
}

#[test]
fn a_stretch_that_also_changed_order_with_code_the_input_kept_in_order_is_the_pipelines_doing() {
    // A fourth seat of the first chunk kept its place and its input
    // order; the third seat went from before it to after it.
    let mut all = swapped_pair_around((10, 45));
    all.extend(seats(&[(40, 40, 95, 95)]));
    all[2].input = (1, 2);
    all[2].left_chunk = true;
    let placed = of(&all);
    assert_eq!(placed[..2], [Placed::InputMoved; 2]);
    assert_eq!(placed[2], Placed::PipelineMoved);
}

#[test]
fn a_stretch_that_changed_order_with_code_of_its_own_input_file_is_not_passed() {
    // The third seat is of the same chunk as the two, and the input
    // kept it after the first.
    let mut all = swapped_pair_around((10, 5));
    all[2].input = (0, 0);
    all[2].start = (20, 70);
    assert_eq!(of(&all)[2], Placed::PipelineMoved);
}

#[test]
fn a_crossing_with_another_chunk_beyond_the_swap_is_not_the_inputs_doing() {
    let placed = of(&swapped_pair_around((25, 5)));
    assert_eq!(placed, [Placed::PipelineMoved; 3]);
}

#[test]
fn a_crossing_with_another_chunk_that_changed_sides_of_the_swapped_seat_is_not_the_inputs_doing() {
    let placed = of(&swapped_pair_around((10, 15)));
    assert_eq!(placed[0], Placed::PipelineMoved);
}

#[test]
fn a_crossing_that_follows_from_a_swap_is_the_inputs_doing_in_the_other_direction_too() {
    // The first seat is last in the from tree and first in the to tree.
    let mut all = seats(&[(30, 1, 60, 0), (10, 20, 0, 50), (20, 25, 7, 7)]);
    all[2].input = (1, 1);
    assert_eq!(of(&all)[..2], [Placed::InputMoved; 2]);
    all[2].line = (5, 25);
    assert_eq!(of(&all)[0], Placed::PipelineMoved);
}

#[test]
fn code_that_left_its_chunk_gets_nothing_from_a_crossing_that_follows_from_a_swap() {
    let mut all = swapped_pair_around((10, 5));
    all[0].left_chunk = true;
    assert_eq!(of(&all)[0], Placed::PipelineMoved);
}
