//! Runnable CommonJS emission for a stable-split tree.
//!
//! The review tree is byte-exact statement slices; this is the RUNNABLE
//! form. Cross-file references become `const <alias> = require("./x.js")`
//! plus `<alias>.x` at every site (form-aware: a bare callee becomes
//! `(0, <alias>.x)(…)`, `delete x` becomes `false`, a shorthand property
//! `x: <alias>.x`, a cross-file `var x = e` redeclaration the setter
//! assignment); declaring files export live accessors BEFORE their require
//! header; the wrapper's module context routes through
//! `.humanify/_bundle.js`; an `index.js` entry loads every file in
//! first-statement order, or in the prior tree's entry order where the
//! load-time effects allow ([`super::entry_order`]). Every rewrite is a byte-range splice of the ONE
//! parse's reference nodes — never a re-parse, never name matching.
//!
//! The emitter DECLINES (an `Err` with the reason) where the input
//! cannot be represented faithfully: cross-file function redeclaration,
//! redeclaration through a destructuring declarator, a redeclared wrapper
//! parameter, a load-time require cycle, an unsupported redeclaration
//! position. The caller then ships the review tree.
//!
//! Scope questions go to [`BabelScopes`] (Babel's model): the
//! wrapper scope's bindings in `Object.keys` order, their reference paths
//! and constant violations. Path questions go to [`babel`].

pub(crate) mod babel;
mod call_needs;
mod startup;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingPattern, Expression, ForStatementInit, ForStatementLeft, FunctionBody, Statement,
    VariableDeclaration, VariableDeclarationKind,
};
use oxc_semantic::{AstNodes, NodeId, Semantic};
use oxc_span::{GetSpan, Span};

use humanify_ag_model::js::cmp_utf16;

use crate::babel_view::unparen;
use crate::naming::waves::generate::{Replacement, TextView};
use crate::place::layout::METADATA_DIR;
use crate::rename::validated::scopes::{BabelScopes, BindingId, BindingKind, SiteType};

use super::align::{AlignSwitches, FileAssigns, align_file_statements, alignment_key};
use super::entry_order::{ENTRY_MARKER, pinned_entry_order};
use super::import_alias::{ImportAliases, ImportScope, PriorImportAliases, build_import_aliases};
use super::load_order::LoadOrderFacts;
use super::paths::compute_relative_import_path;
use super::startup_place::{PriorStartup, StartupCounts};
use startup::{Hosted, PartCall, StartupBody};

use babel::{
    WriteKind, classify_write, delete_of, is_bare_callee, is_load_time_site, is_shorthand_value,
    parent_is_declarator, parent_is_delete, this_belongs_to_wrapper,
};

// ---------------------------------------------------------------------------
// The wrapper
// ---------------------------------------------------------------------------

/// The wrapper function as the emit reads it.
pub struct WrapperView<'a> {
    /// The Function / ArrowFunctionExpression node (the load-time and
    /// `this` classification boundary).
    pub node: NodeId,
    /// Positional parameters: the name when the param is a plain
    /// Identifier (Babel's param list includes a rest element).
    pub params: Vec<Option<String>>,
    pub body: &'a FunctionBody<'a>,
}

