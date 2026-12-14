//! The enclosing-statement contexts — the rung's per-node identity
//! evidence.
//!
//! THE HASH OWNER. The statement is hashed with the SAME rename-invariant
//! serializer the function structural hash runs under (binding identifiers
//! slotted, strings blurred, numbers exact, property names and free
//! identifiers verbatim — [`MATCH_KEY`]):
//! `hash::serialize::canonical_serialize` under
//! `hash::forms::MATCH_KEY` over the statement's oxc ESTree JSON — NOT the
//! split's `statement_hash` (that walk masks property names too and keeps
//! literals verbatim, a different equivalence relation for a different
//! consumer). Digests are never compared across sides; only equality within
//! one side's buckets matters, so the canonical serializer's equivalence
//! classes carry over to statement roots.
//!
//! A BINDING'S CONTEXT is its place, not its statement: the declaration is
//! the clone (`var x = null;`), and what tells one clone from the next is
//! where it stands ([`place_keys`]). Places ARE compared across sides: a
//! place names the nearest statements on both sides of the declaration
//! that no other statement of the side looks like, and every statement
//! between them, so two sides hold one place only when that whole stretch
//! is the same on both. The cap below is the function rows' alone; a
//! place hashes every statement of the list whatever its length.
//!
//! SHAPE. The contexts are precomputed eagerly per row at build time with
//! the memo keyed by statement SPAN, in one pass. The statement is found
//! by climbing the oxc semantic parent chain, and lines are measured from
//! byte offsets over the SAME text the graph's session ids were computed
//! from (babel loc lines and newline counts agree by construction).

use crate::babel_view::{line_number, line_starts, statement_parent};
use std::collections::{HashMap, HashSet};

use oxc_ast::AstKind;
use oxc_semantic::{AstNodes, NodeId, Semantic};
use oxc_span::{GetSpan, Span};
use serde_json::Value;

use crate::graph::UnifiedGraph;
use crate::hash::forms::MATCH_KEY;
use crate::hash::serialize::{SymbolTables, canonical_serialize};

/// Enclosing statements above this loc
/// span carry too much unrelated code (and cost too much to hash) to serve
/// as identity evidence. UNMEASURED WHEN CHOSEN.
pub const MAX_ENCLOSING_STMT_LINES: u32 = 50;

/// The reporting buckets, ordered;
/// the cap falls between the 3rd and 4th.
pub const STMT_SPAN_BUCKETS: [&str; 8] = [
    "1-9", "10-24", "25-49", "50-99", "100-199", "200-499", "500+", "unknown",
];

/// The reporting bucket of a line span, as the index into
/// [`STMT_SPAN_BUCKETS`].
pub fn span_bucket(span_lines: Option<u32>) -> usize {
    match span_lines {
        None => 7,
        Some(lines) if lines < 10 => 0,
        Some(lines) if lines < 25 => 1,
        Some(lines) if lines < 50 => 2,
        Some(lines) if lines < 100 => 3,
        Some(lines) if lines < 200 => 4,
        Some(lines) if lines < 500 => 5,
        Some(_) => 6,
    }
}

/// [`statement_usability`]'s verdict. A span is always present on an oxc
/// node, so the only absent case is the absent statement (`NoNode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StmtUsability {
    Ok { lines: u32 },
    TooLong { lines: u32 },
    NoNode,
}

impl StmtUsability {
    pub fn usable(&self) -> bool {
        matches!(self, StmtUsability::Ok { .. })
    }
}

/// Is a statement usable as identity
/// evidence, and how big is it? THE owner of the cap — the hash path and the
/// abstain diagnostics both ask this, so a counter reporting "excluded by
/// the cap" cannot drift from the rule that actually excluded it. Takes
/// the statement's span and the line starts of the same text.
pub fn statement_usability(stmt_span: Option<Span>, line_starts: &[u32]) -> StmtUsability {
    let Some(span) = stmt_span else {
        return StmtUsability::NoNode;
    };
    let lines = line_span(span, line_starts);
    if lines > MAX_ENCLOSING_STMT_LINES {
        return StmtUsability::TooLong { lines };
    }
    StmtUsability::Ok { lines }
}

/// `loc.end.line - loc.start.line + 1` from byte offsets.
fn line_span(span: Span, line_starts: &[u32]) -> u32 {
    line_number(line_starts, span.end) - line_number(line_starts, span.start) + 1
}

