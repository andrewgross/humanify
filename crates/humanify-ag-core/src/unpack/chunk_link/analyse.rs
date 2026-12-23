//! One chunk, read once: its imports, exports, lazy loads, top-level
//! statements and top-level bindings (with every site that names them),
//! as owned facts — the parse is dropped before the next chunk is read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    ArrowFunctionBody, BindingPattern, Class, Declaration, ExportDefaultDeclarationKind,
    Expression, IdentifierReference, ImportDeclarationSpecifier, ModuleExportName, Statement,
};
use oxc_parser::Parser;
use oxc_semantic::{AstNodes, Scoping, SemanticBuilder, SymbolId};
use oxc_span::{GetSpan, SourceType, Span};
use oxc_syntax::scope::ScopeId;
use oxc_syntax::symbol::SymbolFlags;

use super::ROOT;
use super::embedded::{Callee, FileRef, is_bun_module};
use super::error::LinkError;
use crate::error::{FileError, FileOp};
use crate::inert::Inert;
use crate::output_tree::FolderReader;

/// A text edit: replace `[start, end)` with `text`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Edit {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// Where an import or a lazy load points.
#[derive(Clone, Debug)]
pub(super) enum Spec {
    /// A sibling chunk, by its index in the load order.
    Chunk(usize),
    /// Anything else (a Node built-in, an external package).
    External(String),
}

#[derive(Clone, Debug)]
pub(super) enum Imported {
    Name(String),
    Default,
    Namespace,
}

pub(super) struct ImportDecl {
    pub spec: Spec,
    pub specifiers: Vec<(Imported, SymbolId)>,
}

impl ImportDecl {
    /// A lazy chunk loads this import in its init. Not a Node built-in
    /// read by name or as a namespace: that load runs no code of the
    /// program.
    pub fn loads_in_init(&self) -> bool {
        let Spec::External(spec) = &self.spec else {
            return false;
        };
        let default = |i: &Imported| match i {
            Imported::Default => true,
            Imported::Name(n) => n == "default",
            Imported::Namespace => false,
        };
        !crate::inert::built_in_module(spec)
            || self.specifiers.is_empty()
            || self.specifiers.iter().any(|(i, _)| default(i))
    }
}

#[derive(Clone, Debug)]
pub(super) enum ExportTarget {
    Local(SymbolId),
    From(Spec, Imported),
    /// `export default <expression>`: a binding the linker makes.
    DefaultExpr,
}

/// A load that happens when the code runs, not when the chunk loads.
pub(super) struct LazyEdge {
    /// The whole `import(…)` / `import.meta.require(…)` expression.
    pub span: Span,
    pub target: usize,
    pub sync: bool,
}

pub(super) struct Declarator {
    pub pattern: Span,
    pub init: Option<Span>,
    pub simple: bool,
    pub names: Vec<SymbolId>,
    /// `var x = h(fn, …)` (x a plain name, every argument a function, `h`
    /// a top-level binding): a factory call, order-free when `h` is a
    /// thunk factory ([`Chunk::thunk_factories`]) already declared.
    pub factory_call: Option<SymbolId>,
    /// `var h = (…) => () => …` (h a plain name, never written): a thunk
    /// factory, order-free (building a closure reads nothing).
    pub thunk_factory: bool,
    /// A thunk factory of the shape of Bun's `__esm` or `__commonJS`
    /// helper: a call of it wraps one source module.
    pub module_helper: Option<ModuleHelper>,
    /// Evaluating the value reads no binding and runs no code
    /// ([`Inert::value`]), so it is order-free.
    pub inert_value: bool,
    /// `var x = import.meta.require` (x never written): Bun's ESM runtime
    /// alias of `require`, which the linked program can drop for the
    /// wrapper's own `require` (see `names`).
    pub require_alias: bool,
}

pub(super) enum StmtKind {
    /// An import or `export {…}` / `export … from`: removed.
    Removed,
    /// A function declaration (also `export function` / `export default
    /// function f`).
    Function,
    Class {
        name: SymbolId,
        /// Evaluating it runs no code and reads no binding: order-free.
        inert: bool,
    },
    Var(Vec<Declarator>),
    DefaultExpr {
        expr: Span,
    },
    /// `f(ns, {name: () => binding, …})` after `var ns = {}`: a module's
    /// export table being filled by the top-level binding `f`.
    ExportTable {
        filler: SymbolId,
    },
    /// `nested_decl`: declares a top-level `var` from inside a block.
    Other {
        nested_decl: bool,
    },
}

/// What a statement says about where a source module starts (`modules`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Boundary {
    None,
    /// An import of anything that is not a chunk: Bun keeps it where the
    /// module that imports it starts.
    ExternalImport,
    /// `var ns = {}` followed by `f(ns, {name: () => binding, …})`: a
    /// module's export table, written at the module's start.
    ExportTable,
}

pub(super) struct Stmt {
    pub span: Span,
    pub kind: StmtKind,
    /// The statement's code with names, bunfs paths and comments masked
    /// (as [`Chunk::content_key`]): equal for one statement of two builds.
    pub key: [u8; 32],
    /// The keys of what the statement holds of its module's own code
    /// ([`own_code`]).
    pub code: Vec<[u8; 32]>,
    /// The same of the statements inside `var x = h(() => { … })`, which
    /// are the module's code when `h` is Bun's `__esm`.
    pub wrapped: Option<Vec<[u8; 32]>>,
    pub boundary: Boundary,
}

/// One place a binding's name is written.
#[derive(Clone, Copy)]
pub(super) struct Site {
    pub span: Span,
    /// `{a}` (or `{a} = …`, `var {a} = …`): renaming needs `a: new`.
    pub shorthand: bool,
}

