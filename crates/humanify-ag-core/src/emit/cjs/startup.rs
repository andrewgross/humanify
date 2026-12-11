//! A startup function written in pieces, each where the previous tree
//! had its statements ([`crate::emit::startup_place`]).
//!
//! The first piece is the startup function itself, cut after its last
//! statement there; every later piece is a function declaration the
//! piece before it calls as its last statement. A declaration is
//! hoisted, so a piece may stand anywhere in the file; only the
//! startup functions themselves keep the order the load allows
//! ([`order_respecting_load_order`]).
//!
//! A piece may stand in another file than its startup function. A
//! statement `x = …` whose `x` another file declares is written in that
//! file when the previous tree's file sets `x` in one startup statement
//! ([`Plan::host_startup_statements`]): the input moved the statement
//! to another startup function, and its text stays where it was.
//! A statement beside it that sets no name goes with it when that file's
//! previous text holds the statement as the bundle has it, and so does
//! one that sets a name the file declares and no startup statement of
//! the previous tree sets (its binding took a new name). The
//! file exports the piece, and the piece before it calls it through the
//! file's require like any other name of another file. Which file a
//! statement is written in is decided before any reference is
//! rewritten, so a name is qualified for the file its text is in.

use std::collections::{BTreeMap, HashMap, HashSet};

use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionBody, AssignmentOperator, AssignmentTarget, Expression, Statement,
};
use oxc_span::GetSpan;

use crate::babel_view::parent;
use crate::emit::load_order::order_respecting_load_order;
use crate::emit::startup_place::{
    FilePlaces, PartNames, Piece, Placed, PriorFile, Startup, StartupCounts, read_places,
    statement_key,
};

use super::{
    BindingKind, Edit, EmitError, PartLines, Plan, init_function, reindented, stmt_index_of,
};

/// A startup function the emit may write in pieces.
pub(super) struct StartupBody<'a> {
    stmt: usize,
    name: &'a str,
    /// Its statements after its start list.
    spans: Vec<(u32, u32)>,
    /// Where the text before its first such statement ends.
    lead: u32,
    /// The closing brace of its body.
    close: u32,
}

/// The files the statements of one startup function are written in.
pub(super) struct Hosted {
    /// The function's statements after its start list.
    spans: Vec<(u32, u32)>,
    /// The file each is written in.
    files: Vec<usize>,
}

impl Hosted {
    /// The file of the statement `pos` is in; `None`: `pos` is in none.
    pub(super) fn file_at(&self, pos: u32) -> Option<usize> {
        let at = self.spans.partition_point(|span| span.1 <= pos);
        let span = self.spans.get(at)?;
        (span.0 <= pos).then(|| self.files[at])
    }
}

/// A piece of a startup function calls the piece that follows it, which
/// stands in another file.
pub(super) struct PartCall {
    /// The startup function's statement.
    pub stmt: usize,
    /// The file of the calling piece and of the called one.
    pub from: usize,
    pub to: usize,
    /// A position in the calling piece's text.
    pub at: u32,
    /// The number of the called piece's first statement.
    first: usize,
}

/// The piece of a startup function one entry of a file holds.
pub(super) struct Cut {
    /// The function it is written as; `None`: the startup function.
    name: Option<String>,
    /// What it calls last: the next piece, as this file names it.
    next: Option<String>,
    /// The text of the statement it keeps.
    keep: (u32, u32),
    close: u32,
    nth: u32,
    /// The function has pieces in more than one file.
    apart: bool,
}

/// One statement of a file as written: whole, or a piece of it.
pub(super) struct Entry {
    pub stmt: usize,
    pub cut: Option<Cut>,
}

impl Entry {
    fn whole(stmt: usize) -> Entry {
        Entry { stmt, cut: None }
    }

    /// The entry starts its statement (it is not a later piece).
    pub(super) fn starts(&self) -> bool {
        self.cut.as_ref().is_none_or(|c| c.name.is_none())
    }
}

/// A startup function as one file holds it.
struct Held {
    stmt: usize,
    /// The file holds the function's own statement.
    home: bool,
    /// The numbers of the statements the file holds.
    at: Vec<usize>,
}