/// Locate the wrapper function node whose span the run's bundle layout
/// (`toolchain::BundleLayout`) reported.
pub fn wrapper_view<'a>(semantic: &Semantic<'a>, span: Span) -> Option<WrapperView<'a>> {
    for node in semantic.nodes().iter() {
        match node.kind() {
            AstKind::Function(f) if f.span == span => {
                let mut params: Vec<Option<String>> = f
                    .params
                    .items
                    .iter()
                    .map(|p| match (&p.pattern, &p.initializer) {
                        (BindingPattern::BindingIdentifier(id), None) => Some(id.name.to_string()),
                        _ => None,
                    })
                    .collect();
                if f.params.rest.is_some() {
                    params.push(None);
                }
                return f.body.as_deref().map(|body| WrapperView {
                    node: node.id(),
                    params,
                    body,
                });
            }
            AstKind::ArrowFunctionExpression(a) if a.span == span => {
                let mut params: Vec<Option<String>> = a
                    .params
                    .items
                    .iter()
                    .map(|p| match (&p.pattern, &p.initializer) {
                        (BindingPattern::BindingIdentifier(id), None) => Some(id.name.to_string()),
                        _ => None,
                    })
                    .collect();
                if a.params.rest.is_some() {
                    params.push(None);
                }
                return match &a.body {
                    oxc_ast::ast::ArrowFunctionBody::FunctionBody(body) => Some(WrapperView {
                        node: node.id(),
                        params,
                        body,
                    }),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Inputs and outputs
// ---------------------------------------------------------------------------

/// Everything `emitRunnableCjs(code, ledger, wrapper, prior)` reads.
pub struct RunnableInput<'a, 's> {
    pub code: &'a str,
    pub semantic: &'s Semantic<'a>,
    pub scopes: &'s BabelScopes,
    pub wrapper: &'s WrapperView<'a>,
    /// `ledger.files` (the pipeline's are sorted by UTF-16 code units).
    pub files: &'s [String],
    /// `ledger.order`: each statement's file, bundle order.
    pub order: &'s [String],
    /// `ledger.emitHashes` / `emitNames` — the review split's layout.
    pub emit_hashes: &'s [String],
    pub emit_names: &'s [Option<String>],
    /// The prior tree's require aliases, per importer
    /// ([`super::import_alias::read_prior_import_aliases`]).
    pub prior_aliases: Option<&'s PriorImportAliases>,
    /// The prior tree's entry order (paths, [`super::entry_order`]):
    /// effect-free files keep their prior place in `index.js`.
    pub prior_entry: Option<&'s [String]>,
    /// Where the prior tree's files hold their startup statements
    /// ([`super::startup_place`]): a statement the input moved to
    /// another startup function keeps its place.
    pub prior_startup: Option<&'s PriorStartup>,
    /// `statementHash` / `statementAlignName` per bundle statement.
    pub bundle_hashes: &'s [String],
    pub bundle_names: &'s [Option<String>],
    pub facts: &'s [LoadOrderFacts],
    pub switches: AlignSwitches,
    /// Owner files forced to EXPORT a binding for a vendored body to read:
    /// (file, accessor name). A binding only cross-file
    /// referenced from vendor/ would otherwise get no accessor line — the
    /// emit's export set is driven by app-file references — leaving the
    /// vendor bridge nothing to require.
    pub forced_exports: &'s [(String, String)],
    /// The run's bundle layout: the wrapper parameters' roles in the
    /// shared bundle context (review R5 — by position for the CommonJS
    /// wrapper).
    pub layout: crate::toolchain::BundleLayout,
}

/// Where one emitted file's statements sit, as the emit wrote it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileLines {
    pub path: String,
    /// Lines before the first statement (the header and its blank line).
    pub header_lines: u32,
    /// `(bundle statement index, lines it takes)`, in emitted order.
    pub statements: Vec<(usize, u32)>,
    /// `(bundle statement index, line within the statement, lines)`: a
    /// run of lines the statement had in the bundle text that the file
    /// holds as one line (its start list, written to the load-order file).
    pub lifted: Vec<(usize, u32, u32)>,
    /// The entries of `statements` that hold only some lines of their
    /// statement: the pieces of a startup function written in pieces.
    pub parts: Vec<PartLines>,
}

/// A piece of a startup function, as a file holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartLines {
    /// Which entry of the file's `statements` it is.
    pub entry: usize,
    /// The lines of the statement in the bundle text it holds: the
    /// first (from 0) and how many.
    pub first: u32,
    pub count: u32,
    /// The function it is written as; `None`: the startup function.
    pub name: Option<String>,
    /// Its place among the function's pieces, in the order they run.
    pub nth: u32,
    /// Its last statement is the call of the next piece.
    pub calls_next: bool,
    /// The function has pieces in more than one file.
    pub apart: bool,
}

impl FileLines {
    pub fn total(&self) -> u32 {
        self.header_lines + self.statements.iter().map(|s| s.1).sum::<u32>()
    }

    /// Of a file that holds a startup function in pieces: per entry of
    /// `statements`, which of the statements the file starts it is or
    /// is a piece of (numbered in the order the file starts them), and
    /// which piece; none for a piece of a function with pieces in more
    /// than one file. `None`: every entry is a whole statement.
    pub fn pieces(&self) -> Option<Vec<Option<(usize, u32)>>> {
        if self.parts.is_empty() {
            return None;
        }
        let parts: HashMap<usize, &PartLines> = self.parts.iter().map(|p| (p.entry, p)).collect();
        let later = |entry: usize| parts.get(&entry).is_some_and(|p| p.name.is_some());
        let mut started: HashMap<usize, usize> = HashMap::new();
        for (entry, (statement, _)) in self.statements.iter().enumerate() {
            if !later(entry) {
                let next = started.len();
                started.insert(*statement, next);
            }
        }
        let of_entry = |(entry, (statement, _)): (usize, &(usize, u32))| {
            let part = parts.get(&entry).filter(|p| !p.apart);
            let whole = !parts.contains_key(&entry);
            let piece = part.map(|p| p.nth).or(whole.then_some(0))?;
            Some((*started.get(statement)?, piece))
        };
        Some(self.statements.iter().enumerate().map(of_entry).collect())
    }
}

fn line_count(text: &str) -> u32 {
    text.matches('\n').count() as u32 + 1
}

/// The emitted tree plus what the ledger records from it.
pub struct RunnableTree {
    /// One per ledger file, in `files` order.
    pub lines: Vec<FileLines>,
    /// Relative path → content, in insertion order (ledger files, then
    /// the bundle runtime, then the entry).
    pub files: Vec<(String, String)>,
    /// (importer, module, alias) for every require the tree writes,
    /// sorted by importer then module.
    pub aliases: Vec<(String, String, String)>,
    /// Per file (first-statement order), the bundle statement indexes in
    /// emitted order.
    pub layout: Vec<(String, Vec<usize>)>,
    /// The layout per ledger slot (`record_emitted_layout`).
    pub emit_hashes: Vec<String>,
    pub emit_names: Vec<Option<String>>,
    pub emit_indexes: Vec<usize>,
    /// What the emit did with the startup statements.
    pub startup: StartupCounts,
}

// ---------------------------------------------------------------------------
// The plan
// ---------------------------------------------------------------------------

/// One byte-range replacement inside the bundle text.
#[derive(Clone, Debug)]
struct Edit {
    start: u32,
    end: u32,
    text: String,
}

struct CrossBinding {
    decl_file: usize,
    /// Written from a file other than its own — needs a setter.
    writable: bool,
}

/// The inits one module's init calls before its own code, written to
/// the load-order file in place of the module's file.
struct StartList {
    /// The list's name in the load-order file.
    key: String,
    /// The calls' span in the bundle text.
    start: u32,
    end: u32,
    /// Each call's init and the file that declares it.
    calls: Vec<(String, usize)>,
}

struct BundleContext {
    var_name: String,
    files: HashSet<usize>,
    file_name: String,
}

/// An insertion-ordered `Map<K, Set<V>>`.
#[derive(Default)]
struct OrderedSets {
    keys: Vec<usize>,
    sets: HashMap<usize, (Vec<usize>, HashSet<usize>)>,
}

impl OrderedSets {
    fn add(&mut self, key: usize, value: usize) {
        let entry = self.sets.entry(key).or_insert_with(|| {
            self.keys.push(key);
            (Vec::new(), HashSet::new())
        });
        if entry.1.insert(value) {
            entry.0.push(value);
        }
    }

    fn get(&self, key: usize) -> &[usize] {
        self.sets.get(&key).map_or(&[], |(v, _)| v.as_slice())
    }
}

struct Plan<'a, 's> {
    input: &'s RunnableInput<'a, 's>,
    nodes: &'s AstNodes<'a>,
    statements: &'a [Statement<'a>],
    ranges: Vec<(u32, u32)>,
    /// The printer's view of the bundle text: writes every statement
    /// re-indented to its own depth, raw literal lines kept.
    text: TextView<'a>,
    /// statement index → owning file id (relocated).
    stmt_file: Vec<usize>,
    /// name → cross-file binding (only bindings that cross).
    cross: HashMap<String, CrossBinding>,
    /// statement index → edits (first one per start offset wins).
    edits: Vec<Vec<Edit>>,
    /// statement index → cross-file var redeclarations (id start, name),
    /// insertion order.
    redecls: Vec<Vec<(u32, String)>>,
    /// declaring file → names exported via accessor.
    exports: HashMap<usize, HashSet<String>>,
    /// reader file → declaring files it requires.
    requires: HashMap<usize, HashSet<usize>>,
    /// importer → module → the alias the importer binds it to.
    aliases: ImportAliases,
    directives: Vec<String>,
    load_time_edges: OrderedSets,
    /// The load-time edges that read a VALUE — any binding but a hoisted
    /// function declaration, which is initialized before its file's first
    /// statement runs and so readable mid-load (the accessor block sits
    /// before the requires for exactly that).
    load_time_value_edges: OrderedSets,
    /// file → the files a call it makes at load needs loaded
    /// ([`Plan::load_time_call_needs`]).
    load_time_call_needs: OrderedSets,
    /// Files whose LAZILY used requires are emitted after their body
    /// ([`Plan::settle_load_order`]); empty unless a load-order hazard
    /// was found.
    deferred: HashSet<usize>,
    /// The entry's require order when it is not bundle order
    /// ([`Plan::adopt_prior_entry_order`]).
    entry: Option<Vec<usize>>,
    bundle_context: Option<BundleContext>,
    /// statement index → its start list, when it has one.
    start_lists: Vec<Option<StartList>>,
    /// Where the callee of every listed call starts.
    listed_sites: HashSet<u32>,
    /// The name files bind the load-order file to, and its path.
    load_order: (String, String),
    /// (start, end) → identifier node (IdentifierReference /
    /// BindingIdentifier): violation targets come back as spans.
    ident_at: HashMap<(u32, u32), NodeId>,
    /// name → the binding `getBinding` resolves from the wrapper scope.
    lookup: HashMap<String, BindingId>,
    /// statement index → the startup function it is, when the emit may
    /// write it in pieces ([`startup`]).
    bodies: BTreeMap<usize, StartupBody<'a>>,
    /// statement index → the file of each of its startup statements,
    /// for a startup function with a statement in another file.
    hosted: BTreeMap<usize, Hosted>,
    /// Every call from a piece of a startup function to the piece that
    /// follows it in another file.
    part_calls: Vec<PartCall>,
}

/// The name and the function of `var name = helper(function)`: the
/// shape of a lazily started module's init.
fn init_function<'b, 'a>(statement: &'b Statement<'a>) -> Option<(&'b str, &'b Expression<'a>)> {
    let Statement::VariableDeclaration(declaration) = statement else {
        return None;
    };
    let [declarator] = declaration.declarations.as_slice() else {
        return None;
    };
    let BindingPattern::BindingIdentifier(id) = &declarator.id else {
        return None;
    };
    let Some(Expression::CallExpression(call)) = &declarator.init else {
        return None;
    };
    let [argument] = call.arguments.as_slice() else {
        return None;
    };
    let function = argument.as_expression()?;
    matches!(call.callee, Expression::Identifier(_)).then_some((id.name.as_str(), function))
}

/// The name and body of `var name = helper(() => { … })`.
fn init_body<'b, 'a>(statement: &'b Statement<'a>) -> Option<(&'b str, &'b [Statement<'a>])> {
    let (name, function) = init_function(statement)?;
    let body: &FunctionBody<'a> = match function {
        Expression::ArrowFunctionExpression(arrow) => match &arrow.body {
            oxc_ast::ast::ArrowFunctionBody::FunctionBody(body) => body,
            _ => return None,
        },
        Expression::FunctionExpression(function) => function.body.as_deref()?,
        _ => return None,
    };
    Some((name, &body.statements))
}

/// The load-order file's name in the metadata folder.
pub const LOAD_ORDER_FILE: &str = "load-order.js";

/// The name of an init's start list: `initFoo` gives `beforeFoo`.
pub(crate) fn list_key(init: &str) -> String {
    let rest = init.strip_prefix("init").unwrap_or(init);
    let mut chars = rest.chars();
    let first: String = chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    format!("before{first}{}", chars.as_str())
}

/// Binary-search the top-level statement index containing a position.
fn stmt_index_of(ranges: &[(u32, u32)], pos: u32) -> Option<usize> {
    let (mut lo, mut hi) = (0i64, ranges.len() as i64 - 1);
    while lo <= hi {
        let m = ((lo + hi) >> 1) as usize;
        let (start, end) = ranges[m];
        if pos < start {
            hi = m as i64 - 1;
        } else if pos >= end {
            lo = m as i64 + 1;
        } else {
            return Some(m);
        }
    }
    None
}

impl Plan<'_, '_> {
    fn add_edit(&mut self, stmt: usize, edit: Edit) {
        if !self.edits[stmt].iter().any(|e| e.start == edit.start) {
            self.edits[stmt].push(edit);
        }
    }

    /// The statement a position is in and the file its text is
    /// written in: the statement's file, or for a startup statement
    /// that stands in another file, that file.
    fn file_at(&self, pos: u32) -> Option<(usize, usize)> {
        let stmt = stmt_index_of(&self.ranges, pos)?;
        let hosted = self.hosted.get(&stmt).and_then(|h| h.file_at(pos));
        Some((stmt, hosted.unwrap_or(self.stmt_file[stmt])))
    }

    /// The alias `reader` binds `decl` to.
    fn ns(&self, reader: usize, decl: usize) -> Result<&str, EmitError> {
        self.aliases
            .get(&reader)
            .and_then(|m| m.get(&decl))
            .map(String::as_str)
            .ok_or_else(|| EmitError::NoAlias {
                module: self.input.files[decl].clone(),
                reader: self.input.files[reader].clone(),
            })
    }

    fn wrapper_scope_bindings(&self) -> &[(String, BindingId)] {
        let sid = self.input.scopes.scope_of_node(self.input.wrapper.node);
        &self.input.scopes.initial_maps[sid.0 as usize]
    }

    /// `scope.getBinding(name)` from the wrapper scope (its own map, then
    /// its ancestors').
    fn get_binding(&self, name: &str) -> Option<BindingId> {
        self.lookup.get(name).copied()
    }

    /// The identifier node behind a violation target span.
    fn ident(&self, span: Span) -> Option<NodeId> {
        self.ident_at.get(&(span.start, span.end)).copied()
    }

    fn slice(&self, start: u32, end: u32) -> &str {
        &self.input.code[start as usize..end as usize]
    }

    // -- start lists ----------------------------------------------------------------

    /// The file declaring the init a statement of an init body calls
    /// with no argument, and the init's name.
    fn listed_call(&self, statement: &Statement<'_>) -> Option<(u32, String, usize)> {
        let Statement::ExpressionStatement(e) = statement else {
            return None;
        };
        let Expression::CallExpression(call) = &e.expression else {
            return None;
        };
        let Expression::Identifier(callee) = &call.callee else {
            return None;
        };
        if !call.arguments.is_empty() || call.optional {
            return None;
        }
        let binding = self.input.scopes.binding(self.get_binding(&callee.name)?);
        let at = callee.span.start;
        let declared = stmt_index_of(&self.ranges, binding.id_span.start)?;
        let reads_it = binding.refs.iter().any(|r| r.span.start == at);
        let is_init = init_body(&self.statements[declared]).is_some();
        (reads_it && is_init && binding.kind != BindingKind::Param)
            .then(|| (at, callee.name.to_string(), self.stmt_file[declared]))
    }

    /// Find every init's leading init calls and replace them, in the
    /// init, with one call of its list in the load-order file.
    fn find_start_lists(&mut self) {
        let mut name = "loadOrder".to_string();
        while self.input.code.contains(&name) {
            name.push('_');
        }
        let mut keys = HashSet::new();
        let mut lists = Vec::with_capacity(self.statements.len());
        for statement in self.statements {
            let found = init_body(statement).and_then(|(init, body)| {
                let calls: Vec<(u32, String, usize)> =
                    body.iter().map_while(|s| self.listed_call(s)).collect();
                let last = body.get(calls.len().checked_sub(1)?)?.span().end;
                let mut key = list_key(init);
                while !keys.insert(key.clone()) {
                    key.push('_');
                }
                Some((key, body[0].span().start, last, calls))
            });
            lists.push(found);
        }
        for (idx, found) in lists.into_iter().enumerate() {
            let list = found.map(|(key, start, end, calls)| {
                self.listed_sites.extend(calls.iter().map(|c| c.0));
                let text = format!("(0, {name}.{key})();");
                self.add_edit(idx, Edit { start, end, text });
                StartList {
                    key,
                    start,
                    end,
                    calls: calls.into_iter().map(|c| (c.1, c.2)).collect(),
                }
            });
            self.start_lists.push(list);
        }
        self.load_order.0 = name;
    }

    // -- edits -------------------------------------------------------------------

    /// `editForTarget`: one cross-file READ, form-aware.
    fn edit_for_target(&self, id: NodeId, span: Span, name: &str, target: &str) -> Edit {
        let text = if is_shorthand_value(self.nodes, id, span) {
            format!("{name}: {target}")
        } else if is_bare_callee(self.nodes, id, span) {
            format!("(0, {target})")
        } else {
            target.to_string()
        };
        Edit {
            start: span.start,
            end: span.end,
            text,
        }
    }

    /// `editForWriteTarget`.
    fn edit_for_write_target(&self, id: NodeId, span: Span, name: &str, target: &str) -> Edit {
        let text = if is_shorthand_value(self.nodes, id, span) {
            format!("{name}: {target}")
        } else {
            target.to_string()
        };
        Edit {
            start: span.start,
            end: span.end,
            text,
        }
    }

    // -- bindings ------------------------------------------------------------------

    /// `recordCrossSite`: `reader` is the file the site is written in.
    fn record_cross_site(&mut self, reader: usize, name: &str, decl_file: usize, site: NodeId) {
        self.exports
            .entry(decl_file)
            .or_default()
            .insert(name.to_string());
        self.requires.entry(reader).or_default().insert(decl_file);
        if is_load_time_site(self.nodes, site, self.input.wrapper.node) {
            self.load_time_edges.add(reader, decl_file);
            let hoisted = self
                .get_binding(name)
                .is_some_and(|b| self.input.scopes.binding(b).kind == BindingKind::Hoisted);
            if !hoisted {
                self.load_time_value_edges.add(reader, decl_file);
            }
        }
    }

    /// `planReads`: true when any read crossed.
    fn plan_reads(
        &mut self,
        name: &str,
        binding: BindingId,
        decl_file: usize,
    ) -> Result<bool, EmitError> {
        let refs = self.input.scopes.binding(binding).refs.clone();
        let mut crosses = false;
        for site in refs {
            if site.ty != SiteType::Identifier {
                continue;
            }
            let Some((stmt, file)) = self.file_at(site.span.start) else {
                continue;
            };
            if self.listed_sites.contains(&site.span.start) {
                // Called from the load-order file, not from this one.
                let exported = self.exports.entry(decl_file).or_default();
                exported.insert(name.to_string());
                continue;
            }
            if file == decl_file {
                continue;
            }
            if let Some(unary) = delete_of(self.nodes, site.node, site.span) {
                // Neutralized in place — no namespace reference, no edge.
                self.add_edit(
                    stmt,
                    Edit {
                        start: unary.start,
                        end: unary.end,
                        text: "false".into(),
                    },
                );
                continue;
            }
            let target = format!("{}.{name}", self.ns(file, decl_file)?);
            let edit = self.edit_for_target(site.node, site.span, name, &target);
            self.add_edit(stmt, edit);
            self.record_cross_site(file, name, decl_file, site.node);
            crosses = true;
        }
        Ok(crosses)
    }

    /// `planWriteTarget`: true when it crossed.
    fn plan_write_target(
        &mut self,
        name: &str,
        decl_file: usize,
        span: Span,
    ) -> Result<bool, EmitError> {
        let Some((stmt, file)) = self.file_at(span.start) else {
            return Ok(false);
        };
        if file == decl_file {
            return Ok(false);
        }
        let Some(id) = self.ident(span) else {
            return Err(EmitError::NoIdentifier(span));
        };
        if parent_is_delete(self.nodes, id) {
            // Neutralized by the read rewrite; never a write.
            return Ok(false);
        }
        match classify_write(self.nodes, id, span) {
            WriteKind::FnRedecl => {
                return Err(EmitError::FunctionRedeclaration {
                    name: name.to_string(),
                });
            }
            WriteKind::PatternRedecl => {
                return Err(EmitError::PatternRedeclaration {
                    name: name.to_string(),
                });
            }
            WriteKind::VarRedecl => {
                let list = &mut self.redecls[stmt];
                match list.iter_mut().find(|(s, _)| *s == span.start) {
                    Some(entry) => entry.1 = name.to_string(),
                    None => list.push((span.start, name.to_string())),
                }
            }
            WriteKind::Write => {
                let target = format!("{}.{name}", self.ns(file, decl_file)?);
                let edit = self.edit_for_write_target(id, span, name, &target);
                self.add_edit(stmt, edit);
            }
        }
        self.record_cross_site(file, name, decl_file, id);
        Ok(true)
    }

    /// `planBinding`.
    fn plan_binding(&mut self, name: &str, binding: BindingId) -> Result<(), EmitError> {
        let b = self.input.scopes.binding(binding);
        let Some(decl_stmt) = stmt_index_of(&self.ranges, b.id_span.start) else {
            return Ok(());
        };
        let decl_file = self.stmt_file[decl_stmt];
        let targets = b.violation_targets.clone();
        let read_crosses = self.plan_reads(name, binding, decl_file)?;
        let mut writable = false;
        for spans in targets {
            for span in spans {
                if self.plan_write_target(name, decl_file, span)? {
                    writable = true;
                }
            }
        }
        if read_crosses || writable {
            self.cross.insert(
                name.to_string(),
                CrossBinding {
                    decl_file,
                    writable,
                },
            );
        }
        Ok(())
    }

    // -- the wrapper's module context ------------------------------------------------

    /// `reserveBundleVar`.
    fn reserve_bundle_var(&self) -> String {
        let taken: HashSet<&str> = self
            .aliases
            .values()
            .flat_map(|m| m.values().map(String::as_str))
            .collect();
        let mut v = "__bundle".to_string();
        let mut n = 2;
        while taken.contains(v.as_str()) || self.get_binding(&v).is_some() {
            v = format!("__bundle_{n}");
            n += 1;
        }
        v
    }

    /// `planContextBinding` (reads, then writes) for one wrapper param.
    fn plan_context_binding(
        &mut self,
        param: &str,
        target: &str,
        ctx_files: &mut HashSet<usize>,
    ) -> Result<(), EmitError> {
        let Some(binding) = self.get_binding(param) else {
            return Ok(());
        };
        let b = self.input.scopes.binding(binding);
        if b.kind != BindingKind::Param {
            return Ok(());
        }
        let refs = b.refs.clone();
        let targets = b.violation_targets.clone();
        for site in refs {
            if site.ty != SiteType::Identifier {
                continue;
            }
            let Some((stmt, file)) = self.file_at(site.span.start) else {
                continue;
            };
            if let Some(unary) = delete_of(self.nodes, site.node, site.span) {
                self.add_edit(
                    stmt,
                    Edit {
                        start: unary.start,
                        end: unary.end,
                        text: "false".into(),
                    },
                );
                continue;
            }
            let edit = self.edit_for_target(site.node, site.span, param, target);
            self.add_edit(stmt, edit);
            ctx_files.insert(file);
        }
        for spans in targets {
            for span in spans {
                let Some((stmt, file)) = self.file_at(span.start) else {
                    continue;
                };
                let Some(id) = self.ident(span) else {
                    return Err(EmitError::NoIdentifier(span));
                };
                if parent_is_declarator(self.nodes, id) {
                    return Err(EmitError::ParamRedeclared {
                        param: param.to_string(),
                    });
                }
                let edit = self.edit_for_write_target(id, span, param, target);
                self.add_edit(stmt, edit);
                ctx_files.insert(file);
            }
        }
        Ok(())
    }

    /// `planTopLevelThis`.
    fn plan_top_level_this(&mut self, var_name: &str, ctx_files: &mut HashSet<usize>) {
        let target = format!("{var_name}.thisArg");
        let wrapper = self.input.wrapper.node;
        let wrapper_span = self.nodes.get_node(wrapper).span();
        let this_nodes: Vec<(NodeId, Span)> = self
            .nodes
            .iter()
            .filter_map(|n| match n.kind() {
                AstKind::ThisExpression(t)
                    if t.span.start >= wrapper_span.start && t.span.end <= wrapper_span.end =>
                {
                    Some((n.id(), t.span))
                }
                _ => None,
            })
            .collect();
        for (id, span) in this_nodes {
            if !this_belongs_to_wrapper(self.nodes, id, wrapper) {
                continue;
            }
            let Some((stmt, file)) = self.file_at(span.start) else {
                continue;
            };
            let text = if is_bare_callee(self.nodes, id, span) {
                format!("(0, {target})")
            } else {
                target.clone()
            };
            self.add_edit(
                stmt,
                Edit {
                    start: span.start,
                    end: span.end,
                    text,
                },
            );
            ctx_files.insert(file);
        }
    }

    /// `planWrapperContext`.
    fn plan_wrapper_context(&mut self) -> Result<(), EmitError> {
        let roles = self.input.layout.wrapper_parameter_roles();
        let var_name = self.reserve_bundle_var();
        let mut ctx_files = HashSet::new();
        let params = self.input.wrapper.params.clone();
        for (i, param) in params.iter().enumerate() {
            let (Some(context), Some(param)) = (roles.get(i), param) else {
                continue;
            };
            let prop = context.role;
            self.plan_context_binding(param, &format!("{var_name}.{prop}"), &mut ctx_files)?;
        }
        self.plan_top_level_this(&var_name, &mut ctx_files);
        if !ctx_files.is_empty() {
            self.bundle_context = Some(BundleContext {
                var_name,
                files: ctx_files,
                file_name: String::new(),
            });
        }
        Ok(())
    }

    /// `assertLoadTimeAcyclic`.
    fn assert_load_time_acyclic(&self) -> Result<(), EmitError> {
        #[derive(Clone, Copy, PartialEq)]
        enum Color {
            Gray,
            Black,
        }
        fn visit(
            plan: &Plan<'_, '_>,
            file: usize,
            colors: &mut HashMap<usize, Color>,
            stack: &mut Vec<usize>,
        ) -> Result<(), EmitError> {
            colors.insert(file, Color::Gray);
            stack.push(file);
            for &dep in plan.load_time_edges.get(file) {
                match colors.get(&dep) {
                    Some(Color::Gray) => {
                        let at = stack.iter().position(|&f| f == dep).unwrap_or(0);
                        let mut cycle: Vec<String> = stack[at..]
                            .iter()
                            .map(|&f| plan.input.files[f].clone())
                            .collect();
                        cycle.push(plan.input.files[dep].clone());
                        return Err(EmitError::Cycle(cycle));
                    }
                    Some(Color::Black) => {}
                    None => visit(plan, dep, colors, stack)?,
                }
            }
            stack.pop();
            colors.insert(file, Color::Black);
            Ok(())
        }
        let mut colors = HashMap::new();
        let mut stack = Vec::new();
        for &file in &self.load_time_edges.keys {
            if !colors.contains_key(&file) {
                visit(self, file, &mut colors, &mut stack)?;
            }
        }
        Ok(())
    }
}

impl Plan<'_, '_> {
    /// A file's requires in emitted order: (loaded in the header, loaded on
    /// first use). Only a deferred file has on-first-use requires — its
    /// lazily used files (no load-time read of them), each behind a lazy
    /// namespace ([`lazy_require_line`]).
    fn require_lists(&self, file: usize) -> (Vec<usize>, Vec<usize>) {
        let mut decls: Vec<usize> = self
            .requires
            .get(&file)
            .map(|r| r.iter().copied().collect())
            .unwrap_or_default();
        decls.sort_by(|&a, &b| cmp_utf16(&self.input.files[a], &self.input.files[b]));
        if !self.deferred.contains(&file) {
            return (decls, Vec::new());
        }
        let load_time = self.load_time_edges.get(file);
        decls.into_iter().partition(|d| load_time.contains(d))
    }

    /// The entry's require order (`entry_source`): the adopted order, else
    /// [`Self::bundle_entry_order`].
    fn entry_order(&self) -> Vec<usize> {
        self.entry
            .clone()
            .unwrap_or_else(|| self.bundle_entry_order())
    }

    /// First-statement order, then every file.
    fn bundle_entry_order(&self) -> Vec<usize> {
        let mut seen = HashSet::new();
        self.stmt_file
            .iter()
            .copied()
            .chain(0..self.input.files.len())
            .filter(|f| seen.insert(*f))
            .collect()
    }

    /// Node's CommonJS load of the emitted tree, simulated from its entry:
    /// a file runs its header requires, then its body, then its tail
    /// requires. A HAZARD is a body's load-time read of a file still in its
    /// header — its bindings not yet assigned (the read sees `undefined`);
    /// a hoisted function declaration is readable mid-load, so only VALUE
    /// reads count, and what a function CALLED at load needs
    /// ([`Plan::load_time_call_needs`]).
    /// Returns the load stack from that file to the reader. The
    /// load-time-cycle check cannot see it: the chain into the reader may
    /// run through LAZY requires (a file needed only inside functions is
    /// still required in the header).
    fn load_order_hazard(&self) -> Option<Vec<usize>> {
        #[derive(Clone, Copy, PartialEq)]
        enum Phase {
            Header,
            Ran,
        }
        fn visit(
            plan: &Plan<'_, '_>,
            file: usize,
            phase: &mut HashMap<usize, Phase>,
            stack: &mut Vec<usize>,
        ) -> Option<Vec<usize>> {
            phase.insert(file, Phase::Header);
            stack.push(file);
            // On-first-use requires load whenever first read — never in
            // the header; the entry loads them in its own order.
            let (header, _) = plan.require_lists(file);
            for dep in header {
                if !phase.contains_key(&dep)
                    && let Some(path) = visit(plan, dep, phase, stack)
                {
                    return Some(path);
                }
            }
            let value_reads = plan.load_time_value_edges.get(file);
            let call_needs = plan.load_time_call_needs.get(file);
            for &dep in value_reads.iter().chain(call_needs) {
                if dep != file && phase.get(&dep) == Some(&Phase::Header) {
                    let at = stack.iter().position(|&f| f == dep).unwrap_or(0);
                    return Some(stack[at..].to_vec());
                }
            }
            phase.insert(file, Phase::Ran);
            stack.pop();
            None
        }
        let mut phase = HashMap::new();
        let mut stack = Vec::new();
        for file in self.entry_order() {
            if !phase.contains_key(&file)
                && let Some(path) = visit(self, file, &mut phase, &mut stack)
            {
                return Some(path);
            }
        }
        None
    }

    /// Settle the tree's load order: while the simulated load reads a
    /// file mid-load ([`Self::load_order_hazard`]), every file on that load
    /// stack loads its lazily used files on FIRST USE instead of in its
    /// header. Its body then runs before they load — and a function it
    /// calls at load that does use one still finds it (the namespace
    /// loads it then), which a require moved below the body would not.
    /// Deferring only shortens a header, so it converges; a hazard with
    /// nothing left to defer is a decline. A tree with no hazard is
    /// emitted byte for byte as before.
    fn settle_load_order(&mut self) -> Result<(), EmitError> {
        while let Some(path) = self.load_order_hazard() {
            let newly: Vec<usize> = path
                .iter()
                .copied()
                .filter(|&f| !self.deferred.contains(&f))
                .filter(|&f| {
                    let load_time = self.load_time_edges.get(f);
                    self.requires
                        .get(&f)
                        .is_some_and(|r| r.iter().any(|d| !load_time.contains(d)))
                })
                .collect();
            if newly.is_empty() {
                let name = |i: usize| self.input.files[path[i]].clone();
                return Err(EmitError::LoadOrderHazard {
                    reader: name(path.len() - 1),
                    read: name(0),
                });
            }
            self.deferred.extend(newly);
        }
        Ok(())
    }
}

impl Plan<'_, '_> {
    /// Files whose body does something observable at load
    /// ([`super::entry_order`]): a statement with a load-time effect or a
    /// write to another file's binding.
    fn effect_files(&self) -> Vec<bool> {
        let mut effect = vec![false; self.input.files.len()];
        for (idx, facts) in self.input.facts.iter().enumerate() {
            let Some(&file) = self.stmt_file.get(idx) else {
                continue;
            };
            let foreign_write = facts
                .writes
                .iter()
                .any(|w| self.cross.get(w).is_some_and(|c| c.decl_file != file));
            if facts.effects || foreign_write {
                effect[file] = true;
            }
        }
        effect
    }

    /// Keep the prior tree's entry order where the load allows it
    /// ([`pinned_entry_order`]); bundle order when there is no prior or the
    /// new order would read a file mid-load. Runs after
    /// [`Self::settle_load_order`], whose deferrals it never changes.
    fn adopt_prior_entry_order(&mut self) {
        let Some(prior) = self.input.prior_entry else {
            return;
        };
        let bundle = self.bundle_entry_order();
        let headers: Vec<Vec<usize>> = (0..self.input.files.len())
            .map(|f| self.require_lists(f).0)
            .collect();
        let effect = self.effect_files();
        let Some(order) = pinned_entry_order(&bundle, self.input.files, prior, &headers, &effect)
        else {
            return;
        };
        self.entry = Some(order);
        if self.load_order_hazard().is_some() {
            self.entry = None;
        }
    }
}

/// A namespace that requires its file on FIRST USE (a deferred file's
/// lazily used dependency): every cross-file access is `ns.name` (read)
/// or `ns.name = v` (write), so a get and a set trap cover them.
fn lazy_require_line(ns: &str, rel: &str) -> String {
    format!(
        "const {ns} = new Proxy({{}}, {{ get: (_, k) => require(\"{rel}\")[k], set: (_, k, v) => {{ require(\"{rel}\")[k] = v; return true; }} }});"
    )
}

// ---------------------------------------------------------------------------
// The import scope ([`super::import_alias`] chooses the aliases)
// ---------------------------------------------------------------------------

/// Babel Identifier-node names per statement file:
/// every identifier in a binding or reference position, minus property
/// positions and the cross-file reads the emit itself rewrites.
fn identifier_names_by_file(
    plan: &Plan<'_, '_>,
    rewritten: &HashSet<NodeId>,
    local: &HashSet<u32>,
) -> HashMap<usize, HashSet<String>> {
    let nodes = plan.nodes;
    let mut by_file: HashMap<usize, HashSet<String>> = HashMap::new();
    for &f in &plan.stmt_file {
        by_file.entry(f).or_default();
    }
    let mut add = |span: Span, name: &str| {
        if let Some((_, file)) = plan.file_at(span.start) {
            by_file.entry(file).or_default().insert(name.to_string());
        }
    };
    for node in nodes.iter() {
        match node.kind() {
            AstKind::IdentifierReference(r) => {
                if !rewritten.contains(&node.id()) && !local.contains(&r.span.start) {
                    add(r.span, &r.name);
                }
            }
            AstKind::BindingIdentifier(b) => {
                if !local.contains(&b.span.start) {
                    add(b.span, &b.name);
                }
            }
            AstKind::LabelIdentifier(l) => add(l.span, &l.name),
            AstKind::PrivateIdentifier(p) => add(p.span, &p.name),
            AstKind::IdentifierName(n) => {
                let property = crate::babel_view::parent(nodes, node.id()).is_some_and(|p| {
                    matches!(
                        nodes.kind(p),
                        AstKind::StaticMemberExpression(_)
                            | AstKind::ObjectProperty(_)
                            | AstKind::BindingProperty(_)
                            | AstKind::AssignmentTargetPropertyProperty(_)
                            | AstKind::MethodDefinition(_)
                            | AstKind::PropertyDefinition(_)
                    )
                });
                if !property {
                    add(n.span, &n.name);
                }
            }
            // Babel MetaProperty{meta, property}: two Identifier nodes.
            AstKind::ImportMeta(m) => {
                add(m.span, "import");
                add(m.span, "meta");
            }
            AstKind::NewTarget(m) => {
                add(m.span, "new");
                add(m.span, "target");
            }
            _ => {}
        }
    }
    by_file
}

// ---------------------------------------------------------------------------
// Namespace-augmentation relocation (the 2.1.172+ boot fix)
// ---------------------------------------------------------------------------

/// `isCopyPropsHelper(binding)`: `(target, source) => { for (k in source)
/// f(target, k, …) }`, shape-matched.
fn is_copy_props_helper(plan: &Plan<'_, '_>, binding: BindingId) -> bool {
    let nodes = plan.nodes;
    let path = plan.input.scopes.binding(binding).path_node;
    let (params, body_node) = match nodes.kind(path) {
        AstKind::VariableDeclarator(d) => match d.init.as_ref().map(unparen) {
            Some(Expression::ArrowFunctionExpression(a)) => (a.params.as_ref(), a.body.span()),
            Some(Expression::FunctionExpression(f)) => match &f.body {
                Some(b) => (f.params.as_ref(), b.span),
                None => return false,
            },
            _ => return false,
        },
        AstKind::Function(f) if f.is_declaration() => match &f.body {
            Some(b) => (f.params.as_ref(), b.span),
            None => return false,
        },
        _ => return false,
    };
    // Babel's params list counts a rest element; the first two must be
    // plain Identifiers.
    let count = params.items.len() + usize::from(params.rest.is_some());
    if count < 2 {
        return false;
    }
    let ident = |i: usize| match params.items.get(i) {
        Some(p) if p.initializer.is_none() => match &p.pattern {
            BindingPattern::BindingIdentifier(b) => Some(b.name.as_str()),
            _ => None,
        },
        _ => None,
    };
    let (Some(p0), Some(p1)) = (ident(0), ident(1)) else {
        return false;
    };
    let within = |s: Span, outer: Span| s.start >= outer.start && s.end <= outer.end;
    nodes.iter().any(|n| {
        let AstKind::ForInStatement(f) = n.kind() else {
            return false;
        };
        if !within(f.span, body_node) {
            return false;
        }
        if !matches!(unparen(&f.right), Expression::Identifier(r) if r.name == p1) {
            return false;
        }
        let loop_body = f.body.span();
        nodes.iter().any(|c| match c.kind() {
            AstKind::CallExpression(call) => {
                within(call.span, loop_body)
                    && !babel::is_babel_optional_call(call)
                    && call.arguments.len() >= 2
                    && matches!(
                        call.arguments[0].as_expression().map(unparen),
                        Some(Expression::Identifier(a)) if a.name == p0
                    )
            }
            _ => false,
        })
    })
}

/// `relocateNamespaceAugmentations`: each top-level copy-props call on a
/// bare identifier moves to the file that DEFINES its target.
fn relocate_namespace_augmentations(plan: &mut Plan<'_, '_>) {
    for (idx, decl_idx) in namespace_augmentations(plan) {
        plan.stmt_file[idx] = plan.stmt_file[decl_idx];
    }
}

/// The top-level copy-props calls on a bare identifier, each with the
/// statement that declares its target (declared earlier in the bundle),
/// in statement order — whatever file each statement is in.
fn namespace_augmentations(plan: &Plan<'_, '_>) -> Vec<(usize, usize)> {
    let mut helper_cache: HashMap<BindingId, bool> = HashMap::new();
    let mut out = Vec::new();
    for idx in 0..plan.statements.len() {
        let Statement::ExpressionStatement(stmt) = &plan.statements[idx] else {
            continue;
        };
        let Expression::CallExpression(call) = unparen(&stmt.expression) else {
            continue;
        };
        if call.arguments.len() < 2 {
            continue;
        }
        let (Expression::Identifier(callee), Some(Expression::Identifier(target))) = (
            unparen(&call.callee),
            call.arguments[0].as_expression().map(unparen),
        ) else {
            continue;
        };
        let Some(helper) = plan.get_binding(&callee.name) else {
            continue;
        };
        let is_helper = match helper_cache.get(&helper) {
            Some(&v) => v,
            None => {
                let v = is_copy_props_helper(plan, helper);
                helper_cache.insert(helper, v);
                v
            }
        };
        if !is_helper {
            continue;
        }
        let Some(tb) = plan.get_binding(&target.name) else {
            continue;
        };
        let b = plan.input.scopes.binding(tb);
        if b.kind == BindingKind::Param {
            continue;
        }
        let Some(decl_idx) = stmt_index_of(&plan.ranges, b.id_span.start) else {
            continue;
        };
        if decl_idx > idx {
            continue;
        }
        out.push((idx, decl_idx));
    }
    out
}

/// The bundle's load-time references between top-level statements,
/// whatever file each statement is placed in: what
/// [`Plan::assert_load_time_acyclic`] reads once the files are fixed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadGraph {
    /// (reading statement, declaring statement): a read or write of a
    /// wrapper-scope binding that runs while the reader's file loads.
    pub edges: Vec<(usize, usize)>,
    /// (statement, statement it follows): the runnable emit writes a
    /// namespace augmentation into the file of the statement declaring
    /// its target, in this order.
    pub follows: Vec<(usize, usize)>,
}