/// The contexts of one function row (parallel to `graph.functions`).
#[derive(Debug)]
pub struct FnStmtContext {
    /// The statement node (babel's `getStatementParent`): the FIRST
    /// babel-Statement node on the parent chain that sits in an ARRAY
    /// container (a statement-list slot), STARTING at the row node itself —
    /// a FunctionDeclaration/ClassDeclaration row IS its own statement (it
    /// sits in a list), while a Statement in a single-statement slot
    /// (`if (x) a = () => {}`'s ExpressionStatement, an export's
    /// `declaration` field) is climbed past — see [`statement_parent_of`].
    /// The probe pinned babel's Statement alias: declarations and
    /// export/import declarations are Statements; function/method
    /// expressions, `SwitchCase`, `StaticBlock` and `Program` are not, and
    /// `Program` is the climb's no-parent fallback.
    pub stmt_node_id: Option<NodeId>,
    /// The statement node's span (the usability question's input).
    pub stmt_span: Option<Span>,
    pub is_own_statement: bool,
    /// Computed on the STATEMENT, so
    /// an own-statement function measures its own lines (the bucket ignores
    /// it, the reason does not).
    pub usability: StmtUsability,
    /// Null when the function IS its
    /// own statement or the statement exceeds the cap.
    pub hash: Option<String>,
    /// The place ([`place_keys`]) of a function that IS its own statement,
    /// when it stands in the program's statement list or in one that holds
    /// module bindings. One function of a side at most has a given place.
    pub place: Option<String>,
}

/// The contexts of one binding row (parallel to `graph.module_bindings`).
#[derive(Debug)]
pub struct BindingStmtContext {
    /// The declaration statement of the binding's identifier.
    pub stmt_node_id: Option<NodeId>,
    /// The declaration statement's span.
    pub stmt_span: Option<Span>,
    /// The binding's place ([`place_keys`]): where its declaration stands
    /// between the two nearest statements no other statement of this side
    /// looks like. One binding of a side at most has a given place.
    pub hash: Option<String>,
}

/// The per-side statement contexts the cascade's rung reads — the
/// statement hashes plus the statement bookkeeping (the rung's arrival
/// counters need node identities the hashes alone cannot answer).
///
/// Built eagerly per side (per parsed text). Pure memoization of
/// deterministic questions. The build's working
/// state (the wanted statements' JSON nodes and their hashes) is consumed at
/// construction and not kept.
pub struct StatementContexts {
    functions: Vec<FnStmtContext>,
    bindings: Vec<BindingStmtContext>,
}

impl StatementContexts {
    /// Build the contexts for one side: `graph` + `semantic` + `tables` are
    /// that side's, `program` its parsed program, `text` the same text the
    /// graph's session ids were computed from (the line measure).
    pub fn build(
        graph: &UnifiedGraph,
        semantic: &Semantic<'_>,
        tables: &SymbolTables,
        program: &oxc_ast::ast::Program<'_>,
        text: &str,
    ) -> StatementContexts {
        let estree = crate::ingest::program_estree_json(program);
        Self::build_with_json(graph, semantic, tables, &estree, text)
    }

