//! Which input units are certainly unchanged between two versions.
//!
//! Units are compared by text with identifiers ignored. Two units are the
//! same code only when the names they read from outside agree: each name
//! is a declaration, `(input file, byte)`, and every declaration maps to
//! one declaration of the other version. A name a chunk imports is the
//! declaration the other chunk exports, so code that Bun moved to another
//! chunk, and that now reads the same code through an import line, still
//! pairs. A unit whose import now names another export does not pair. An
//! import from a file that is not an input (`node:fs`) stays a name of its
//! own file.
//!
//! A unit whose text the other version has but that has no certain pair
//! is [`Standing::Duplicate`] (the label `input-duplicate`): repeated
//! text, or unchanged-looking code whose outside names disagree with
//! the other pairs, so it may read other code now. Repeated text is
//! paired when its copies stand between the same unchanged neighbours in
//! both versions.
//!
//! Two input files are partners when each holds most of the other's
//! unchanged units; code changed chunk when its two files are not each
//! other's partner and at least one of them has a partner.

use std::collections::BTreeMap;

use super::units::{FreeName, InputFile};

/// What the inputs say about one input byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Inside a unit paired with one unit of the other version; the pair's
    /// number (the outermost such unit's).
    Unchanged(u32),
    /// Its unit's text is in the other version, but not as one certain
    /// pair.
    Duplicate,
    /// Its unit's text is not in the other version.
    Changed,
    OutsideUnits,
    UnknownFile,
}

pub struct Side {
    files: Vec<InputFile>,
    by_name: BTreeMap<String, usize>,
    /// Per file, per unit.
    standing: Vec<Vec<Standing>>,
    /// Per file, the other version's file holding most of its unchanged
    /// units, when that file's choice is this one.
    partner: Vec<Option<u32>>,
}

pub struct Truth {
    pub from: Side,
    pub to: Side,
    pub pairs: u32,
    /// Per pair, its unit of each version.
    units: Vec<(UnitRef, UnitRef)>,
}

/// `(file, unit)`.
type UnitRef = (u32, u32);

/// An outside name of one version: `(file, name)`.
type Name = (u32, FreeName);

/// A candidate pair's outside names side by side, each with its vote.
type NamePairs = Vec<(Name, Name, u32)>;

/// A settled pair of units and its outside names.
type Settled = ((UnitRef, UnitRef), NamePairs);

/// A repeated text paired by its neighbours gives the next round new
/// neighbours.
const NEIGHBOUR_ROUNDS: usize = 4;

/// How many files a name is followed through when each exports what it
/// imports from the next.
const IMPORT_HOPS: usize = 8;

/// A declaration's own name outvotes every reader of it.
const OWN_NAME_VOTE: u32 = 1 << 20;

fn by_text(files: &[InputFile]) -> BTreeMap<u128, Vec<UnitRef>> {
    let mut out: BTreeMap<u128, Vec<UnitRef>> = BTreeMap::new();
    for (f, file) in files.iter().enumerate() {
        for (u, unit) in file.units.iter().enumerate() {
            out.entry(unit.text_key)
                .or_default()
                .push((f as u32, u as u32));
        }
    }
    out
}

/// `None` when the two units read outside names in different places.
fn name_pairs(from: &Side, to: &Side, a: UnitRef, b: UnitRef) -> Option<NamePairs> {
    let (fa, fb) = (&from.files[a.0 as usize], &to.files[b.0 as usize]);
    let (na, nb) = (fa.free_names(a.1), fb.free_names(b.1));
    if na.len() != nb.len() {
        return None;
    }
    let own = |file: &InputFile, unit: u32, name: FreeName| {
        let u = &file.units[unit as usize];
        matches!(name, FreeName::Declared(d) if d >= u.start && d < u.end)
    };
    let mut out = Vec::new();
    for pair in na.into_iter().zip(nb) {
        match pair {
            (None, None) => {}
            (Some(x), Some(y)) => {
                let same_kind = match (x, y) {
                    (FreeName::Global(g), FreeName::Global(h)) => g == h,
                    (FreeName::Declared(_), FreeName::Declared(_)) => true,
                    _ => false,
                };
                if !same_kind {
                    return None;
                }
                let vote = if own(fa, a.1, x) { OWN_NAME_VOTE } else { 1 };
                out.push((from.declaration((a.0, x)), to.declaration((b.0, y)), vote));
            }
            _ => return None,
        }
    }
    out.sort_unstable();
    out.dedup();
    Some(out)
}

