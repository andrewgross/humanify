//! Where a file's startup statements are written: where the previous
//! tree had them.
//!
//! The chunk linker gathers each input chunk's load-time statements in
//! one startup function. When the bundler moves code to another chunk,
//! its statements run in another startup function. Their text stays
//! where it stood: the function that held them is cut there and goes on
//! in a part it calls as its last statement. Every startup function
//! still runs its statements in the input's order.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::align::unmoved;
use crate::layout_record::{Layout, NEXT_PART, START_LIST, STARTUP, STARTUP_PART, Unit};

/// A function of the previous tree's file that holds startup statements.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PriorFunction {
    /// The name it is declared under.
    pub name: String,
    /// The startup function it is, or is a later part of.
    pub init: String,
    /// It is the startup function itself, not a later part.
    pub head: bool,
}

/// The startup statements of one file of the previous tree, in written
/// order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PriorFile {
    pub functions: Vec<PriorFunction>,
    /// Each statement's function and its text ([`statement_key`]).
    pub statements: Vec<(usize, String)>,
}

/// The previous tree's startup statements, by file.
pub type PriorStartup = BTreeMap<String, PriorFile>;

/// A startup function of the file being written: its name and the text
/// of each statement ([`statement_key`]), in the order they run.
pub struct Startup<'a> {
    pub name: &'a str,
    pub statements: Vec<String>,
}

/// A run of one startup function's statements written together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Which of the file's startup functions.
    pub init: usize,
    /// Its statements `from..to`.
    pub from: usize,
    pub to: usize,
    /// The function it is written as; `None`: the startup function.
    pub name: Option<String>,
    /// The part it calls as its last statement.
    pub next: Option<String>,
}

/// What a run did with its startup statements
/// (`.humanify/placement-stats.json`, `startupPlaces`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupCounts {
    /// Files with a startup function written in pieces or at another
    /// place than its own.
    pub files: u64,
    /// Startup functions written in more than one piece.
    pub functions_in_pieces: u64,
    /// The pieces of those functions.
    pub pieces: u64,
    /// Files left as they were because the load does not allow the
    /// order their startup functions would stand in.
    pub files_held_by_load_order: u64,
}

impl StartupCounts {
    /// Nothing was written apart and no file was held.
    pub fn is_empty(&self) -> bool {
        *self == StartupCounts::default()
    }
}

/// A statement's text as both trees are compared: its lines without
/// their indentation.
pub fn statement_key(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_start).collect();
    lines.join("\n")
}

/// The name a statement sets, when it is an assignment to a name or
/// to a name of another file (`x = …`, `file.x = …`).
fn assigned_name(key: &str) -> Option<&str> {
    let first = key.lines().next()?;
    let (target, _) = first.split_once(" = ")?;
    let word = |w: &str| {
        !w.is_empty()
            && !w.starts_with(|c: char| c.is_ascii_digit())
            && w.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
    };
    let mut words = target.split('.');
    let (one, two, more) = (words.next()?, words.next(), words.next());
    match (two, more) {
        (None, _) => word(one).then_some(one),
        (Some(name), None) => (word(one) && word(name)).then_some(name),
        _ => None,
    }
}

/// Where each key stands in a list, for the keys that stand there once.
fn once<'k>(keys: impl Iterator<Item = Option<&'k str>>) -> HashMap<&'k str, usize> {
    let mut found: HashMap<&str, Option<usize>> = HashMap::new();
    for (at, key) in keys.enumerate() {
        if let Some(key) = key {
            found
                .entry(key)
                .and_modify(|seen| *seen = None)
                .or_insert(Some(at));
        }
    }
    let single = found.into_iter();
    single.filter_map(|(key, at)| Some((key, at?))).collect()
}

