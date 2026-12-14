//! Which line diff counts a pair of texts: the minimal one, or the plain
//! one when the minimal search would not finish.
//!
//! The changed lines are the minimal diff's (`diff --minimal`), file by
//! file. The bound on how far two texts may differ is computed from the
//! two texts alone, so the same trees always get the same diff. On the
//! stored walk two hops cross it, 2.1.241 to 2.1.242 and 2.1.247 to
//! 2.1.248, both on `.humanify/humanified.js`. The card lists such files
//! in `lineDiff.plainFiles`, and a card with a file there compares only
//! with a card that lists the same files: the plain diff charges more
//! lines than the minimal one.

use std::collections::BTreeMap;

use crate::runners::tree_diff::LINE_DIFF_FLAGS;

/// A pair of texts that may differ by more lines than this is counted by
/// the plain diff. The minimal diff's time grows with the square of the
/// changed lines: about a minute at 250,000 on two texts of 1.2 million
/// lines, over an hour at 1.3 million.
pub const PLAIN_ABOVE: u64 = 500_000;

/// The minimal diff's flags when the two texts differ by at most `limit`
/// lines; `None`: the plain diff counts this pair.
pub fn flags(a: &str, b: &str, limit: u64) -> Option<&'static [&'static str]> {
    let lines = (a.lines().count() + b.lines().count()) as u64;
    (lines <= limit || changed_at_most(a, b) <= limit).then_some(LINE_DIFF_FLAGS)
}

/// Per line of `a` that both texts hold once: its position in each.
fn lines_held_once(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let mut seen: BTreeMap<&str, (u32, u32, usize)> = BTreeMap::new();
    for line in a {
        seen.entry(line).or_default().0 += 1;
    }
    for (at, line) in b.iter().enumerate() {
        if let Some(entry) = seen.get_mut(line) {
            entry.1 += 1;
            entry.2 = at;
        }
    }
    let once = |line: &&str| seen.get(*line).filter(|e| e.0 == 1 && e.1 == 1);
    let placed = a.iter().enumerate();
    placed
        .filter_map(|(at, line)| once(line).map(|e| (at, e.2)))
        .collect()
}

/// The longest run of pairs, in the order given, whose second positions
/// rise.
fn rising(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = Vec::with_capacity(pairs.len());
    for (index, pair) in pairs.iter().enumerate() {
        let length = ends.partition_point(|end| pairs[*end].1 < pair.1);
        before.push(length.checked_sub(1).map(|l| ends[l]));
        if length == ends.len() {
            ends.push(index);
        } else {
            ends[length] = index;
        }
    }
    let mut out = Vec::with_capacity(ends.len());
    let mut at = ends.last().copied();
    while let Some(index) = at {
        out.push(pairs[index]);
        at = before[index];
    }
    out.reverse();
    out
}

/// The equal lines at the start and at the end of two stretches, no line
/// counted twice.
fn equal_ends(a: &[&str], b: &[&str]) -> usize {
    let most = a.len().min(b.len());
    let same = |pair: &(&&str, &&str)| pair.0 == pair.1;
    let start = a.iter().zip(b).take_while(same).count();
    let end = a.iter().rev().zip(b.iter().rev()).take_while(same).count();
    start + end.min(most - start)
}

/// A count the minimal diff's changed lines cannot exceed: the lines
/// left over once the lines both texts hold once are paired in order,
/// each pair taking the equal lines next to it.
pub fn changed_at_most(a: &str, b: &str) -> u64 {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let anchors = rising(&lines_held_once(&a, &b));
    let mut kept = anchors.len();
    let mut open = (0, 0);
    for (in_a, in_b) in anchors.iter().copied().chain([(a.len(), b.len())]) {
        kept += equal_ends(&a[open.0..in_a], &b[open.1..in_b]);
        open = ((in_a + 1).min(a.len()), (in_b + 1).min(b.len()));
    }
    (a.len() + b.len() - 2 * kept) as u64
}

#[cfg(test)]
#[path = "linediff_test.rs"]
mod linediff_test;