/// The [`LoadGraph`] of `input`'s bundle (its `files`/`order` only have
/// to be consistent; the graph does not depend on them).
pub fn load_graph(input: &RunnableInput<'_, '_>) -> Result<LoadGraph, EmitError> {
    let plan = new_plan(input)?;
    let wrapper = input.wrapper.node;
    let mut edges = BTreeSet::new();
    let mut add = |reader: Option<usize>, decl: usize, id: NodeId| {
        if let Some(reader) = reader
            && reader != decl
            && is_load_time_site(plan.nodes, id, wrapper)
        {
            edges.insert((reader, decl));
        }
    };
    for (_, bid) in plan.wrapper_scope_bindings() {
        let b = input.scopes.binding(*bid);
        if b.kind == BindingKind::Param {
            continue;
        }
        let Some(decl) = stmt_index_of(&plan.ranges, b.id_span.start) else {
            continue;
        };
        for site in &b.refs {
            if site.ty != SiteType::Identifier
                || delete_of(plan.nodes, site.node, site.span).is_some()
            {
                continue;
            }
            add(
                stmt_index_of(&plan.ranges, site.span.start),
                decl,
                site.node,
            );
        }
        for span in b.violation_targets.iter().flatten() {
            let Some(id) = plan.ident(*span) else {
                continue;
            };
            if parent_is_delete(plan.nodes, id) {
                continue;
            }
            add(stmt_index_of(&plan.ranges, span.start), decl, id);
        }
    }
    Ok(LoadGraph {
        edges: edges.into_iter().collect(),
        follows: namespace_augmentations(&plan),
    })
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

/// The text of `[start, end)`, re-indented, with
/// the non-overlapping splices applied, every line moved left by the
/// indentation of the line `start` sits on — the bytes the formatter
/// prints for the node at depth 0, wherever it sat in the bundle. A line
/// that begins inside a template quasi or a string is content and stays
/// byte for byte (the one owner: [`TextView::pretty`]).
fn reindented(
    text: &TextView<'_>,
    start: u32,
    end: u32,
    edits: &[Edit],
) -> Result<String, EmitError> {
    let mut sorted: Vec<&Edit> = edits.iter().collect();
    sorted.sort_by_key(|e| (e.start, e.end));
    if sorted.windows(2).any(|w| w[1].start < w[0].end) {
        return Err(EmitError::Internal(
            "runnable emit: overlapping rewrites (internal)",
        ));
    }
    let replacements: Vec<Replacement> = sorted
        .into_iter()
        .map(|e| Replacement {
            span: Span::new(e.start, e.end),
            text: e.text.clone(),
        })
        .collect();
    Ok(text.pretty(Span::new(start, end), &replacements, true))
}

/// `takeWithin`: remove and return the pool edits inside [start, end).
fn take_within(pool: &mut Vec<Edit>, start: u32, end: u32) -> Vec<Edit> {
    let mut taken = Vec::new();
    let mut i = pool.len();
    while i > 0 {
        i -= 1;
        if pool[i].start >= start && pool[i].end <= end {
            taken.push(pool.remove(i));
        }
    }
    taken
}

fn declaration_kind(kind: VariableDeclarationKind) -> &'static str {
    match kind {
        VariableDeclarationKind::Var => "var",
        VariableDeclarationKind::Let => "let",
        VariableDeclarationKind::Const => "const",
        VariableDeclarationKind::Using => "using",
        VariableDeclarationKind::AwaitUsing => "await using",
    }
}

