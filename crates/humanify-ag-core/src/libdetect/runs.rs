//! Neighbour runs: which stretches of one chunk's statements are one
//! package's code, although the chunk as a whole is not.
//!
//! A chunk that mixes app code with a library, or two libraries, does
//! not move as a whole. Inside it, in input order, a RUN is a maximal stretch
//! of neighbouring statements all claimed for the same package. A
//! statement under the index floor (`var x;`, a re-export, a bare call:
//! the index holds no row for it, so no claim can land on it) between two
//! claims of that package belongs to the run. Any other unclaimed
//! statement, a claim of another package or the end of the chunk ends it.
//! A run with at least [`RUN_MIN_CLAIMED`] claimed statements may move to
//! `vendor/<package>/`; everything else stays.
//!
//! A claim counts when it stands on the statement itself: the index knows
//! its print, or every caller of it is the package's. A claim the MODULE
//! rule grew (the statement sits in a module whose other claims are the
//! package's) counts as no claim, because since chunk linking a module can
//! be a whole chunk that mixes one library with app code. Such a
//! statement, when small, can still sit inside a run.
//!
//! This module owns the run's extent (docs/responsibility.md). Whether a
//! run moves, and where to, is the placement planner's question
//! (`place::library_layout`).

use std::collections::BTreeMap;

use serde::Serialize;

use super::discovery::{Discovery, PlacementStatementRow, Rule};
use crate::cut::units::UnitKind;
use crate::graph::references::ReferenceGraph;
use crate::libindex::units::UNIT_ROW_MIN_NODES;

/// The fewest claimed statements a run needs.
pub const RUN_MIN_CLAIMED: usize = 5;

/// One statement of a chunk as the rule sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot<'a> {
    /// Claimed for this package.
    Claimed(&'a str),
    /// Unclaimed and under the index floor.
    Small,
    /// Anything else: unclaimed at or over the floor, or a statement whose
    /// own parts disagree.
    Other,
}

/// One run: its package, its members' positions in the sequence (claimed
/// and small ones, ascending) and how many of them are claimed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub package: String,
    pub members: Vec<usize>,
    pub claimed: usize,
}

/// The runs of one chunk's statements, `sequence` in input order.
pub fn neighbour_runs(sequence: &[Slot<'_>]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let mut open: Option<Run> = None;
    // Small statements seen since the open run's last claim.
    let mut gap: Vec<usize> = Vec::new();
    let mut close = |open: &mut Option<Run>| {
        if let Some(run) = open.take().filter(|r| r.claimed >= RUN_MIN_CLAIMED) {
            out.push(run);
        }
    };
    for (i, slot) in sequence.iter().enumerate() {
        match (slot, open.as_mut()) {
            (Slot::Claimed(package), Some(run)) if run.package == *package => {
                run.members.append(&mut gap);
                run.members.push(i);
                run.claimed += 1;
            }
            (Slot::Claimed(package), _) => {
                close(&mut open);
                gap.clear();
                open = Some(Run {
                    package: package.to_string(),
                    members: vec![i],
                    claimed: 1,
                });
            }
            (Slot::Small, Some(_)) => gap.push(i),
            (Slot::Small, None) => {}
            (Slot::Other, _) => {
                close(&mut open);
                gap.clear();
            }
        }
    }
    close(&mut open);
    out
}

/// What the rule reads about one unit beside its claim.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnitFact {
    /// The nodes of the unit's whole print (0: a wrapper or a module).
    pub nodes: u32,
    /// The top-level statement the unit sits in.
    pub statement: (u32, u32),
}

/// Every unit's [`UnitFact`], `statements` the container's top-level
/// statement spans in bundle order and `nodes` each unit's print size.
pub fn unit_facts(
    graph: &ReferenceGraph,
    statements: &[(u32, u32)],
    nodes: impl Fn(u32) -> u32,
) -> Vec<UnitFact> {
    (0..graph.units.len() as u32)
        .map(|u| {
            let span = graph.units[u as usize].span;
            let at = statements.partition_point(|s| s.0 <= span.start);
            let statement = at
                .checked_sub(1)
                .map(|i| statements[i])
                .filter(|s| span.end <= s.1)
                .unwrap_or((span.start, span.end));
            UnitFact {
                nodes: nodes(u),
                statement,
            }
        })
        .collect()
}

/// Where the first input byte of a span of the bundle text came from:
/// the chunk and the offset in it. `None`: no byte of the span is the
/// input's own (the chunk linker wrote it).
pub type InputOrigin<'x> = &'x (dyn Fn(u32, u32) -> Option<(u32, u32)> + Sync);

/// One qualifying run, as the placement reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementRunRow {
    pub package: String,
    /// The chunk the run is in.
    pub chunk: u32,
    /// How many of the run's statements are claimed.
    pub claimed: u32,
    /// The run's plain top-level statements, in input order, by RAW
    /// span: the ones that can move. A small unclaimed statement inside the run has
    /// no package.
    pub statements: Vec<PlacementStatementRow>,
    /// The run's statements that stay where they are: those inside the
    /// linker's init for the chunk, and lazy modules' wrappers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<PlacementStatementRow>,
}

/// One statement of a chunk on its way into the rule.
struct Element<'a> {
    chunk: u32,
    offset: u32,
    span: (u32, u32),
    slot: Slot<'a>,
    /// A plain top-level statement of the input (false: a statement of
    /// the linker's init, or a lazy module's wrapper).
    movable: bool,
}