pub(super) struct Sym {
    pub id: SymbolId,
    pub name: String,
    pub is_import: bool,
    pub decls: Vec<Site>,
    pub refs: Vec<Site>,
    /// No reference sits where a nested scope binds `require`: the
    /// binding could be read as the wrapper's `require`.
    pub require_safe: bool,
}

pub(super) struct Chunk {
    pub path: PathBuf,
    pub text: String,
    pub imports: Vec<ImportDecl>,
    pub exports: Vec<(String, ExportTarget)>,
    pub lazy: Vec<LazyEdge>,
    pub stmts: Vec<Stmt>,
    /// Top-level bindings, in declaration order.
    pub syms: Vec<Sym>,
    pub sym_index: BTreeMap<SymbolId, usize>,
    /// Names declared in any nested scope.
    pub nested_names: BTreeSet<String>,
    /// Names read but bound nowhere in the chunk (globals).
    pub unresolved: BTreeSet<String>,
    /// Top-level `var h = (…) => () => …` bindings, never written, with
    /// the index of the statement declaring each: calling one has no
    /// effect (Bun's `__esm` / `__commonJS` shapes).
    pub thunk_factories: BTreeMap<SymbolId, usize>,
    /// Top-level bindings of the shape of Bun's `__export`, with no write
    /// after the declaration: a call sets getters on its first argument and
    /// runs nothing else.
    pub export_registrars: BTreeSet<SymbolId>,
    /// The chunk's Bun `__toESM` helper, recognised by shape (the
    /// toolchain's interop piece), when it declares one.
    pub to_esm: Option<SymbolId>,
    /// Block comments before the first statement (`/*!` licences).
    pub leading_comments: Vec<String>,
    /// `import.meta.*` rewritten to the CommonJS bindings.
    pub meta_edits: Vec<Edit>,
    /// `export <declaration>` prefixes (`[start, declaration)`), removed.
    pub export_prefixes: Vec<(u32, u32)>,
    pub static_deps: Vec<usize>,
    /// Every use of an embedded (non-chunk) bunfs file (`embedded`).
    pub file_refs: Vec<FileRef>,
    /// The chunk's code with every name masked ([`masked_spans`]): what
    /// the linker's own names for it are derived from.
    pub content_key: [u8; 32],
}

/// The load queue: every chunk path gets an index the first time any
/// chunk names it.
pub(super) struct Loader<'d> {
    /// The shell's reader of the files beside the entry.
    pub disk: &'d dyn FolderReader,
    pub dir: PathBuf,
    pub index: BTreeMap<PathBuf, usize>,
    pub queue: Vec<PathBuf>,
}