impl Plan<'_, '_> {
    fn ns_of_cross(&self, reader: usize, name: &str) -> Result<&str, EmitError> {
        let c = self
            .cross
            .get(name)
            .ok_or_else(|| EmitError::NoCrossRecord {
                name: name.to_string(),
            })?;
        self.ns(reader, c.decl_file)
    }

    /// `assignmentFor`: `ns.name = <init>` (None for a bare redeclaration).
    fn assignment_for(
        &self,
        reader: usize,
        name: &str,
        init: Option<&Expression<'_>>,
        pool: &mut Vec<Edit>,
    ) -> Result<Option<String>, EmitError> {
        let Some(init) = init else {
            return Ok(None);
        };
        let s = init.span();
        let taken = take_within(pool, s.start, s.end);
        let text = reindented(&self.text, s.start, s.end, &taken)?;
        Ok(Some(format!(
            "{}.{name} = {text}",
            self.ns_of_cross(reader, name)?
        )))
    }

    fn redecl_name(
        redecls: &[(u32, String)],
        d: &oxc_ast::ast::VariableDeclarator<'_>,
    ) -> Option<String> {
        match &d.id {
            BindingPattern::BindingIdentifier(id) => redecls
                .iter()
                .find(|(s, _)| *s == id.span.start)
                .map(|(_, n)| n.clone()),
            _ => None,
        }
    }