type Votes = BTreeMap<Name, BTreeMap<Name, u32>>;

/// Each name's single most-voted partner.
fn winners(votes: &Votes) -> BTreeMap<Name, Name> {
    let mut out = BTreeMap::new();
    for (name, partners) in votes {
        let best = partners.values().copied().max().unwrap_or(0);
        let mut top = partners.iter().filter(|(_, v)| **v == best);
        if let (Some((partner, _)), None) = (top.next(), top.next()) {
            out.insert(*name, *partner);
        }
    }
    out
}

/// Drop candidates until every declared outside name maps to one name of
/// the other version, both ways.
fn settle(names: &[Option<NamePairs>]) -> Vec<bool> {
    let mut alive: Vec<bool> = names.iter().map(Option::is_some).collect();
    for _ in 0..20 {
        let (mut forward, mut backward) = (Votes::new(), Votes::new());
        for pairs in names
            .iter()
            .zip(&alive)
            .filter_map(|(n, a)| n.as_ref().filter(|_| *a))
        {
            for (x, y, vote) in pairs
                .iter()
                .filter(|p| matches!(p.0.1, FreeName::Declared(_)))
            {
                *forward.entry(*x).or_default().entry(*y).or_default() += vote;
                *backward.entry(*y).or_default().entry(*x).or_default() += vote;
            }
        }
        let (forward, backward) = (winners(&forward), winners(&backward));
        let agrees = |(x, y, _): &(Name, Name, u32)| {
            matches!(x.1, FreeName::Global(_))
                || (forward.get(x) == Some(y) && backward.get(y) == Some(x))
        };
        let mut dropped = false;
        for (i, pairs) in names.iter().enumerate() {
            if alive[i] && !pairs.as_ref().is_some_and(|p| p.iter().all(agrees)) {
                alive[i] = false;
                dropped = true;
            }
        }
        if !dropped {
            break;
        }
    }
    alive
}

/// Per file, the single other file with the best score.
fn favourites<S: Ord + Copy>(scores: impl Iterator<Item = (u32, u32, S)>) -> BTreeMap<u32, u32> {
    let mut by_file: BTreeMap<u32, Vec<(S, u32)>> = BTreeMap::new();
    for (file, other, score) in scores {
        by_file.entry(file).or_default().push((score, other));
    }
    let mut out = BTreeMap::new();
    for (file, mut others) in by_file {
        others.sort_unstable_by(|a, b| b.cmp(a));
        if others.get(1).is_none_or(|second| second.0 < others[0].0) {
            out.insert(file, others[0].1);
        }
    }
    out
}

/// Unit texts and export names, each with its count.
type TextCounts = BTreeMap<(bool, u128), u32>;

fn text_counts(file: &InputFile) -> TextCounts {
    let mut out = BTreeMap::new();
    for unit in &file.units {
        *out.entry((false, unit.text_key)).or_default() += 1;
    }
    for name in file.exports.keys() {
        *out.entry((true, super::units::name_key(name))).or_default() += 1;
    }
    out
}

/// For the files still unpaired: `(from file, to file, (texts and export
/// names both have, minus those only one has))`.
fn shared_texts(from: &Side, to: &Side) -> Vec<(u32, u32, (u32, i64))> {
    let unpaired = |side: &Side| -> Vec<(u32, TextCounts)> {
        let files = side.files.iter().enumerate();
        let open = files.filter(|(i, _)| side.partner[*i].is_none());
        open.map(|(i, f)| (i as u32, text_counts(f))).collect()
    };
    let (open_from, open_to) = (unpaired(from), unpaired(to));
    let mut out = Vec::new();
    for (a, texts_a) in &open_from {
        for (b, texts_b) in &open_to {
            let both: u32 = texts_a
                .iter()
                .map(|(key, n)| (*n).min(texts_b.get(key).copied().unwrap_or(0)))
                .sum();
            let units = |texts: &TextCounts| i64::from(texts.values().sum::<u32>());
            if both > 0 {
                let only_one = units(texts_a) + units(texts_b) - 2 * i64::from(both);
                out.push((*a, *b, (both, -only_one)));
            }
        }
    }
    out
}

