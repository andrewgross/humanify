//! Where a file's startup statements are written: where the previous
//! tree had them.
//!
//! The chunk linker gathers each input chunk's load-time statements in
//! one startup function. When the bundler moves code to another chunk,
//! its statements run in another startup function. Their text stays
//! where it stood: the function that held them is cut there and goes on
//! in a part it calls as its last statement. Every startup function
//! still runs its statements in the input's order.
//!
//! A statement may stand in another file than its startup function
//! (the emit decides which, before it writes any text). A file is then
//! given only the statements it holds, each with its number among the
//! function's statements, and a piece that ends before the function
//! does calls the piece that holds the next statement, whichever file
//! that is in. The names of the pieces are given over all files
//! ([`PartNames`]).

use std::collections::{BTreeMap, HashMap, HashSet};

use super::align::unmoved;
use crate::layout_record::{Layout, NEXT_PART, START_LIST, STARTUP, STARTUP_PART, Unit};

/// The fewest lines a run of statements has to be written apart from
/// the statements it runs with (in another file than its startup
/// function, or at its previous place against the order its function
/// runs in). A part costs about ten lines of its own (the function
/// around it, the call of it, the cut of the function on each side and,
/// in another file, its export), and a kept statement saves its lines
/// twice, once on each side of the diff.
pub const PART_MIN_LINES: u32 = 5;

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

impl PriorFile {
    /// Per text of a statement of the file: how many statements have
    /// it, and the function the last of them stands in.
    pub fn texts(&self) -> HashMap<&str, (usize, usize)> {
        let mut out: HashMap<&str, (usize, usize)> = HashMap::new();
        for (function, key) in &self.statements {
            let seen = out.entry(key.as_str()).or_insert((0, *function));
            *seen = (seen.0 + 1, *function);
        }
        out
    }

    /// Per name a statement of the file sets under the name alone
    /// (`x = …`: the file declares it): how many statements set it, and
    /// the function the last of them stands in.
    pub fn sets(&self) -> HashMap<&str, (usize, usize)> {
        let mut out: HashMap<&str, (usize, usize)> = HashMap::new();
        for (function, key) in &self.statements {
            let target = key.lines().next().and_then(|first| first.split_once(" = "));
            let bare =
                target.filter(|(name, _)| !name.contains('.') && assigned_name(key).is_some());
            if let Some((name, _)) = bare {
                let seen = out.entry(name).or_insert((0, *function));
                *seen = (seen.0 + 1, *function);
            }
        }
        out
    }

    /// Every name a statement of the file sets, under the name alone or
    /// through a file (`x = …`, `file.x = …`).
    pub fn names_set(&self) -> impl Iterator<Item = &str> {
        self.statements.iter().filter_map(|s| assigned_name(&s.1))
    }

    /// Function `function` of the file is a later part of the startup
    /// function `init`.
    pub fn is_part_of(&self, function: usize, init: &str) -> bool {
        let part = self.functions.get(function);
        part.is_some_and(|part| !part.head && part.init == init)
    }
}

/// The previous tree's startup statements, by file.
pub type PriorStartup = BTreeMap<String, PriorFile>;

/// A startup function as one file holds it.
pub struct Startup<'a> {
    pub name: &'a str,
    /// The statements this file holds, in the order they run: each
    /// one's number among the function's statements and its text
    /// ([`statement_key`]).
    pub statements: Vec<(usize, String)>,
    /// How many statements the function has in all its files.
    pub count: usize,
    /// The file holds the function's own statement; false: it holds
    /// statements of a function another file starts.
    pub home: bool,
}

