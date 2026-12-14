//! Whether a stretch of unchanged input kept its place among a file's
//! unchanged stretches, and when it did not, whether the input moved it.
//!
//! The labeller reads each [`Placed`] as one label: `displaced`,
//! `input-reordered`, `input-passed`, or `moved-in-file` for a stretch the
//! pipeline moved.

use std::collections::BTreeMap;

/// What happened to the place of a stretch of unchanged input in one
/// output file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placed {
    /// It stands in the same order with every other stretch of the file.
    Kept,
    /// It changed order with a stretch of its own input file, and the
    /// input changed the order of each of those with it too; a stretch
    /// that stayed in its chunk may also have changed order with stretches
    /// the input moved to another chunk, and with stretches of another
    /// chunk that stand between it and one of its own file's.
    InputMoved,
    /// It stands in the same order with every stretch the input did not
    /// move: each stretch it changed order with is of another input file,
    /// was moved by the input, and had to pass it on the way past a
    /// stretch of that file ([`passed_on_the_way`]). A stretch that also
    /// changed order with a stretch the input did not move, with one of
    /// its own input file, or with one that did not have to pass it is
    /// [`Placed::PipelineMoved`].
    Passed,
    /// The output changed its order with a stretch and the input did not.
    PipelineMoved,
}

/// One stretch of unchanged input in one output file. Each pair is
/// `(from, to)`.
#[derive(Clone, Copy)]
pub struct Seat {
    /// Its first line in the output file.
    pub line: (u32, u32),
    /// Its input file.
    pub input: (u32, u32),
    /// The input byte its first line came from.
    pub start: (u32, u32),
    /// The input has its code in another chunk than it had.
    pub left_chunk: bool,
    /// The diff keeps no line of it as the line it is on the other side.
    pub charged: bool,
}

/// One line of an unchanged unit that both trees have in one output
/// file. Each pair is `(from, to)`.
#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub line: (u32, u32),
    /// The input byte the line came from.
    pub byte: (u32, u32),
    /// The unit's pair number.
    pub pair: u32,
}

/// A pair's input file in each version, `(from, to)`, and whether the
/// input has its unit in another chunk than it had.
pub type Home = ((u32, u32), bool);

/// What happened to the place of each run of lines that one unit has
/// next to each other in both trees.
#[derive(Default)]
pub struct Runs {
    /// Per side (from, to), per first line of a run: its length and what
    /// happened to it.
    starts: [BTreeMap<u32, (u32, Placed)>; 2],
}

impl Runs {
    /// The runs of one output file's links; `input` gives a pair's home.
    pub fn of(
        mut links: Vec<Link>,
        input: &dyn Fn(u32) -> Option<Home>,
        charged: &dyn Fn((u32, u32), u32) -> bool,
    ) -> Runs {
        links.sort_unstable_by_key(|l| l.line.0);
        let mut firsts: Vec<(Link, u32)> = Vec::new();
        let mut before: Option<Link> = None;
        for link in links {
            let follows = |b: Link| {
                b.pair == link.pair && b.line.0 + 1 == link.line.0 && b.line.1 + 1 == link.line.1
            };
            match firsts.last_mut() {
                Some(run) if before.is_some_and(follows) => run.1 += 1,
                _ => firsts.push((link, 1)),
            }
            before = Some(link);
        }
        firsts.retain(|(first, _)| input(first.pair).is_some());
        let seat = |(first, length): &(Link, u32)| {
            let (input, left_chunk) = input(first.pair).unwrap_or_default();
            Seat {
                line: first.line,
                input,
                start: first.byte,
                left_chunk,
                charged: charged(first.line, *length),
            }
        };
        let seats: Vec<Seat> = firsts.iter().map(seat).collect();
        let mut runs = Runs::default();
        for ((first, length), placed) in firsts.iter().zip(placed(&seats)) {
            runs.starts[0].insert(first.line.0, (*length, placed));
            runs.starts[1].insert(first.line.1, (*length, placed));
        }
        runs
    }

    /// What happened to the run holding a line of one side.
    pub fn at(&self, to_side: bool, line: u32) -> Option<Placed> {
        let (start, (length, placed)) = self.starts[usize::from(to_side)]
            .range(..=line)
            .next_back()?;
        (line - start < *length).then_some(*placed)
    }
}

fn sum_below(tree: &[u32], mut end: usize) -> u32 {
    let mut sum = 0;
    while end > 0 {
        sum += tree[end];
        end &= end - 1;
    }
    sum
}

fn add_at(tree: &mut [u32], index: usize) {
    let mut at = index + 1;
    while at < tree.len() {
        tree[at] += 1;
        at += at.isolate_lowest_one();
    }
}

