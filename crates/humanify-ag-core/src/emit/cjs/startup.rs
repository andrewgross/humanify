//! A startup function written in pieces, each where the previous tree
//! had its statements ([`crate::emit::startup_place`]).
//!
//! The first piece is the startup function itself, cut after its last
//! statement there; every later piece is a function declaration the
//! piece before it calls as its last statement. A declaration is
//! hoisted, so a piece may stand anywhere in the file; only the
//! startup functions themselves keep the order the load allows
//! ([`order_respecting_load_order`]).

use std::collections::{HashMap, HashSet};

use oxc_ast::AstKind;
use oxc_ast::ast::{ArrowFunctionBody, Expression, Statement};
use oxc_span::GetSpan;

use crate::babel_view::parent;
use crate::emit::load_order::order_respecting_load_order;
use crate::emit::startup_place::{Piece, PriorFile, Startup, StartupCounts, place, statement_key};

use super::{Edit, EmitError, PartLines, Plan, init_function, reindented};

/// A startup function the emit may write in pieces.
struct StartupBody<'a> {
    stmt: usize,
    name: &'a str,
    /// Its statements after its start list.
    spans: Vec<(u32, u32)>,
    /// Where the text before its first such statement ends.
    lead: u32,
    /// The closing brace of its body.
    close: u32,
}

/// The piece of a startup function one entry of a file holds.
pub(super) struct Cut {
    /// The function it is written as; `None`: the startup function.
    name: Option<String>,
    /// The piece it calls last.
    next: Option<String>,
    /// The text of the statement it keeps.
    keep: (u32, u32),
    close: u32,
    nth: u32,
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

impl<'a> Plan<'a, '_> {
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