/// Each item with the item that scores best with it, when that item's
/// best is this one: `(from, to)`.
pub(super) fn mutual_best<S: Ord + Copy>(scores: &[(u32, u32, S)]) -> Vec<(u32, u32)> {
    let forward = favourites(scores.iter().copied());
    let backward = favourites(scores.iter().map(|(a, b, s)| (*b, *a, *s)));
    let mutual = |(a, b): &(u32, u32)| backward.get(b) == Some(a);
    forward.into_iter().filter(mutual).collect()
}

/// Pair each file with the file that scores best with it, when that
/// file's best is this one.
fn pair_files<S: Ord + Copy>(from: &mut Side, to: &mut Side, scores: &[(u32, u32, S)]) {
    for (a, b) in mutual_best(scores) {
        from.partner[a as usize] = Some(b);
        to.partner[b as usize] = Some(a);
    }
}

impl Side {
    fn new(files: Vec<InputFile>) -> Side {
        Side {
            by_name: files
                .iter()
                .enumerate()
                .map(|(i, f)| (f.name.clone(), i))
                .collect(),
            standing: files
                .iter()
                .map(|f| vec![Standing::Changed; f.units.len()])
                .collect(),
            partner: vec![None; files.len()],
            files,
        }
    }

    /// The declaration a name stands for: an import binding is the name
    /// the file it imports from exports, when that file is an input and
    /// declares it; every other name is itself.
    fn declaration(&self, mut name: Name) -> Name {
        for _ in 0..IMPORT_HOPS {
            let Some(exported) = self.exported(name) else {
                break;
            };
            name = exported;
        }
        name
    }

    /// The exported declaration an import binding reads.
    fn exported(&self, (file, name): Name) -> Option<Name> {
        let FreeName::Declared(binding) = name else {
            return None;
        };
        let (source, imported) = self.files[file as usize].imports.get(&binding)?;
        let exporter = *self.by_name.get(source)?;
        let local = (*self.files[exporter].exports.get(imported)?)?;
        Some((exporter as u32, FreeName::Declared(local)))
    }

    fn set(&mut self, unit: UnitRef, standing: Standing) {
        self.standing[unit.0 as usize][unit.1 as usize] = standing;
    }

    /// Where the function a layout names by `byte` starts here: at that
    /// byte, or for a method, whose layout byte is its key's, at the first
    /// function after it.
    pub fn function_from(&self, file: &str, byte: u32) -> Option<u32> {
        let units = &self.files[*self.by_name.get(file)?].units;
        let first = units.partition_point(|u| u.start < byte);
        units[first..]
            .iter()
            .find(|u| !u.statement)
            .map(|u| u.start)
    }

    /// Whether the outermost unchanged unit holding the byte is inside
    /// another unit, which is then not unchanged.
    pub fn inside_changed(&self, file: &str, offset: u32) -> bool {
        let Some(&f) = self.by_name.get(file) else {
            return false;
        };
        let units = &self.files[f].units;
        let mut at = self.files[f].innermost(offset);
        let mut outermost = None;
        while let Some(unit) = at {
            if matches!(self.standing[f][unit as usize], Standing::Unchanged(_)) {
                outermost = Some(unit);
            }
            at = units[unit as usize].parent;
        }
        outermost.is_some_and(|unit| units[unit as usize].parent.is_some())
    }

    /// What the inputs say about the byte: the outermost unchanged unit
    /// holding it, else its smallest unit's standing. A repeated text
    /// inside a changed unit reads as that unit.
    pub fn at(&self, file: &str, offset: u32) -> Standing {
        let Some(&f) = self.by_name.get(file) else {
            return Standing::UnknownFile;
        };
        let Some(innermost) = self.files[f].innermost(offset) else {
            return Standing::OutsideUnits;
        };
        let mut found = self.standing[f][innermost as usize];
        let mut at = self.files[f].units[innermost as usize].parent;
        while let Some(unit) = at {
            match self.standing[f][unit as usize] {
                unchanged @ Standing::Unchanged(_) => found = unchanged,
                Standing::Changed if found == Standing::Duplicate => found = Standing::Changed,
                _ => {}
            }
            at = self.files[f].units[unit as usize].parent;
        }
        found
    }
}