/// Per value of a list: how many values stand on the other side of it
/// than their size says (a larger one before it, a smaller one after).
fn crossings(values: &[u32]) -> Vec<u32> {
    crossings_with(values, &vec![true; values.len()])
}

/// [`crossings`], counting only the values `counted` marks.
fn crossings_with(values: &[u32], counted: &[bool]) -> Vec<u32> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let rank = |value: &u32| sorted.partition_point(|s| s < value);
    let mut out = vec![0; values.len()];
    let mut tree = vec![0; values.len() + 1];
    let mut before = 0;
    for (index, value) in values.iter().enumerate() {
        out[index] = before - sum_below(&tree, rank(value) + 1);
        if counted[index] {
            add_at(&mut tree, rank(value));
            before += 1;
        }
    }
    tree.fill(0);
    for (index, value) in values.iter().enumerate().rev() {
        out[index] += sum_below(&tree, rank(value));
        if counted[index] {
            add_at(&mut tree, rank(value));
        }
    }
    out
}

/// Whether two seats stand in another order in the to version than in
/// the from version, by one pair of positions.
fn swapped(of: fn(&Seat) -> (u32, u32), one: &Seat, other: &Seat) -> bool {
    let (one, other) = (of(one), of(other));
    (one.0 < other.0) != (one.1 < other.1)
}

/// Which seats count as the reason a seat is in the diff.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Witnesses {
    All,
    /// Only seats the diff keeps a line of: a seat it keeps no line of
    /// is in no kept order, so it is not why another seat is charged.
    Kept,
}

impl Witnesses {
    fn counts(self, seat: &Seat) -> bool {
        self == Witnesses::All || !seat.charged
    }
}

/// How many seats of its own input file a seat changed output order
/// with; `None` when the input kept the order of one of them.
fn moved_by_input(seat: &Seat, group: &[&Seat], witnesses: Witnesses) -> Option<u32> {
    let mut count = 0;
    let crossed = |o: &&&Seat| witnesses.counts(o) && swapped(|s| s.line, seat, o);
    for other in group.iter().filter(crossed) {
        if !swapped(|s| s.start, seat, other) {
            return None;
        }
        count += 1;
    }
    Some(count)
}

/// The seats of its own input file that a seat changed order with, as
/// `(from line, to line)` by from line: the ones after it in the from
/// tree, each with the last to line of itself and the seats after it,
/// and the ones before it, each with the first to line of itself and
/// the seats before it.
fn own_crossed(seat: &Seat, group: &[&Seat], witnesses: Witnesses) -> [Vec<(u32, u32)>; 2] {
    let crossed = |o: &&&Seat| witnesses.counts(o) && swapped(|s| s.line, seat, o);
    let [mut after, mut before] = [Vec::new(), Vec::new()];
    for other in group.iter().filter(crossed) {
        match other.line.0 < seat.line.0 {
            true => before.push(other.line),
            false => after.push(other.line),
        }
    }
    after.sort_unstable();
    before.sort_unstable();
    let mut last = 0;
    for own in after.iter_mut().rev() {
        last = last.max(own.1);
        own.1 = last;
    }
    let mut first = u32::MAX;
    for own in &mut before {
        first = first.min(own.1);
        own.1 = first;
    }
    [after, before]
}

/// Whether a seat had to pass `other`, a seat of another chunk, once it
/// had passed a seat of its own file: `other` stands between the two in
/// the from tree and is on the same side of the own seat in both trees.
fn passed_on_the_way(seat: &Seat, other: &Seat, own: &[Vec<(u32, u32)>; 2]) -> bool {
    let [after, before] = own;
    if other.line.0 > seat.line.0 {
        let beyond = after.partition_point(|k| k.0 < other.line.0);
        after.get(beyond).is_some_and(|k| k.1 > other.line.1)
    } else {
        let beyond = before.partition_point(|k| k.0 < other.line.0);
        let nearest = beyond.checked_sub(1).and_then(|at| before.get(at));
        nearest.is_some_and(|k| k.1 < other.line.1)
    }
}

/// Whether every seat of another chunk that a seat changed order with,
/// and that stayed in its chunk, is one the seat had to pass on the way
/// past a seat of its own file ([`passed_on_the_way`]).
fn others_passed_on_the_way(
    seat: &Seat,
    group: &[&Seat],
    seats: &[Seat],
    witnesses: Witnesses,
) -> bool {
    let own = own_crossed(seat, group, witnesses);
    let crossed = |o: &&Seat| {
        o.input != seat.input
            && !o.left_chunk
            && witnesses.counts(o)
            && swapped(|s| s.line, seat, o)
    };
    seats
        .iter()
        .filter(crossed)
        .all(|other| passed_on_the_way(seat, other, &own))
}

