//! One name per binding: do a tree's split files, its named text and
//! its layout record call every binding of a placed statement the same?
//!
//! The named text is the next run's previous version and the split
//! files are what a reader diffs, so a binding with one name here and
//! another there changes name on a later run with no change upstream.
//! A placed statement is the same code in both texts, so the names it
//! declares, in written order, are held equal; the record's `names` are
//! held to be declared by the named text's statement. Two things a split
//! file has by itself are left out: the name of a library import
//! (`finish::library_names`) and what the `using` rewrite adds
//! (`finish::using`).

use std::collections::BTreeMap;

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{Expression, Program, Statement};
use oxc_span::GetSpan;

use super::{Layout, STARTUP_PART, Unit};
use crate::babel_view::unparen;
use crate::finish::library_names::library_import_symbols;
use crate::finish::using::is_context_name;
use crate::ingest::Ingest;
use crate::modules::inline_modules::function_body;

#[cfg(test)]
mod agree_test;

/// Which two of the three disagree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Between {
    /// The split file and the named text.
    FileAndNamedText,
    /// The record's `names` and the named text.
    RecordAndNamedText,
}

/// One placed statement whose names differ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disagreement {
    pub between: Between,
    pub file: String,
    /// The statement's first line in the file.
    pub line: u32,
    /// File and named text: the first name the file has otherwise
    /// (empty: it declares fewer). Record: empty.
    pub in_file: String,
    /// What the named text has there, or the recorded name the named
    /// text's statement does not declare.
    pub other: String,
}

/// What could not be compared, and what differs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Agreement {
    /// Placed statements compared.
    pub statements: usize,
    pub disagreements: Vec<Disagreement>,
    /// Files of the record that are missing or fail to parse; the named
    /// text also when its statements are not the split's.
    pub unread: Vec<String>,
}

/// One place a text declares a name.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Declared {
    line: u32,
    name: String,
    /// The file names this binding by itself: a library import.
    per_file: bool,
}

/// A declaration the `using` rewrite of a split file adds
/// (`finish::using`): its context variable or the parameter of its
/// catch. The named text has neither.
fn is_using_rewrite(text: &str, name: &str, end: u32) -> bool {
    let caught = || {
        let after = text[end as usize..].strip_prefix(") {");
        let context = after.and_then(|rest| rest.split('.').next());
        context.is_some_and(is_context_name)
    };
    is_context_name(name) || (name == "_" && caught())
}

/// The statements of a function the whole text is wrapped in, called on
/// the spot or not.
fn wrapped_statements<'a>(wrapper: &'a Expression<'a>) -> Option<&'a [Statement<'a>]> {
    match unparen(wrapper) {
        Expression::CallExpression(call) => function_body(&call.callee),
        other => function_body(other),
    }
}

/// Where the `count` statements the split placed start in the named
/// text: the program's own statements, or those of the one function the
/// program is wrapped in.
fn statement_starts(program: &Program<'_>, count: usize) -> Option<Vec<u32>> {
    let starts = |body: &[Statement<'_>]| body.iter().map(|s| s.span().start).collect();
    if program.body.len() == count {
        return Some(starts(&program.body));
    }
    program.body.iter().find_map(|statement| {
        let Statement::ExpressionStatement(e) = statement else {
            return None;
        };
        let body = wrapped_statements(&e.expression)?;
        (body.len() == count).then(|| starts(body))
    })
}

/// A parsed text: every place it declares a name, in written order (a
/// `var` declared twice is two places), and the first line of each of
/// its `count` statements when it has that many.
struct Parsed {
    declared: Vec<Declared>,
    statements: Option<Vec<u32>>,
}

/// `None` when the text does not parse.
fn parse(text: &str, count: Option<usize>) -> Option<Parsed> {
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    if !ingest.errors.is_empty() {
        return None;
    }
    let line_starts: Vec<u32> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at as u32 + 1))
        .collect();
    let line_of = |offset: u32| line_starts.partition_point(|start| *start <= offset) as u32;
    let semantic = ingest.semantic();
    let imports = library_import_symbols(semantic);
    let mut places: Vec<(u32, &str, bool)> = Vec::new();
    for node in semantic.nodes().iter() {
        let AstKind::BindingIdentifier(id) = node.kind() else {
            continue;
        };
        if is_using_rewrite(text, &id.name, id.span.end) {
            continue;
        }
        let per_file = id.symbol_id.get().is_some_and(|s| imports.contains(&s));
        places.push((id.span.start, id.name.as_str(), per_file));
    }
    places.sort_unstable();
    let declared = places.into_iter().map(|(start, name, per_file)| Declared {
        line: line_of(start),
        name: name.to_string(),
        per_file,
    });
    let statements = count.and_then(|count| statement_starts(ingest.program, count));
    Some(Parsed {
        declared: declared.collect(),
        statements: statements.map(|starts| starts.into_iter().map(line_of).collect()),
    })
}

/// The names declared on lines `first..end`.
fn names_in(declared: &[Declared], first: u32, end: u32) -> &[Declared] {
    let from = declared.partition_point(|d| d.line < first);
    let to = declared.partition_point(|d| d.line < end);
    &declared[from..to]
}