/// Per statement of the file being written (functions in order, then
/// statements): the previous statement it is. A text that stands once
/// on each side is that statement; a statement left over is the one
/// previous statement left over that sets the name it sets.
fn claims(inits: &[Startup<'_>], prior: &PriorFile) -> Vec<Option<usize>> {
    let fresh: Vec<&str> = inits
        .iter()
        .flat_map(|i| i.statements.iter().map(String::as_str))
        .collect();
    let before: Vec<&str> = prior.statements.iter().map(|s| s.1.as_str()).collect();
    let fresh_at = once(fresh.iter().map(|k| Some(*k)));
    let before_at = once(before.iter().map(|k| Some(*k)));
    let mut out: Vec<Option<usize>> = fresh
        .iter()
        .map(|key| {
            let at = before_at.get(key).copied();
            at.filter(|_| fresh_at.contains_key(key))
        })
        .collect();
    let mut taken: HashSet<usize> = out.iter().flatten().copied().collect();
    let fresh_names = once(
        fresh
            .iter()
            .zip(&out)
            .map(|(key, claim)| claim.is_none().then(|| assigned_name(key)).flatten()),
    );
    let before_names = once(
        before
            .iter()
            .enumerate()
            .map(|(at, key)| (!taken.contains(&at)).then(|| assigned_name(key)).flatten()),
    );
    for (at, key) in fresh.iter().enumerate() {
        let name = assigned_name(key).filter(|_| out[at].is_none());
        let named = name.filter(|n| fresh_names.contains_key(n));
        if let Some(found) = named.and_then(|n| before_names.get(n).copied())
            && taken.insert(found)
        {
            out[at] = Some(found);
        }
    }
    out
}

/// The previous startup function of each previous function, numbered by
/// first appearance.
fn prior_inits(prior: &PriorFile) -> Vec<usize> {
    let mut ids: HashMap<&str, usize> = HashMap::new();
    let mut out = Vec::with_capacity(prior.functions.len());
    for function in &prior.functions {
        let next = ids.len();
        out.push(*ids.entry(function.init.as_str()).or_insert(next));
    }
    out
}

/// One startup function's statements against the previous tree.
struct Seen<'a> {
    /// Per statement: the previous statement it is.
    claims: &'a [Option<usize>],
    /// Per statement: the previous startup function it stood in.
    origins: Vec<Option<usize>>,
    /// The previous startup function this function is.
    home: Option<usize>,
}

impl Seen<'_> {
    /// The statements whose previous place is kept: per previous
    /// startup function, a longest run of statements in rising previous
    /// order.
    fn anchors(&self) -> Vec<bool> {
        let mut kept = vec![false; self.claims.len()];
        let mut classes: Vec<usize> = self.origins.iter().flatten().copied().collect();
        classes.sort_unstable();
        classes.dedup();
        for class in classes {
            let ranks: Vec<Option<i64>> = self
                .claims
                .iter()
                .zip(&self.origins)
                .map(|(claim, origin)| claim.filter(|_| *origin == Some(class)).map(|c| c as i64))
                .collect();
            for (at, held) in unmoved(&ranks).into_iter().enumerate() {
                kept[at] |= held;
            }
        }
        kept
    }

    /// Per statement, the anchor of its own previous function that
    /// follows it, as a sort position.
    fn following(&self, anchors: &[bool]) -> Vec<Option<i64>> {
        let mut next: HashMap<usize, i64> = HashMap::new();
        let mut out = vec![None; self.claims.len()];
        for at in (0..self.claims.len()).rev() {
            let (Some(claim), Some(origin)) = (self.claims[at], self.origins[at]) else {
                continue;
            };
            if anchors[at] {
                next.insert(origin, 2 * claim as i64);
            }
            out[at] = next.get(&origin).copied();
        }
        out
    }

    /// Per statement, the next statement at or after it that is an
    /// anchor of this function's own previous function, as a sort
    /// position.
    fn next_at_home(&self, anchors: &[bool]) -> Vec<Option<i64>> {
        let mut next = None;
        let mut out = vec![None; self.claims.len()];
        for at in (0..self.claims.len()).rev() {
            if anchors[at] && self.origins[at] == self.home {
                next = self.claims[at].map(|claim| 2 * claim as i64);
            }
            out[at] = next;
        }
        out
    }

    /// Each statement's sort position among the file's startup
    /// statements: an anchor's is its previous place; a statement that
    /// changed order inside its function follows the anchor of that
    /// function before it; a new statement follows the last statement
    /// before it that stood in this function's own previous function
    /// (the statement before it when this function is no previous one).
    /// `None`: the function has no statement of the previous tree.
    fn positions(&self) -> Option<Vec<i64>> {
        let anchors = self.anchors();
        let first = (0..anchors.len()).find(|at| anchors[*at])?;
        let lead = 2 * self.claims[first]? as i64 - 1;
        let following = self.following(&anchors);
        let next_at_home = self.next_at_home(&anchors);
        let mut last: HashMap<usize, i64> = HashMap::new();
        let mut at_home: Option<i64> = None;
        let mut out: Vec<i64> = Vec::with_capacity(anchors.len());
        for at in 0..anchors.len() {
            let before = out.last().map_or(lead, |b| *b | 1);
            let position = match (self.claims[at], self.origins[at]) {
                (Some(claim), Some(origin)) if anchors[at] => {
                    last.insert(origin, 2 * claim as i64 + 1);
                    2 * claim as i64
                }
                (_, Some(origin)) => match (last.get(&origin), following[at]) {
                    (Some(after), _) => *after,
                    (None, Some(next)) => next - 1,
                    (None, None) => before,
                },
                _ if self.home.is_none() => before,
                _ => match (at_home, next_at_home[at]) {
                    (Some(own), _) => own | 1,
                    (None, Some(next)) => next - 1,
                    (None, None) => before,
                },
            };
            if self.origins[at].is_some() && self.origins[at] == self.home {
                at_home = Some(position);
            }
            out.push(position);
        }
        Some(out)
    }
}