impl<'d> Loader<'d> {
    pub fn new(entry: &Path, disk: &'d dyn FolderReader) -> Loader<'d> {
        let dir = entry.parent().unwrap_or(Path::new(".")).to_path_buf();
        Loader {
            disk,
            dir,
            index: BTreeMap::from([(entry.to_path_buf(), 0)]),
            queue: vec![entry.to_path_buf()],
        }
    }

    /// A `/$bunfs/root/<rest>` specifier → its sibling file, queued;
    /// anything else is external. A bunfs specifier whose file is
    /// missing fails: the layout would be linked with a hole.
    pub fn spec(&mut self, s: &str) -> Result<Spec, LinkError> {
        let Some(rest) = s.strip_prefix(ROOT) else {
            return Ok(Spec::External(s.to_string()));
        };
        let path = self.dir.join(rest);
        if !self.disk.has_file(&path) {
            return Err(LinkError::Missing {
                spec: s.to_string(),
                path,
            });
        }
        let next = self.index.len();
        let id = *self.index.entry(path.clone()).or_insert(next);
        if id == next {
            self.queue.push(path);
        }
        Ok(Spec::Chunk(id))
    }
}

/// Read and analyse one chunk.
pub(super) fn analyse(path: &Path, loader: &mut Loader<'_>) -> Result<Chunk, LinkError> {
    let bytes = loader
        .disk
        .read(path)
        .map_err(FileError::at(FileOp::CannotRead, path))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let alloc = Allocator::default();
    let ret = Parser::new(&alloc, &text, SourceType::mjs()).parse();
    if let Some(e) = ret.diagnostics.first() {
        return Err(LinkError::Parse {
            path: path.to_path_buf(),
            diagnostic: e.to_string(),
        });
    }
    let program = alloc.alloc(ret.program);
    let semantic = SemanticBuilder::new()
        .with_build_nodes(true)
        .build(program)
        .semantic;
    let ctx = Ctx {
        scoping: semantic.scoping(),
        nodes: semantic.nodes(),
        root: semantic.scoping().root_scope_id(),
        path,
    };
    let mut chunk = Chunk {
        path: path.to_path_buf(),
        text: String::new(),
        imports: Vec::new(),
        exports: Vec::new(),
        lazy: Vec::new(),
        stmts: Vec::new(),
        syms: Vec::new(),
        sym_index: BTreeMap::new(),
        nested_names: BTreeSet::new(),
        unresolved: BTreeSet::new(),
        thunk_factories: BTreeMap::new(),
        export_registrars: BTreeSet::new(),
        to_esm: None,
        leading_comments: Vec::new(),
        meta_edits: Vec::new(),
        export_prefixes: Vec::new(),
        static_deps: Vec::new(),
        file_refs: Vec::new(),
        content_key: [0; 32],
    };
    for (i, st) in program.body.iter().enumerate() {
        let filler = (i.checked_sub(1))
            .and_then(|before| export_table_filler(&program.body[before], Some(st)))
            .and_then(|f| ctx.top_level(f));
        let kind = match filler {
            Some(filler) => StmtKind::ExportTable { filler },
            None => ctx.statement(st, loader, &mut chunk)?,
        };
        let boundary = if matches!(st, Statement::ImportDeclaration(_))
            && chunk
                .imports
                .last()
                .is_some_and(|d| matches!(d.spec, Spec::External(_)))
        {
            Boundary::ExternalImport
        } else if export_table_filler(st, program.body.get(i + 1)).is_some() {
            Boundary::ExportTable
        } else {
            Boundary::None
        };
        chunk.stmts.push(Stmt {
            span: st.span(),
            kind,
            key: [0; 32],
            code: Vec::new(),
            wrapped: None,
            boundary,
        });
    }
    chunk.thunk_factories = chunk
        .stmts
        .iter()
        .enumerate()
        .flat_map(|(i, st)| match &st.kind {
            StmtKind::Var(ds) => ds
                .iter()
                .filter(|d| d.thunk_factory)
                .flat_map(|d| d.names.iter().map(move |s| (*s, i)))
                .collect(),
            _ => Vec::new(),
        })
        .collect();
    chunk.export_registrars = export_registrars(&program.body, ctx.scoping);
    chunk.to_esm = to_esm_helper(&text, &program.body, ctx.scoping);
    let shorthand = ctx.walk_nodes(loader, &mut chunk)?;
    ctx.bindings(&mut chunk, &shorthand);
    mark_nested_decls(&mut chunk);
    let first = program
        .body
        .first()
        .map_or(text.len(), |s| s.span().start as usize);
    let masked = masked_spans(ctx.nodes, &program.comments, FileName::Masked);
    chunk.content_key = masked_hash(&text, &masked, (0, text.len()));
    let key_of = |s: Span| masked_hash(&text, &masked, (s.start as usize, s.end as usize));
    // Code that names an embedded file is known by the file, in two keys:
    // the whole name, and the name without the hash an edit changes.
    let named: Vec<u32> = (chunk.file_refs.iter())
        .filter(|f| !is_script(&f.rest))
        .map(|f| f.literal.start)
        .collect();
    let by_name = (!named.is_empty()).then(|| {
        [FileName::Whole, FileName::Stem]
            .map(|kept| masked_spans(ctx.nodes, &program.comments, kept))
    });
    // A block's last statement is written without its semicolon.
    let code_keys = |s: Span| -> Vec<[u8; 32]> {
        let end = (s.source_text(&text).trim_end_matches(';').len() as u32) + s.start;
        let range = (s.start as usize, end as usize);
        match &by_name {
            Some(masks) if named.iter().any(|at| (s.start..end).contains(at)) => {
                masks.iter().map(|m| masked_hash(&text, m, range)).collect()
            }
            _ => vec![masked_hash(&text, &masked, range)],
        }
    };
    for (st, node) in chunk.stmts.iter_mut().zip(&program.body) {
        st.key = key_of(st.span);
        st.code = own_code(node).into_iter().flat_map(code_keys).collect();
        st.wrapped = wrapped_statements(node).map(|inner| {
            (inner.iter().flat_map(own_code))
                .flat_map(code_keys)
                .collect()
        });
    }
    chunk.leading_comments = program
        .comments
        .iter()
        .filter(|c| c.is_block() && (c.span.end as usize) <= first)
        .map(|c| text[c.span.start as usize..c.span.end as usize].to_string())
        .collect();
    drop(semantic);
    chunk.text = text;
    Ok(chunk)
}

/// The parts of a statement that are its module's own code, whichever
/// build wrote it, one per binding: a class from what it extends on, a
/// variable's or an assignment's value, else the statement. Nothing of a
/// start-up call (`x();`), which is how a build orders its modules, or of
/// a name declared without a value. The rule is
/// [`crate::hash::binding_code`]'s, read here from the chunk's text.
fn own_code(st: &Statement<'_>) -> Vec<Span> {
    let variables = |v: &oxc_ast::ast::VariableDeclaration<'_>| {
        (v.declarations.iter())
            .filter_map(|d| {
                let init = d.init.as_ref()?;
                Some(match d.id {
                    BindingPattern::BindingIdentifier(_) => value_code(init),
                    _ => d.span,
                })
            })
            .collect()
    };
    match st {
        Statement::ImportDeclaration(_)
        | Statement::ExportNamedDeclaration(_)
        | Statement::ExportFromDeclaration(_)
        | Statement::ExportAllDeclaration(_) => Vec::new(),
        Statement::ExportDeclaration(d) => match &d.declaration {
            Declaration::VariableDeclaration(v) => variables(v),
            Declaration::ClassDeclaration(c) => vec![class_code(c)],
            other => vec![other.span()],
        },
        Statement::VariableDeclaration(v) => variables(v),
        Statement::ClassDeclaration(c) => vec![class_code(c)],
        Statement::ExpressionStatement(e) => match e.expression.without_parentheses() {
            Expression::SequenceExpression(s) => {
                s.expressions.iter().filter_map(expression_code).collect()
            }
            one => expression_code(one).into_iter().collect(),
        },
        _ => vec![st.span()],
    }
}

/// `x = value` holds the value, a start-up call nothing, any other
/// expression itself.
fn expression_code(e: &Expression<'_>) -> Option<Span> {
    use oxc_ast::ast::AssignmentTarget;
    use oxc_syntax::operator::AssignmentOperator;
    match e.without_parentheses() {
        Expression::CallExpression(c)
            if c.arguments.is_empty()
                && matches!(c.callee.without_parentheses(), Expression::Identifier(_)) =>
        {
            None
        }
        Expression::AssignmentExpression(a)
            if a.operator == AssignmentOperator::Assign
                && matches!(a.left, AssignmentTarget::AssignmentTargetIdentifier(_)) =>
        {
            Some(value_code(&a.right))
        }
        other => Some(other.span()),
    }
}

fn value_code(value: &Expression<'_>) -> Span {
    match value.without_parentheses() {
        Expression::ClassExpression(c) => class_code(c),
        other => other.span(),
    }
}