/// The first place a file's statement and the named text's differ; a
/// library import of the file is not compared.
fn first_difference(file: &[Declared], named: &[Declared]) -> Option<(String, String)> {
    fn name(list: &[Declared], i: usize) -> &str {
        list.get(i).map_or("", |d| d.name.as_str())
    }
    (0..file.len().max(named.len()))
        .filter(|&i| file.len() != named.len() || !file[i].per_file)
        .find(|&i| name(file, i) != name(named, i))
        .map(|i| (name(file, i).to_string(), name(named, i).to_string()))
}

/// What the later pieces of the startup functions declare, by the
/// statement each is a piece of and its place among the pieces
/// (`emit::startup_place`). A piece may stand in another file than its
/// function.
type LaterPieces = BTreeMap<(u32, u32), Vec<Declared>>;

/// The later pieces one file holds. A piece's own name is the emit's,
/// not a name of the statement.
fn later_pieces(units: &[Unit], own: &[Declared]) -> Vec<((u32, u32), Vec<Declared>)> {
    let mut out = Vec::new();
    for (at, piece) in units.iter().enumerate() {
        let (Some(of), Some(nth)) = (piece.of, piece.nth) else {
            continue;
        };
        if piece.linker.as_deref() != Some(STARTUP_PART) {
            continue;
        }
        let end = units.get(at + 1).map_or(u32::MAX, |next| next.line);
        let names = names_in(own, piece.line, end).iter();
        let inner = names.filter(|d| !(d.line == piece.line && piece.names.contains(&d.name)));
        out.push(((of, nth), inner.cloned().collect()));
    }
    out
}

/// A statement's names: `first`, and when it is a startup function
/// written in pieces the names of its later pieces in the order they
/// run.
fn with_later_pieces(pieces: &LaterPieces, n: u32, first: &[Declared]) -> Vec<Declared> {
    let mut out = first.to_vec();
    for (_, names) in pieces.range((n, 0)..=(n, u32::MAX)) {
        out.extend(names.iter().cloned());
    }
    out
}

/// One split file's statements held against the named text and the
/// record. `own`: what the file declares.
fn file_disagreements(
    (path, units): (&str, &[Unit]),
    own: &[Declared],
    named: &[Declared],
    statements: &[u32],
    pieces: &LaterPieces,
) -> Agreement {
    let mut out = Agreement::default();
    for (i, unit) in units.iter().enumerate() {
        let Some(n) = unit.n else {
            continue;
        };
        let end = units.get(i + 1).map_or(u32::MAX, |next| next.line);
        let in_pieces = with_later_pieces(pieces, n, names_in(own, unit.line, end));
        let in_file = in_pieces.as_slice();
        let n = n as usize;
        let named_end = statements.get(n + 1).copied().unwrap_or(u32::MAX);
        let in_named = names_in(named, statements[n], named_end);
        out.statements += 1;
        let mut differs = |between, in_file: String, other: String| {
            out.disagreements.push(Disagreement {
                between,
                file: path.to_string(),
                line: unit.line,
                in_file,
                other,
            });
        };
        if let Some((mine, theirs)) = first_difference(in_file, in_named) {
            differs(Between::FileAndNamedText, mine, theirs);
        }
        let recorded = unit.names.iter();
        let stale = recorded
            .clone()
            .find(|name| !in_named.iter().any(|d| d.name == **name));
        if let Some(stale) = stale {
            differs(Between::RecordAndNamedText, String::new(), stale.clone());
        }
    }
    out
}

/// Hold every placed statement's names in the split files against the
/// named text and the record. `text_of` reads a file of the tree by its
/// path from the tree root. A layout with no split statements agrees.
pub fn name_agreement(
    layout: &Layout,
    text_of: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Agreement {
    let mut out = Agreement::default();
    let split: BTreeMap<&str, &[Unit]> = layout
        .files
        .iter()
        .filter(|(path, entry)| {
            let placed = |u: &Unit| u.n.is_some() || u.linker.as_deref() == Some(STARTUP_PART);
            **path != layout.named_text && entry.units.iter().any(placed)
        })
        .map(|(path, entry)| (path.as_str(), entry.units.as_slice()))
        .collect();
    let count: usize = split
        .values()
        .map(|units| units.iter().filter(|u| u.n.is_some()).count())
        .sum();
    if count == 0 {
        return out;
    }
    let named = text_of(&layout.named_text).and_then(|text| parse(&text, Some(count)));
    let Some((named, statements)) = named.and_then(|p| Some((p.declared, p.statements?))) else {
        out.unread.push(layout.named_text.clone());
        return out;
    };
    let files: Vec<(&str, &[Unit])> = split.into_iter().collect();
    let declared = crate::par::map_ordered(&files, |(path, _)| {
        let parsed = text_of(path).and_then(|text| parse(&text, None));
        parsed.map(|parsed| parsed.declared)
    });
    let mut pieces = LaterPieces::new();
    for ((_, units), own) in files.iter().zip(&declared) {
        pieces.extend(own.iter().flat_map(|own| later_pieces(units, own)));
    }
    let at: Vec<usize> = (0..files.len()).collect();
    let parts = crate::par::map_ordered(&at, |&at| match &declared[at] {
        Some(own) => file_disagreements(files[at], own, &named, &statements, &pieces),
        None => Agreement {
            unread: vec![files[at].0.to_string()],
            ..Agreement::default()
        },
    });
    for part in parts {
        out.statements += part.statements;
        out.disagreements.extend(part.disagreements);
        out.unread.extend(part.unread);
    }
    out
}