/// Whether the input moved a seat that changed output order with
/// `moved` seats: it changed order with a seat of its own input file and
/// the input changed the order of each of those with it too. When it
/// stayed in its chunk, any other seat it changed order with either left
/// its chunk or is one it had to pass on the way past a seat of its own
/// file.
fn moved_with_other_chunks(
    seat: &Seat,
    group: &[&Seat],
    (leavers, seats): (&[&Seat], &[Seat]),
    (moved, witnesses): (u32, Witnesses),
) -> bool {
    let Some(own) = moved_by_input(seat, group, witnesses).filter(|own| *own > 0) else {
        return false;
    };
    if own == moved {
        return true;
    }
    if seat.left_chunk {
        return false;
    }
    let crossed = |other: &&&Seat| {
        other.input != seat.input && witnesses.counts(other) && swapped(|s| s.line, seat, other)
    };
    own + leavers.iter().filter(crossed).count() as u32 == moved
        || others_passed_on_the_way(seat, group, seats, witnesses)
}

/// Whether a seat the output changed the order of stood where it was:
/// every seat it changed order with is of another input file, was moved
/// by the input, and had to pass it on the way past a seat of that file
/// that the input changed its order with too ([`passed_on_the_way`]).
/// Its order with that seat is the same in both trees, so the crossing
/// follows from the input's swap alone.
fn stood_while_passed(seat: &Seat, seats: &[Seat], placed: &[Placed], groups: &Groups<'_>) -> bool {
    let crossers = || {
        let crossed = |(_, other): &(usize, &Seat)| swapped(|s| s.line, seat, other);
        seats.iter().enumerate().filter(crossed)
    };
    let moved_by_input = |(index, other): (usize, &Seat)| {
        other.input != seat.input && placed[index] == Placed::InputMoved
    };
    if !crossers().all(moved_by_input) {
        return false;
    }
    let had_to_pass = |(_, other): (usize, &Seat)| {
        let swapped_by_input = |own: &&&Seat| swapped(|s| s.start, other, own);
        let own: Vec<&Seat> = groups[&other.input]
            .iter()
            .filter(swapped_by_input)
            .copied()
            .collect();
        passed_on_the_way(other, seat, &own_crossed(other, &own, Witnesses::All))
    };
    crossers().all(had_to_pass)
}

/// The seats of each input file pair.
type Groups<'s> = BTreeMap<(u32, u32), Vec<&'s Seat>>;

/// What happened to each seat's place.
pub fn placed(seats: &[Seat]) -> Vec<Placed> {
    let mut by_line: Vec<usize> = (0..seats.len()).collect();
    by_line.sort_by_key(|i| seats[*i].line.0);
    let to_lines: Vec<u32> = by_line.iter().map(|i| seats[*i].line.1).collect();
    let kept: Vec<bool> = by_line.iter().map(|i| !seats[*i].charged).collect();
    let moved = crossings(&to_lines);
    let past_kept = crossings_with(&to_lines, &kept);
    let mut groups: Groups<'_> = BTreeMap::new();
    for seat in seats {
        groups.entry(seat.input).or_default().push(seat);
    }
    let leavers: Vec<&Seat> = seats.iter().filter(|s| s.left_chunk).collect();
    let counts = moved.into_iter().zip(past_kept);
    let moved_seats: Vec<(usize, (u32, u32))> = by_line.into_iter().zip(counts).collect();
    let of_seat = |(index, (moved, past_kept)): &(usize, (u32, u32))| {
        let seat = &seats[*index];
        let group = &groups[&seat.input];
        let by_input = |count: (u32, Witnesses)| {
            moved_with_other_chunks(seat, group, (&leavers, seats), count)
        };
        if *moved == 0 {
            Placed::Kept
        } else if by_input((*moved, Witnesses::All))
            || (*past_kept > 0 && by_input((*past_kept, Witnesses::Kept)))
        {
            Placed::InputMoved
        } else {
            Placed::PipelineMoved
        }
    };
    let mut out = vec![Placed::Kept; seats.len()];
    let placed = humanify_ag_core::par::map_ordered(&moved_seats, of_seat);
    for ((index, _), placed) in moved_seats.iter().zip(placed) {
        out[*index] = placed;
    }
    let by_pipeline: Vec<usize> = (0..seats.len())
        .filter(|index| out[*index] == Placed::PipelineMoved)
        .collect();
    let stood = |index: &usize| stood_while_passed(&seats[*index], seats, &out, &groups);
    let stood = humanify_ag_core::par::map_ordered(&by_pipeline, stood);
    for (index, _) in by_pipeline.iter().zip(stood).filter(|(_, stood)| *stood) {
        out[*index] = Placed::Passed;
    }
    out
}

#[cfg(test)]
#[path = "order_test.rs"]
mod order_test;