    /// [`StatementContexts::build`] over the side's already-parsed program
    /// ESTree JSON ([`crate::ingest::program_estree_json`]) — the dump
    /// shares one per side across every consumer.
    pub fn build_with_json(
        graph: &UnifiedGraph,
        semantic: &Semantic<'_>,
        tables: &SymbolTables,
        estree: &Value,
        text: &str,
    ) -> StatementContexts {
        let nodes = semantic.nodes();
        let line_starts = line_starts(text);
        let row_ids = super::row_node_ids(&graph.functions, nodes);

        // The binding identifiers' arena nodes — one sweep over the semantic
        // (a span no longer names a node; row_node_ids' pattern).
        let binding_spans: HashSet<(u32, u32)> = graph
            .module_bindings
            .iter()
            .map(|b| (b.span.start, b.span.end))
            .collect();
        let mut binding_ids: HashMap<(u32, u32), NodeId> = HashMap::new();
        for node in nodes.iter() {
            let span = node.span();
            let key = (span.start, span.end);
            if binding_spans.contains(&key) {
                binding_ids.entry(key).or_insert(node.id());
            }
        }

        // The statement lists whose statements have places, each read
        // once: the program's own, and every list that holds a module
        // binding's declaration.
        let mut lists: Vec<Vec<Span>> = Vec::new();
        let mut list_of_parent: HashMap<NodeId, usize> = HashMap::new();
        let mut read_list = |stmt: NodeId| {
            let parent = nodes.parent_id(stmt);
            if !list_of_parent.contains_key(&parent)
                && let Some(list) = statement_list(nodes, stmt)
            {
                lists.push(list);
                list_of_parent.insert(parent, lists.len() - 1);
            }
        };

        // ── pass 1: the statement bookkeeping, per row ───────────────────
        let mut functions: Vec<FnStmtContext> = Vec::with_capacity(graph.functions.len());
        let mut wanted: HashSet<(u32, u32)> = HashSet::new();
        // The statement span each function row will hash (None when it is
        // its own statement or has no row node); hashing lands in
        // pass 2 so the program JSON is serialized once.
        let mut fn_hash_span: Vec<Option<Span>> = Vec::with_capacity(graph.functions.len());
        // The statement of each row that IS its own statement.
        let mut fn_own_stmt: Vec<Option<NodeId>> = Vec::with_capacity(graph.functions.len());
        for f in &graph.functions {
            let row_node_id = row_ids.get(&(f.span.start, f.span.end)).map(|(id, _)| *id);
            let stmt_node_id = row_node_id.and_then(|id| statement_parent_of(nodes, id));
            let stmt_span = stmt_node_id.map(|id| nodes.get_node(id).span());
            let is_own_statement = stmt_node_id.is_some() && stmt_node_id == row_node_id;
            let usability = statement_usability(stmt_span, &line_starts);
            // Own statement → null; the
            // cap and the hash land in pass 2.
            let hash_span = if is_own_statement || !usability.usable() {
                None
            } else {
                stmt_span
            };
            if let Some(span) = hash_span {
                wanted.insert((span.start, span.end));
            }
            fn_hash_span.push(hash_span);
            let own_stmt = stmt_node_id.filter(|_| is_own_statement);
            if let Some(stmt) = own_stmt
                && matches!(nodes.parent_kind(stmt), AstKind::Program(_))
            {
                read_list(stmt);
            }
            fn_own_stmt.push(own_stmt);
            functions.push(FnStmtContext {
                stmt_node_id,
                stmt_span,
                is_own_statement,
                usability,
                hash: None,  // filled below
                place: None, // filled below
            });
        }

        let mut bindings: Vec<BindingStmtContext> = Vec::with_capacity(graph.module_bindings.len());
        let mut binding_stmt: Vec<Option<NodeId>> = Vec::with_capacity(graph.module_bindings.len());
        for b in &graph.module_bindings {
            let id_node = binding_ids
                .get(&(b.span.start, b.span.end))
                .copied()
                .unwrap_or(NodeId::DUMMY);
            let stmt_node_id = statement_parent_of(nodes, id_node);
            let stmt_span = stmt_node_id.map(|id| nodes.get_node(id).span());
            if let Some(stmt) = stmt_node_id {
                read_list(stmt);
            }
            binding_stmt.push(stmt_node_id);
            bindings.push(BindingStmtContext {
                stmt_node_id,
                stmt_span,
                hash: None, // filled below
            });
        }
        for span in lists.iter().flatten() {
            wanted.insert((span.start, span.end));
        }

        // ── pass 2: the wanted statements' JSON nodes, their hashes ──────
        let hashes = wanted_statement_hashes(estree, &wanted, tables);
        let hash_of = |s: Span| hashes.get(&(s.start, s.end)).cloned();
        // Function rows: null when the statement is unusable, else the
        // canonical hash of the statement.
        for (ctx, hash_span) in functions.iter_mut().zip(fn_hash_span) {
            ctx.hash = hash_span.and_then(hash_of);
        }
        // A row that is its own statement, in a list that was read: the
        // statement's place.
        let keys = place_keys(&lists, &hashes);
        for (ctx, stmt) in functions.iter_mut().zip(fn_own_stmt) {
            let place = stmt.and_then(|stmt| place_in_lists(nodes, stmt, &lists, &list_of_parent));
            if let Some((list, at)) = place {
                ctx.place = keys[list][at].clone();
            }
        }
        // Binding rows: the place of the declaration, and which of the
        // statement's bindings this one is.
        let mut nth_in_statement: HashMap<(usize, usize), usize> = HashMap::new();
        for (ctx, stmt) in bindings.iter_mut().zip(binding_stmt) {
            let place = stmt.and_then(|stmt| place_in_lists(nodes, stmt, &lists, &list_of_parent));
            let Some((list, at)) = place else { continue };
            let nth = nth_in_statement.entry((list, at)).or_insert(0);
            ctx.hash = keys[list][at].as_ref().map(|key| format!("{key}#{nth}"));
            *nth += 1;
        }

        StatementContexts {
            functions,
            bindings,
        }
    }