/// A class from what it extends on: its own name and the form it is
/// bound in left out.
fn class_code(c: &Class<'_>) -> Span {
    let start = c
        .heritage
        .as_ref()
        .map_or(c.body.span.start, |h| h.expression.span().start);
    Span::new(start, c.span.end)
}

/// The statements inside `var x = h(() => { … })`, the form of a module
/// Bun wrapped in its own init.
fn wrapped_statements<'b, 'a>(st: &'b Statement<'a>) -> Option<&'b [Statement<'a>]> {
    let Statement::VariableDeclaration(v) = st else {
        return None;
    };
    let [d] = v.declarations.as_slice() else {
        return None;
    };
    let Some(Expression::CallExpression(call)) = &d.init else {
        return None;
    };
    let [arg] = call.arguments.as_slice() else {
        return None;
    };
    match arg.as_expression()? {
        Expression::ArrowFunctionExpression(f) if f.params.items.is_empty() => match &f.body {
            ArrowFunctionBody::FunctionBody(b) => Some(b.statements.as_slice()),
            _ => None,
        },
        _ => None,
    }
}

/// How a key spells the name of an embedded file that is no script: a
/// document's name says which one the code loads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FileName {
    /// As every other bunfs path: masked.
    Masked,
    Whole,
    /// Without the hash of its contents and the extension.
    Stem,
}

impl FileName {
    fn of(self, path: &str) -> &[u8] {
        match self {
            _ if is_script(path) => b"\x00",
            FileName::Masked => b"\x00",
            FileName::Whole => path.as_bytes(),
            FileName::Stem => {
                let stem = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
                stem.rsplit_once('-').map_or(stem, |(s, _)| s).as_bytes()
            }
        }
    }
}

/// Is this embedded name a script's (a chunk, or a file run as code)?
fn is_script(name: &str) -> bool {
    name.ends_with(".js")
}

/// What the chunk's and each statement's key ([`masked_hash`]) mask:
/// everything that varies between two builds of an unchanged module: every binding and reference (Bun
/// re-minifies them per build), every bunfs path (a chunk's file name is
/// a hash of its contents, so it changes when ANY chunk it imports
/// changes), and the chunk's import and export lists — the edges of the
/// chunk graph, not its code: a chunk lists a side-effect import of every
/// chunk it needs, which changes whenever the graph around it does (on
/// one real hop, most chunks whose key changed had changed only there).
/// Comments are dropped (every chunk's header names the release).
/// Property names, strings and code shape are kept.
/// An unchanged module keeps its key however the chunks around it move.
fn masked_spans<'t>(
    nodes: &AstNodes<'t>,
    comments: &[oxc_ast::Comment],
    embedded: FileName,
) -> Vec<(Span, &'t [u8])> {
    // (span, replacement): a name becomes one marker byte, a dropped
    // piece nothing (a chunk that gains an import keeps its key).
    let mut masked: Vec<(Span, &[u8])> = nodes
        .iter()
        .filter_map(|node| match node.kind() {
            AstKind::BindingIdentifier(i) => Some((i.span, &b"\x00"[..])),
            AstKind::IdentifierReference(i) => Some((i.span, &b"\x00"[..])),
            AstKind::LabelIdentifier(i) => Some((i.span, &b"\x00"[..])),
            AstKind::StringLiteral(s) if s.value.starts_with(ROOT) => {
                Some((s.span, embedded.of(s.value.as_str())))
            }
            AstKind::ImportDeclaration(i) => Some((i.span, &b""[..])),
            AstKind::ExportNamedDeclaration(e) => Some((e.span, &b""[..])),
            AstKind::ExportAllDeclaration(e) => Some((e.span, &b""[..])),
            _ => None,
        })
        .chain(comments.iter().map(|c| (c.span, &b""[..])))
        .collect();
    // Outer spans first: a dropped declaration hides the names inside it.
    masked.sort_unstable_by_key(|(s, _)| (s.start, std::cmp::Reverse(s.end)));
    masked
}

/// SHA-256 of `text[range]` with the [`masked_spans`] inside it masked.
fn masked_hash(text: &str, masked: &[(Span, &[u8])], (lo, hi): (usize, usize)) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    let mut at = lo;
    let first = masked.partition_point(|(s, _)| (s.start as usize) < lo);
    for (span, replacement) in &masked[first..] {
        let (start, end) = (span.start as usize, span.end as usize);
        if start >= hi {
            break;
        }
        if start < at || end > hi {
            continue; // inside a dropped declaration, or not inside the range
        }
        hasher.update(&text.as_bytes()[at..start]);
        hasher.update(replacement);
        at = end;
    }
    hasher.update(&text.as_bytes()[at..hi]);
    hasher.finalize().into()
}

/// `var ns = {}` (one name, an empty object) whose next statement is
/// `f(ns, {name: () => …, …})`: Bun's `__export` table of a module. The
/// `f` it is filled by.
fn export_table_filler<'b>(
    st: &Statement<'_>,
    next: Option<&'b Statement<'_>>,
) -> Option<&'b IdentifierReference<'b>> {
    let Statement::VariableDeclaration(v) = st else {
        return None;
    };
    let [d] = v.declarations.as_slice() else {
        return None;
    };
    let (Some(name), Some(Expression::ObjectExpression(o))) = (d.id.get_identifier_name(), &d.init)
    else {
        return None;
    };
    if !o.properties.is_empty() {
        return None;
    }
    let Some(Statement::ExpressionStatement(e)) = next else {
        return None;
    };
    let Expression::CallExpression(call) = &e.expression else {
        return None;
    };
    let Expression::Identifier(filler) = &call.callee else {
        return None;
    };
    let [target, table] = call.arguments.as_slice() else {
        return None;
    };
    let names_ns =
        matches!(target.as_expression(), Some(Expression::Identifier(i)) if i.name == name);
    let getters = match table.as_expression() {
        Some(Expression::ObjectExpression(t)) => {
            !t.properties.is_empty()
                && t.properties.iter().all(|p| {
                    p.as_property()
                        .is_some_and(|p| matches!(p.value, Expression::ArrowFunctionExpression(_)))
                })
        }
        _ => false,
    };
    (names_ns && getters).then_some(&**filler)
}