/// Per file and unit: the pair numbers of the nearest unchanged unit
/// starting before it and of the nearest starting after it.
fn neighbours(side: &Side) -> Vec<Vec<(Option<u32>, Option<u32>)>> {
    let pair = |s: &Standing| match s {
        Standing::Unchanged(pair) => Some(*pair),
        _ => None,
    };
    let nearest = |standing: &mut dyn Iterator<Item = &Standing>| -> Vec<Option<u32>> {
        let mut last = None;
        let mut out = Vec::new();
        for s in standing {
            out.push(last);
            last = pair(s).or(last);
        }
        out
    };
    let of_file = |standing: &Vec<Standing>| {
        let before = nearest(&mut standing.iter());
        let mut after = nearest(&mut standing.iter().rev());
        after.reverse();
        before.into_iter().zip(after).collect()
    };
    side.standing.iter().map(of_file).collect()
}

type Texts = BTreeMap<u128, Vec<UnitRef>>;

/// The units of a repeated text that stand between the same unchanged
/// neighbours in both versions, as many in one as in the other, paired
/// in order.
fn pairs_by_neighbours(sides: (&Side, &Side), texts: (&Texts, &Texts)) -> Vec<(UnitRef, UnitRef)> {
    type Place = (u128, Option<u32>, Option<u32>);
    let placed = |side: &Side, texts: &Texts| -> BTreeMap<Place, Vec<UnitRef>> {
        let around = neighbours(side);
        let mut out: BTreeMap<Place, Vec<UnitRef>> = BTreeMap::new();
        for (key, units) in texts {
            for unit in units {
                let (before, after) = around[unit.0 as usize][unit.1 as usize];
                let open = side.standing[unit.0 as usize][unit.1 as usize] == Standing::Duplicate;
                if open && (before.is_some() || after.is_some()) {
                    out.entry((*key, before, after)).or_default().push(*unit);
                }
            }
        }
        out
    };
    let (from, to) = (placed(sides.0, texts.0), placed(sides.1, texts.1));
    let mut out = Vec::new();
    for (place, a) in &from {
        match to.get(place) {
            Some(b) if a.len() == b.len() => out.extend(a.iter().copied().zip(b.iter().copied())),
            _ => {}
        }
    }
    out
}

/// A repeated text whose every copy in one version is paired: the
/// copies the other version has left over are new there, or gone.
fn settle_leftovers(side: &Side, other: &mut Side, texts: (&Texts, &Texts)) {
    for (key, units) in texts.0 {
        let paired = |u: &UnitRef| {
            matches!(
                side.standing[u.0 as usize][u.1 as usize],
                Standing::Unchanged(_)
            )
        };
        if !units.iter().all(paired) {
            continue;
        }
        for unit in texts.1.get(key).into_iter().flatten() {
            if other.standing[unit.0 as usize][unit.1 as usize] == Standing::Duplicate {
                other.set(*unit, Standing::Changed);
            }
        }
    }
}

impl Truth {
    pub fn compare(from: Vec<InputFile>, to: Vec<InputFile>) -> Truth {
        let (mut from, mut to) = (Side::new(from), Side::new(to));
        let (texts_from, texts_to) = (by_text(&from.files), by_text(&to.files));
        let mut candidates: Vec<(UnitRef, UnitRef)> = Vec::new();
        for (key, a) in &texts_from {
            let Some(b) = texts_to.get(key) else { continue };
            if let ([a], [b]) = (a.as_slice(), b.as_slice()) {
                candidates.push((*a, *b));
            }
            a.iter().for_each(|u| from.set(*u, Standing::Duplicate));
            b.iter().for_each(|u| to.set(*u, Standing::Duplicate));
        }
        let mut truth = Truth {
            from,
            to,
            pairs: 0,
            units: Vec::new(),
        };
        let mut settled = truth.settle_candidates(&candidates, Vec::new());
        let mut shared: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for ((a, b), _) in &settled {
            *shared.entry((a.0, b.0)).or_default() += 1;
        }
        let shared: Vec<_> = shared.into_iter().map(|((a, b), n)| (a, b, n)).collect();
        pair_files(&mut truth.from, &mut truth.to, &shared);
        let by_texts = shared_texts(&truth.from, &truth.to);
        pair_files(&mut truth.from, &mut truth.to, &by_texts);
        for _ in 0..NEIGHBOUR_ROUNDS {
            let repeated = pairs_by_neighbours((&truth.from, &truth.to), (&texts_from, &texts_to));
            let before = truth.pairs;
            settled = truth.settle_candidates(&repeated, settled);
            if truth.pairs == before {
                break;
            }
        }
        settle_leftovers(&truth.from, &mut truth.to, (&texts_from, &texts_to));
        settle_leftovers(&truth.to, &mut truth.from, (&texts_to, &texts_from));
        truth
    }