/// A run of one function's statements that stand together in the file
/// and run one after the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    init: usize,
    from: usize,
    to: usize,
}

/// The file's startup statements in written order, as runs.
fn runs(positions: &[Option<Vec<i64>>]) -> Vec<Run> {
    let mut all: Vec<(i64, usize, usize)> = Vec::new();
    for (init, of_init) in positions.iter().enumerate() {
        let listed = of_init.iter().flatten().enumerate();
        all.extend(listed.map(|(at, position)| (*position, init, at)));
    }
    all.sort_unstable();
    let mut out: Vec<Run> = Vec::new();
    for (_, init, at) in all {
        match out.last_mut() {
            Some(run) if run.init == init && run.to == at => run.to = at + 1,
            _ => out.push(Run {
                init,
                from: at,
                to: at + 1,
            }),
        }
    }
    out
}

/// Per previous startup function, the function being written that is
/// it: each holds more of the other's statements than any other does,
/// the function of the same name first when two hold as many.
fn same_functions(
    inits: &[Startup<'_>],
    prior: &PriorFile,
    prior_init: &[usize],
    claims: &[Option<usize>],
) -> BTreeMap<usize, usize> {
    let mut named: HashMap<usize, &str> = HashMap::new();
    for (function, init) in prior.functions.iter().zip(prior_init) {
        named.entry(*init).or_insert(function.init.as_str());
    }
    let mut votes: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut at = 0;
    for (init, startup) in inits.iter().enumerate() {
        for claim in claims[at..at + startup.statements.len()].iter().flatten() {
            let before = prior_init[prior.statements[*claim].0];
            *votes.entry((init, before)).or_insert(0) += 1;
        }
        at += startup.statements.len();
    }
    let mut ranked: Vec<((usize, usize), usize)> = votes.into_iter().collect();
    let renamed = |(init, before): &(usize, usize)| named.get(before) != Some(&inits[*init].name);
    ranked.sort_by_key(|(pair, count)| (std::cmp::Reverse(*count), renamed(pair), *pair));
    let (mut of_fresh, mut of_before) = (HashMap::new(), BTreeMap::new());
    for ((init, before), _) in ranked {
        of_fresh.entry(init).or_insert(before);
        of_before.entry(before).or_insert(init);
    }
    of_before.retain(|before, init| of_fresh.get(init) == Some(before));
    of_before
}

/// What the previous tree says about the file being written.
struct Reading<'a> {
    prior: &'a PriorFile,
    /// Per previous function, its startup function's number.
    prior_init: Vec<usize>,
    /// Per function being written: where its first statement is in
    /// `claims`.
    starts: Vec<usize>,
    claims: Vec<Option<usize>>,
    positions: Vec<Option<Vec<i64>>>,
    /// Per previous startup function, the function being written that
    /// is it ([`same_functions`]).
    same: BTreeMap<usize, usize>,
}