    /// `declStatementComposite`.
    fn decl_statement_composite(
        &self,
        reader: usize,
        decl: &VariableDeclaration<'_>,
        redecls: &[(u32, String)],
        pool: &mut Vec<Edit>,
    ) -> Result<Edit, EmitError> {
        let mut lines = Vec::new();
        for d in &decl.declarations {
            if let Some(name) = Self::redecl_name(redecls, d) {
                if let Some(assign) = self.assignment_for(reader, &name, d.init.as_ref(), pool)? {
                    lines.push(format!("{assign};"));
                }
            } else {
                let taken = take_within(pool, d.span.start, d.span.end);
                let text = reindented(&self.text, d.span.start, d.span.end, &taken)?;
                lines.push(format!("{} {text};", declaration_kind(decl.kind)));
            }
        }
        Ok(Edit {
            start: decl.span.start,
            end: decl.span.end,
            text: if lines.is_empty() {
                ";".into()
            } else {
                lines.join("\n")
            },
        })
    }

    /// `forInitComposite`.
    fn for_init_composite(
        &self,
        reader: usize,
        init: &VariableDeclaration<'_>,
        redecls: &[(u32, String)],
        pool: &mut Vec<Edit>,
    ) -> Result<Edit, EmitError> {
        let mut parts = Vec::new();
        for d in &init.declarations {
            let Some(name) = Self::redecl_name(redecls, d) else {
                return Err(EmitError::Internal(
                    "runnable emit: for-init mixes a cross-file var redeclaration with local declarators",
                ));
            };
            if let Some(assign) = self.assignment_for(reader, &name, d.init.as_ref(), pool)? {
                parts.push(assign);
            }
        }
        Ok(Edit {
            start: init.span.start,
            end: init.span.end,
            text: parts.join(", "),
        })
    }