    /// Mark as unchanged the candidates whose outside names agree with
    /// each other and with the pairs settled before; all settled pairs
    /// come back, each with its names.
    fn settle_candidates(
        &mut self,
        candidates: &[(UnitRef, UnitRef)],
        settled: Vec<Settled>,
    ) -> Vec<Settled> {
        let names = humanify_ag_core::par::map_ordered(candidates, |(a, b)| {
            name_pairs(&self.from, &self.to, *a, *b)
        });
        let earlier = settled.len();
        let mut all: Vec<Option<NamePairs>> = settled.iter().map(|s| Some(s.1.clone())).collect();
        all.extend(names);
        let alive = settle(&all);
        let mut out = settled;
        for (i, (a, b)) in candidates.iter().enumerate() {
            if let (true, Some(names)) = (alive[earlier + i], all[earlier + i].take()) {
                self.from.set(*a, Standing::Unchanged(self.pairs));
                self.to.set(*b, Standing::Unchanged(self.pairs));
                self.pairs += 1;
                self.units.push((*a, *b));
                out.push(((*a, *b), names));
            }
        }
        out
    }

    /// Where a pair's unit is in one version's input: its file, numbered
    /// among that version's files, and the byte it starts at.
    pub fn place(&self, to_side: bool, pair: u32) -> Option<(u32, u32)> {
        let (from, to) = self.units.get(pair as usize)?;
        let (side, unit) = if to_side {
            (&self.to, to)
        } else {
            (&self.from, from)
        };
        let start = side.files[unit.0 as usize].units[unit.1 as usize].start;
        Some((unit.0, start))
    }

    /// Whether the input has a pair's unit in another chunk than it had.
    /// Its two files are not each other's partner, and at least one of
    /// them has a partner: with no partner on either side nothing says
    /// which file is which.
    pub fn changed_chunk(&self, pair: u32) -> bool {
        let Some((from, to)) = self.units.get(pair as usize) else {
            return false;
        };
        let was = self.from.partner[from.0 as usize];
        let is = self.to.partner[to.0 as usize];
        was != Some(to.0) && (was.is_some() || is.is_some())
    }

    /// `(paired, from files, to files)`.
    pub fn file_counts(&self) -> (usize, usize, usize) {
        let paired = self.from.partner.iter().flatten().count();
        (paired, self.from.files.len(), self.to.files.len())
    }

    /// The files with no paired file, each with its unit count.
    pub fn unpaired_files(&self, to_side: bool) -> Vec<(&str, usize)> {
        let side = if to_side { &self.to } else { &self.from };
        let files = side.files.iter().zip(&side.partner);
        let open = files.filter(|(_, partner)| partner.is_none());
        open.map(|(f, _)| (f.name.as_str(), f.units.len()))
            .collect()
    }

    /// Every paired input file with its partner, `(from, to)`.
    pub fn paired_files(&self) -> Vec<(&str, &str)> {
        let files = self.from.files.iter().zip(&self.from.partner);
        files
            .filter_map(|(f, partner)| {
                let to = &self.to.files[(*partner)? as usize];
                Some((f.name.as_str(), to.name.as_str()))
            })
            .collect()
    }

    /// Whether any unit of an input file is paired with a unit of the
    /// other version.
    pub fn has_unchanged_code(&self, to_side: bool, name: &str) -> bool {
        let side = if to_side { &self.to } else { &self.from };
        side.by_name.get(name).is_some_and(|f| {
            let units = side.standing[*f].iter();
            units
                .into_iter()
                .any(|s| matches!(s, Standing::Unchanged(_)))
        })
    }

    /// The other version's file an input file is paired with.
    pub fn paired_file(&self, to_side: bool, name: &str) -> Option<&str> {
        let (side, other) = if to_side {
            (&self.to, &self.from)
        } else {
            (&self.from, &self.to)
        };
        let partner = side.partner[*side.by_name.get(name)?]?;
        Some(other.files[partner as usize].name.as_str())
    }
}

#[cfg(test)]
#[path = "truth_test.rs"]
mod truth_test;