impl<'a> Reading<'a> {
    fn new(inits: &[Startup<'_>], prior: &'a PriorFile) -> Reading<'a> {
        let claims = claims(inits, prior);
        let prior_init = prior_inits(prior);
        let same = same_functions(inits, prior, &prior_init, &claims);
        let mut home: Vec<Option<usize>> = vec![None; inits.len()];
        for (before, init) in &same {
            home[*init] = Some(*before);
        }
        let mut starts = Vec::with_capacity(inits.len());
        let mut positions = Vec::with_capacity(inits.len());
        let mut at = 0;
        for (init, home) in inits.iter().zip(home) {
            let own = &claims[at..at + init.statements.len()];
            let origin = |claim: &Option<usize>| claim.map(|c| prior_init[prior.statements[c].0]);
            let seen = Seen {
                claims: own,
                origins: own.iter().map(origin).collect(),
                home,
            };
            positions.push(seen.positions());
            starts.push(at);
            at += init.statements.len();
        }
        Reading {
            prior,
            prior_init,
            starts,
            claims,
            positions,
            same,
        }
    }

    /// The previous function the first kept statement of a run stood in.
    fn stood_in(&self, run: &Run) -> Option<usize> {
        let positions = self.positions[run.init].as_ref()?;
        let kept = (run.from..run.to).find(|at| positions[*at] % 2 == 0)?;
        let claim = self.claims[self.starts[run.init] + kept]?;
        Some(self.prior.statements[claim].0)
    }

    /// The runs written at each function's place. A run whose first
    /// kept statement stood at the head of a previous startup function
    /// takes the place of the function that is it now; any other run
    /// follows the run before it.
    fn places(&self, runs: &[Run]) -> Vec<Vec<usize>> {
        let same = &self.same;
        let mut seen: HashSet<usize> = HashSet::new();
        let mut at: Vec<Vec<usize>> = vec![Vec::new(); self.starts.len()];
        let mut waiting: Vec<usize> = Vec::new();
        let mut place: Option<usize> = None;
        for (number, run) in runs.iter().enumerate() {
            let head = self.stood_in(run).filter(|f| self.prior.functions[*f].head);
            let before = head.map(|f| self.prior_init[f]);
            let home = before.and_then(|b| same.get(&b).copied().filter(|_| seen.insert(b)));
            if let Some(home) = home {
                at[home].append(&mut waiting);
                place = Some(home);
            }
            match place {
                Some(place) => at[place].push(number),
                None => waiting.push(number),
            }
        }
        if let Some(first) = waiting.first().copied() {
            at[runs[first].init] = waiting;
        }
        at
    }