    /// `withRedeclComposites`.
    fn with_redecl_composites(
        &self,
        reader: usize,
        stmt: &Statement<'_>,
        redecls: &[(u32, String)],
        mut pool: Vec<Edit>,
    ) -> Result<Vec<Edit>, EmitError> {
        let all_within = |s: Span| {
            redecls
                .iter()
                .all(|(start, _)| *start >= s.start && *start < s.end)
        };
        let composite = match stmt {
            Statement::VariableDeclaration(d) => {
                self.decl_statement_composite(reader, d, redecls, &mut pool)?
            }
            Statement::ForStatement(f) if matches!(&f.init, Some(ForStatementInit::VariableDeclaration(d)) if all_within(d.span)) =>
            {
                let Some(ForStatementInit::VariableDeclaration(d)) = &f.init else {
                    unreachable!()
                };
                self.for_init_composite(reader, d, redecls, &mut pool)?
            }
            Statement::ForOfStatement(_) | Statement::ForInStatement(_) => {
                let left = match stmt {
                    Statement::ForOfStatement(f) => &f.left,
                    Statement::ForInStatement(f) => &f.left,
                    _ => unreachable!(),
                };
                match left {
                    ForStatementLeft::VariableDeclaration(d) if all_within(d.span) => {
                        let name = &redecls[0].1;
                        Edit {
                            start: d.span.start,
                            end: d.span.end,
                            text: format!("{}.{name}", self.ns_of_cross(reader, name)?),
                        }
                    }
                    _ => return Err(self.unsupported_redecl(redecls)),
                }
            }
            _ => return Err(self.unsupported_redecl(redecls)),
        };
        let mut out = vec![composite];
        out.extend(pool);
        Ok(out)
    }

    fn unsupported_redecl(&self, redecls: &[(u32, String)]) -> EmitError {
        let mut names: Vec<String> = Vec::new();
        for (_, n) in redecls {
            if !names.contains(n) {
                names.push(n.clone());
            }
        }
        EmitError::UnsupportedRedeclaration(names)
    }

    /// `stmtText`: the statement re-indented to its own depth,
    /// spliced where it was rewritten.
    fn stmt_text(&self, idx: usize) -> Result<String, EmitError> {
        let (start, end) = self.ranges[idx];
        let edits = &self.edits[idx];
        let redecls = &self.redecls[idx];
        let pool = edits.clone();
        let final_edits = if redecls.is_empty() {
            pool
        } else {
            self.with_redecl_composites(self.stmt_file[idx], &self.statements[idx], redecls, pool)?
        };
        reindented(&self.text, start, end, &final_edits)
    }

    /// `accessorLine`.
    fn accessor_line(&self, name: &str) -> String {
        let writable = self.cross.get(name).is_some_and(|c| c.writable);
        let body = if writable {
            format!(
                "{{ get: () => {name}, set: v => {{ {name} = v; }}, enumerable: true, configurable: true }}"
            )
        } else {
            format!("{{ get: () => {name}, enumerable: true, configurable: true }}")
        };
        format!("Object.defineProperty(module.exports, \"{name}\", {body});")
    }

    /// `assembleFile`: directives, accessor block, require header, body.
    fn assemble_file(
        &self,
        file: usize,
        entries: &[startup::Entry],
    ) -> Result<(String, FileLines), EmitError> {
        let stmt_idxs: Vec<usize> = entries.iter().map(|e| e.stmt).collect();
        let stmt_idxs = stmt_idxs.as_slice();
        let path = self.input.files[file].as_str();
        let mut header: Vec<String> = self.directives.clone();
        if let Some(exps) = self.exports.get(&file) {
            let mut names: Vec<&String> = exps.iter().collect();
            names.sort_by(|a, b| cmp_utf16(a, b));
            for name in names {
                header.push(self.accessor_line(name));
            }
        }
        if let Some(bc) = &self.bundle_context
            && bc.files.contains(&file)
        {
            header.push(format!(
                "const {} = require(\"{}\");",
                bc.var_name,
                compute_relative_import_path(path, &bc.file_name)
            ));
        }
        let starts = entries.iter().filter(|e| e.starts());
        if starts
            .into_iter()
            .any(|e| self.start_lists[e.stmt].is_some())
        {
            let (name, lists) = &self.load_order;
            let from = compute_relative_import_path(path, lists);
            header.push(format!("const {name} = require(\"{from}\");"));
        }
        let rel = |decl: usize| compute_relative_import_path(path, &self.input.files[decl]);
        let (head_reqs, lazy_reqs) = self.require_lists(file);
        for decl in head_reqs {
            let ns = self.ns(file, decl)?;
            header.push(format!("const {ns} = require(\"{}\");", rel(decl)));
        }
        for decl in lazy_reqs {
            header.push(lazy_require_line(self.ns(file, decl)?, &rel(decl)));
        }
        let mut body: Vec<String> = Vec::with_capacity(entries.len());
        for entry in entries {
            body.push(self.entry_text(entry)?);
        }
        if header.is_empty() {
            self.neutralize_leading_string(stmt_idxs, &mut body);
        }
        let lines = FileLines {
            path: path.to_string(),
            header_lines: match header.iter().map(|h| line_count(h)).sum::<u32>() {
                0 => 0,
                n => n + 1,
            },
            statements: stmt_idxs
                .iter()
                .zip(&body)
                .map(|(idx, text)| (*idx, line_count(text)))
                .collect(),
            lifted: entries
                .iter()
                .filter(|e| e.starts())
                .filter_map(|e| self.lifted_lines(e.stmt))
                .collect(),
            parts: self.part_lines(entries),
        };
        let sections: Vec<String> = [header, body]
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(|s| s.join("\n"))
            .collect();
        Ok((format!("{}\n", sections.join("\n\n")), lines))
    }

    /// Where statement `idx`'s start list stood in the bundle text: the
    /// statement, the line within it, and how many lines.
    fn lifted_lines(&self, idx: usize) -> Option<(usize, u32, u32)> {
        let list = self.start_lists[idx].as_ref()?;
        let breaks = |from: u32, to: u32| self.slice(from, to).matches('\n').count() as u32;
        let at = breaks(self.ranges[idx].0, list.start);
        Some((idx, at, breaks(list.start, list.end) + 1))
    }

    /// The load-order file: every start list under its name, by name.
    fn load_order_source(&self) -> String {
        let path = &self.load_order.1;
        let mut lists: Vec<&StartList> = self.start_lists.iter().flatten().collect();
        lists.sort_by(|a, b| cmp_utf16(&a.key, &b.key));
        let mut lines = vec![
            "\"use strict\";".to_string(),
            String::new(),
            "// Generated: the modules each module starts before its own code,".to_string(),
            "// in order.".to_string(),
            "module.exports = {".to_string(),
        ];
        for list in lists {
            lines.push(format!("  {}() {{", list.key));
            for (name, decl) in &list.calls {
                let from = compute_relative_import_path(path, &self.input.files[*decl]);
                lines.push(format!("    require(\"{from}\").{name}();"));
            }
            lines.push("  },".to_string());
        }
        lines.push("};".to_string());
        format!("{}\n", lines.join("\n"))
    }

    /// `neutralizeLeadingString`: a headerless file whose first statement
    /// is a bare string literal would promote it to a directive.
    fn neutralize_leading_string(&self, stmt_idxs: &[usize], body: &mut [String]) {
        let Some(&first) = stmt_idxs.first() else {
            return;
        };
        if let Statement::ExpressionStatement(e) = &self.statements[first]
            && let Expression::StringLiteral(s) = unparen(&e.expression)
        {
            body[0] = format!("({});", self.slice(s.span.start, s.span.end));
        }
    }

    /// `entrySource`.
    fn entry_source(&self, entry: &str) -> String {
        let mut lines: Vec<String> = self.directives.clone();
        lines.push(format!("{ENTRY_MARKER}: loads every module in the"));
        lines.push(if self.entry.is_some() {
            "// prior tree's order, load-time effects in bundle order.".into()
        } else {
            "// original bundle's first-statement order.".into()
        });
        if let Some(bc) = &self.bundle_context {
            lines.push(format!(
                "const {} = require(\"{}\");",
                bc.var_name,
                compute_relative_import_path(entry, &bc.file_name)
            ));
            lines.push(format!(
                "{}.init(module, require, __filename, __dirname, this);",
                bc.var_name
            ));
            lines.push(String::new());
        }
        for file in self.entry_order() {
            lines.push(format!(
                "require(\"{}\");",
                compute_relative_import_path(entry, &self.input.files[file])
            ));
        }
        format!("{}\n", lines.join("\n"))
    }
}

const BUNDLE_RUNTIME: &str = "\"use strict\";