impl<'a> Startup<'a> {
    /// A function whose statements all stand in its own file.
    pub fn whole(name: &'a str, statements: Vec<String>) -> Startup<'a> {
        Startup {
            name,
            count: statements.len(),
            statements: statements.into_iter().enumerate().collect(),
            home: true,
        }
    }

    /// Statement `at` of the file runs right after the one before it.
    fn follows(&self, at: usize) -> bool {
        at > 0 && self.statements[at].0 == self.statements[at - 1].0 + 1
    }

    /// The function's statements a run holds, `from..to`.
    fn span(&self, run: &Run) -> (usize, usize) {
        let last = self.statements[run.to - 1].0;
        (self.statements[run.from].0, last + 1)
    }

    /// The runs of a function with no statement of the previous tree:
    /// its statements in the order they run.
    fn segments(&self, init: usize) -> Vec<Run> {
        let mut out: Vec<Run> = Vec::new();
        for at in 0..self.statements.len() {
            match out.last_mut() {
                Some(run) if self.follows(at) => run.to = at + 1,
                _ => out.push(Run {
                    init,
                    from: at,
                    to: at + 1,
                }),
            }
        }
        out
    }
}

/// A run of one startup function's statements written together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Which of the file's startup functions.
    pub init: usize,
    /// The function's statements `from..to`; none (`from == to`): the
    /// startup function of which another file holds the first statement.
    pub from: usize,
    pub to: usize,
    /// The function it is written as; `None`: the startup function.
    pub name: Option<String>,
    /// The part it calls as its last statement: the one that holds
    /// statement `to`, in this file or another.
    pub next: Option<String>,
}

/// One file's pieces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placed {
    /// The pieces written at each startup function's place, in written
    /// order; none at a function the file does not start.
    pub at: Vec<Vec<Piece>>,
    /// Pieces of functions other files start that follow no statement
    /// of this file: written after its last statement.
    pub last: Vec<Piece>,
}

/// The names of the later pieces of every startup function, given file
/// by file: a name stands for one piece in the whole tree.
#[derive(Clone, Debug, Default)]
pub struct PartNames {
    /// Names the previous tree's pieces have: a new piece takes none.
    before: HashSet<String>,
    given: HashSet<String>,
    /// (startup function, the number of the piece's first statement).
    starts: HashMap<(String, usize), String>,
}

impl PartNames {
    /// No name given yet; a new piece takes no name of `prior`.
    pub fn after(prior: Option<&PriorStartup>) -> PartNames {
        let functions = prior.into_iter().flat_map(|p| p.values());
        let before = functions.flat_map(|file| file.functions.iter().map(|f| f.name.clone()));
        PartNames {
            before: before.collect(),
            ..PartNames::default()
        }
    }

    /// The name of the piece of `init` that starts with statement `at`.
    pub fn of(&self, init: &str, at: usize) -> Option<&String> {
        self.starts.get(&(init.to_string(), at))
    }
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
    /// Statements written in the file the previous tree had them in,
    /// which is not the file of their startup function.
    pub statements_kept_in_another_file: u64,
    /// The pieces that hold those statements.
    pub pieces_in_another_file: u64,
    /// Startup functions with a piece in another file.
    pub functions_with_pieces_elsewhere: u64,
    /// Statements that would have been kept in another file and were
    /// not, because the tree's load did not allow it.
    pub statements_held_by_load_order: u64,
    /// Statements the input moved to another startup function, in
    /// another order than they stood, that keep their previous place
    /// as a piece of their own.
    pub statements_kept_out_of_order: u64,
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
        .flat_map(|i| i.statements.iter().map(|s| s.1.as_str()))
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
    /// Per statement: the previous function it stood in (a startup
    /// function or a later part of one).
    origins: Vec<Option<usize>>,
    /// Per statement: the input moved it here from another startup
    /// function.
    moved: Vec<bool>,
    /// Per statement: how many lines it has.
    lines: Vec<u32>,
    /// Per statement: it runs right after the statement before it.
    follows: Vec<bool>,
    /// The previous statements that stand where they stood: the ones
    /// in order in the function that holds them now, in any function
    /// of the file.
    stays: &'a HashSet<usize>,
    /// Per previous statement: the previous function it stood in.
    stood: &'a [(usize, String)],
}