/// The qualifying runs of a discovery. `origin` orders the statements as
/// the input had them; without one the bundle is one chunk in its own
/// order. Empty when the discovery carries no unit facts.
pub fn placement_runs(
    graph: &ReferenceGraph,
    found: &Discovery,
    origin: Option<InputOrigin<'_>>,
) -> Vec<PlacementRunRow> {
    if found.run_facts.len() != graph.units.len() {
        return Vec::new();
    }
    let mut elements = elements(graph, found, origin);
    elements.sort_by_key(|e| (e.chunk, e.offset, e.span));
    let mut out = Vec::new();
    for chunk in elements.chunk_by(|a, b| a.chunk == b.chunk) {
        let slots: Vec<Slot<'_>> = chunk.iter().map(|e| e.slot).collect();
        for run in neighbour_runs(&slots) {
            let row = |e: &Element<'_>| PlacementStatementRow {
                start: e.span.0,
                end: e.span.1,
                package: matches!(e.slot, Slot::Claimed(_)).then(|| run.package.clone()),
            };
            let members = run.members.iter().map(|&i| &chunk[i]);
            let (moving, held): (Vec<_>, Vec<_>) = members.partition(|e| e.movable);
            out.push(PlacementRunRow {
                package: run.package.clone(),
                chunk: chunk[0].chunk,
                claimed: run.claimed as u32,
                statements: moving.into_iter().map(row).collect(),
                held: held.into_iter().map(row).collect(),
            });
        }
    }
    out
}

/// The slot of statements that are judged together: one package among
/// the claims and every unclaimed one small is that package's; no claim
/// and all small is small.
fn fold_slot<'a>(parts: impl IntoIterator<Item = (Option<&'a str>, u32)>) -> Slot<'a> {
    let mut package: Option<&str> = None;
    for (claim, nodes) in parts {
        match (claim, package) {
            (Some(claim), None) => package = Some(claim),
            (Some(claim), Some(seen)) if claim != seen => return Slot::Other,
            (Some(_), Some(_)) => {}
            (None, _) if nodes == 0 || nodes >= UNIT_ROW_MIN_NODES => return Slot::Other,
            (None, _) => {}
        }
    }
    package.map_or(Slot::Small, Slot::Claimed)
}

/// Every statement the rule looks at (module doc): the input's top-level
/// statements — a lazy module is one statement, judged with its body —
/// and each statement of a linker init. Text the linker wrote and bundled
/// CommonJS module bodies are not statements of the chunk.
fn elements<'a>(
    graph: &ReferenceGraph,
    found: &'a Discovery,
    origin: Option<InputOrigin<'_>>,
) -> Vec<Element<'a>> {
    let origin_of = |start: u32, end: u32| match origin {
        Some(origin) => origin(start, end),
        None => Some((0, start)),
    };
    // A claim the MODULE rule grew is no claim here: that rule reads the
    // module's other claims as its boundary, and a module can be a whole
    // chunk of mixed code.
    let claim = |u: u32| {
        found
            .claims
            .get(&u)
            .filter(|c| c.rule != Rule::Module)
            .map(|c| c.package.as_str())
    };
    let part = |u: u32| (claim(u), found.run_facts[u as usize].nodes);
    let mut by_statement: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
    for u in 0..graph.units.len() as u32 {
        by_statement
            .entry(found.run_facts[u as usize].statement)
            .or_default()
            .push(u);
    }
    let mut out = Vec::new();
    for (span, units) in by_statement {
        let kind = |u: &u32| graph.units[*u as usize].kind;
        let heads: Vec<u32> = units
            .iter()
            .copied()
            .filter(|u| matches!(kind(u), UnitKind::LazyModule))
            .collect();
        let factory = units
            .iter()
            .any(|u| matches!(kind(u), UnitKind::Factory | UnitKind::FactoryBody { .. }));
        let plain = units.iter().any(|u| matches!(kind(u), UnitKind::Statement));
        // A linker init: its opening is not the input's text.
        let linker_init = match heads.as_slice() {
            [head] => {
                let start = graph.units[*head as usize].span.start;
                origin_of(start, start + 1).is_none()
            }
            _ => false,
        };
        if linker_init {
            for &u in units
                .iter()
                .filter(|u| matches!(kind(u), UnitKind::LazyBody { .. }))
            {
                let s = graph.units[u as usize].span;
                if let Some((chunk, offset)) = origin_of(s.start, s.end) {
                    out.push(Element {
                        chunk,
                        offset,
                        span: (s.start, s.end),
                        slot: fold_slot([part(u)]),
                        movable: false,
                    });
                }
            }
            continue;
        }
        let Some((chunk, offset)) = origin_of(span.0, span.1) else {
            continue;
        };
        let slot = if factory || heads.len() > 1 || (heads.len() == 1 && plain) {
            Slot::Other
        } else {
            fold_slot(
                units
                    .iter()
                    .filter(|u| !matches!(kind(u), UnitKind::LazyModule) || claim(**u).is_some())
                    .map(|&u| match kind(&u) {
                        // A wrapper has no print of its own.
                        UnitKind::LazyModule => (claim(u), 1),
                        _ => part(u),
                    }),
            )
        };
        out.push(Element {
            chunk,
            offset,
            span,
            slot,
            // A lazy module's wrapper is its module's init: it stays with
            // the module's file.
            movable: heads.is_empty(),
        });
    }
    out
}

#[cfg(test)]
#[path = "runs_test.rs"]
mod runs_test;