/// One file's startup functions and where their statements go.
struct FilePlan<'p> {
    file: usize,
    held: Vec<Held>,
    places: FilePlaces<'p>,
}

/// The fewest lines a run of statements has to be kept in another file
/// than its startup function. A part costs about ten lines of its own
/// (the function around it, its export, the call of it, and the cut of
/// the function on each side), and a kept statement saves its lines
/// twice, once in each file.
pub const HOSTED_MIN_LINES: u32 = 5;

/// Per file: what its previous startup statements say of a name or of a
/// text ([`PriorFile::sets`], [`PriorFile::texts`]).
type PriorIndex<'s> = HashMap<usize, HashMap<&'s str, (usize, usize)>>;

/// Where a startup statement is written when that is not its
/// function's file.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Host {
    file: usize,
    /// The previous tree has it there in a part of this startup
    /// function.
    was_part: bool,
}

/// What the previous tree's startup statements say, read once.
#[derive(Default)]
struct PriorWords<'s> {
    /// Per file, the names its statements set under the name alone.
    sets: PriorIndex<'s>,
    /// Per file, the texts of its statements.
    texts: PriorIndex<'s>,
    /// Every name a statement of any file sets, under the name alone
    /// or through a file.
    set_anywhere: HashSet<&'s str>,
}

const NO_PRIOR: &PriorFile = &PriorFile {
    functions: Vec::new(),
    statements: Vec::new(),
};

/// The arrow function a startup function runs, with its name, when the
/// arrow takes no parameter and is not async.
fn startup_arrow<'b, 'a>(
    statement: &'b Statement<'a>,
) -> Option<(&'b str, &'b oxc_ast::ast::ArrowFunctionExpression<'a>)> {
    let (name, Expression::ArrowFunctionExpression(arrow)) = init_function(statement)? else {
        return None;
    };
    let plain = !arrow.r#async && arrow.params.items.is_empty() && arrow.params.rest.is_none();
    plain.then_some((name, &**arrow))
}

/// The statements a file's entries start, in written order.
fn starts_of(entries: &[Entry]) -> Vec<usize> {
    let starts = entries.iter().filter(|e| e.starts());
    starts.map(|e| e.stmt).collect()
}

fn declares(statement: &Statement<'_>) -> bool {
    matches!(
        statement,
        Statement::VariableDeclaration(_)
            | Statement::FunctionDeclaration(_)
            | Statement::ClassDeclaration(_)
    )
}

/// The name a statement sets and where the name stands, when the
/// statement is `name = …`.
fn plain_assignment<'b>(statement: &'b Statement<'_>) -> Option<(&'b str, oxc_span::Span)> {
    let Statement::ExpressionStatement(statement) = statement else {
        return None;
    };
    let Expression::AssignmentExpression(assignment) = &statement.expression else {
        return None;
    };
    let AssignmentTarget::AssignmentTargetIdentifier(target) = &assignment.left else {
        return None;
    };
    let plain = assignment.operator == AssignmentOperator::Assign;
    plain.then_some((target.name.as_str(), target.span))
}

impl<'a, 's> Plan<'a, 's> {
    /// The arrows of the startup functions whose meaning a plain
    /// function would change: one that reads `this`, `arguments`,
    /// `super` or `new.target` of the code around it, or returns,
    /// awaits or yields in its own body. By the arrow's first byte.
    fn arrows_that_stay_whole(&self, arrows: &HashSet<u32>) -> HashSet<u32> {
        let mut out = HashSet::new();
        for node in self.nodes.iter() {
            let through_arrows = match node.kind() {
                AstKind::ThisExpression(_) | AstKind::Super(_) | AstKind::NewTarget(_) => true,
                AstKind::IdentifierReference(r) => {
                    if r.name != "arguments" {
                        continue;
                    }
                    true
                }
                AstKind::ReturnStatement(_)
                | AstKind::AwaitExpression(_)
                | AstKind::YieldExpression(_) => false,
                _ => continue,
            };
            out.extend(self.enclosing_startup(node.id(), through_arrows, arrows));
        }
        out
    }