impl Seen<'_> {
    /// Per previous function (a startup function or one of its parts),
    /// a longest run of statements in rising previous order.
    fn in_order(&self) -> Vec<bool> {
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

    /// The statements whose previous place is kept: the ones in order
    /// ([`Seen::in_order`]) and the long runs the input moved here
    /// ([`Seen::keep_moved_runs`]).
    fn anchors(&self) -> Vec<bool> {
        let mut kept = self.in_order();
        self.keep_moved_runs(&mut kept);
        kept
    }

    /// How many statements keep their place only as a moved run
    /// ([`Seen::keep_moved_runs`]).
    fn kept_out_of_order(&self) -> u64 {
        let in_order = self.in_order();
        let kept = self.anchors();
        let apart = kept
            .iter()
            .zip(&in_order)
            .filter(|(now, was)| **now && !**was);
        apart.count() as u64
    }

    /// Statement `at` goes on the run of the statement before it: both
    /// came from one previous function, where they stood one after the
    /// other, and run one after the other.
    fn goes_on(&self, at: usize) -> bool {
        let together = self.claims[at - 1].map(|claim| claim + 1) == self.claims[at];
        self.follows[at] && together && self.origins[at] == self.origins[at - 1]
    }

    /// The statement that stood right before `first` or right after
    /// `last` in their previous function stands where it stood.
    fn beside_a_kept_statement(&self, first: usize, last: usize) -> bool {
        let function = self.stood[first].0;
        let stays = |at: Option<usize>| {
            let there = at.filter(|at| self.stood.get(*at).is_some_and(|s| s.0 == function));
            there.is_some_and(|at| self.stays.contains(&at))
        };
        stays(first.checked_sub(1)) || stays(Some(last + 1))
    }

    /// A run of statements the input moved here from another startup
    /// function, in another order than the rest of them, keeps its
    /// previous place too when it has [`PART_MIN_LINES`] lines and a
    /// statement beside it still stands there
    /// ([`Seen::beside_a_kept_statement`]): it is written there as a
    /// piece of its own. A shorter run follows the order its function
    /// runs in, and so does one whose neighbours both left, which has
    /// no place to keep.
    fn keep_moved_runs(&self, kept: &mut [bool]) {
        let loose = |at: usize, kept: &[bool]| self.moved[at] && !kept[at];
        let mut from = 0;
        while from < kept.len() {
            let mut to = from + 1;
            if loose(from, kept) {
                while to < kept.len() && loose(to, kept) && self.goes_on(to) {
                    to += 1;
                }
                let lines: u32 = self.lines[from..to].iter().sum();
                let ends = self.claims[from].zip(self.claims[to - 1]);
                let beside = ends.is_some_and(|(a, b)| self.beside_a_kept_statement(a, b));
                if lines >= PART_MIN_LINES && beside {
                    kept[from..to].fill(true);
                }
            }
            from = to;
        }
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

    /// Each statement's sort position among the file's startup
    /// statements: an anchor's is its previous place; a statement that
    /// changed order inside its function follows the anchor of that
    /// function before it; a new statement follows the statement before
    /// it. `None`: the function has no statement of the previous tree.
    fn positions(&self) -> Option<Vec<i64>> {
        let anchors = self.anchors();
        let first = (0..anchors.len()).find(|at| anchors[*at])?;
        let lead = 2 * self.claims[first]? as i64 - 1;
        let following = self.following(&anchors);
        let mut last: HashMap<usize, i64> = HashMap::new();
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
                _ => before,
            };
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

/// The file's startup statements in written order, as runs. `from` and
/// `to` count the statements the file holds of the function.
fn runs(inits: &[Startup<'_>], positions: &[Option<Vec<i64>>]) -> Vec<Run> {
    let mut all: Vec<(i64, usize, usize)> = Vec::new();
    for (init, of_init) in positions.iter().enumerate() {
        let listed = of_init.iter().flatten().enumerate();
        all.extend(listed.map(|(at, position)| (*position, init, at)));
    }
    all.sort_unstable();
    let mut out: Vec<Run> = Vec::new();
    for (_, init, at) in all {
        match out.last_mut() {
            Some(run) if run.init == init && run.to == at && inits[init].follows(at) => {
                run.to = at + 1;
            }
            _ => out.push(Run {
                init,
                from: at,
                to: at + 1,
            }),
        }
    }
    out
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
    /// Per previous startup function, the function this file starts
    /// that is it ([`Reading::same_function`]).
    same: HashMap<usize, usize>,
    positions: Vec<Option<Vec<i64>>>,
    /// Statements that keep their place as a moved run.
    kept_out_of_order: u64,
}

impl<'a> Reading<'a> {
    fn new(inits: &[Startup<'_>], prior: &'a PriorFile) -> Reading<'a> {
        let claims = claims(inits, prior);
        let prior_init = prior_inits(prior);
        let mut starts = Vec::with_capacity(inits.len());
        let mut at = 0;
        for init in inits {
            starts.push(at);
            at += init.statements.len();
        }
        let mut reading = Reading {
            prior,
            prior_init,
            starts,
            claims,
            same: HashMap::new(),
            positions: Vec::new(),
            kept_out_of_order: 0,
        };
        reading.same = reading.same_function(inits);
        let none = HashSet::new();
        let mut stays: HashSet<usize> = HashSet::new();
        for init in 0..inits.len() {
            let seen = reading.seen(inits, init, &none);
            let claims = seen.claims.iter().zip(seen.in_order());
            stays.extend(claims.filter_map(|(claim, kept)| claim.filter(|_| kept)));
        }
        for init in 0..inits.len() {
            let seen = reading.seen(inits, init, &stays);
            let (positions, apart) = (seen.positions(), seen.kept_out_of_order());
            reading.kept_out_of_order += positions.as_ref().map_or(0, |_| apart);
            reading.positions.push(positions);
        }
        reading
    }

    /// The statements of function `init` against the previous tree.
    /// `stays`: the previous statements that stand where they stood.
    fn seen<'r>(
        &'r self,
        inits: &[Startup<'_>],
        init: usize,
        stays: &'r HashSet<usize>,
    ) -> Seen<'r> {
        let startup = &inits[init];
        let start = self.starts[init];
        let claims = &self.claims[start..start + startup.statements.len()];
        let origin = |claim: &Option<usize>| claim.map(|c| self.prior.statements[c].0);
        let origins: Vec<Option<usize>> = claims.iter().map(origin).collect();
        // A statement of the function this one was, or of a part of it,
        // was not moved.
        let own = |function: usize| {
            let was = self.same.get(&self.prior_init[function]);
            was == Some(&init) || self.prior.functions[function].init == startup.name
        };
        Seen {
            claims,
            moved: origins.iter().map(|o| o.is_some_and(|f| !own(f))).collect(),
            origins,
            lines: (startup.statements.iter())
                .map(|s| s.1.lines().count() as u32)
                .collect(),
            follows: (0..claims.len()).map(|at| startup.follows(at)).collect(),
            stays,
            stood: &self.prior.statements,
        }
    }

    /// The previous function the first kept statement of a run stood in.
    fn stood_in(&self, run: &Run) -> Option<usize> {
        let positions = self.positions[run.init].as_ref()?;
        let kept = (run.from..run.to).find(|at| positions[*at] % 2 == 0)?;
        let claim = self.claims[self.starts[run.init] + kept]?;
        Some(self.prior.statements[claim].0)
    }

    /// The previous functions the statements of a run stood in, in the
    /// order the run holds them.
    fn all_stood_in<'r>(&'r self, run: &Run) -> impl Iterator<Item = usize> + 'r {
        let start = self.starts[run.init];
        let claims = self.claims[start + run.from..start + run.to].iter();
        claims
            .flatten()
            .map(|claim| self.prior.statements[*claim].0)
    }

    /// Per previous startup function, the function this file starts
    /// that is it: the one that has its name and holds a statement of
    /// it, because the file's statements are ordered by name
    /// ([`super::align`]) and that function stands at the previous
    /// place. A previous function whose name no function has is the
    /// function that holds more of its statements than any other does,
    /// when it holds more of that function's than any other does.
    fn same_function(&self, inits: &[Startup<'_>]) -> HashMap<usize, usize> {
        let mut named: HashMap<usize, &str> = HashMap::new();
        for (function, init) in self.prior.functions.iter().zip(&self.prior_init) {
            named.entry(*init).or_insert(function.init.as_str());
        }
        let mut votes: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for (init, start) in self.starts.iter().enumerate() {
            let end = self
                .starts
                .get(init + 1)
                .copied()
                .unwrap_or(self.claims.len());
            let claims = self.claims[*start..end].iter().flatten();
            for claim in claims.filter(|_| inits[init].home) {
                let before = self.prior_init[self.prior.statements[*claim].0];
                *votes.entry((init, before)).or_insert(0) += 1;
            }
        }
        let mut ranked: Vec<((usize, usize), usize)> = votes.into_iter().collect();
        let renamed =
            |(init, before): &(usize, usize)| named.get(before) != Some(&inits[*init].name);
        ranked.sort_by_key(|(pair, count)| (renamed(pair), std::cmp::Reverse(*count), *pair));
        let (mut of_fresh, mut of_before) = (HashMap::new(), HashMap::new());
        for ((init, before), _) in ranked {
            of_fresh.entry(init).or_insert(before);
            of_before.entry(before).or_insert(init);
        }
        of_before.retain(|before, init| of_fresh.get(init) == Some(before));
        of_before
    }

    /// The runs written at each function's place, and the runs written
    /// last. A run whose first kept statement stood at the head of a
    /// previous startup function takes the place of the function that
    /// is it now; any other run follows the run before it. Runs before
    /// the first place stand at their own function's place, or last
    /// when another file starts it.
    fn places(&self, inits: &[Startup<'_>], runs: &[Run]) -> (Vec<Vec<usize>>, Vec<usize>) {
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
        let own = waiting.first().map(|first| runs[*first].init);
        match own.filter(|init| inits[*init].home) {
            Some(init) => at[init] = waiting,
            None => return (at, waiting),
        }
        (at, Vec::new())
    }
}

/// One file's startup statements placed, before its pieces are named.
pub struct FilePlaces<'a> {
    reading: Reading<'a>,
    runs: Vec<Run>,
    /// The runs written at each function's place.
    at: Vec<Vec<usize>>,
    /// The runs written after the file's last statement.
    last: Vec<usize>,
}

/// Where the startup statements a file holds are written, after the
/// previous tree's file (`prior`).
pub fn read_places<'a>(inits: &[Startup<'_>], prior: &'a PriorFile) -> FilePlaces<'a> {
    let reading = Reading::new(inits, prior);
    let mut runs = runs(inits, &reading.positions);
    let (mut at, mut last) = reading.places(inits, &runs);
    for (init, startup) in inits.iter().enumerate() {
        if reading.positions[init].is_some() {
            continue;
        }
        let own = startup.segments(init);
        let numbers = runs.len()..runs.len() + own.len();
        runs.extend(own);
        match startup.home {
            true => {
                at[init].splice(0..0, numbers);
            }
            false => last.extend(numbers),
        }
    }
    FilePlaces {
        reading,
        runs,
        at,
        last,
    }
}