    /// The context hash of one index node: functions read their enclosing
    /// statement, bindings the place of their declaration.
    pub fn context_hash(&self, node: super::IndexNode) -> Option<&str> {
        match node {
            super::IndexNode::Function(i) => self.functions[i].hash.as_deref(),
            super::IndexNode::Binding(j) => self.bindings[j].hash.as_deref(),
        }
    }

    /// The place of a function that is its own statement
    /// ([`FnStmtContext::place`]); a binding's place is its context.
    pub fn function_place(&self, node: super::IndexNode) -> Option<&str> {
        match node {
            super::IndexNode::Function(i) => self.functions[i].place.as_deref(),
            super::IndexNode::Binding(_) => None,
        }
    }

    /// The function row's statement bookkeeping (the rung's arrival
    /// counters).
    pub fn fn_context(&self, row: usize) -> Option<&FnStmtContext> {
        self.functions.get(row)
    }

    /// The binding row's context.
    pub fn binding_context(&self, row: usize) -> Option<&BindingStmtContext> {
        self.bindings.get(row)
    }

    /// All function rows in graph order (the parity probe's dump).
    pub fn function_rows(&self) -> &[FnStmtContext] {
        &self.functions
    }

    /// All binding rows in graph order (the parity probe's dump).
    pub fn binding_rows(&self) -> &[BindingStmtContext] {
        &self.bindings
    }
}

/// The statement hash for every wanted statement span: the canonical hash
/// of the statement's JSON subtree. A span with no JSON node answers None
/// (absent). The hashes are pure per-statement maps and run on the pool.
fn wanted_statement_hashes(
    estree: &Value,
    wanted: &HashSet<(u32, u32)>,
    tables: &SymbolTables,
) -> HashMap<(u32, u32), String> {
    let mut found: Vec<((u32, u32), &Value)> = Vec::new();
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    collect_wanted(estree, wanted, &mut seen, &mut found);
    let hashes = crate::par::map_ordered(&found, |(_, node)| {
        canonical_serialize(node, tables, &MATCH_KEY).hash
    });
    found.into_iter().map(|(key, _)| key).zip(hashes).collect()
}

/// The place of every statement of every list, as a key two sides can
/// compare. A statement whose hash no other statement of the side has is a
/// landmark, and is its own place. Any other statement stands in the
/// stretch between two landmarks (or an end of its list): its place is the
/// two landmarks, every statement of the stretch in order, and its
/// position in it. So two sides give one place to a statement only when
/// the whole stretch around it is the same on both, and one statement of a
/// side at most has a given place. A stretch that holds a statement with no
/// hash has no places.
fn place_keys(
    lists: &[Vec<Span>],
    hashes: &HashMap<(u32, u32), String>,
) -> Vec<Vec<Option<String>>> {
    let hash_of = |s: &Span| hashes.get(&(s.start, s.end)).map(String::as_str);
    let mut count: HashMap<&str, usize> = HashMap::new();
    for hash in lists.iter().flatten().filter_map(hash_of) {
        *count.entry(hash).or_insert(0) += 1;
    }
    let landmark = |s: &Span| hash_of(s).filter(|hash| count[hash] == 1);
    lists
        .iter()
        .map(|list| {
            let mut keys: Vec<Option<String>> = vec![None; list.len()];
            let mut start = 0;
            while start < list.len() {
                if let Some(hash) = landmark(&list[start]) {
                    keys[start] = Some(format!("={hash}"));
                    start += 1;
                    continue;
                }
                let len = (list[start..].iter())
                    .take_while(|s| landmark(s).is_none())
                    .count();
                let before = start.checked_sub(1).and_then(|at| landmark(&list[at]));
                let after = list.get(start + len).and_then(landmark);
                let stretch: Option<Vec<&str>> =
                    list[start..start + len].iter().map(hash_of).collect();
                if let Some(stretch) = stretch {
                    let digest = stretch_digest(&stretch);
                    for (nth, key) in keys[start..start + len].iter_mut().enumerate() {
                        *key = Some(format!(
                            "{}|{nth}|{digest}|{}",
                            before.unwrap_or("^"),
                            after.unwrap_or("$")
                        ));
                    }
                }
                start += len;
            }
            keys
        })
        .collect()
}

