//! Whether a stretch of unchanged input kept its place among a file's
//! unchanged stretches, and when it did not, whether the input moved it.

use std::collections::BTreeMap;

/// What happened to the place of a stretch of unchanged input in one
/// output file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placed {
    /// It stands in the same order with every other stretch of the file.
    Kept,
    /// Every stretch it changed order with is of its own input file, and
    /// the input changed the order of each of them with it too.
    InputMoved,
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
}

/// One line of an unchanged unit that both trees have in one output
/// file. Each pair is `(from, to)`.
#[derive(Clone, Copy)]
pub struct Link {
    pub line: (u32, u32),
    /// The input byte the line came from.
    pub byte: (u32, u32),
    /// The unit's pair number.
    pub pair: u32,
}

/// What happened to the place of each run of lines that one unit has
/// next to each other in both trees.
#[derive(Default)]
pub struct Runs {
    /// Per side (from, to), per first line of a run: its length and what
    /// happened to it.
    starts: [BTreeMap<u32, (u32, Placed)>; 2],
}

impl Runs {
    /// The runs of one output file's links; `input` gives a pair's input
    /// file in each version.
    pub fn of(mut links: Vec<Link>, input: &dyn Fn(u32) -> Option<(u32, u32)>) -> Runs {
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
        let seat = |(first, _): &(Link, u32)| Seat {
            line: first.line,
            input: input(first.pair).unwrap_or_default(),
            start: first.byte,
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
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let rank = |value: &u32| sorted.partition_point(|s| s < value);
    let mut out = vec![0; values.len()];
    let mut tree = vec![0; values.len() + 1];
    for (index, value) in values.iter().enumerate() {
        out[index] = index as u32 - sum_below(&tree, rank(value) + 1);
        add_at(&mut tree, rank(value));
    }
    tree.fill(0);
    for (index, value) in values.iter().enumerate().rev() {
        out[index] += sum_below(&tree, rank(value));
        add_at(&mut tree, rank(value));
    }
    out
}

/// Whether two seats stand in another order in the to version than in
/// the from version, by one pair of positions.
fn swapped(of: fn(&Seat) -> (u32, u32), one: &Seat, other: &Seat) -> bool {
    let (one, other) = (of(one), of(other));
    (one.0 < other.0) != (one.1 < other.1)
}

/// How many seats of its own input file a seat changed output order
/// with; `None` when the input kept the order of one of them.
fn moved_by_input(seat: &Seat, group: &[&Seat]) -> Option<u32> {
    let mut count = 0;
    for other in group.iter().filter(|o| swapped(|s| s.line, seat, o)) {
        if !swapped(|s| s.start, seat, other) {
            return None;
        }
        count += 1;
    }
    Some(count)
}

/// What happened to each seat's place.
pub fn placed(seats: &[Seat]) -> Vec<Placed> {
    let mut by_line: Vec<usize> = (0..seats.len()).collect();
    by_line.sort_by_key(|i| seats[*i].line.0);
    let to_lines: Vec<u32> = by_line.iter().map(|i| seats[*i].line.1).collect();
    let moved = crossings(&to_lines);
    let mut groups: BTreeMap<(u32, u32), Vec<&Seat>> = BTreeMap::new();
    for seat in seats {
        groups.entry(seat.input).or_default().push(seat);
    }
    let moved_seats: Vec<(usize, u32)> = by_line.into_iter().zip(moved).collect();
    let of_seat = |(index, moved): &(usize, u32)| {
        let seat = &seats[*index];
        if *moved == 0 {
            Placed::Kept
        } else if moved_by_input(seat, &groups[&seat.input]) == Some(*moved) {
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
    out
}

#[cfg(test)]
#[path = "order_test.rs"]
mod order_test;