    /// The name of each run that is not the start of its function: the
    /// previous part its first kept statement stood in, else the first
    /// free number.
    fn names(
        &self,
        inits: &[Startup<'_>],
        runs: &[Run],
        taken: &dyn Fn(&str) -> bool,
    ) -> Vec<Option<String>> {
        let mut used: HashSet<String> = HashSet::new();
        let mut names: Vec<Option<String>> = vec![None; runs.len()];
        for (number, run) in runs.iter().enumerate().filter(|(_, r)| r.from > 0) {
            let part = self.stood_in(run).map(|f| &self.prior.functions[f]);
            let own = part.filter(|p| !p.head && p.init == inits[run.init].name);
            if let Some(part) = own.filter(|p| !taken(&p.name) && used.insert(p.name.clone())) {
                names[number] = Some(part.name.clone());
            }
        }
        used.extend(self.prior.functions.iter().map(|f| f.name.clone()));
        let mut order: Vec<usize> = (0..runs.len()).collect();
        order.sort_by_key(|number| (runs[*number].init, runs[*number].from));
        for number in order {
            let run = &runs[number];
            if run.from == 0 || names[number].is_some() {
                continue;
            }
            let numbered = (2..).map(|k| format!("{}Part{k}", inits[run.init].name));
            let free = numbered
                .into_iter()
                .find(|n| !taken(n) && !used.contains(n));
            used.extend(free.clone());
            names[number] = free;
        }
        names
    }
}

/// The pieces written at each startup function's place, in written
/// order; `None`: every function is written whole at its own place.
pub fn place(
    inits: &[Startup<'_>],
    prior: &PriorFile,
    taken: &dyn Fn(&str) -> bool,
) -> Option<Vec<Vec<Piece>>> {
    let reading = Reading::new(inits, prior);
    let runs = runs(&reading.positions);
    let mut at = reading.places(&runs);
    let whole = |init: usize| Run {
        init,
        from: 0,
        to: inits[init].statements.len(),
    };
    let unchanged = (0..inits.len()).all(|init| match &reading.positions[init] {
        None => true,
        Some(_) => at[init].len() == 1 && runs[at[init][0]] == whole(init),
    });
    if unchanged {
        return None;
    }
    let names = reading.names(inits, &runs, taken);
    let next: HashMap<(usize, usize), &String> = runs
        .iter()
        .zip(&names)
        .filter_map(|(run, name)| Some(((run.init, run.from), name.as_ref()?)))
        .collect();
    let piece = |number: usize| {
        let run = runs[number];
        Piece {
            init: run.init,
            from: run.from,
            to: run.to,
            name: names[number].clone(),
            next: next.get(&(run.init, run.to)).map(|n| (*n).clone()),
        }
    };
    let mut out: Vec<Vec<Piece>> = Vec::with_capacity(inits.len());
    for (init, numbers) in at.iter_mut().enumerate() {
        let mut pieces: Vec<Piece> = numbers.iter().map(|n| piece(*n)).collect();
        if reading.positions[init].is_none() {
            let run = whole(init);
            pieces.insert(
                0,
                Piece {
                    init,
                    from: run.from,
                    to: run.to,
                    name: None,
                    next: None,
                },
            );
        }
        out.push(pieces);
    }
    Some(out)
}

/// One file's startup statements, read from its units and its lines.
fn read_file(units: &[Unit], lines: &[&str]) -> PriorFile {
    let kind = |unit: &Unit, kind: &str| unit.linker.as_deref() == Some(kind);
    let named = |unit: &Unit| unit.names.first().cloned();
    let chunk = |unit: &Unit| unit.at.map(|at| at.0);
    let mut inits: BTreeMap<u32, String> = BTreeMap::new();
    for unit in units.iter().filter(|u| kind(u, STARTUP)) {
        inits.extend(chunk(unit).zip(named(unit)));
    }
    let mut file = PriorFile::default();
    for (at, unit) in units.iter().enumerate() {
        let init = chunk(unit).and_then(|c| inits.get(&c));
        let (Some(name), Some(init)) = (named(unit), init) else {
            continue;
        };
        let head = kind(unit, STARTUP);
        if !(head || kind(unit, STARTUP_PART)) || unit.body.is_empty() {
            continue;
        }
        let closes = units
            .get(at + 1)
            .map_or(lines.len() as u32, |next| next.line - 1);
        let ends = unit.body.iter().skip(1).map(|b| b.line).chain([closes]);
        let function = file.functions.len();
        for (inner, end) in unit.body.iter().zip(ends) {
            let text = lines.get(inner.line as usize - 1..end as usize - 1);
            let listed = kind(inner, START_LIST) || kind(inner, NEXT_PART);
            if let Some(text) = text.filter(|t| !listed && !t.is_empty()) {
                file.statements
                    .push((function, statement_key(&text.join("\n"))));
            }
        }
        file.functions.push(PriorFunction {
            name,
            init: init.clone(),
            head,
        });
    }
    file
}

/// The startup statements each file of a tree holds, read from the
/// tree's layout record and its files (`text_of`).
pub fn read_prior_startup(
    layout: &Layout,
    text_of: impl Fn(&str) -> Option<String>,
) -> PriorStartup {
    let mut out = PriorStartup::new();
    for (path, entry) in &layout.files {
        let startup = |u: &Unit| u.linker.as_deref() == Some(STARTUP) && !u.body.is_empty();
        if *path == layout.named_text || !entry.units.iter().any(startup) {
            continue;
        }
        let Some(text) = text_of(path) else {
            continue;
        };
        let lines: Vec<&str> = text.lines().collect();
        let file = read_file(&entry.units, &lines);
        if !file.statements.is_empty() {
            out.insert(path.clone(), file);
        }
    }
    out
}

#[cfg(test)]
mod startup_place_test;