/// One digest for the statement hashes of a stretch, in order.
fn stretch_digest(stretch: &[&str]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for hash in stretch {
        hasher.update(hash.as_bytes());
        hasher.update(b",");
    }
    let digest = hasher.finalize();
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Babel's `getStatementParent` (`ancestry.js:37`): walk STARTING at the
/// given node, breaking on the first babel-Statement that sits in an ARRAY
/// container — babel's break is
/// `!path.parentPath || (Array.isArray(path.container) && path.isStatement())`.
/// A babel-Statement in a NON-array slot is NOT the answer: babel keeps
/// climbing past it. The non-array statement slots are exactly the
/// single-statement containers — an `if`/`else`/`for`/`while`/`do`/
/// `labeled` body without a block (`if (x) a = () => {}` resolves to the
/// IfStatement, not the ExpressionStatement) and an
/// `export` declaration's own `declaration` field (`export function f() {}`
/// resolves to the ExportNamedDeclaration, not the function). Probed against
/// @babel/traverse. The rest of the alias is pinned by
/// [`crate::babel_view::is_babel_statement`]; a top-level FunctionDeclaration/ClassDeclaration
/// sits in `Program.body` — an array — so it IS its own statement.
fn statement_parent_of(nodes: &AstNodes<'_>, start: NodeId) -> Option<NodeId> {
    // A climb that reaches the root answers the root here (Babel throws
    // there instead; every row's chain crosses a statement list first).
    statement_parent(nodes, start).or_else(|| nodes.ancestor_ids(start).last().or(Some(start)))
}

/// Where `stmt` stands in the lists read so far: (list, position). None
/// when its list is not one of them.
fn place_in_lists(
    nodes: &AstNodes<'_>,
    stmt: NodeId,
    lists: &[Vec<Span>],
    list_of_parent: &HashMap<NodeId, usize>,
) -> Option<(usize, usize)> {
    let list = *list_of_parent.get(&nodes.parent_id(stmt))?;
    let span = nodes.get_node(stmt).span();
    let at = lists[list].partition_point(|s| s.start < span.start);
    (lists[list].get(at) == Some(&span)).then_some((list, at))
}

/// The statement list `stmt` stands in, as spans in source order — the
/// statement-list containers [`crate::babel_view::in_statement_list`]
/// answers for (`Program.body`, `BlockStatement.body` (which in oxc splits
/// by context — a function/arrow body is oxc's own `FunctionBody` node,
/// whose statements it holds), `StaticBlock.body`, `SwitchCase.consequent`,
/// `TSModuleBlock.body`). A statement whose parent is anything else stands
/// in no list. Module bindings live in wrapper function bodies, so the
/// FunctionBody arm is the common case.
fn statement_list(nodes: &AstNodes<'_>, stmt: NodeId) -> Option<Vec<Span>> {
    let parent_id = nodes.parent_id(stmt);
    if parent_id == stmt {
        return None;
    }
    let list: &[oxc_ast::ast::Statement] = match nodes.get_node(parent_id).kind() {
        AstKind::Program(p) => &p.body,
        AstKind::FunctionBody(b) => &b.statements,
        AstKind::BlockStatement(b) => &b.body,
        AstKind::StaticBlock(b) => &b.body,
        AstKind::SwitchCase(c) => &c.consequent,
        AstKind::TSModuleBlock(b) => &b.body,
        _ => return None,
    };
    Some(list.iter().map(|s| s.span()).collect())
}

/// One DFS over the program JSON, recording every WANTED node span's
/// first JSON node in pre-order (statement spans are unique among wanted
/// nodes — parens cannot wrap statements).
fn collect_wanted<'v>(
    value: &'v Value,
    wanted: &HashSet<(u32, u32)>,
    seen: &mut HashSet<(u32, u32)>,
    out: &mut Vec<((u32, u32), &'v Value)>,
) {
    match value {
        Value::Object(map) => {
            if let (Some(_), Some(start), Some(end)) = (
                map.get("type").and_then(Value::as_str),
                map.get("start").and_then(Value::as_u64),
                map.get("end").and_then(Value::as_u64),
            ) {
                let key = (start as u32, end as u32);
                if wanted.contains(&key) && seen.insert(key) {
                    out.push((key, value));
                }
            }
            for child in map.values() {
                collect_wanted(child, wanted, seen, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_wanted(item, wanted, seen, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod statement_context_test;