// Shared original-wrapper module context. index.js initializes it with
// the ENTRY module's require/module/__filename/__dirname/this, so every
// split file sees the single context the original bundle had. `exports`
// captures mod.exports at init time — matching the wrapper's `exports`
// parameter, which never retargets when module.exports is reassigned.
module.exports = {
  module: null,
  exports: null,
  require: null,
  filename: \"\",
  dirname: \"\",
  thisArg: null,
  init(mod, req, filename, dirname, thisArg) {
    this.module = mod;
    this.exports = mod.exports;
    this.require = req;
    this.filename = filename;
    this.dirname = dirname;
    this.thisArg = thisArg;
  }
};
";

/// `pickFreeFile`: prefix `_` until the name is free.
fn pick_free_file(name: &str, taken: &HashSet<String>) -> String {
    let mut v = name.to_string();
    while taken.contains(&v) {
        v = format!("_{v}");
    }
    v
}

// ---------------------------------------------------------------------------
// The entry point
// ---------------------------------------------------------------------------

/// Build the plan's scaffolding and the import scope, then the aliases.
fn new_plan<'a, 's>(input: &'s RunnableInput<'a, 's>) -> Result<Plan<'a, 's>, EmitError> {
    let nodes = input.semantic.nodes();
    let statements: &'a [Statement<'a>] = &input.wrapper.body.statements;
    if input.order.len() != statements.len() {
        return Err(EmitError::OrderLength {
            order: input.order.len(),
            statements: statements.len(),
        });
    }
    let file_id: HashMap<&str, usize> = input
        .files
        .iter()
        .enumerate()
        .map(|(i, f)| (f.as_str(), i))
        .collect();
    let mut stmt_file = Vec::with_capacity(input.order.len());
    for f in input.order {
        let id = file_id
            .get(f.as_str())
            .ok_or_else(|| EmitError::OrderMissing { file: f.clone() })?;
        stmt_file.push(*id);
    }
    let directives = input
        .wrapper
        .body
        .directives
        .iter()
        .map(|d| input.code[d.span.start as usize..d.span.end as usize].to_string())
        .collect();
    let mut ident_at = HashMap::new();
    for n in nodes.iter() {
        match n.kind() {
            AstKind::IdentifierReference(r) => {
                ident_at.insert((r.span.start, r.span.end), n.id());
            }
            AstKind::BindingIdentifier(b) => {
                ident_at.insert((b.span.start, b.span.end), n.id());
            }
            _ => {}
        }
    }
    // `getBinding` from the wrapper scope: the nearest scope wins, so
    // outer maps are laid down first and inner ones overwrite them.
    let mut chain = Vec::new();
    let mut cur = Some(input.scopes.scope_of_node(input.wrapper.node));
    while let Some(sid) = cur {
        chain.push(sid);
        cur = input.scopes.scope(sid).parent;
    }
    let mut lookup = HashMap::new();
    for sid in chain.into_iter().rev() {
        for (name, b) in &input.scopes.initial_maps[sid.0 as usize] {
            lookup.insert(name.clone(), *b);
        }
    }
    Ok(Plan {
        input,
        lookup,
        nodes,
        statements,
        ranges: statements
            .iter()
            .map(|s| (s.span().start, s.span().end))
            .collect(),
        text: TextView::build(input.semantic),
        stmt_file,
        cross: HashMap::new(),
        edits: vec![Vec::new(); statements.len()],
        redecls: vec![Vec::new(); statements.len()],
        exports: HashMap::new(),
        requires: HashMap::new(),
        aliases: ImportAliases::new(),
        directives,
        load_time_edges: OrderedSets::default(),
        load_time_value_edges: OrderedSets::default(),
        load_time_call_needs: OrderedSets::default(),
        deferred: HashSet::new(),
        entry: None,
        bundle_context: None,
        start_lists: Vec::new(),
        listed_sites: HashSet::new(),
        load_order: (String::new(), String::new()),
        ident_at,
        bodies: BTreeMap::new(),
        hosted: BTreeMap::new(),
        part_calls: Vec::new(),
    })
}

/// `buildImportScope`: per importer, the modules it reads or writes
/// across files and the names it uses.
fn build_import_scope(plan: &Plan<'_, '_>) -> ImportScope {
    let scopes = plan.input.scopes;
    let mut rewritten = HashSet::new();
    let mut imports: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    let mut reads: HashMap<(usize, usize), Vec<u32>> = HashMap::new();
    for (_, bid) in plan.wrapper_scope_bindings() {
        let b = scopes.binding(*bid);
        if b.kind == BindingKind::Param {
            continue;
        }
        let Some(decl_stmt) = stmt_index_of(&plan.ranges, b.id_span.start) else {
            continue;
        };
        let decl_file = plan.stmt_file[decl_stmt];
        for site in &b.refs {
            if plan.listed_sites.contains(&site.span.start) {
                rewritten.insert(site.node);
                continue;
            }
            if let Some((_, f)) = plan.file_at(site.span.start)
                && f != decl_file
            {
                if site.ty == SiteType::Identifier {
                    rewritten.insert(site.node);
                }
                imports.entry(f).or_default().insert(decl_file);
                reads
                    .entry((f, decl_file))
                    .or_default()
                    .push(site.span.start);
            }
        }
        for site in &b.violations {
            if let Some((_, f)) = plan.file_at(site.span.start)
                && f != decl_file
            {
                imports.entry(f).or_default().insert(decl_file);
                reads
                    .entry((f, decl_file))
                    .or_default()
                    .push(site.span.start);
            }
        }
    }
    for call in &plan.part_calls {
        imports.entry(call.from).or_default().insert(call.to);
        reads.entry((call.from, call.to)).or_default().push(call.at);
    }
    let (locals, local) = local_bindings(plan);
    ImportScope {
        always_taken: plan
            .input
            .wrapper
            .params
            .iter()
            .flatten()
            .cloned()
            .collect(),
        names_by_file: identifier_names_by_file(plan, &rewritten, &local),
        imports,
        locals,
        reads,
    }
}

/// Each file's bindings declared below the wrapper's own scope, by name
/// with the scope they are visible in, and where their identifiers
/// stand. A function declaration is left out: in a block it can also
/// bind its name in the enclosing function.
#[allow(clippy::type_complexity)]
fn local_bindings(
    plan: &Plan<'_, '_>,
) -> (
    HashMap<usize, HashMap<String, Vec<(u32, u32)>>>,
    HashSet<u32>,
) {
    let scopes = plan.input.scopes;
    let wrapper = scopes.scope_of_node(plan.input.wrapper.node);
    let below_wrapper = |mut scope: crate::rename::validated::scopes::BScopeId| {
        while let Some(parent) = scopes.scope(scope).parent {
            if parent == wrapper {
                return true;
            }
            scope = parent;
        }
        false
    };
    let mut by_file: HashMap<usize, HashMap<String, Vec<(u32, u32)>>> = HashMap::new();
    let mut positions = HashSet::new();
    for b in &scopes.bindings {
        if b.kind == BindingKind::Hoisted || !below_wrapper(b.owner) {
            continue;
        }
        let Some((_, file)) = plan.file_at(b.id_span.start) else {
            continue;
        };
        let span = scopes.scope(b.owner).span;
        by_file
            .entry(file)
            .or_default()
            .entry(b.name.clone())
            .or_default()
            .push((span.start, span.end));
        positions.insert(b.id_span.start);
        positions.extend(b.refs.iter().map(|site| site.span.start));
        positions.extend(b.violation_targets.iter().flatten().map(|s| s.start));
    }
    (by_file, positions)
}

/// `orderedIndexesByFile`: each file's statements (relocated grouping,
/// bundle order) aligned to the ledger's emitted layout.
fn ordered_indexes_by_file(plan: &Plan<'_, '_>) -> Vec<(usize, Vec<usize>)> {
    let input = plan.input;
    let mut by_file: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut pos: HashMap<usize, usize> = HashMap::new();
    for (idx, &f) in plan.stmt_file.iter().enumerate() {
        let k = *pos.entry(f).or_insert_with(|| {
            by_file.push((f, Vec::new()));
            by_file.len() - 1
        });
        by_file[k].1.push(idx);
    }
    // `ledger.emitHashes ?? ledger.hashes`: absent on a ledger that never
    // recorded a layout — then bundle order stands.
    if input.switches.emit_align_disabled || input.emit_hashes.is_empty() {
        return by_file;
    }
    let target = input.emit_hashes;
    let prior_names = !input.switches.name_align_disabled && input.emit_names.len() == target.len();
    let keys: Vec<String> = if prior_names {
        input
            .bundle_hashes
            .iter()
            .zip(input.bundle_names)
            .map(|(h, n)| alignment_key(h, n.as_deref()))
            .collect()
    } else {
        input.bundle_hashes.to_vec()
    };
    let mut seq_by_file: HashMap<&str, Vec<String>> = HashMap::new();
    for (k, file) in input.order.iter().enumerate() {
        let key = if prior_names {
            alignment_key(&target[k], input.emit_names[k].as_deref())
        } else {
            target[k].clone()
        };
        seq_by_file.entry(file.as_str()).or_default().push(key);
    }
    for (f, idxs) in &mut by_file {
        let seq = seq_by_file.get(input.files[*f].as_str()).map(Vec::as_slice);
        *idxs = align_file_statements(idxs, &keys, seq, &FileAssigns::NONE, input.facts);
    }
    by_file
}

/// `recordEmittedLayout`: per ledger slot, the emitted statement.
fn record_emitted_layout(
    plan: &Plan<'_, '_>,
    by_file: &[(usize, Vec<usize>)],
) -> (Vec<String>, Vec<Option<String>>, Vec<usize>) {
    let input = plan.input;
    let queues: HashMap<&str, &[usize]> = by_file
        .iter()
        .map(|(f, idxs)| (input.files[*f].as_str(), idxs.as_slice()))
        .collect();
    let mut cursor: HashMap<&str, usize> = HashMap::new();
    let n = input.order.len();
    let (mut hashes, mut names, mut indexes) = (
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
    );
    for slot in 0..n {
        let file = input.order[slot].as_str();
        let at = cursor.get(file).copied().unwrap_or(0);
        let pick = match queues.get(file) {
            Some(q) if at < q.len() => {
                cursor.insert(file, at + 1);
                q[at]
            }
            _ => slot,
        };
        hashes.push(input.bundle_hashes[pick].clone());
        names.push(input.bundle_names[pick].clone());
        indexes.push(pick);
    }
    (hashes, names, indexes)
}