    /// The startup function at `idx`, when it may be written in pieces:
    /// an arrow with no parameters whose body declares nothing and has
    /// a statement after its start list.
    fn startup_body(&self, idx: usize) -> Option<(StartupBody<'a>, u32)> {
        let (name, arrow) = startup_arrow(&self.statements[idx])?;
        let ArrowFunctionBody::FunctionBody(body) = &arrow.body else {
            return None;
        };
        let listed = self.start_lists[idx].as_ref().map_or(0, |l| l.calls.len());
        let own = body.statements.get(listed..)?;
        let fits = self.redecls[idx].is_empty()
            && body.directives.is_empty()
            && !own.is_empty()
            && !own.iter().any(declares);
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

    /// The edits of a statement that lie in `[start, end]`.
    fn edits_within(&self, idx: usize, (start, end): (u32, u32)) -> Vec<Edit> {
        let inside = |e: &&Edit| e.start >= start && e.end <= end;
        self.edits[idx].iter().filter(inside).cloned().collect()
    }

    /// Each statement of a startup function as the file would hold it,
    /// without indentation.
    fn statement_keys(&self, body: &StartupBody<'_>) -> Result<Vec<String>, EmitError> {
        let mut out = Vec::with_capacity(body.spans.len());
        for &(start, end) in &body.spans {
            let edits = self.edits_within(body.stmt, (start, end));
            out.push(statement_key(&reindented(&self.text, start, end, &edits)?));
        }
        Ok(out)
    }

    fn cut(&self, body: &StartupBody<'_>, piece: &Piece, nth: u32) -> Option<Cut> {
        let whole = piece.from == 0 && piece.to == body.spans.len();
        let start = match piece.from {
            0 => self.ranges[body.stmt].0,
            from => body.spans[from - 1].1.max(body.lead),
        };
        (!whole).then(|| Cut {
            name: piece.name.clone(),
            next: piece.next.clone(),
            keep: (start, body.spans[piece.to - 1].1),
            close: body.close,
            nth,
        })
    }

    /// One file's entries with its startup statements where the
    /// previous tree's file (`prior`) had them; `None`: the file is
    /// written as it is. `bodies`: its startup functions that may be
    /// written in pieces, in the file's order.
    fn startup_entries(
        &self,
        prior: &PriorFile,
        idxs: &[usize],
        bodies: &[StartupBody<'_>],
    ) -> Result<Option<Vec<Entry>>, EmitError> {
        let mut inits = Vec::with_capacity(bodies.len());
        for body in bodies {
            inits.push(Startup {
                name: body.name,
                statements: self.statement_keys(body)?,
            });
        }
        let taken = |name: &str| self.input.code.contains(name);
        let Some(placed) = place(&inits, prior, &taken) else {
            return Ok(None);
        };
        let slot: HashMap<usize, usize> =
            (bodies.iter().enumerate().map(|(k, b)| (b.stmt, k))).collect();
        let mut order: Vec<&Piece> = placed.iter().flatten().collect();
        order.sort_by_key(|p| (p.init, p.from));
        let mut nth = vec![0u32; bodies.len()];
        let mut numbers: HashMap<(usize, usize), u32> = HashMap::new();
        for piece in order {
            numbers.insert((piece.init, piece.from), nth[piece.init]);
            nth[piece.init] += 1;
        }
        let mut entries = Vec::with_capacity(idxs.len());
        for idx in idxs {
            let Some(at) = slot.get(idx) else {
                entries.push(Entry::whole(*idx));
                continue;
            };
            for piece in &placed[*at] {
                let body = &bodies[piece.init];
                let cut = self.cut(body, piece, numbers[&(piece.init, piece.from)]);
                entries.push(Entry {
                    stmt: body.stmt,
                    cut,
                });
            }
        }
        Ok(Some(entries))
    }

    /// Per file of `by_file`, its startup functions that may be written
    /// in pieces, in the file's order: none for a file the previous tree
    /// records no startup statement of.
    fn startup_bodies(&self, by_file: &[(usize, Vec<usize>)]) -> Vec<Vec<StartupBody<'a>>> {
        let mut found: Vec<Vec<(StartupBody<'a>, u32)>> = Vec::with_capacity(by_file.len());
        for (file, idxs) in by_file {
            let bodies = idxs.iter().filter_map(|i| self.startup_body(*i));
            found.push(match self.prior_startup(*file) {
                Some(_) => bodies.collect(),
                None => Vec::new(),
            });
        }
        let arrows: HashSet<u32> = found.iter().flatten().map(|f| f.1).collect();
        let whole = match arrows.is_empty() {
            true => HashSet::new(),
            false => self.arrows_that_stay_whole(&arrows),
        };
        let cuttable = |of_file: Vec<(StartupBody<'a>, u32)>| {
            let kept = of_file.into_iter().filter(|f| !whole.contains(&f.1));
            kept.map(|f| f.0).collect()
        };
        found.into_iter().map(cuttable).collect()
    }

    /// What the previous tree records of a file's startup statements.
    fn prior_startup(&self, file: usize) -> Option<&PriorFile> {
        let path = self.input.files[file].as_str();
        let known = self
            .input
            .prior_startup
            .filter(|_| !self.input.switches.emit_align_disabled);
        known.and_then(|p| p.get(path))
    }

    /// Every file's entries: its statements in `by_file`'s order, a
    /// startup function in pieces where the previous tree had its
    /// statements. A file whose startup functions would then stand in an
    /// order its load does not allow is written as it is. `by_file`
    /// takes the order the startup functions are written in.
    pub(super) fn entries_by_file(
        &self,
        by_file: &mut [(usize, Vec<usize>)],
    ) -> Result<(HashMap<usize, Vec<Entry>>, StartupCounts), EmitError> {
        let mut out = HashMap::new();
        let mut counts = StartupCounts::default();
        let bodies = self.startup_bodies(by_file);
        for ((file, idxs), bodies) in by_file.iter_mut().zip(&bodies) {
            let found = match self.prior_startup(*file) {
                Some(prior) => self.startup_entries(prior, idxs, bodies)?,
                None => None,
            };
            let written = found.filter(|entries| {
                let desired: Vec<usize> = starts_of(entries);
                let mut slots = idxs.clone();
                slots.sort_unstable();
                let fits =
                    order_respecting_load_order(&slots, &desired, self.input.facts) == desired;
                counts.files_held_by_load_order += u64::from(!fits);
                fits
            });
            if let Some(entries) = &written {
                *idxs = starts_of(entries);
                let later = entries.iter().filter(|e| !e.starts()).count() as u64;
                let cut = entries
                    .iter()
                    .filter(|e| e.cut.as_ref().is_some_and(|c| c.nth == 0));
                counts.files += 1;
                counts.functions_in_pieces += cut.count() as u64;
                counts.pieces += later;
            }
            let entries =
                written.unwrap_or_else(|| idxs.iter().map(|i| Entry::whole(*i)).collect());
            out.insert(*file, entries);
        }
        counts.pieces += counts.functions_in_pieces;
        Ok((out, counts))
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
            });
        }
        out
    }
}