    /// The startup arrow a node belongs to: the nearest function around
    /// it, looking through inner arrows when `through_arrows`.
    fn enclosing_startup(
        &self,
        id: oxc_semantic::NodeId,
        through_arrows: bool,
        arrows: &HashSet<u32>,
    ) -> Option<u32> {
        let mut cur = parent(self.nodes, id);
        while let Some(p) = cur {
            match self.nodes.kind(p) {
                AstKind::Function(_) | AstKind::PropertyDefinition(_) | AstKind::StaticBlock(_) => {
                    return None;
                }
                AstKind::ArrowFunctionExpression(arrow) => {
                    let start = arrow.span.start;
                    if arrows.contains(&start) {
                        return Some(start);
                    }
                    if !through_arrows {
                        return None;
                    }
                }
                _ => {}
            }
            cur = parent(self.nodes, p);
        }
        None
    }

    /// The statements of the startup function at `idx` after its start
    /// list.
    fn own_statements(&self, idx: usize) -> Option<&'a [Statement<'a>]> {
        let (_, arrow) = startup_arrow(&self.statements[idx])?;
        let ArrowFunctionBody::FunctionBody(body) = &arrow.body else {
            return None;
        };
        let listed = self.start_lists[idx].as_ref().map_or(0, |l| l.calls.len());
        body.statements.get(listed..)
    }

    /// The startup function at `idx`, when it may be written in pieces:
    /// an arrow with no parameters whose body declares nothing and has
    /// a statement after its start list.
    fn startup_body(&self, idx: usize) -> Option<(StartupBody<'a>, u32)> {
        let (name, arrow) = startup_arrow(&self.statements[idx])?;
        let ArrowFunctionBody::FunctionBody(body) = &arrow.body else {
            return None;
        };
        let own = self.own_statements(idx)?;
        let fits = body.directives.is_empty() && !own.is_empty() && !own.iter().any(declares);
        let lead = match self.start_lists[idx].as_ref() {
            Some(list) => list.end,
            None => body.span.start + 1,
        };
        let startup = StartupBody {
            stmt: idx,
            name,
            spans: own.iter().map(|s| (s.span().start, s.span().end)).collect(),
            lead,
            close: body.span.end - 1,
        };
        fits.then_some((startup, arrow.span.start))
    }

    /// Every startup function the emit may write in pieces, by its
    /// statement; none without a previous tree's startup statements.
    fn startup_bodies(&self) -> BTreeMap<usize, StartupBody<'a>> {
        let known = self.input.prior_startup.is_some() && !self.input.switches.emit_align_disabled;
        if !known {
            return BTreeMap::new();
        }
        let found: Vec<(StartupBody<'a>, u32)> = (0..self.statements.len())
            .filter_map(|idx| self.startup_body(idx))
            .collect();
        let arrows: HashSet<u32> = found.iter().map(|f| f.1).collect();
        let whole = match arrows.is_empty() {
            true => HashSet::new(),
            false => self.arrows_that_stay_whole(&arrows),
        };
        let cut = found.into_iter().filter(|f| !whole.contains(&f.1));
        cut.map(|f| (f.0.stmt, f.0)).collect()
    }

    /// The name a statement `name = …` sets and the file that declares
    /// the name.
    fn name_set<'b>(&self, statement: &'b Statement<'_>) -> Option<(&'b str, usize)> {
        let (name, target) = plain_assignment(statement)?;
        let binding = self.input.scopes.binding(self.get_binding(name)?);
        let mut written_here = binding.violation_targets.iter().flatten();
        let own = binding.kind != BindingKind::Param && written_here.any(|s| *s == target);
        let declared = stmt_index_of(&self.ranges, binding.id_span.start).filter(|_| own)?;
        Some((name, self.stmt_file[declared]))
    }

    /// Where statement `statement` of the startup function `stmt` is
    /// written when that is not the function's file: the file that
    /// declares the one name the statement sets, when the previous
    /// tree's file sets that name in one startup statement.
    fn host_of(
        &self,
        statement: &Statement<'_>,
        stmt: usize,
        words: &mut PriorWords<'s>,
    ) -> Option<Host> {
        let (name, file) = self.name_set(statement)?;
        let home = self.stmt_file[stmt];
        let prior = self.prior_startup(file).filter(|_| file != home)?;
        let of_file = words.sets.entry(file).or_insert_with(|| prior.sets());
        let (_, function) = of_file.get(name).filter(|seen| seen.0 == 1)?;
        let was_part = prior.is_part_of(*function, self.bodies[&stmt].name);
        Some(Host { file, was_part })
    }

    /// `statement` sets a name that `file` declares and that no startup
    /// statement of the previous tree sets, in any file: its binding
    /// took a new name, so the previous tree has its text nowhere under
    /// this name, and the file that declares the name is where a
    /// statement beside it stood.
    fn sets_new_name_of(
        &self,
        statement: &Statement<'_>,
        file: usize,
        words: &PriorWords<'s>,
    ) -> bool {
        let set = self.name_set(statement);
        set.is_some_and(|(name, declared)| declared == file && !words.set_anywhere.contains(name))
    }

    /// A statement beside one that is written in another file goes with
    /// it when the previous tree's file holds its text, as the bundle
    /// has it, in one startup statement: the file reads every name of
    /// it under the name alone, as before. So does one that sets a new
    /// name of that file ([`Plan::sets_new_name_of`]).
    fn host_neighbours(
        &self,
        (stmt, own): (usize, &[Statement<'_>]),
        hosts: &mut [Option<Host>],
        words: &mut PriorWords<'s>,
    ) {
        let body = &self.bodies[&stmt];
        let mut held = |file: usize, at: usize| {
            let prior = self.prior_startup(file)?;
            if self.sets_new_name_of(&own[at], file, words) {
                let was_part = false;
                return Some(Host { file, was_part });
            }
            let (start, end) = body.spans[at];
            let Ok(text) = reindented(&self.text, start, end, &[]) else {
                return None;
            };
            let of_file = words.texts.entry(file).or_insert_with(|| prior.texts());
            let seen = of_file.get(statement_key(&text).as_str());
            let (_, function) = seen.filter(|seen| seen.0 == 1)?;
            let was_part = prior.is_part_of(*function, body.name);
            Some(Host { file, was_part })
        };
        for at in 1..hosts.len() {
            if let (None, Some(beside)) = (hosts[at], hosts[at - 1]) {
                hosts[at] = held(beside.file, at);
            }
        }
        for at in (0..hosts.len().saturating_sub(1)).rev() {
            if let (None, Some(beside)) = (hosts[at], hosts[at + 1]) {
                hosts[at] = held(beside.file, at);
            }
        }
    }

    /// A run of statements written in one other file that has fewer
    /// than [`HOSTED_MIN_LINES`] lines goes with its startup function,
    /// unless the previous tree already has one of them there as a part
    /// of this function: a part that stands is not taken back.
    fn drop_short_runs(&self, stmt: usize, hosts: &mut [Option<Host>]) {
        let spans = &self.bodies[&stmt].spans;
        let lines =
            |at: usize| self.slice(spans[at].0, spans[at].1).matches('\n').count() as u32 + 1;
        let mut from = 0;
        while from < hosts.len() {
            let file = hosts[from].map(|host| host.file);
            let same = |host: &Option<Host>| host.map(|host| host.file) == file;
            let to = from + hosts[from..].iter().take_while(|host| same(host)).count();
            let run = from..to;
            let stands = hosts[run.clone()]
                .iter()
                .flatten()
                .any(|host| host.was_part);
            let short = run.clone().map(lines).sum::<u32>() < HOSTED_MIN_LINES;
            if file.is_some() && short && !stands {
                hosts[run].fill(None);
            }
            from = to;
        }
    }

    /// Decide which startup statements are written in another file than
    /// their startup function, before any reference is rewritten.
    /// Returns how many would be and are not, when `hosting` is off.
    pub(super) fn host_startup_statements(&mut self, hosting: bool) -> u64 {
        self.bodies = self.startup_bodies();
        let files = self
            .input
            .prior_startup
            .into_iter()
            .flat_map(|p| p.values());
        let mut words = PriorWords {
            set_anywhere: files.flat_map(PriorFile::names_set).collect(),
            ..PriorWords::default()
        };
        let mut hosted = BTreeMap::new();
        let mut elsewhere = 0;
        for &stmt in self.bodies.keys() {
            let name = self.bodies[&stmt].name;
            let declared_here = self.get_binding(name).is_some_and(|b| {
                let at = self.input.scopes.binding(b).id_span.start;
                stmt_index_of(&self.ranges, at) == Some(stmt)
            });
            let Some(own) = self.own_statements(stmt).filter(|_| declared_here) else {
                continue;
            };
            let mut hosts: Vec<Option<Host>> = own
                .iter()
                .map(|statement| self.host_of(statement, stmt, &mut words))
                .collect();
            if hosts.iter().any(Option::is_some) {
                self.host_neighbours((stmt, own), &mut hosts, &mut words);
                self.drop_short_runs(stmt, &mut hosts);
            }
            if hosts.iter().any(Option::is_some) {
                let home = self.stmt_file[stmt];
                elsewhere += hosts.iter().flatten().count() as u64;
                let files = hosts.into_iter().map(|host| host.map_or(home, |h| h.file));
                let spans = self.bodies[&stmt].spans.clone();
                let files = files.collect();
                hosted.insert(stmt, Hosted { spans, files });
            }
        }
        if !hosting {
            return elsewhere;
        }
        self.hosted = hosted;
        self.part_calls = self.find_part_calls();
        for call in &self.part_calls {
            self.requires.entry(call.from).or_default().insert(call.to);
        }
        0
    }

    /// Every place a piece of a startup function is followed by a piece
    /// in another file: where the file of the function's statements
    /// changes, the function's own file first.
    fn find_part_calls(&self) -> Vec<PartCall> {
        let mut out = Vec::new();
        for (&stmt, hosted) in &self.hosted {
            let mut from = self.stmt_file[stmt];
            let mut at = self.bodies[&stmt].lead;
            for (first, (&to, span)) in hosted.files.iter().zip(&hosted.spans).enumerate() {
                if to != from {
                    out.push(PartCall {
                        stmt,
                        from,
                        to,
                        at,
                        first,
                    });
                }
                from = to;
                at = span.1 - 1;
            }
        }
        out
    }

    /// The file statement `at` of the startup function `stmt` is
    /// written in.
    fn statement_file(&self, stmt: usize, at: usize) -> usize {
        let hosted = self.hosted.get(&stmt).and_then(|h| h.files.get(at));
        hosted.copied().unwrap_or(self.stmt_file[stmt])
    }

    /// The edits of a statement that lie in `[start, end]`.
    fn edits_within(&self, idx: usize, (start, end): (u32, u32)) -> Vec<Edit> {
        let inside = |e: &&Edit| e.start >= start && e.end <= end;
        self.edits[idx].iter().filter(inside).cloned().collect()
    }

    /// Each statement of a startup function as its file holds it,
    /// without indentation.
    fn statement_keys(&self, body: &StartupBody<'_>) -> Result<Vec<String>, EmitError> {
        let mut out = Vec::with_capacity(body.spans.len());
        for &(start, end) in &body.spans {
            let edits = self.edits_within(body.stmt, (start, end));
            out.push(statement_key(&reindented(&self.text, start, end, &edits)?));
        }
        Ok(out)
    }

    /// A piece as an entry of `file`; a function written whole in its
    /// own file is the statement itself. `nth`: its place among the
    /// function's pieces.
    fn cut(
        &self,
        file: usize,
        (stmt, home): (usize, bool),
        piece: &Piece,
        nth: u32,
    ) -> Result<Entry, EmitError> {
        let body = &self.bodies[&stmt];
        let whole = home && piece.from == 0 && piece.to == body.spans.len();
        if whole {
            return Ok(Entry::whole(body.stmt));
        }
        let before = |at: usize| match at {
            0 => body.lead,
            at => body.spans[at - 1].1.max(body.lead),
        };
        let start = match piece.name {
            None => self.ranges[body.stmt].0,
            Some(_) => before(piece.from),
        };
        let next = match &piece.next {
            None => None,
            Some(name) => Some(match self.statement_file(body.stmt, piece.to) {
                other if other == file => name.clone(),
                other => format!("(0, {}.{name})", self.ns(file, other)?),
            }),
        };
        let cut = Cut {
            name: piece.name.clone(),
            next,
            keep: (start, before(piece.to)),
            close: body.close,
            nth,
            apart: self.hosted.contains_key(&body.stmt),
        };
        Ok(Entry {
            stmt: body.stmt,
            cut: Some(cut),
        })
    }

    /// What the previous tree records of a file's startup statements.
    fn prior_startup(&self, file: usize) -> Option<&'s PriorFile> {
        let path = self.input.files[file].as_str();
        let known = self
            .input
            .prior_startup
            .filter(|_| !self.input.switches.emit_align_disabled);
        known.and_then(|p| p.get(path))
    }

    /// The startup functions `file` holds statements of: the ones it
    /// starts (`idxs`, when the previous tree records startup statements
    /// of the file or a statement of the function stands elsewhere),
    /// then the ones other files start.
    fn held_in(&self, file: usize, idxs: &[usize]) -> Vec<Held> {
        let recorded = self.prior_startup(file).is_some();
        let mut out = Vec::new();
        for &stmt in idxs {
            let Some(body) = self.bodies.get(&stmt) else {
                continue;
            };
            let all = 0..body.spans.len();
            let at: Vec<usize> = match self.hosted.get(&stmt) {
                Some(hosted) => all.filter(|at| hosted.files[*at] == file).collect(),
                None if recorded && self.redecls[stmt].is_empty() => all.collect(),
                None => continue,
            };
            let home = true;
            out.push(Held { stmt, home, at });
        }
        for (&stmt, hosted) in &self.hosted {
            let all = 0..hosted.files.len();
            let at: Vec<usize> = all.filter(|at| hosted.files[*at] == file).collect();
            if self.stmt_file[stmt] != file && !at.is_empty() {
                let home = false;
                out.push(Held { stmt, home, at });
            }
        }
        out
    }

    /// The startup functions of a file as the placing reads them.
    fn startups<'k>(&self, held: &[Held], keys: &'k HashMap<usize, Vec<String>>) -> Vec<Startup<'k>>
    where
        'a: 'k,
    {
        let one = |held: &Held| {
            let body = &self.bodies[&held.stmt];
            let text = |at: &usize| (*at, keys[&held.stmt][*at].clone());
            Startup {
                name: body.name,
                statements: held.at.iter().map(text).collect(),
                count: body.spans.len(),
                home: held.home,
            }
        };
        held.iter().map(one).collect()
    }

    /// The statements a file starts, in the order `placed` writes them.
    fn starts_in_order(&self, idxs: &[usize], held: &[Held], placed: &Placed) -> Vec<usize> {
        let slot: HashMap<usize, usize> = (held.iter().enumerate())
            .filter(|(_, h)| h.home)
            .map(|(k, h)| (h.stmt, k))
            .collect();
        let mut out = Vec::with_capacity(idxs.len());
        for idx in idxs {
            match slot.get(idx) {
                None => out.push(*idx),
                Some(at) => {
                    let head = |p: &&Piece| held[p.init].home && p.from == 0;
                    out.extend(
                        placed.at[*at]
                            .iter()
                            .filter(head)
                            .map(|p| held[p.init].stmt),
                    );
                }
            }
        }
        out
    }

    /// Where one file's startup statements go: where the previous
    /// tree's file had them, or, when its startup functions would then
    /// stand in an order its load does not allow, each function's
    /// statements at the function's own place (`held_back`).
    fn file_plan(
        &self,
        (file, idxs): (usize, &[usize]),
        keys: &HashMap<usize, Vec<String>>,
        held_back: &mut u64,
    ) -> Option<FilePlan<'s>> {
        let held = self.held_in(file, idxs);
        if held.is_empty() {
            return None;
        }
        let inits = self.startups(&held, keys);
        let prior = self.prior_startup(file).unwrap_or(NO_PRIOR);
        let mut places = read_places(&inits, prior);
        if let Some(draft) = places.pieces(&inits, &PartNames::default()) {
            let desired = self.starts_in_order(idxs, &held, &draft);
            let mut slots = idxs.to_vec();
            slots.sort_unstable();
            if order_respecting_load_order(&slots, &desired, self.input.facts) != desired {
                *held_back += 1;
                places = read_places(&inits, NO_PRIOR);
            }
        }
        Some(FilePlan { file, held, places })
    }

    /// Every file's entries: its statements in `by_file`'s order, a
    /// startup function in pieces where the previous tree had its
    /// statements. `by_file` takes the order the startup functions are
    /// written in.
    pub(super) fn entries_by_file(
        &mut self,
        by_file: &mut [(usize, Vec<usize>)],
    ) -> Result<(HashMap<usize, Vec<Entry>>, StartupCounts), EmitError> {
        let mut counts = StartupCounts::default();
        if self
            .hosted
            .keys()
            .any(|stmt| !self.redecls[*stmt].is_empty())
        {
            return Err(EmitError::Internal(
                "runnable emit: a startup function with a statement in another file is declared twice (internal)",
            ));
        }
        let mut keys: HashMap<usize, Vec<String>> = HashMap::new();
        for (stmt, body) in &self.bodies {
            keys.insert(*stmt, self.statement_keys(body)?);
        }
        let mut plans: Vec<FilePlan<'s>> = Vec::new();
        for (file, idxs) in by_file.iter() {
            let held_back = &mut counts.files_held_by_load_order;
            plans.extend(self.file_plan((*file, idxs), &keys, held_back));
        }
        let aliases: HashSet<&str> = (self.aliases.values())
            .flat_map(|by_module| by_module.values().map(String::as_str))
            .collect();
        let taken = |name: &str| self.input.code.contains(name) || aliases.contains(name);
        let mut names = PartNames::after(self.input.prior_startup);
        for plan in &plans {
            plan.places
                .name(&self.startups(&plan.held, &keys), &taken, &mut names);
        }
        let mut placed: BTreeMap<usize, (&FilePlan<'_>, Placed)> = BTreeMap::new();
        for plan in &plans {
            let inits = self.startups(&plan.held, &keys);
            if let Some(pieces) = plan.places.pieces(&inits, &names) {
                placed.insert(plan.file, (plan, pieces));
            }
        }
        let nth = self.piece_numbers(&placed)?;
        let mut out = HashMap::new();
        let mut exported: Vec<(usize, String)> = Vec::new();
        for (file, idxs) in by_file.iter_mut() {
            let Some((plan, pieces)) = placed.get(file) else {
                out.insert(*file, idxs.iter().map(|i| Entry::whole(*i)).collect());
                continue;
            };
            let slot: HashMap<usize, usize> = (plan.held.iter().enumerate())
                .filter(|(_, h)| h.home)
                .map(|(k, h)| (h.stmt, k))
                .collect();
            let mut entries = Vec::with_capacity(idxs.len());
            let write = |piece: &Piece, entries: &mut Vec<Entry>| {
                let held = &plan.held[piece.init];
                let number = nth[&(held.stmt, piece.from, piece.name.is_some())];
                entries.push(self.cut(*file, (held.stmt, held.home), piece, number)?);
                Ok::<(), EmitError>(())
            };
            for idx in idxs.iter() {
                match slot.get(idx) {
                    None => entries.push(Entry::whole(*idx)),
                    Some(at) => {
                        for piece in &pieces.at[*at] {
                            write(piece, &mut entries)?;
                        }
                    }
                }
            }
            for piece in &pieces.last {
                write(piece, &mut entries)?;
            }
            *idxs = starts_of(&entries);
            let later = entries.iter().filter(|e| !e.starts()).count() as u64;
            let heads = entries
                .iter()
                .filter(|e| e.cut.as_ref().is_some_and(|c| c.nth == 0));
            counts.files += 1;
            counts.functions_in_pieces += heads.count() as u64;
            counts.pieces += later;
            let guests = plan.held.iter().filter(|h| !h.home);
            counts.statements_kept_in_another_file +=
                guests.map(|h| h.at.len() as u64).sum::<u64>();
            let all = pieces.at.iter().flatten().chain(&pieces.last);
            let apart = all.filter(|p| !plan.held[p.init].home);
            counts.pieces_in_another_file += apart.count() as u64;
            out.insert(*file, entries);
        }
        for call in &self.part_calls {
            let name = names.of(self.bodies[&call.stmt].name, call.first).cloned();
            let name = name.ok_or(EmitError::Internal(
                "runnable emit: a piece another file calls has no name (internal)",
            ))?;
            exported.push((call.to, name));
        }
        for (file, name) in exported {
            self.exports.entry(file).or_default().insert(name);
        }
        counts.pieces += counts.functions_in_pieces;
        counts.functions_with_pieces_elsewhere = self.hosted.len() as u64;
        Ok((out, counts))
    }

    /// The place of every piece among its function's pieces, in the
    /// order they run, by (statement, first statement, later piece).
    /// Held here: the pieces of a function, over all files, hold each of
    /// its statements once, in order, and each calls the one after it.
    fn piece_numbers(
        &self,
        placed: &BTreeMap<usize, (&FilePlan<'_>, Placed)>,
    ) -> Result<HashMap<(usize, usize, bool), u32>, EmitError> {
        let mut by_stmt: BTreeMap<usize, Vec<&Piece>> = BTreeMap::new();
        for (plan, pieces) in placed.values() {
            for piece in pieces.at.iter().flatten().chain(&pieces.last) {
                let stmt = plan.held[piece.init].stmt;
                by_stmt.entry(stmt).or_default().push(piece);
            }
        }
        let broken = EmitError::Internal(
            "runnable emit: the pieces of a startup function do not run its statements in order (internal)",
        );
        let mut out = HashMap::new();
        for (stmt, mut pieces) in by_stmt {
            pieces.sort_by_key(|p| (p.from, p.name.is_some()));
            let count = self.bodies[&stmt].spans.len();
            let mut at = 0;
            for (nth, piece) in pieces.iter().enumerate() {
                let first = nth == 0;
                let follows = pieces.get(nth + 1).map(|next| next.name.as_ref());
                let linked = match follows {
                    Some(next) => next.is_some() && piece.next.as_ref() == next,
                    None => piece.next.is_none() && piece.to == count,
                };
                if piece.from != at || piece.name.is_none() != first || !linked {
                    return Err(broken);
                }
                at = piece.to;
                out.insert((stmt, piece.from, piece.name.is_some()), nth as u32);
            }
        }
        Ok(out)
    }

    /// An entry's text.
    pub(super) fn entry_text(&self, entry: &Entry) -> Result<String, EmitError> {
        let Some(cut) = &entry.cut else {
            return self.stmt_text(entry.stmt);
        };
        let (start, end) = self.ranges[entry.stmt];
        let mut edits = self.edits_within(entry.stmt, cut.keep);
        let call = cut
            .next
            .as_ref()
            .map_or(String::new(), |n| format!("\n  {n}();"));
        match &cut.name {
            Some(name) => {
                edits.push(Edit {
                    start,
                    end: cut.keep.0,
                    text: format!("function {name}() {{"),
                });
                edits.push(Edit {
                    start: cut.keep.1,
                    end,
                    text: format!("{call}\n}}"),
                });
            }
            None => edits.push(Edit {
                start: cut.keep.1,
                end: cut.close,
                text: format!("{call}\n"),
            }),
        }
        reindented(&self.text, start, end, &edits)
    }

    /// What a file records about its entries that are pieces.
    pub(super) fn part_lines(&self, entries: &[Entry]) -> Vec<PartLines> {
        let mut out = Vec::new();
        for (at, entry) in entries.iter().enumerate() {
            let Some(cut) = &entry.cut else {
                continue;
            };
            let start = self.ranges[entry.stmt].0;
            let breaks = |to: u32| self.slice(start, to).matches('\n').count() as u32;
            let first = match cut.name {
                Some(_) => breaks(cut.keep.0) + 1,
                None => 0,
            };
            out.push(PartLines {
                entry: at,
                first,
                count: breaks(cut.keep.1) + 1 - first,
                name: cut.name.clone(),
                nth: cut.nth,
                calls_next: cut.next.is_some(),
                apart: cut.apart,
            });
        }
        out
    }
}