impl FilePlaces<'_> {
    /// How many statements keep their previous place against the order
    /// their function runs in ([`StartupCounts::statements_kept_out_of_order`]).
    pub fn kept_out_of_order(&self) -> u64 {
        self.reading.kept_out_of_order
    }

    /// The run starts its startup function in the function's own file.
    fn is_head(&self, inits: &[Startup<'_>], run: &Run) -> bool {
        let startup = &inits[run.init];
        startup.home && startup.span(run).0 == 0
    }

    /// Every function is whole in this file and stands at its own place.
    fn unchanged(&self, inits: &[Startup<'_>]) -> bool {
        let whole = |init: usize| Run {
            init,
            from: 0,
            to: inits[init].count,
        };
        let own_place = |init: usize| {
            let complete = inits[init].home && inits[init].statements.len() == inits[init].count;
            complete && self.at[init].len() == 1 && self.runs[self.at[init][0]] == whole(init)
        };
        self.last.is_empty() && (0..inits.len()).all(own_place)
    }

    /// Name every run that is not the start of its function in the
    /// function's own file: the previous part its first kept statement
    /// stood in; else a previous part one of its statements stood in,
    /// when no run has that name; else the first free number. `taken`:
    /// a name the program uses.
    pub fn name(&self, inits: &[Startup<'_>], taken: &dyn Fn(&str) -> bool, names: &mut PartNames) {
        if self.unchanged(inits) {
            return;
        }
        let key = |run: &Run| {
            (
                inits[run.init].name.to_string(),
                inits[run.init].span(run).0,
            )
        };
        let later = |run: &&Run| !self.is_head(inits, run);
        let keep = |run: &Run, stood: &mut dyn Iterator<Item = usize>, names: &mut PartNames| {
            let mut parts = stood.map(|f| &self.reading.prior.functions[f]);
            let own = |p: &&PriorFunction| !p.head && p.init == inits[run.init].name;
            let free = |p: &&PriorFunction| !taken(&p.name) && !names.given.contains(&p.name);
            if let Some(part) = parts.find(|p| own(p) && free(p)) {
                names.given.insert(part.name.clone());
                names.starts.insert(key(run), part.name.clone());
            }
        };
        for run in self.runs.iter().filter(later) {
            keep(run, &mut self.reading.stood_in(run).into_iter(), names);
        }
        for run in self.runs.iter().filter(later) {
            if !names.starts.contains_key(&key(run)) {
                keep(run, &mut self.reading.all_stood_in(run), names);
            }
        }
        let mut order: Vec<&Run> = self.runs.iter().filter(later).collect();
        order.sort_by_key(|run| key(run));
        for run in order {
            if names.starts.contains_key(&key(run)) {
                continue;
            }
            let numbered = (2..).map(|k| format!("{}Part{k}", inits[run.init].name));
            let free =
                |n: &String| !taken(n) && !names.given.contains(n) && !names.before.contains(n);
            if let Some(name) = numbered.into_iter().find(free) {
                names.given.insert(name.clone());
                names.starts.insert(key(run), name);
            }
        }
    }

    /// The file's pieces, once every file's are named; `None`: every
    /// function is written whole at its own place.
    pub fn pieces(&self, inits: &[Startup<'_>], names: &PartNames) -> Option<Placed> {
        if self.unchanged(inits) {
            return None;
        }
        let piece = |number: &usize| {
            let run = &self.runs[*number];
            let startup = &inits[run.init];
            let (from, to) = startup.span(run);
            let named = |at: usize| names.of(startup.name, at).cloned();
            Piece {
                init: run.init,
                from,
                to,
                name: named(from).filter(|_| !self.is_head(inits, run)),
                next: named(to).filter(|_| to < startup.count),
            }
        };
        let mut at: Vec<Vec<Piece>> = self
            .at
            .iter()
            .map(|numbers| numbers.iter().map(piece).collect())
            .collect();
        let started: HashSet<usize> = self
            .runs
            .iter()
            .filter(|run| self.is_head(inits, run))
            .map(|run| run.init)
            .collect();
        for (init, startup) in inits.iter().enumerate() {
            if startup.home && !started.contains(&init) {
                let head = Piece {
                    init,
                    from: 0,
                    to: 0,
                    name: None,
                    next: names.of(startup.name, 0).cloned(),
                };
                at[init].insert(0, head);
            }
        }
        Some(Placed {
            at,
            last: self.last.iter().map(piece).collect(),
        })
    }
}

/// One file's pieces by itself: the pieces written at each startup
/// function's place, in written order; `None`: every function is
/// written whole at its own place.
pub fn place(
    inits: &[Startup<'_>],
    prior: &PriorFile,
    taken: &dyn Fn(&str) -> bool,
) -> Option<Placed> {
    let places = read_places(inits, prior);
    let mut names = PartNames {
        before: prior.functions.iter().map(|f| f.name.clone()).collect(),
        ..PartNames::default()
    };
    places.name(inits, taken, &mut names);
    places.pieces(inits, &names)
}

/// One file's startup statements, read from its units and its lines.
/// `inits`: the name of each input file's startup function.
fn read_file(units: &[Unit], lines: &[&str], inits: &BTreeMap<u32, String>) -> PriorFile {
    let kind = |unit: &Unit, kind: &str| unit.linker.as_deref() == Some(kind);
    let named = |unit: &Unit| unit.names.first().cloned();
    let chunk = |unit: &Unit| unit.at.map(|at| at.0);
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
    let kind = |u: &Unit, kind: &str| u.linker.as_deref() == Some(kind);
    let split = || layout.files.iter().filter(|f| *f.0 != layout.named_text);
    let mut inits: BTreeMap<u32, String> = BTreeMap::new();
    for unit in split()
        .flat_map(|f| &f.1.units)
        .filter(|u| kind(u, STARTUP))
    {
        let chunk = unit.at.map(|at| at.0);
        inits.extend(chunk.zip(unit.names.first().cloned()));
    }
    let mut out = PriorStartup::new();
    for (path, entry) in split() {
        let holds = |u: &Unit| (kind(u, STARTUP) || kind(u, STARTUP_PART)) && !u.body.is_empty();
        if !entry.units.iter().any(holds) {
            continue;
        }
        let Some(text) = text_of(path) else {
            continue;
        };
        let lines: Vec<&str> = text.lines().collect();
        let file = read_file(&entry.units, &lines, &inits);
        if !file.statements.is_empty() {
            out.insert(path.clone(), file);
        }
    }
    out
}

#[cfg(test)]
mod startup_place_test;