struct Ctx<'s, 'a> {
    scoping: &'s Scoping,
    nodes: &'s AstNodes<'a>,
    root: ScopeId,
    path: &'s Path,
}

fn export_name(n: &ModuleExportName<'_>) -> String {
    match n {
        ModuleExportName::IdentifierName(i) => i.name.to_string(),
        ModuleExportName::IdentifierReference(i) => i.name.to_string(),
        ModuleExportName::StringLiteral(s) => s.value.to_string(),
    }
}

/// `import.meta.require`.
fn is_import_meta_require(e: &Expression<'_>) -> bool {
    match e.without_parentheses() {
        Expression::StaticMemberExpression(m) => {
            m.property.name == "require" && matches!(m.object, Expression::ImportMeta(_))
        }
        _ => false,
    }
}

fn is_function_value(e: &Expression<'_>) -> bool {
    matches!(
        e.without_parentheses(),
        Expression::FunctionExpression(_) | Expression::ArrowFunctionExpression(_)
    )
}

/// `(…) => () => …` / `(…) => function …`: Bun's `__esm` and
/// `__commonJS` helper shapes, whose call only builds a thunk.
fn is_thunk_factory(e: &Expression<'_>) -> bool {
    match e.without_parentheses() {
        Expression::ArrowFunctionExpression(a) => {
            a.body.as_expression().is_some_and(is_function_value)
        }
        _ => false,
    }
}

/// Which of Bun's module helpers a thunk factory is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ModuleHelper {
    /// `__esm`, `(fn, res) => () => (fn && (res = fn(fn = 0)), res)`: an
    /// ES module's init.
    Esm,
    /// `__commonJS`, `(cb, mod) => () => (mod || cb(…), mod.exports)`: a
    /// CommonJS module.
    CommonJs,
}

/// Two parameters, a thunk whose body is a pair whose first half is
/// `a && …` (`__esm`) or `a || …` (`__commonJS`).
fn module_helper(e: &Expression<'_>) -> Option<ModuleHelper> {
    use oxc_syntax::operator::LogicalOperator;
    let Expression::ArrowFunctionExpression(outer) = e.without_parentheses() else {
        return None;
    };
    let Some(Expression::ArrowFunctionExpression(thunk)) = outer
        .body
        .as_expression()
        .map(Expression::without_parentheses)
    else {
        return None;
    };
    if outer.params.items.len() != 2 || !thunk.params.items.is_empty() {
        return None;
    }
    let Some(Expression::SequenceExpression(pair)) = thunk
        .body
        .as_expression()
        .map(Expression::without_parentheses)
    else {
        return None;
    };
    let [first, _] = pair.expressions.as_slice() else {
        return None;
    };
    match first.without_parentheses() {
        Expression::LogicalExpression(l) if l.operator == LogicalOperator::And => {
            Some(ModuleHelper::Esm)
        }
        Expression::LogicalExpression(l) if l.operator == LogicalOperator::Or => {
            Some(ModuleHelper::CommonJs)
        }
        _ => None,
    }
}