/// (importer, module, alias) for every require the tree writes.
/// (Every required pair has one: the assembly just looked each up.)
fn written_aliases(plan: &Plan<'_, '_>) -> Vec<(String, String, String)> {
    let files = plan.input.files;
    let mut out = Vec::new();
    for (&reader, by_module) in &plan.aliases {
        let Some(required) = plan.requires.get(&reader) else {
            continue;
        };
        for (&decl, ns) in by_module {
            if required.contains(&decl) {
                out.push((files[reader].clone(), files[decl].clone(), ns.clone()));
            }
        }
    }
    out.sort_by(|a, b| cmp_utf16(&a.0, &b.0).then_with(|| cmp_utf16(&a.1, &b.1)));
    out
}

/// A declined runnable emit: the reason, and what is ALREADY on the
/// ledger the caller persists when the decline comes: the emitted layout
/// once the tree is being assembled (`record_emitted_layout` runs before
/// the per-file assembly). The ledger no longer records aliases (they are
/// per importer, carried from the prior tree's own require lines).
#[derive(Debug)]
pub struct EmitDecline {
    pub reason: EmitError,
    pub layout: Option<Box<EmittedLayout>>,
}

/// `recordEmittedLayout`'s record: the layout per ledger slot, and the
/// per-file emitted statement order the dump's `emit.json` captures.
#[derive(Debug, Clone)]
pub struct EmittedLayout {
    pub emit_hashes: Vec<String>,
    pub emit_names: Vec<Option<String>>,
    pub emit_indexes: Vec<usize>,
    pub by_file: Vec<(String, Vec<usize>)>,
}

impl From<EmitError> for EmitDecline {
    fn from(reason: EmitError) -> Self {
        EmitDecline {
            reason,
            layout: None,
        }
    }
}

/// Why the runnable emit declined: the review tree is written instead.
/// Each variant prints the text the emit reported before the error was
/// typed (the decline reason reaches the run's stats).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EmitError {
    /// No namespace alias for a module in a reader (an internal step).
    #[error("runnable emit: no alias for {module} in {reader} (internal)")]
    NoAlias { module: String, reader: String },
    /// No identifier node at a reference's span.
    #[error("runnable emit: no identifier node at {0:?}")]
    NoIdentifier(Span),
    /// A cross-file function redeclaration.
    #[error(
        "runnable emit: cross-file function redeclaration of \"{name}\" cannot preserve hoisting"
    )]
    FunctionRedeclaration { name: String },
    /// A cross-file redeclaration through a destructuring declarator.
    #[error(
        "runnable emit: cross-file redeclaration of \"{name}\" through a destructuring declarator is not supported"
    )]
    PatternRedeclaration { name: String },
    /// A wrapper parameter is redeclared.
    #[error("runnable emit: wrapper parameter \"{param}\" is redeclared")]
    ParamRedeclared { param: String },
    /// A load-time reference cycle through these files.
    #[error("runnable emit: load-time reference cycle: {}", .0.join(" -> "))]
    Cycle(Vec<String>),
    /// A file reads another at load before that one's body runs.
    #[error("runnable emit: load-order hazard: {reader} reads {read} at load before its body runs")]
    LoadOrderHazard { reader: String, read: String },
    /// A step that holds by construction did not (the text names it).
    #[error("{0}")]
    Internal(&'static str),
    /// No cross-file record for a name.
    #[error("runnable emit: no cross record for {name}")]
    NoCrossRecord { name: String },
    /// Cross-file var redeclarations in a position the emit cannot rewrite.
    #[error(
        "runnable emit: cross-file var redeclaration of \"{}\" in an unsupported position",
        .0.join(", ")
    )]
    UnsupportedRedeclaration(Vec<String>),
    /// The ledger's order and the wrapper disagree on the statement count.
    #[error(
        "runnable emit: ledger.order has {order} entries but the wrapper has {statements} statements"
    )]
    OrderLength { order: usize, statements: usize },
    /// The ledger's order names a file the ledger does not list.
    #[error("runnable emit: ledger.order references \"{file}\" missing from ledger.files")]
    OrderMissing { file: String },
    /// No free namespace variable for a module in an importer.
    #[error("runnable emit: no free namespace variable for {module} in {importer}")]
    NoNamespaceVariable { module: String, importer: String },
    /// A vendor bridge's owner file is not emitted.
    #[error("vendor bridge: no emitted file {file} to export {name} from")]
    BridgeNoFile { file: String, name: String },
}

/// The runnable tree. A startup statement the previous tree had in
/// another file than its startup function is written there again
/// ([`startup`]); when the tree cannot be written that way (its load
/// would read a file before it ran), it is written with every startup
/// statement in its function's file, and the statements are counted.
pub fn emit_runnable_cjs(input: &RunnableInput<'_, '_>) -> Result<RunnableTree, EmitDecline> {
    match emit_tree(input, true) {
        Err(Hosting::Refused) => match emit_tree(input, false) {
            Err(Hosting::Refused) => Err(EmitError::Internal(
                "runnable emit: a tree with no startup statement in another file was refused for one",
            )
            .into()),
            Err(Hosting::Declined(decline)) => Err(decline),
            Ok(tree) => Ok(tree),
        },
        Err(Hosting::Declined(decline)) => Err(decline),
        Ok(tree) => Ok(tree),
    }
}

/// Why one way of writing the tree failed.
enum Hosting {
    /// The tree is declined whichever file its startup statements are in.
    Declined(EmitDecline),
    /// It failed with startup statements in other files: write it without.
    Refused,
}

impl<E: Into<EmitDecline>> From<E> for Hosting {
    fn from(reason: E) -> Self {
        Hosting::Declined(reason.into())
    }
}

/// The runnable tree; `hosting`: a startup statement may stand in
/// another file than its startup function.
fn emit_tree(input: &RunnableInput<'_, '_>, hosting: bool) -> Result<RunnableTree, Hosting> {
    let mut plan = new_plan(input)?;
    // Runnable-form only: the shipped ledger keeps the original order.
    relocate_namespace_augmentations(&mut plan);
    plan.find_start_lists();
    let held = plan.host_startup_statements(hosting);
    let refuse = |plan: &Plan<'_, '_>, reason: EmitDecline| match plan.hosted.is_empty() {
        true => Hosting::Declined(reason),
        false => Hosting::Refused,
    };
    let scope = build_import_scope(&plan);
    plan.aliases = build_import_aliases(input.files, &scope, input.prior_aliases)
        .map_err(|e| refuse(&plan, e.into()))?;
    let bindings: Vec<(String, BindingId)> = plan.wrapper_scope_bindings().to_vec();
    for (name, bid) in &bindings {
        if input.scopes.binding(*bid).kind == BindingKind::Param {
            continue;
        }
        plan.plan_binding(name, *bid)
            .map_err(|e| refuse(&plan, e.into()))?;
    }
    plan.plan_wrapper_context()
        .map_err(|e| refuse(&plan, e.into()))?;
    // Vendor bridges: the owner files export their
    // captured bindings whether or not any app file references them.
    for (file, name) in input.forced_exports {
        let Some(f) = input.files.iter().position(|p| p == file) else {
            return Err(EmitError::BridgeNoFile {
                file: file.clone(),
                name: name.clone(),
            }
            .into());
        };
        plan.exports.entry(f).or_default().insert(name.clone());
    }
    plan.assert_load_time_acyclic()
        .map_err(|e| refuse(&plan, e.into()))?;
    plan.load_time_call_needs = plan.load_time_call_needs();
    plan.settle_load_order()
        .map_err(|e| refuse(&plan, e.into()))?;
    plan.adopt_prior_entry_order();
    let mut by_file = ordered_indexes_by_file(&plan);
    let (entries, mut startup) = plan
        .entries_by_file(&mut by_file)
        .map_err(|e| refuse(&plan, e.into()))?;
    startup.statements_held_by_load_order = held;
    let (emit_hashes, emit_names, emit_indexes) = record_emitted_layout(&plan, &by_file);
    let layout = || EmittedLayout {
        emit_hashes: emit_hashes.clone(),
        emit_names: emit_names.clone(),
        emit_indexes: emit_indexes.clone(),
        by_file: by_file
            .iter()
            .map(|(f, v)| (input.files[*f].clone(), v.clone()))
            .collect(),
    };

    let mut taken: HashSet<String> = input.files.iter().cloned().collect();
    if let Some(bc) = &mut plan.bundle_context {
        bc.file_name = pick_free_file(&format!("{METADATA_DIR}/_bundle.js"), &taken);
        taken.insert(bc.file_name.clone());
    }
    if plan.start_lists.iter().any(Option::is_some) {
        plan.load_order.1 = pick_free_file(&format!("{METADATA_DIR}/{LOAD_ORDER_FILE}"), &taken);
        taken.insert(plan.load_order.1.clone());
    }
    let entry = pick_free_file("index.js", &taken);

    let mut files = Vec::with_capacity(input.files.len() + 2);
    let mut lines = Vec::with_capacity(input.files.len());
    for (f, path) in input.files.iter().enumerate() {
        let of_file = entries.get(&f).map_or(&[][..], Vec::as_slice);
        // -- the emitted layout is recorded (recordEmittedLayout ran) ------
        let (content, file_lines) = plan.assemble_file(f, of_file).map_err(|reason| {
            let decline = EmitDecline {
                reason,
                layout: Some(Box::new(layout())),
            };
            refuse(&plan, decline)
        })?;
        files.push((path.clone(), content));
        lines.push(file_lines);
    }
    if let Some(bc) = &plan.bundle_context {
        files.push((bc.file_name.clone(), BUNDLE_RUNTIME.to_string()));
    }
    if !plan.load_order.1.is_empty() {
        files.push((plan.load_order.1.clone(), plan.load_order_source()));
    }
    files.push((entry.clone(), plan.entry_source(&entry)));
    Ok(RunnableTree {
        files,
        lines,
        aliases: written_aliases(&plan),
        layout: by_file
            .into_iter()
            .map(|(f, v)| (input.files[f].clone(), v))
            .collect(),
        emit_hashes,
        emit_names,
        emit_indexes,
        startup,
    })
}

#[cfg(test)]
mod cjs_test;