/// The top-level bindings with no write after the declaration whose value
/// has the shape of Bun's `__export`.
fn export_registrars(body: &[Statement<'_>], scoping: &Scoping) -> BTreeSet<SymbolId> {
    body.iter()
        .filter_map(|st| match st {
            Statement::VariableDeclaration(v) => Some(v),
            _ => None,
        })
        .flat_map(|v| v.declarations.iter())
        .filter(|d| crate::emit::load_order::registrar_name(d).is_some())
        .filter_map(|d| d.id.get_binding_identifier())
        .map(|b| b.symbol_id())
        .filter(|s| !scoping.symbol_is_mutated(*s))
        .collect()
}

/// The first never-written top-level binding whose value has Bun's
/// `__toESM` shape.
fn to_esm_helper(text: &str, body: &[Statement<'_>], scoping: &Scoping) -> Option<SymbolId> {
    body.iter()
        .filter_map(|st| match st {
            Statement::VariableDeclaration(v) => Some(v),
            _ => None,
        })
        .flat_map(|v| v.declarations.iter())
        .find_map(|d| match (&d.id, &d.init) {
            (BindingPattern::BindingIdentifier(b), Some(init))
                if !scoping.symbol_is_mutated(b.symbol_id())
                    && crate::toolchain::InteropHelpers::Bun.recognise(text, init)
                        == Some("__toESM") =>
            {
                Some(b.symbol_id())
            }
            _ => None,
        })
}

impl Ctx<'_, '_> {
    /// This chunk refuses `what`.
    fn refused(&self, what: &'static str) -> LinkError {
        LinkError::Refused {
            path: self.path.to_path_buf(),
            what,
        }
    }

    fn inert(&self) -> Inert<'_, '_> {
        Inert {
            scoping: self.scoping,
            nodes: None,
        }
    }

    /// A class declaration's kind (an anonymous one is any other statement).
    fn class_kind(&self, c: &Class<'_>) -> StmtKind {
        match &c.id {
            Some(id) => StmtKind::Class {
                name: id.symbol_id(),
                inert: self.inert().class(c),
            },
            None => StmtKind::Other { nested_decl: false },
        }
    }

    fn symbol_of_ref(&self, r: &IdentifierReference<'_>) -> Option<SymbolId> {
        self.scoping.get_reference(r.reference_id()).symbol_id()
    }

    /// The top-level binding `r` names, when it names one.
    fn top_level(&self, r: &IdentifierReference<'_>) -> Option<SymbolId> {
        self.symbol_of_ref(r)
            .filter(|s| self.scoping.symbol_scope_id(*s) == self.root)
    }

    /// `h(fn, …)` with `h` a top-level binding and every argument a
    /// function: the callee.
    fn factory_call(&self, e: &Expression<'_>) -> Option<SymbolId> {
        let Expression::CallExpression(c) = e.without_parentheses() else {
            return None;
        };
        let Expression::Identifier(callee) = c.callee.without_parentheses() else {
            return None;
        };
        let sym = self.top_level(callee)?;
        let args_are_functions = !c.arguments.is_empty()
            && c.arguments
                .iter()
                .all(|a| a.as_expression().is_some_and(is_function_value));
        args_are_functions.then_some(sym)
    }

    fn statement(
        &self,
        st: &Statement<'_>,
        loader: &mut Loader,
        chunk: &mut Chunk,
    ) -> Result<StmtKind, LinkError> {
        Ok(match st {
            Statement::ImportDeclaration(d) => {
                let spec = loader.spec(&d.source.value)?;
                if let Spec::Chunk(c) = spec {
                    chunk.static_deps.push(c);
                }
                let specifiers = d
                    .specifiers
                    .iter()
                    .flatten()
                    .map(import_specifier)
                    .collect();
                chunk.imports.push(ImportDecl { spec, specifiers });
                StmtKind::Removed
            }
            Statement::ExportNamedDeclaration(d) => {
                for s in &d.specifiers {
                    let target = self.export_local(&s.local)?;
                    chunk
                        .exports
                        .push((export_name(&s.exported), ExportTarget::Local(target)));
                }
                StmtKind::Removed
            }
            Statement::ExportFromDeclaration(d) => {
                let spec = loader.spec(&d.source.value)?;
                if let Spec::Chunk(c) = spec {
                    chunk.static_deps.push(c);
                }
                for s in &d.specifiers {
                    let from =
                        ExportTarget::From(spec.clone(), Imported::Name(export_name(&s.local)));
                    chunk.exports.push((export_name(&s.exported), from));
                }
                StmtKind::Removed
            }
            Statement::ExportAllDeclaration(_) => {
                return Err(self.refused("`export *` is not linked"));
            }
            Statement::ExportDefaultDeclaration(d) => {
                self.export_default(d.span.start, &d.declaration, chunk)
            }
            Statement::ExportDeclaration(d) => {
                self.export_declaration(&d.declaration, chunk);
                chunk
                    .export_prefixes
                    .push((d.span.start, d.declaration.span().start));
                match &d.declaration {
                    Declaration::VariableDeclaration(v) => {
                        StmtKind::Var(self.declarators(&v.declarations))
                    }
                    Declaration::FunctionDeclaration(_) => StmtKind::Function,
                    Declaration::ClassDeclaration(c) => self.class_kind(c),
                    _ => StmtKind::Other { nested_decl: false },
                }
            }
            Statement::FunctionDeclaration(_) => StmtKind::Function,
            Statement::ClassDeclaration(c) => self.class_kind(c),
            Statement::VariableDeclaration(v) => StmtKind::Var(self.declarators(&v.declarations)),
            _ => StmtKind::Other { nested_decl: false },
        })
    }

    fn export_local(&self, local: &ModuleExportName<'_>) -> Result<SymbolId, LinkError> {
        match local {
            ModuleExportName::IdentifierReference(r) => self.symbol_of_ref(r),
            _ => None,
        }
        .ok_or_else(|| self.refused("exports an unbound name"))
    }

    fn export_default(
        &self,
        start: u32,
        d: &ExportDefaultDeclarationKind<'_>,
        chunk: &mut Chunk,
    ) -> StmtKind {
        let named = match d {
            ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                f.id.as_ref()
                    .map(|i| (i.symbol_id(), f.span, StmtKind::Function))
            }
            ExportDefaultDeclarationKind::ClassDeclaration(c) => {
                c.id.as_ref()
                    .map(|i| (i.symbol_id(), c.span, self.class_kind(c)))
            }
            _ => None,
        };
        if let Some((sym, span, kind)) = named {
            chunk
                .exports
                .push(("default".into(), ExportTarget::Local(sym)));
            chunk.export_prefixes.push((start, span.start));
            return kind;
        }
        chunk
            .exports
            .push(("default".into(), ExportTarget::DefaultExpr));
        StmtKind::DefaultExpr { expr: d.span() }
    }

    fn export_declaration(&self, d: &Declaration<'_>, chunk: &mut Chunk) {
        let mut names = Vec::new();
        match d {
            Declaration::VariableDeclaration(v) => {
                v.declarations
                    .iter()
                    .for_each(|dc| names.extend(dc.id.get_symbol_ids()));
            }
            Declaration::FunctionDeclaration(f) => {
                names.extend(f.id.as_ref().map(|i| i.symbol_id()))
            }
            Declaration::ClassDeclaration(c) => names.extend(c.id.as_ref().map(|i| i.symbol_id())),
            _ => {}
        }
        for s in names {
            chunk.exports.push((
                self.scoping.symbol_name(s).to_string(),
                ExportTarget::Local(s),
            ));
        }
    }

    fn declarators(&self, decls: &[oxc_ast::ast::VariableDeclarator<'_>]) -> Vec<Declarator> {
        decls
            .iter()
            .map(|dc| {
                let mut names = Vec::new();
                names.extend(dc.id.get_symbol_ids());
                let plain = match (&dc.id, &dc.init) {
                    (BindingPattern::BindingIdentifier(b), Some(init)) => {
                        Some((!self.scoping.symbol_is_mutated(b.symbol_id()), init))
                    }
                    _ => None,
                };
                Declarator {
                    pattern: dc.id.span(),
                    init: dc.init.as_ref().map(GetSpan::span),
                    simple: matches!(dc.id, BindingPattern::BindingIdentifier(_)),
                    names,
                    factory_call: plain.and_then(|(_, init)| self.factory_call(init)),
                    inert_value: dc.init.as_ref().is_some_and(|e| self.inert().value(e)),
                    thunk_factory: plain
                        .is_some_and(|(unwritten, init)| unwritten && is_thunk_factory(init)),
                    module_helper: plain
                        .filter(|(unwritten, _)| *unwritten)
                        .and_then(|(_, init)| module_helper(init)),
                    require_alias: plain
                        .is_some_and(|(unwritten, init)| unwritten && is_import_meta_require(init)),
                }
            })
            .collect()
    }

    /// One pass over every node: lazy loads, `import.meta`, top-level
    /// await (refused), and the shorthand binding sites.
    fn walk_nodes(
        &self,
        loader: &mut Loader,
        chunk: &mut Chunk,
    ) -> Result<BTreeSet<(u32, u32)>, LinkError> {
        let mut shorthand = BTreeSet::new();
        for node in self.nodes.iter() {
            match node.kind() {
                AstKind::BindingProperty(p) if p.shorthand => {
                    let s = p.value.span();
                    shorthand.insert((s.start, s.end));
                }
                AstKind::ImportExpression(ie) => {
                    if let Expression::StringLiteral(s) = &ie.source
                        && s.value.starts_with(ROOT)
                        && let Spec::Chunk(target) = loader.spec(&s.value)?
                    {
                        chunk.lazy.push(LazyEdge {
                            span: ie.span,
                            target,
                            sync: false,
                        });
                    }
                }
                AstKind::ImportMeta(m) => self.import_meta(node.id(), m.span, loader, chunk)?,
                AstKind::StringLiteral(s)
                    if s.value.len() > ROOT.len() && s.value.starts_with(ROOT) =>
                {
                    self.file_ref(node.id(), s, loader, chunk);
                }
                AstKind::AwaitExpression(_) => self.refuse_top_level_await(node.id())?,
                AstKind::ForOfStatement(f) if f.r#await => {
                    self.refuse_top_level_await(node.id())?
                }
                _ => {}
            }
        }
        Ok(shorthand)
    }

    fn refuse_top_level_await(&self, id: oxc_semantic::NodeId) -> Result<(), LinkError> {
        let in_function = self.nodes.ancestor_kinds(id).any(|k| {
            matches!(
                k,
                AstKind::Function(_) | AstKind::ArrowFunctionExpression(_)
            )
        });
        if in_function {
            return Ok(());
        }
        Err(self.refused("top-level await cannot be linked into one program"))
    }

    /// `import.meta.<p>` → its CommonJS equivalent; `import.meta.require(
    /// "/$bunfs/root/…")` → a synchronous load of that chunk.
    fn import_meta(
        &self,
        id: oxc_semantic::NodeId,
        span: Span,
        loader: &mut Loader,
        chunk: &mut Chunk,
    ) -> Result<(), LinkError> {
        let parent = self.nodes.parent_id(id);
        let AstKind::StaticMemberExpression(member) = self.nodes.kind(parent) else {
            return Err(self.refused("a bare `import.meta` is not linked"));
        };
        let prop = member.property.name.as_str();
        if prop == "require"
            && let AstKind::CallExpression(call) = self.nodes.parent_kind(parent)
            && let Some(Expression::StringLiteral(s)) =
                call.arguments.first().and_then(|a| a.as_expression())
            && is_chunk_specifier(loader, &s.value)
            && let Spec::Chunk(target) = loader.spec(&s.value)?
        {
            chunk.lazy.push(LazyEdge {
                span: call.span,
                target,
                sync: true,
            });
            return Ok(());
        }
        let (text, needs) = match prop {
            "url" => (
                "require(\"url\").pathToFileURL(__filename).href",
                ["require", "__filename"].as_slice(),
            ),
            // `dir`, `path`, `file` and `main` are Bun's own properties.
            "dirname" | "dir" => ("__dirname", ["__dirname"].as_slice()),
            "filename" | "path" => ("__filename", ["__filename"].as_slice()),
            "file" => (
                "require(\"path\").basename(__filename)",
                ["require", "__filename"].as_slice(),
            ),
            "main" => ("(require.main===module)", ["require", "module"].as_slice()),
            "require" => ("require", ["require"].as_slice()),
            "env" => ("process.env", ["process"].as_slice()),
            other => {
                return Err(LinkError::MetaProperty {
                    path: self.path.to_path_buf(),
                    prop: other.to_string(),
                });
            }
        };
        let scope = self.nodes.get_node(id).scope_id();
        if let Some(name) = needs
            .iter()
            .find(|n| self.scoping.find_binding(scope, (**n).into()).is_some())
        {
            return Err(LinkError::MetaShadowed {
                path: self.path.to_path_buf(),
                prop: prop.to_string(),
                name,
            });
        }
        chunk.meta_edits.push(Edit {
            start: member.span.start as usize,
            end: member.span.end as usize,
            text: text.to_string(),
        });
        let _ = span;
        Ok(())
    }

    /// A `"/$bunfs/root/<rest>"` string in expression position that is not
    /// a chunk specifier: a use of an embedded file (`embedded`).
    fn file_ref(
        &self,
        id: oxc_semantic::NodeId,
        s: &oxc_ast::ast::StringLiteral<'_>,
        loader: &Loader,
        chunk: &mut Chunk,
    ) {
        let mut call = None;
        let mut extra_args = false;
        match self.nodes.parent_kind(id) {
            AstKind::ImportDeclaration(_)
            | AstKind::ExportNamedDeclaration(_)
            | AstKind::ExportFromDeclaration(_)
            | AstKind::ExportAllDeclaration(_)
            | AstKind::ImportExpression(_)
            | AstKind::ImportSpecifier(_)
            | AstKind::ExportSpecifier(_)
            | AstKind::ImportAttribute(_)
            | AstKind::Directive(_) => return,
            AstKind::ObjectProperty(p) if p.key.span() == s.span => return,
            AstKind::BindingProperty(p) if p.key.span() == s.span => return,
            AstKind::MethodDefinition(p) if p.key.span() == s.span => return,
            AstKind::PropertyDefinition(p) if p.key.span() == s.span => return,
            AstKind::AccessorProperty(p) if p.key.span() == s.span => return,
            AstKind::CallExpression(c)
                if c.arguments.first().is_some_and(|a| a.span() == s.span) =>
            {
                extra_args = c.arguments.len() > 1;
                if is_import_meta_require(&c.callee) {
                    if is_chunk_specifier(loader, &s.value) {
                        return; // a synchronous chunk load (`lazy`)
                    }
                    call = Some((c.span, Callee::MetaRequire));
                } else if let Expression::Identifier(r) = c.callee.without_parentheses()
                    && let Some(sym) = self.symbol_of_ref(r)
                    && self.scoping.symbol_scope_id(sym) == self.root
                {
                    call = Some((c.span, Callee::Sym(sym)));
                }
            }
            _ => {}
        }
        let scope = self.nodes.get_node(id).scope_id();
        chunk.file_refs.push(FileRef {
            literal: s.span,
            rest: s.value[ROOT.len()..].to_string(),
            call,
            extra_args,
            dirname_free: self
                .scoping
                .find_binding(scope, "__dirname".into())
                .is_none(),
        });
    }

    /// Every top-level binding with its declaration and reference sites;
    /// the nested-scope and unresolved name sets.
    fn bindings(&self, chunk: &mut Chunk, shorthand: &BTreeSet<(u32, u32)>) {
        let mut ids: Vec<SymbolId> = self
            .scoping
            .get_bindings(self.root)
            .values()
            .copied()
            .collect();
        ids.sort();
        let site = |span: Span| Site {
            span,
            shorthand: shorthand.contains(&(span.start, span.end)),
        };
        for id in ids {
            let mut decls = vec![site(self.scoping.symbol_span(id))];
            decls.extend(
                self.scoping
                    .symbol_redeclarations(id)
                    .iter()
                    .map(|r| site(r.span)),
            );
            let refs = self
                .scoping
                .get_resolved_references(id)
                .filter_map(|r| self.reference_site(r.node_id()))
                .collect();
            let require_safe = self
                .scoping
                .get_resolved_references(id)
                .all(|r| self.require_unshadowed(r.node_id()));
            chunk.sym_index.insert(id, chunk.syms.len());
            chunk.syms.push(Sym {
                id,
                name: self.scoping.symbol_name(id).to_string(),
                is_import: self.scoping.symbol_flags(id).contains(SymbolFlags::Import),
                decls,
                refs,
                require_safe,
            });
        }
        for id in self.scoping.symbol_ids() {
            if self.scoping.symbol_scope_id(id) != self.root {
                chunk
                    .nested_names
                    .insert(self.scoping.symbol_name(id).to_string());
            }
        }
        chunk.unresolved = self
            .scoping
            .root_unresolved_references()
            .keys()
            .map(|k| k.to_string())
            .collect();
    }

    /// Does `require` at this node mean the program's top-level
    /// `require` (no nested scope binds the name)?
    fn require_unshadowed(&self, node: oxc_semantic::NodeId) -> bool {
        let scope = self.nodes.get_node(node).scope_id();
        self.scoping
            .find_binding(scope, "require".into())
            .is_none_or(|s| self.scoping.symbol_scope_id(s) == self.root)
    }

    fn reference_site(&self, node: oxc_semantic::NodeId) -> Option<Site> {
        let AstKind::IdentifierReference(id) = self.nodes.kind(node) else {
            return None;
        };
        let shorthand = match self.nodes.parent_kind(node) {
            AstKind::ObjectProperty(p) => p.shorthand,
            AstKind::AssignmentTargetPropertyIdentifier(_) => true,
            _ => false,
        };
        Some(Site {
            span: id.span,
            shorthand,
        })
    }
}

/// Does `import.meta.require(spec)` load a chunk (a Bun-built module
/// beside the entry), not an embedded file?
fn is_chunk_specifier(loader: &Loader, spec: &str) -> bool {
    spec.strip_prefix(ROOT)
        .is_some_and(|rest| is_bun_module(loader.disk, &loader.dir.join(rest)))
}

fn import_specifier(s: &ImportDeclarationSpecifier<'_>) -> (Imported, SymbolId) {
    match s {
        ImportDeclarationSpecifier::ImportSpecifier(s) => (
            Imported::Name(export_name(&s.imported)),
            s.local.symbol_id(),
        ),
        ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => {
            (Imported::Default, s.local.symbol_id())
        }
        ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => {
            (Imported::Namespace, s.local.symbol_id())
        }
    }
}

/// A non-declaration statement that declares a top-level `var` from a
/// nested block (`if (x) { var y }`) must stay where it is: moved into a
/// chunk's init, its `var` would become the init's own.
fn mark_nested_decls(chunk: &mut Chunk) {
    let decl_spans: Vec<Span> = chunk
        .syms
        .iter()
        .flat_map(|s| s.decls.iter().map(|d| d.span))
        .collect();
    for st in &mut chunk.stmts {
        if let StmtKind::Other { nested_decl } = &mut st.kind {
            *nested_decl = decl_spans
                .iter()
                .any(|d| d.start >= st.span.start && d.end <= st.span.end);
        }
    }
}
