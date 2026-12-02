//! Statement-level content alignment for close-matched function pairs
//! (WP2.2 part 2) — TS original: `src/prior-version/statement-align.ts`
//! (539 LOC), ported whole. TS `computeBodyLocalTransfers` (:493) is the
//! single entry point, here [`compute_body_local_transfers`].
//!
//! Close matches transfer only function name + params through signature
//! position; their body locals were the largest remaining rename-noise
//! population. This module aligns top-level body statements between the
//! prior and new versions on rename-invariant content and bridges names
//! through per-statement placeholder slots — the same mechanism exact
//! matches use, applied per statement.
//!
//! Precision gates (a wrong transfer is worse than a missed one):
//! - Statements pair only within equal-count same-hash groups (unique
//!   hashes are the size-1 case). An unequal group means an edit landed
//!   inside it, so the group pairs nothing by position. The GROUP hash
//!   masks numbers (see "THE NUMBER POLICY" below); inside a group the
//!   exact numbers break the tie, and a positional pair that would cross
//!   a pair the numbers fixed is refused.
//! - Edited containers (if/try/loop/switch/block whose hash changed) are
//!   descended in pairs: a node type present once on each side pairs as
//!   is; several same-type siblings pair only by content (exp225: each
//!   the other's strict best above the shingle floor, source order kept),
//!   so indistinguishable siblings never pair.
//! - Declaration anchor: a function-owned binding transfers only when its
//!   declaration lives inside an aligned statement — its defining content
//!   is provably unchanged. Use-sites alone never carry a name, with one
//!   exception (exp225): a use-site hint whose DEFINITION is also
//!   unchanged (snap-eligible) and whose prior name no other binding's
//!   evidence names.
//! - Unanimity: conflicting prior names for one identifier drop it.
//! - Bindings owned by nested functions are skipped entirely (the nested
//!   function has its own match); outer bindings pass through as candidate
//!   pairs for vote propagation, which applies its own binding-identity
//!   gate and vote floor.
//!
//! # SUBSTRATE — the hash owner, and why
//!
//! The TS hashes every alignment unit with `hashPathWithMapping`
//! (structural-hash.ts :977 = `hashAndMapPath(path, false)`): binding
//! identifiers slotted, literals BLURRED, property names and free
//! identifiers verbatim. NOT the split's `hash::statement_hash` (that walk
//! masks property names and keeps literals verbatim — a different
//! equivalence relation for a different consumer; the task brief named it,
//! and this module doc is the correction).
//!
//! This module owns its own token walk ([`Tokenizer`], used by
//! [`walk_unit`]) rather than calling `hash::serialize`'s
//! `canonical_serialize`, for two reasons parity testing pinned:
//! - CHILD ORDER is load-bearing. The TS walks `Object.keys(babelNode)` —
//!   babel's field order (`callee` before `arguments`); a serde BTreeMap
//!   walks keys alphabetically. Hash EQUALITY classes survive any fixed
//!   order (a relabeling, applied to both sides), but the slot ORDINALS
//!   are assigned by first occurrence in the walk — they decide the
//!   evidence map's insertion order (the transfer/hint output order the
//!   frozen probe pins) — and the content SHINGLES are k-grams over the
//!   token stream, so the overlap between a changed initializer and its
//!   prior version depends on WHERE the change lands in the stream. Both
//!   observables moved in parity testing (hint order o,m,k vs o,k,m; a
//!   snap verdict 8/17 → 10/20 across the 0.5 floor), so the walk follows
//!   babel's PARSED field order ([`BABEL_CHILD_KEYS`] — NOT VISITOR_KEYS,
//!   which disagrees wherever the parser slots a non-child scalar between
//!   the children, e.g. MemberExpression's `computed`).
//! - oxc's ESTree JSON carries fields babel omits (`optional: false` on
//!   every call/member) and vice versa; the walk skips what babel's nodes
//!   do not carry (pinned by test/parity/wp22-tok-debug.mjs). Node SHAPES
//!   diverge too, and each gets a translation in [`Tokenizer::serialize_node`]:
//!   oxc's "Property" is babel's ObjectProperty/ObjectMethod; an empty
//!   BlockStatement omits `directives`; ArrowFunctionExpression carries an
//!   ESTree `expression` bool babel leaves unset; and an optional chain is
//!   wrapped in ChainExpression with plain MemberExpression/CallExpression
//!   links where babel types the links Optional* with per-link `optional`
//!   flags (no wrapper).
//!
//! The walk's shared rules come from `hash::serialize`, the one owner —
//! no copies (2026-10-13; they were KEEP-IN-SYNC copies before): the
//! literal classes (`literal_class`, spelled here as tokens), the
//! identifier roles (`identifier_role` with `MemberNodeNames::Babel` —
//! this walk's parents carry babel's object-member names), the bare-position
//! block unwrap, the skip keys and the string escaping. Numbers and
//! bigints are EXACT under every mode (exp093: same as the canonical
//! serializer — the magnitude buckets bridged 0 real pairs); only the
//! string classes follow the mode.
//!
//! Digests are compared ACROSS sides here (prior hash == fresh hash is
//! the alignment test), so this module leans on the same-walk-same-order
//! property: structurally identical subtrees of the two sides hash equal.
//! Only equality classes matter, not bytes — though with the shared walk
//! the unit hashes actually match the TS's own sha256-16 digests when the
//! streams do.
//!
//! # THE NUMBER POLICY — function identity vs local-name alignment
//!
//! Function identity (which prior function a new one IS — MatchKey
//! fingerprints, statement twins) keeps numbers EXACT (exp093). This
//! module answers a different question: the function is ALREADY matched,
//! and the question is which of its statements are the same statement.
//! Here a number is not evidence of change: a React-compiler component
//! renumbers its memo cache on every upstream edit (`X.c(126)` →
//! `X.c(131)`, `cache[58]` → `cache[63]`), and with exact numbers none of
//! those statements aligned — their locals lost their carried names and
//! went to the model (finding #70: 2.1.119 `renderApp`, +332 real lines
//! across the eval). So:
//! - statements GROUP by the numbers-masked unit hash
//!   (`HashedUnit::masked_hash`; every number/bigint token reduced to its
//!   class), with the equal-count rule applied to the masked group;
//! - inside an equal masked group the EXACT hash is the tie-break:
//!   same-constant statements pair first (two lines that differ only by a
//!   constant pair by it), the rest pair by ordinal, and an ordinal pair
//!   that would cross a constant-fixed pair is refused;
//! - an unequal masked group pairs nothing by position — masking never
//!   creates a pair there; only its exact-constant pairs stand, which are
//!   exactly the pairs the exact-number alignment made. So every pair the
//!   exact alignment makes is still made, and masking only ADDS pairs
//!   inside equal-count groups (refusing the whole unequal group instead
//!   lost correct carries on the real 2.1.198 pair: a run of
//!   `let a = 0; let b = 3; …` counters that gained one member);
//! - the declaration-anchor and unanimity gates are untouched, and the
//!   snap gate's definition hash and the switch-case test signature keep
//!   numbers exact (they decide a forced snap and a case pairing — not
//!   this question).
//!
//! Forms, all through the one walk (named in `hash::forms`):
//! - [`ALIGN_UNIT`] — unit hashes, placeholder tables and the snap gate's
//!   definition hash: strings blurred (`preserveLiterals: false`), numbers
//!   and bigints EXACT (exp093); [`ALIGN_GROUP`] — the unit's alignment
//!   GROUP key, the same stream with the numbers masked (the number
//!   policy above);
//! - [`ALIGN_EXACT`] — switch-case pairing's test signature (TS
//!   `computeStructuralSignature` :1013 = `hashAndMapPath(path, true)`) —
//!   `case "open"` and `case "data"` blur to the same statement hash, so a
//!   reordered case would cross-pair bodies without a literal-preserving
//!   gate;
//! - [`ALIGN_CONTENT`] — the content shingles (`computeContentShingles`
//!   binding-role.ts :44 =
//!   `serializePathTokens(path, {preserveLiterals: true})`), with slot
//!   ordinals BLINDED after the walk (`$3`→`$`, `L1`→`L`): ordinals are
//!   assigned in walk order, so one inserted declaration inside a large
//!   initializer would renumber every later slot and crater the
//!   similarity of otherwise unchanged content.
//!
//! # SUBSTRATE — babel paths vs oxc
//!
//! The TS walks NodePaths and resolves Babel `Binding`s. The Rust side
//! walks the row's oxc ESTree JSON structurally (no span lookups on the
//! alignment path — the units are reached by field navigation from the
//! row JSON, so an ExpressionStatement and its sole expression, which
//! share a span when no semicolon follows, can never be confused) and
//! resolves oxc `SymbolId`s through `hash::serialize::SymbolTables`
//! (07 §1's span-keyed identity).
//!
//! Positional questions (decl-inside-statement, decl-inside-function,
//! write-inside-statement) are span containment on:
//! - `scoping.symbol_span(symbol)` — the BindingIdentifier span — for
//!   PARAMS (see `decl_span_of`);
//! - `nodes.get_node(scoping.symbol_declaration(symbol)).span()` — the
//!   declaration node's span — otherwise. This mirrors the TS
//!   `binding.path` per kind: the VariableDeclarator for vars, the
//!   FunctionDeclaration/ClassDeclaration for decl-form bindings, the
//!   param identifier for params. The one oxc wrinkle is params:
//!   `symbol_declaration` can answer the FUNCTION node for a param, so
//!   the param case is detected off the declaration identifier's parent
//!   chain (`FormalParameter`) and falls back to the identifier span.
//! - the owning-scope test (TS `binding.scope.getFunctionParent() !==
//!   fn.path.scope`) walks `scope_ancestors` to the first
//!   Function/Arrow/StaticBlock scope and compares that scope's owner
//!   node span with the ROW's function span (the row JSON's `value`
//!   function for method rows, the row span otherwise — babel has ONE
//!   node for a method; oxc nests a Function under the MethodDefinition).
//!
//! JSON values are carried OWNED (cloned) rather than borrowed: the two
//! sides' program JSONs have independent lifetimes, and an alignment pair
//! holds one unit from each. The close tier runs on the unmatched
//! remnant only — a few pairs per version hop — so the clone cost is
//! noise.

use crate::ingest::node_type;
use std::collections::{BTreeSet, HashMap};

use oxc_ast::AstKind;
use oxc_semantic::Semantic;
use oxc_span::{GetSpan, Span};
use oxc_syntax::reference::ReferenceFlags;
use oxc_syntax::scope::ScopeFlags;
use oxc_syntax::symbol::SymbolId;
use serde_json::Value;

use sha2::{Digest, Sha256};

use crate::hash::forms::{
    ALIGN_CONTENT, ALIGN_EXACT, ALIGN_GROUP, ALIGN_UNIT, CanonicalForm, Locals, Numbers, Privates,
    Strings, Walk,
};
use crate::hash::serialize::{
    LiteralClass, MemberNodeNames, SKIP_KEYS, SymbolTables, identifier_role, json_escape,
    literal_class, unwrappable_block,
};

use super::SHINGLE_SIMILARITY_FLOOR;
use crate::similarity::{jaccard, shingle_windows};

/// TS `MAX_ALIGN_DEPTH` (:123): recursion budget for descending into
/// changed container statements. Each else-if link of a chain costs one
/// level (if → alternate-if → ...), and real bundles nest
/// transport-style chains inside try blocks 5-6 branches deep — the old
/// budget of 4 stopped exactly there, so locals in the tail branches
/// were never anchored and the LLM re-named them every version hop.
/// Descent only follows type-unique remainders, so a deep budget adds no
/// ambiguity, and each level hashes a strictly smaller subtree.
pub const MAX_ALIGN_DEPTH: usize = 16;

/// Shingle k-gram size (binding-role.ts `SHINGLE_K`).
const SHINGLE_K: usize = 4;
/// Deterministic cap on shingles kept per binding (binding-role.ts
/// `SHINGLE_CAP`, walk order).
const SHINGLE_CAP: usize = 2048;

/// One side's context for a close pair's alignment: the side's semantic
/// tables, its program ESTree JSON (for the snap gate's content lookups),
/// the function ROW's own ESTree JSON (the alignment walk navigates this
/// structurally — see the module doc) and the row/function spans.
pub struct AlignSide<'a, 'j> {
    semantic: &'a Semantic<'a>,
    tables: &'a SymbolTables,
    /// The side's whole-program span indexes, built ONCE per side by the
    /// caller ([`build_side_index`]) and shared by every pair.
    index: &'j SideIndex<'j>,
    row_json: &'j Value,
    /// The graph row's span (the MethodDefinition for method rows).
    row_span: Span,
    /// The span of the node that owns the row's function scope (the row
    /// itself, or the `value` function for method rows) — the owning-
    /// scope test's comparison target.
    fn_span: Span,
}

impl<'a, 'j> AlignSide<'a, 'j> {
    /// Build one side. `index` is the side's whole-program lookup index
    /// ([`build_side_index`], built ONCE per side); `row_json` the row's
    /// own ESTree JSON (its node in the side's program JSON — [`row_json_in`]);
    /// `row_span` the graph row's span.
    pub fn build(
        semantic: &'a Semantic<'a>,
        tables: &'a SymbolTables,
        index: &'j SideIndex<'j>,
        row_json: &'j Value,
        row_span: Span,
    ) -> AlignSide<'a, 'j> {
        let fn_span = row_function_span(row_json, row_span);
        AlignSide {
            semantic,
            tables,
            index,
            row_json,
            row_span,
            fn_span,
        }
    }

    /// The graph row's span (the MethodDefinition for method rows).
    pub fn row_span(&self) -> Span {
        self.row_span
    }
}

/// TS `alignmentUnits`' body indirection for method rows: the row node is
/// a MethodDefinition/ObjectProperty whose function lives under `value`;
/// a plain function row IS the function. Matches
/// `matching::features`' body lookup. oxc's ESTree serializer names the
/// object-property node "Property" (babel's ObjectMethod/ObjectProperty),
/// and an object METHOD row is that node — the value FunctionExpression
/// is the owning scope the classify tests compare against. Missing it
/// left every own-scope local of an object method classified `nested`
/// (owning-scope span ≠ the property's span) and dropped ALL of the
/// method's local transfers and hints.
fn row_function_span(row_json: &Value, row_span: Span) -> Span {
    let ty = node_type(row_json);
    if matches!(ty, "MethodDefinition" | "ObjectProperty" | "Property")
        && let Some(span) = json_span_opt(row_json.get("value"))
    {
        return span;
    }
    row_span
}

// ---------------------------------------------------------------------------
// The alignment walk (statement-align.ts :40-299)
// ---------------------------------------------------------------------------

/// One hashed alignment unit — TS `HashedStatement` (:40). The unit is a
/// statement JSON node (or an arrow's returned expression); `mapping` is
/// the canonical walk's placeholder table in FIRST-OCCURRENCE order (the
/// TS's `mapping` Map insertion order) with the slot's resolved symbol.
#[derive(Debug, Clone)]
struct HashedUnit<'v> {
    /// Borrowed from the side's program JSON (units are never copied).
    value: &'v Value,
    /// The unit's span — the statement path for the containment tests.
    span: Span,
    /// The unit's node type (`path.node.type` for the type-unique
    /// remainders).
    type_name: String,
    /// The unit hash with numbers and bigints EXACT — the tie-break
    /// inside a masked group (see [`align_statements`]).
    hash: String,
    /// The same walk with every number/bigint token masked — the
    /// alignment GROUP key: a renumbered constant (a React memo slot
    /// shifted by an upstream edit) is not evidence the statement
    /// changed.
    masked_hash: String,
    /// (slot, symbol, name) in first-occurrence order.
    mapping: Vec<(String, Option<SymbolId>, String)>,
    /// slot string → index into `mapping`.
    slot_index: HashMap<String, usize>,
}

/// One aligned (prior, fresh) unit pair — TS `AlignedPair` (:74).
#[derive(Debug, Clone)]
struct AlignedUnitPair<'v> {
    prior: HashedUnit<'v>,
    next: HashedUnit<'v>,
}

fn json_span_opt(value: Option<&Value>) -> Option<Span> {
    let value = value?;
    let start = value.get("start").and_then(Value::as_u64)? as u32;
    let end = value.get("end").and_then(Value::as_u64)? as u32;
    Some(Span::new(start, end))
}

/// The paths a body aligns on (TS `alignmentUnits` :55). An arrow
/// expression body and a block that is exactly `return <expr>;` are the
/// same function written two ways — both normalize to the returned
/// expression, so a style change between versions doesn't zero out the
/// pair's alignment evidence.
fn alignment_units(row_json: &Value) -> Vec<&Value> {
    // Method rows carry the function under `value` (see
    // `row_function_span`); plain rows under `body`.
    let body = row_json
        .get("value")
        .and_then(|v| v.get("body"))
        .or_else(|| row_json.get("body"));
    let Some(body) = body else {
        return vec![];
    };
    if node_type(body) != "BlockStatement" {
        return vec![body]; // expression body
    }
    let Some(statements) = body.get("body").and_then(Value::as_array) else {
        return vec![];
    };
    if statements.len() == 1 && node_type(&statements[0]) == "ReturnStatement" {
        // TS `if (!Array.isArray(argument) && argument.node)` — a bare
        // `return;` (argument null/absent) keeps the statement.
        let argument = statements[0].get("argument");
        if let Some(arg) = argument.filter(|v| !v.is_null()) {
            return vec![arg];
        }
    }
    statements.iter().collect()
}

/// Hash every alignment unit of a function body (TS `hashBodyStatements`
/// :70 / `hashUnits` :200).
fn hash_units<'v>(units: Vec<&'v Value>, tables: &SymbolTables) -> Vec<HashedUnit<'v>> {
    // Each unit is a pure function of its JSON: the units build on the
    // pool and come back in unit order (a close pair's body can be a
    // bundle-sized function — thousands of statements).
    crate::par::map_ordered(&units, |&value| {
        // The unit hash is THIS module's own walk (below) — TS
        // `hashPathWithMapping` = the same token walk the content
        // shingles use, under `preserveLiterals: false`. It used to go
        // through `hash::serialize::canonical_serialize`, whose walk
        // order (serde BTreeMap: `arguments` before `callee`) and
        // null-field skipping diverge from the TS — the order decides
        // slot ordinals, and the ordinals decide both the evidence
        // output order and (cross-side) which k-grams two different
        // contents share.
        let walk = walk_unit(value, tables, &ALIGN_UNIT);
        let span = json_span_opt(Some(value)).unwrap_or(Span::new(u32::MAX, 0));
        let type_name = node_type(value).to_string();
        let mut slot_index = HashMap::with_capacity(walk.mapping.len());
        for (i, (slot, _, _)) in walk.mapping.iter().enumerate() {
            slot_index.insert(slot.clone(), i);
        }
        HashedUnit {
            value,
            span,
            type_name,
            hash: sha256_16(walk.stream(&ALIGN_UNIT).as_bytes()),
            masked_hash: sha256_16(walk.stream(&ALIGN_GROUP).as_bytes()),
            mapping: walk.mapping,
            slot_index,
        }
    })
}

/// One walk's outputs — the TS `SerializeState` (`parts` + `mapping`).
struct UnitWalk {
    parts: Vec<String>,
    mapping: Vec<(String, Option<SymbolId>, String)>,
    /// Indices into `parts` of the number/bigint literal tokens.
    number_tokens: Vec<usize>,
}

impl UnitWalk {
    /// The stream as `form` reads it. Under a numbers-masked form
    /// ([`ALIGN_GROUP`], the alignment group key) every number/bigint token
    /// is replaced by its bare class marker (`N`/`B`) — the same walk's
    /// tokens, not a second walk. The slot ordinals are untouched (a
    /// literal never occupies a slot), so two units with equal masked
    /// streams still have aligned slot sets.
    fn stream(&self, form: &CanonicalForm) -> String {
        if form.numbers == Numbers::Exact {
            return self.parts.join("");
        }
        let mut masked = self.parts.clone();
        for &i in &self.number_tokens {
            masked[i] = masked[i][..1].to_string();
        }
        masked.join("")
    }
}

/// The token walk over one node ([`Tokenizer`]) — TS
/// `serializePathTokens`/`hashAndMapPath`'s `serializeValue(node, null,
/// "root", state)`.
fn walk_unit(value: &Value, tables: &SymbolTables, form: &CanonicalForm) -> UnitWalk {
    let mut tokenizer = Tokenizer::new(tables, form);
    tokenizer.serialize_value(value, None, "");
    UnitWalk {
        parts: tokenizer.parts,
        mapping: tokenizer.mapping,
        number_tokens: tokenizer.number_tokens,
    }
}

/// TS `buildPlaceholderTable(fnPath)` = `hashAndMapPath(path, false)`'s
/// mapping + bindings views over ONE node: (slot, resolved symbol, source
/// name) in FIRST-OCCURRENCE order of babel's walk — the order
/// `translatePriorNames` iterates the prior table in (WP3.2). Binding slots
/// only.
pub(crate) fn placeholder_table(
    value: &Value,
    tables: &SymbolTables,
) -> Vec<(String, Option<SymbolId>, String)> {
    walk_unit(value, tables, &ALIGN_UNIT).mapping
}

/// The walk's 16-hex digest (TS `createHash("sha256").update(parts.join("")).digest("hex").slice(0, 16)`; the same digest
/// `hash::serialize` computes for its own streams).
fn sha256_16(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(16);
    for byte in &digest[..8] {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// The unit hash for one node — [`hash_units`]'s per-unit step, also the
/// snap gate's definition hash and the switch-case test signature.
fn unit_hash(value: &Value, tables: &SymbolTables, form: &CanonicalForm) -> String {
    let walk = walk_unit(value, tables, form);
    sha256_16(walk.stream(form).as_bytes())
}

/// Insertion-ordered groups of the given unit indices by a hash key (TS
/// `groupByHash` :79 — a Map keyed by hash, so iteration order is
/// first-seen order).
fn group_indices<'a>(
    units: &'a [HashedUnit<'_>],
    members: impl IntoIterator<Item = usize>,
    key: fn(&'a HashedUnit<'_>) -> &'a str,
) -> Vec<(&'a str, Vec<usize>)> {
    let mut order: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for i in members {
        let k = key(&units[i]);
        match index.get(k) {
            Some(&g) => order[g].1.push(i),
            None => {
                index.insert(k, order.len());
                order.push((k, vec![i]));
            }
        }
    }
    order
}

/// The alignment group key: the numbers-masked unit hash.
fn masked_key<'a>(unit: &'a HashedUnit<'_>) -> &'a str {
    unit.masked_hash.as_str()
}

/// The tie-break key: the exact unit hash.
fn exact_key<'a>(unit: &'a HashedUnit<'_>) -> &'a str {
    unit.hash.as_str()
}

/// Content-aligns statements (TS `alignStatements` :97, with the number
/// policy of finding #70). Statements GROUP by their numbers-masked hash
/// and [`pair_masked_group`] pairs each group present on both sides. When
/// the group's counts are equal, its renumbered statements may pair by
/// position; when they differ, an insertion or removal landed inside the
/// group and every positional pairing after it would shift — so only the
/// exact-constant pairs stand there, which is precisely what the
/// exact-number alignment paired before masking. Every pair the exact
/// alignment makes is therefore still made; masking only ADDS pairs, and
/// only inside equal-count groups.
fn align_statements(prior: &[HashedUnit], next: &[HashedUnit]) -> Vec<(usize, usize)> {
    let prior_groups = group_indices(prior, 0..prior.len(), masked_key);
    let next_groups = group_indices(next, 0..next.len(), masked_key);
    let next_by: HashMap<&str, &Vec<usize>> = next_groups.iter().map(|(h, v)| (*h, v)).collect();
    let mut pairs = Vec::new();
    for (hash, prior_list) in prior_groups {
        let Some(next_list) = next_by.get(hash) else {
            continue;
        };
        let positional = next_list.len() == prior_list.len();
        pairs.extend(pair_masked_group(
            prior,
            next,
            &prior_list,
            next_list,
            positional,
        ));
    }
    pairs
}

/// Pairs one masked group (both lists in source order).
///
/// 1. ANCHORS: inside the group, statements whose EXACT hashes (numbers
///    included) form an equal-count subgroup pair by ordinal — two lines
///    that differ only by a constant pair by that constant, so a reorder
///    is followed. These are exactly the pairs the exact-number
///    alignment made.
/// 2. Only when `positional` (the group's counts are equal on both
///    sides): the rest pair by ordinal among themselves (their counts are
///    equal because the group's and every anchored subgroup's are) — the
///    renumbered statements, whose constants match nothing. A leftover
///    pair that would CROSS an anchor (before it on one side, after it on
///    the other) contradicts the order the constants proved — a removed
///    statement and an added one meeting across the anchors — and is
///    refused.
///
/// A group with no numbers has one exact subgroup equal to itself, so it
/// pairs exactly as before (ordinal, source order, equal counts only).
/// The output is in prior source order.
fn pair_masked_group(
    prior: &[HashedUnit],
    next: &[HashedUnit],
    prior_list: &[usize],
    next_list: &[usize],
    positional: bool,
) -> Vec<(usize, usize)> {
    let prior_exact = group_indices(prior, prior_list.iter().copied(), exact_key);
    let next_exact = group_indices(next, next_list.iter().copied(), exact_key);
    let next_exact_by: HashMap<&str, &Vec<usize>> =
        next_exact.iter().map(|(h, v)| (*h, v)).collect();
    let mut anchors: Vec<(usize, usize)> = Vec::new();
    for (hash, prior_sub) in &prior_exact {
        if let Some(next_sub) = next_exact_by.get(hash)
            && next_sub.len() == prior_sub.len()
        {
            anchors.extend(prior_sub.iter().copied().zip(next_sub.iter().copied()));
        }
    }
    if !positional {
        anchors.sort_unstable();
        return anchors;
    }
    let anchored_prior: BTreeSet<usize> = anchors.iter().map(|&(p, _)| p).collect();
    let anchored_next: BTreeSet<usize> = anchors.iter().map(|&(_, n)| n).collect();
    let rest_prior = prior_list.iter().filter(|i| !anchored_prior.contains(i));
    let rest_next = next_list.iter().filter(|i| !anchored_next.contains(i));
    let crosses = |p: usize, n: usize| anchors.iter().any(|&(ap, an)| (p < ap) != (n < an));
    let mut pairs: Vec<(usize, usize)> = rest_prior
        .zip(rest_next)
        .map(|(&p, &n)| (p, n))
        .filter(|&(p, n)| !crosses(p, n))
        .collect();
    pairs.extend(anchors);
    pairs.sort_unstable();
    pairs
}

/// Insertion-ordered groups of unit indices by TYPE (the `byType` helper
/// inside TS `typeUniquePairs` :133).
fn indices_by_type<'u>(units: &[&'u HashedUnit]) -> Vec<(&'u str, Vec<usize>)> {
    let mut order: Vec<(&'u str, Vec<usize>)> = Vec::new();
    let mut index: HashMap<&'u str, usize> = HashMap::new();
    for (i, unit) in units.iter().enumerate() {
        let ty = unit.type_name.as_str();
        match index.get(ty) {
            Some(&g) => order[g].1.push(i),
            None => {
                index.insert(ty, order.len());
                order.push((ty, vec![i]));
            }
        }
    }
    order
}

/// Unaligned-remainder pairs whose statement node type appears exactly
/// once on each side (TS `typeUniquePairs` :133) — the only pairing that
/// is unambiguous without content evidence. Two changed same-type
/// siblings (e.g. two edited if statements) stay unpaired: positional
/// pairing there would be a guess, and a wrong container pair could
/// align generic same-hash inner statements across unrelated code.
fn type_unique_pairs<'u, 'v>(
    rest_prior: &[&'u HashedUnit<'v>],
    rest_next: &[&'u HashedUnit<'v>],
) -> Vec<(&'u HashedUnit<'v>, &'u HashedUnit<'v>)> {
    let prior_by_type = indices_by_type(rest_prior);
    let next_by_type = indices_by_type(rest_next);
    let next_single: HashMap<&str, usize> = next_by_type
        .iter()
        .filter(|(_, list)| list.len() == 1)
        .map(|(ty, list)| (*ty, list[0]))
        .collect();
    let mut pairs = Vec::new();
    for (ty, prior_list) in prior_by_type {
        if prior_list.len() == 1
            && let Some(&next_index) = next_single.get(ty)
        {
            // The UNITS, not their rest positions: TS `typeUniquePairs`
            // returns the filtered statement OBJECTS, and the caller
            // descends them directly. Indexing the ORIGINAL vectors with
            // rest positions shifted every descent whose unpaired unit
            // sits after a hash-paired one — the descent entered the
            // already-paired unit, minting phantom aligned pairs and
            // dropping the true pair's evidence (found by the WP2.2
            // close-dump gate, 2026-09-21; probe
            // test/parity/wp22-align-red-probe.mjs).
            pairs.push((rest_prior[prior_list[0]], rest_next[next_index]));
        }
    }
    pairs
}

/// The container statement types [`corresponding_blocks`] can descend.
const CONTAINER_TYPES: [&str; 10] = [
    "IfStatement",
    "TryStatement",
    "SwitchStatement",
    "ForStatement",
    "ForOfStatement",
    "ForInStatement",
    "WhileStatement",
    "DoWhileStatement",
    "BlockStatement",
    "LabeledStatement",
];

/// A remainder group larger than this on either side is not paired by
/// content (the similarity matrix is quadratic; a body with hundreds of
/// edited same-type containers is a rewrite, not an edit).
const MAX_SIMILAR_GROUP: usize = 64;

/// exp225: unaligned container remainders of one node type that are NOT
/// type-unique (two edited `if`s, say), paired by CONTENT. Each candidate
/// pair's similarity is the Jaccard overlap of the two containers'
/// slot-blind, literal-preserving shingles ([`content_shingles`]'s form,
/// uncapped). A pair stands only when it clears
/// [`SHINGLE_SIMILARITY_FLOOR`], each side is the other's STRICT best (a
/// tie is a coin flip and abstains), and it does not cross the source
/// order of a better pair already taken. Type-unique groups keep
/// [`type_unique_pairs`]' rule, so this only ADDS descents; a wrong pair
/// still needs identical-modulo-names inner statements to carry anything.
fn similar_container_pairs<'u, 'v>(
    rest_prior: &[&'u HashedUnit<'v>],
    rest_next: &[&'u HashedUnit<'v>],
    prior_tables: &SymbolTables,
    next_tables: &SymbolTables,
) -> Vec<(&'u HashedUnit<'v>, &'u HashedUnit<'v>)> {
    let prior_by_type = indices_by_type(rest_prior);
    let next_by_type = indices_by_type(rest_next);
    let mut out = Vec::new();
    for (ty, prior_list) in prior_by_type {
        if !CONTAINER_TYPES.contains(&ty) {
            continue;
        }
        let Some((_, next_list)) = next_by_type.iter().find(|(t, _)| *t == ty) else {
            continue;
        };
        let type_unique = prior_list.len() == 1 && next_list.len() == 1;
        if type_unique
            || prior_list.len() > MAX_SIMILAR_GROUP
            || next_list.len() > MAX_SIMILAR_GROUP
        {
            continue;
        }
        let shingles = |unit: &HashedUnit, tables: &SymbolTables| {
            content_shingles_capped(tables, unit.value, usize::MAX)
        };
        let prior_sets: Vec<BTreeSet<String>> = prior_list
            .iter()
            .map(|&i| shingles(rest_prior[i], prior_tables))
            .collect();
        let next_sets: Vec<BTreeSet<String>> = next_list
            .iter()
            .map(|&j| shingles(rest_next[j], next_tables))
            .collect();
        let sims: Vec<Vec<f64>> = prior_sets
            .iter()
            .map(|p| next_sets.iter().map(|n| jaccard(p, n)).collect())
            .collect();
        for (pi, ni) in mutual_best_in_order(&sims) {
            out.push((rest_prior[prior_list[pi]], rest_next[next_list[ni]]));
        }
    }
    out
}

/// The (row, column) pairs of a similarity matrix that clear the floor,
/// are each other's STRICT best, and keep source order — taken best
/// first, a pair crossing an already-taken one is refused.
fn mutual_best_in_order(sims: &[Vec<f64>]) -> Vec<(usize, usize)> {
    let strict_best = |values: &mut dyn Iterator<Item = (usize, f64)>| -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        let mut tied = false;
        for (k, v) in values {
            match best {
                Some((_, b)) if v > b => {
                    best = Some((k, v));
                    tied = false;
                }
                Some((_, b)) if v == b => tied = true,
                None => best = Some((k, v)),
                _ => {}
            }
        }
        best.filter(|_| !tied).map(|(k, _)| k)
    };
    let cols = sims.first().map_or(0, Vec::len);
    let mut candidates: Vec<(usize, usize, f64)> = Vec::new();
    for (i, row) in sims.iter().enumerate() {
        let Some(j) = strict_best(&mut row.iter().copied().enumerate()) else {
            continue;
        };
        let v = row[j];
        if v < SHINGLE_SIMILARITY_FLOOR {
            continue;
        }
        let col_best = strict_best(&mut (0..sims.len()).map(|r| (r, sims[r][j])));
        if col_best == Some(i) && j < cols {
            candidates.push((i, j, v));
        }
    }
    candidates.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    let mut taken: Vec<(usize, usize)> = Vec::new();
    for (i, j, _) in candidates {
        if taken.iter().all(|&(ti, tj)| (i < ti) == (j < tj)) {
            taken.push((i, j));
        }
    }
    taken.sort_unstable();
    taken
}

/// Aligns two unit lists, then descends into unaligned container
/// statements that pair unambiguously by node type (TS
/// `collectAlignedPairs` :165) — an edit nested inside an if/try/loop/
/// switch leaves the container's hash changed while its untouched inner
/// statements still align. A tentative pair that is actually unrelated
/// aligns nothing inside and contributes nothing.
fn collect_aligned_pairs<'v>(
    prior: Vec<HashedUnit<'v>>,
    next: Vec<HashedUnit<'v>>,
    depth: usize,
    prior_tables: &SymbolTables,
    next_tables: &SymbolTables,
) -> Vec<AlignedUnitPair<'v>> {
    let index_pairs = align_statements(&prior, &next);
    // The aligned units MOVE into the pairs (each index is aligned at most
    // once); the remainders stay behind in their original order.
    let mut prior: Vec<Option<HashedUnit>> = prior.into_iter().map(Some).collect();
    let mut next: Vec<Option<HashedUnit>> = next.into_iter().map(Some).collect();
    let mut pairs: Vec<AlignedUnitPair> = index_pairs
        .iter()
        .map(|&(p, n)| AlignedUnitPair {
            prior: prior[p].take().expect("each prior unit aligns once"),
            next: next[n].take().expect("each next unit aligns once"),
        })
        .collect();
    if depth >= MAX_ALIGN_DEPTH {
        return pairs;
    }

    let rest_prior: Vec<&HashedUnit> = prior.iter().flatten().collect();
    let rest_next: Vec<&HashedUnit> = next.iter().flatten().collect();

    let mut descend = type_unique_pairs(&rest_prior, &rest_next);
    descend.extend(similar_container_pairs(
        &rest_prior,
        &rest_next,
        prior_tables,
        next_tables,
    ));
    for (prior_unit, next_unit) in descend {
        let block_pairs =
            corresponding_blocks(prior_unit.value, next_unit.value, prior_tables, next_tables);
        let before = pairs.len();
        for (prior_block, next_block) in block_pairs {
            let prior_children = hash_units(prior_block, prior_tables);
            let next_children = hash_units(next_block, next_tables);
            pairs.extend(collect_aligned_pairs(
                prior_children,
                next_children,
                depth + 1,
                prior_tables,
                next_tables,
            ));
        }
        if pairs.len() > before {
            pairs.extend(head_pairs(
                prior_unit.value,
                next_unit.value,
                prior_tables,
                next_tables,
            ));
        }
    }
    pairs
}

/// The parts of a container's head that can declare a binding or say
/// what it walks: a loop's variable and source, a try's catch parameter.
fn head_keys(type_name: &str) -> &'static [&'static str] {
    match type_name {
        "ForOfStatement" | "ForInStatement" => &["left", "right"],
        "ForStatement" => &["init", "test", "update"],
        "TryStatement" => &["handler.param"],
        _ => &[],
    }
}

/// The head parts of two paired containers as aligned units, when every
/// part is unchanged. The caller has found aligned statements inside the
/// pair, so the two are the same container and the head's bindings are
/// the same bindings.
fn head_pairs<'v>(
    prior: &'v Value,
    next: &'v Value,
    prior_tables: &SymbolTables,
    next_tables: &SymbolTables,
) -> Vec<AlignedUnitPair<'v>> {
    let keys = head_keys(node_type(prior));
    let mut prior_parts = Vec::new();
    let mut next_parts = Vec::new();
    for key in keys {
        match (child(prior, key), child(next, key)) {
            (Some(p), Some(n)) => {
                prior_parts.push(p);
                next_parts.push(n);
            }
            (None, None) => {}
            _ => return vec![],
        }
    }
    let prior_units = hash_units(prior_parts, prior_tables);
    let next_units = hash_units(next_parts, next_tables);
    if prior_units
        .iter()
        .zip(&next_units)
        .any(|(p, n)| p.hash != n.hash)
    {
        return vec![];
    }
    prior_units
        .into_iter()
        .zip(next_units)
        .map(|(prior, next)| AlignedUnitPair { prior, next })
        .collect()
}

/// Child statement lists of a block value, or the single statement
/// itself (TS `unitsOf` :194).
fn units_of(value: Option<&Value>) -> Vec<&Value> {
    let Some(value) = value else {
        return vec![];
    };
    if value.is_null() {
        return vec![];
    }
    if node_type(value) == "BlockStatement" {
        return value
            .get("body")
            .and_then(Value::as_array)
            .map(|a| a.iter().collect())
            .unwrap_or_default();
    }
    vec![value]
}

/// Walks dotted keys one segment at a time (TS `child` :222):
/// `get("handler.body")` must not throw when `handler` is null (a
/// try/finally with no catch); an array or null hit answers None.
fn child<'j>(value: &'j Value, key: &str) -> Option<&'j Value> {
    let mut current = Some(value);
    for part in key.split('.') {
        current = current
            .and_then(|v| v.get(part))
            .filter(|v| !v.is_null() && !v.is_array());
    }
    current
}

/// The corresponding child-block unit lists of two same-typed container
/// statements (TS `correspondingBlocks` :212): if/else branches,
/// loop bodies, try/catch/finally blocks. Non-container statements yield
/// nothing.
/// The corresponding child-block unit lists of two same-typed container
/// statements (TS `correspondingBlocks` :212): if/else branches,
/// loop bodies, try/catch/finally blocks. Non-container statements yield
/// nothing.
fn corresponding_blocks<'v>(
    prior: &'v Value,
    next: &'v Value,
    prior_tables: &SymbolTables,
    next_tables: &SymbolTables,
) -> Vec<(Vec<&'v Value>, Vec<&'v Value>)> {
    fn zip<'v>(a: Option<&'v Value>, b: Option<&'v Value>) -> (Vec<&'v Value>, Vec<&'v Value>) {
        (units_of(a), units_of(b))
    }
    let ptype = node_type(prior);
    let ntype = node_type(next);
    if ptype == "IfStatement" && ntype == "IfStatement" {
        return vec![
            zip(child(prior, "consequent"), child(next, "consequent")),
            zip(child(prior, "alternate"), child(next, "alternate")),
        ];
    }
    if ptype == "TryStatement" && ntype == "TryStatement" {
        return vec![
            zip(child(prior, "block"), child(next, "block")),
            zip(child(prior, "handler.body"), child(next, "handler.body")),
            zip(child(prior, "finalizer"), child(next, "finalizer")),
        ];
    }
    if ptype == "SwitchStatement" && ntype == "SwitchStatement" {
        return switch_case_pairs(prior, next, prior_tables, next_tables);
    }
    if ptype == ntype
        && matches!(
            ptype,
            "ForStatement"
                | "ForOfStatement"
                | "ForInStatement"
                | "WhileStatement"
                | "DoWhileStatement"
                | "BlockStatement"
                | "LabeledStatement"
        )
    {
        // TS :258 — `key = prior.isBlockStatement() ? null : "body"`; the
        // block case zips the blocks themselves (their `body` ARRAYS are
        // the unit lists — `child(block, "body")` would hit an array and
        // answer null).
        if ptype == "BlockStatement" {
            return vec![zip(Some(prior), Some(next))];
        }
        return vec![zip(child(prior, "body"), child(next, "body"))];
    }
    vec![]
}

/// Case-body unit lists of two switch statements (TS `switchCasePairs`
/// :272). Cases pair positionally, gated on an exact-literal test match
/// (or both default) — the length-normalized statement hash would treat
/// `case "open"` and `case "data"` as equal, so a reordered case could
/// cross-pair bodies without the literal-preserving signature. A
/// mismatched position pairs nothing.
fn switch_case_pairs<'v>(
    prior: &'v Value,
    next: &'v Value,
    prior_tables: &SymbolTables,
    next_tables: &SymbolTables,
) -> Vec<(Vec<&'v Value>, Vec<&'v Value>)> {
    let Some(prior_cases) = prior.get("cases").and_then(Value::as_array) else {
        return vec![];
    };
    let Some(next_cases) = next.get("cases").and_then(Value::as_array) else {
        return vec![];
    };
    if prior_cases.len() != next_cases.len() {
        return vec![];
    }
    let test_signature = |case: &Value, tables: &SymbolTables| -> Option<String> {
        let test = case.get("test")?;
        if test.is_null() {
            return None; // default:
        }
        // TS `computeStructuralSignature` = `hashAndMapPath(path, true)` —
        // the verbatim-literal walk, this module's own.
        Some(unit_hash(test, tables, &ALIGN_EXACT))
    };
    let mut pairs = Vec::new();
    for i in 0..prior_cases.len() {
        if test_signature(&prior_cases[i], prior_tables)
            != test_signature(&next_cases[i], next_tables)
        {
            continue;
        }
        let prior_body = prior_cases[i]
            .get("consequent")
            .and_then(Value::as_array)
            .map(|a| a.iter().collect())
            .unwrap_or_default();
        let next_body = next_cases[i]
            .get("consequent")
            .and_then(Value::as_array)
            .map(|a| a.iter().collect())
            .unwrap_or_default();
        pairs.push((prior_body, next_body));
    }
    pairs
}

// ---------------------------------------------------------------------------
// Occurrence classification (statement-align.ts :301-365)
// ---------------------------------------------------------------------------

/// TS `OccurrenceKind` (:301).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OccurrenceKind {
    /// Binding owned by THIS function (not a nested one) and declared
    /// inside the aligned statement — safe to auto-transfer AND hint.
    Anchored,
    /// Binding declared outside the function — candidate for vote
    /// propagation downstream (transfer channel only, not an own local).
    Outer,
    /// Use-site of an own-scope binding whose declaration lives elsewhere
    /// in this function — hint only (see the module doc and
    /// `defined_by_aligned_write` for the exception).
    LocalUse,
    /// A nested function's binding, or a param/name that belongs to the
    /// signature transfer — never carried here at all.
    Nested,
}

/// The declaration span the positional tests run on (see the module doc):
/// the param identifier for params (oxc's `symbol_declaration` can answer
/// the FUNCTION for a param — babel's `binding.path` is the identifier),
/// else the declaration node's span (babel's `binding.path` per kind).
fn decl_span_of(side: &AlignSide<'_, '_>, symbol: SymbolId) -> Span {
    let scoping = side.semantic.scoping();
    if is_param_symbol(side, symbol) {
        return scoping.symbol_span(symbol);
    }
    let decl_id = scoping.symbol_declaration(symbol);
    side.semantic.nodes().get_node(decl_id).span()
}

/// Is this symbol a function PARAMETER? Detected off the declaration
/// identifier's parent chain — the walk stops at the owning function
/// (a param sits under a `FormalParameter` before that).
fn is_param_symbol(side: &AlignSide<'_, '_>, symbol: SymbolId) -> bool {
    let scoping = side.semantic.scoping();
    let ident_span = scoping.symbol_span(symbol);
    let Some(&node_id) = side
        .index
        .node_by_span
        .get(&(ident_span.start, ident_span.end))
    else {
        return false;
    };
    let nodes = side.semantic.nodes();
    let mut cur = node_id;
    loop {
        let parent = nodes.parent_id(cur);
        if parent == cur {
            return false;
        }
        match nodes.get_node(parent).kind() {
            AstKind::FormalParameter(_) | AstKind::FormalParameterRest(_) => return true,
            AstKind::Function(_) | AstKind::ArrowFunctionExpression(_) => return false,
            _ => cur = parent,
        }
    }
}

/// TS `binding.scope.getFunctionParent()`'s span: walk the scope chain to
/// the first Function/Arrow/StaticBlock scope and take its owner node's
/// span (babel's `isFunctionParent` alias covers functions, arrows,
/// methods and class static blocks). None at the program root — which the
/// TS reads as `null !== fn.path.scope` → nested.
fn owning_function_span(side: &AlignSide<'_, '_>, symbol: SymbolId) -> Option<Span> {
    let scoping = side.semantic.scoping();
    let mut scope = scoping.symbol_scope_id(symbol);
    loop {
        let flags = scoping.scope_flags(scope);
        if flags.contains(ScopeFlags::Function)
            || flags.contains(ScopeFlags::Arrow)
            || flags.contains(ScopeFlags::ClassStaticBlock)
        {
            let owner = scoping.get_node_id(scope);
            return Some(side.semantic.nodes().get_node(owner).span());
        }
        scope = scoping.scope_parent_id(scope)?;
    }
}

/// The spans of the symbol's WRITE references — the oxc analogue of
/// babel's `binding.constantViolations`: assignments (Write), update
/// expressions (read_write), for-in/of assignment targets. Member-write
/// OBJECTS (`a.b = 1`'s `a`) carry no Write flag, matching babel's
/// `getAssignmentIdentifiers` (a MemberExpression target contributes no
/// binding identifiers). Order is reference registration order — source
/// order for the FIRST write, which is all the content resolution reads.
fn write_spans(side: &AlignSide<'_, '_>, symbol: SymbolId) -> Vec<Span> {
    let scoping = side.semantic.scoping();
    let nodes = side.semantic.nodes();
    scoping
        .get_resolved_reference_ids(symbol)
        .iter()
        .filter_map(|&reference_id| {
            let reference = scoping.get_reference(reference_id);
            if !reference.flags().contains(ReferenceFlags::Write) {
                return None;
            }
            Some(nodes.get_node(reference.node_id()).span())
        })
        .collect()
}

/// Is this binding DEFINED by a write inside the aligned statement? (TS
/// `definedByAlignedWrite` :354.)
///
/// `let x;` declares nothing about content — the assignment that follows
/// is the definition. Anchoring only on the declaration means a statement
/// that declares several locals at once decides all their fates together:
/// the failing case declares 24 locals in one `let`, the next release
/// inserts two, the declarator count changes, that one statement stops
/// aligning, and NONE of the two dozen bindings can auto-transfer even
/// where their own defining assignment is byte-identical modulo the name.
///
/// Requires the SOLE write. A binding assigned in several places has no
/// single defining statement, so one aligned write does not prove its
/// content unchanged — that is the condition the local-use refusal exists
/// for, and it still holds.
fn defined_by_aligned_write(
    side: &AlignSide<'_, '_>,
    symbol: SymbolId,
    statement_span: Span,
) -> bool {
    let scoping = side.semantic.scoping();
    let nodes = side.semantic.nodes();
    let decl_id = scoping.symbol_declaration(symbol);
    let AstKind::VariableDeclarator(decl) = nodes.get_node(decl_id).kind() else {
        return false;
    };
    if decl.init.is_some() {
        return false;
    }
    let writes = write_spans(side, symbol);
    if writes.len() != 1 {
        return false;
    }
    let write = writes[0];
    write.start >= statement_span.start && write.end <= statement_span.end
}

/// TS `classifyOccurrence` (:320). See [`OccurrenceKind`].
fn classify_occurrence(
    side: &AlignSide<'_, '_>,
    symbol: SymbolId,
    statement_span: Span,
) -> OccurrenceKind {
    let decl_span = decl_span_of(side, symbol);
    // TS `!declPath.isDescendant(fn.path)`: the declaration is not inside
    // the function. Span equality (the row's own FunctionDeclaration
    // node) is NOT a descendant — babel's isDescendant excludes self.
    // The comparison target is the FUNCTION node (the `value` function
    // for method rows), not the row node — babel has one node for a
    // method, oxc nests.
    let fn_span = side.fn_span;
    let inside_row = decl_span.start >= fn_span.start
        && decl_span.end <= fn_span.end
        && !(decl_span.start == fn_span.start && decl_span.end == fn_span.end);
    if !inside_row {
        return OccurrenceKind::Outer;
    }
    // TS `binding.scope.getFunctionParent() !== fn.path.scope` → nested.
    match owning_function_span(side, symbol) {
        None => return OccurrenceKind::Nested,
        Some(owner) if owner == side.fn_span => {}
        Some(_) => return OccurrenceKind::Nested,
    }
    // TS `declPath === statementPath || declPath.isDescendant(statementPath)`.
    if decl_span.start >= statement_span.start && decl_span.end <= statement_span.end {
        return OccurrenceKind::Anchored;
    }
    if defined_by_aligned_write(side, symbol, statement_span) {
        return OccurrenceKind::Anchored;
    }
    OccurrenceKind::LocalUse
}

// ---------------------------------------------------------------------------
// Evidence + the snap gate (statement-align.ts :367-465)
// ---------------------------------------------------------------------------

/// TS `BindingEvidence` (:367) — keyed by the slot's resolved BINDING
/// (oxc `SymbolId`, stored on the entry); name-keyed evidence collapsed
/// same-named sibling bindings onto one key — their (different) prior
/// names then failed unanimity and ALL of them were dropped. The slot
/// walk already resolved the exact binding, which also covers
/// block-scoped declarations inside aligned container statements that a
/// scope lookup from the statement path cannot see. The Vec keeps the
/// TS Map's insertion order (first occurrence across the pair walk).
struct BindingEvidence {
    /// The new binding this entry is about (the TS Map key).
    binding: SymbolId,
    new_name: String,
    /// Prior names from anchored/outer occurrences — the auto-transfer
    /// set. Insertion-ordered (the TS's Set).
    transfer_prior_names: Vec<String>,
    /// Prior names from anchored/local-use occurrences — the LLM-hint
    /// set.
    hint_prior_names: Vec<String>,
    /// The prior-side symbol for this slot — for the snap content gate.
    prior_symbol: Option<SymbolId>,
}

/// Record one slot pair's evidence (TS `recordSlotEvidence` :389). The
/// transfer and hint prior-name sets are kept separate so a use-site
/// (hint-only) occurrence never pollutes the auto-transfer unanimity
/// check — transfers stay exactly as strict as before this hint channel
/// was added.
fn record_slot_evidence(
    evidence: &mut Vec<BindingEvidence>,
    pair: &AlignedUnitPair,
    slot: &str,
    binding: SymbolId,
    new_name: &str,
    fresh: &AlignSide<'_, '_>,
) {
    let Some(&prior_idx) = pair.prior.slot_index.get(slot) else {
        return;
    };
    let (_, prior_symbol, prior_name) = &pair.prior.mapping[prior_idx];
    // Equal statement hashes guarantee aligned slot sets — same
    // serialization walk, ordinals by first occurrence — so the slot
    // string lookup lands on the matching prior occurrence. A missing or
    // IDENTICAL name carries nothing.
    if prior_name.is_empty() || prior_name == new_name {
        return;
    }
    let prior_symbol = *prior_symbol;
    let kind = classify_occurrence(fresh, binding, pair.next.span);
    if kind == OccurrenceKind::Nested {
        return;
    }

    let entry_index = match evidence.iter().position(|e| e.binding == binding) {
        Some(index) => {
            if evidence[index].prior_symbol.is_none() {
                evidence[index].prior_symbol = prior_symbol;
            }
            index
        }
        None => {
            evidence.push(BindingEvidence {
                binding,
                new_name: new_name.to_string(),
                transfer_prior_names: Vec::new(),
                hint_prior_names: Vec::new(),
                prior_symbol,
            });
            evidence.len() - 1
        }
    };
    let entry = &mut evidence[entry_index];
    if matches!(kind, OccurrenceKind::Anchored | OccurrenceKind::Outer)
        && !entry.transfer_prior_names.iter().any(|n| n == prior_name)
    {
        entry.transfer_prior_names.push(prior_name.clone());
    }
    if matches!(kind, OccurrenceKind::Anchored | OccurrenceKind::LocalUse)
        && !entry.hint_prior_names.iter().any(|n| n == prior_name)
    {
        entry.hint_prior_names.push(prior_name.clone());
    }
}

/// A per-identifier prior-name hint that failed the auto-transfer gate
/// (TS `NameHint` :425).
#[derive(Debug, Clone, PartialEq)]
pub struct NameHint {
    /// Minified name in the NEW version.
    pub new_name: String,
    /// The name its prior-version counterpart carried.
    pub prior_name: String,
    /// True when the new binding's DEFINITION still corroborates its
    /// prior counterpart (rename-identical hash or shingle overlap ≥ the
    /// single-vote floor). Only these may be force-snapped post-LLM (A2)
    /// — a hint whose definition changed is prompt guidance the model may
    /// override, never a forced snap, so a repurposed binding is never
    /// mispinned.
    pub snap_eligible: bool,
}

/// TS `TransferPair` (rename/lifecycle.ts) as this module emits it:
/// `old_name` is the minified name in the NEW version and `new_name` the
/// PRIOR name it inherits — the TS field names, kept verbatim.
#[derive(Debug, Clone, PartialEq)]
pub struct TransferPair {
    pub old_name: String,
    pub new_name: String,
    /// The new binding (oxc symbol) the transfer applies to.
    pub binding: Option<SymbolId>,
}

/// TS `BodyAlignment` (:467).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BodyAlignment {
    /// Binding-carried pairs for anchored, per-binding-unanimous names.
    pub transfers: Vec<TransferPair>,
    /// Per-identifier prior-name hints for own-scope locals resolved from
    /// aligned use-sites that did NOT meet the auto-transfer gate.
    /// Superset of `transfers` restricted to this function's own bindings
    /// — LLM prompt material, never applied directly.
    pub hints: Vec<NameHint>,
    /// Content-aligned statement pairs — the pair's corroboration
    /// evidence.
    pub aligned_statements: usize,
    /// Top-level statements in the NEW body (denominator for coverage).
    pub total_new_statements: usize,
    /// Each private member use inside an aligned statement: its `#name`
    /// node in the NEW text and the name the prior statement had there.
    pub private_names: Vec<(Span, String)>,
}

/// Computes body-local name transfers for a close-matched pair by
/// aligning statements on rename-invariant content and bridging
/// placeholder slots within each aligned pair (TS
/// `computeBodyLocalTransfers` :493). Transfers cover names that are
/// declaration-anchored (or outer-binding candidates) and unanimous
/// across all aligned statements. The aligned-statement count doubles as
/// the pair's content corroboration — a close pair sharing ZERO identical
/// normalized statements is a shape coincidence, and callers must not
/// transfer anything for it.
pub fn compute_body_local_transfers(
    prior: &AlignSide<'_, '_>,
    fresh: &AlignSide<'_, '_>,
) -> BodyAlignment {
    let next_units = hash_units(alignment_units(fresh.row_json), fresh.tables);
    let prior_units = hash_units(alignment_units(prior.row_json), prior.tables);
    let total_new_statements = next_units.len();
    let pairs = collect_aligned_pairs(prior_units, next_units, 0, prior.tables, fresh.tables);
    let mut result = BodyAlignment {
        transfers: Vec::new(),
        hints: Vec::new(),
        aligned_statements: pairs.len(),
        total_new_statements,
        private_names: aligned_private_names(&pairs),
    };
    if pairs.is_empty() {
        return result;
    }

    let mut evidence: Vec<BindingEvidence> = Vec::new();
    for pair in &pairs {
        // Equal statement hashes guarantee aligned slot sets — same
        // serialization walk, ordinals by first occurrence.
        for (slot, binding, name) in &pair.next.mapping {
            let Some(binding) = binding else {
                continue;
            };
            record_slot_evidence(&mut evidence, pair, slot, *binding, name, fresh);
        }
    }

    for entry in &evidence {
        // Transfers: anchored/outer, unanimous — auto-applied downstream.
        if entry.transfer_prior_names.len() == 1 {
            result.transfers.push(TransferPair {
                old_name: entry.new_name.clone(),
                new_name: entry.transfer_prior_names[0].clone(),
                binding: Some(entry.binding),
            });
        }
    }
    // Hints: own-scope names known (possibly only from use-sites),
    // unanimous. The snap gate's contents are resolved here (the lookups
    // read the AST); comparing them is pure and runs on the pool, in hint
    // order.
    let hint_entries: Vec<&BindingEvidence> = evidence
        .iter()
        .filter(|entry| entry.hint_prior_names.len() == 1)
        .collect();
    let contents: Vec<(Option<&Value>, Option<&Value>)> = hint_entries
        .iter()
        .map(|entry| binding_contents(prior, entry.prior_symbol, fresh, entry.binding))
        .collect();
    let snaps = crate::par::map_ordered(&contents, |&(prior_content, fresh_content)| {
        contents_agree(prior_content, prior.tables, fresh_content, fresh.tables)
    });
    for (entry, snap_eligible) in hint_entries.into_iter().zip(snaps) {
        // exp225: a snap-eligible hint with no conflicting anchored
        // evidence is carried mechanically — its use sites say which
        // prior binding it is and its definition is unchanged, the two
        // proofs the snap gate requires. Carried before any model answer,
        // it also claims its name before a new binding of the same
        // function can take it.
        // Injective only: a prior name some OTHER binding's evidence also
        // names (an anchored transfer, or a hint) is not this binding's to
        // take — the aligned use sites were paired by a statement whose
        // other slots already contradict it.
        let prior_name = &entry.hint_prior_names[0];
        let contested = evidence.iter().any(|other| {
            other.binding != entry.binding
                && (other.transfer_prior_names.contains(prior_name)
                    || other.hint_prior_names.contains(prior_name))
        });
        if snap_eligible && entry.transfer_prior_names.is_empty() && !contested {
            result.transfers.push(TransferPair {
                old_name: entry.new_name.clone(),
                new_name: entry.hint_prior_names[0].clone(),
                binding: Some(entry.binding),
            });
        }
        result.hints.push(NameHint {
            new_name: entry.new_name.clone(),
            prior_name: entry.hint_prior_names[0].clone(),
            snap_eligible,
        });
    }
    result
}

/// The prior name of every private member use in the aligned statements,
/// in source order of the new text.
fn aligned_private_names(pairs: &[AlignedUnitPair<'_>]) -> Vec<(Span, String)> {
    let mut found: Vec<(String, Span, String)> = Vec::new();
    for pair in pairs {
        crate::twins::gates::collect_private_pairs(pair.next.value, pair.prior.value, &mut found);
    }
    let mut names: Vec<(Span, String)> = found.into_iter().map(|(_, at, was)| (at, was)).collect();
    names.sort_by(|a, b| (a.0.start, &a.1).cmp(&(b.0.start, &b.1)));
    names.dedup();
    names
}

// ---------------------------------------------------------------------------
// The snap gate's content comparison (binding-role.ts + function-graph.ts)
// ---------------------------------------------------------------------------

/// TS `resolveBindingContentPath` (function-graph.ts :409): the node
/// holding a binding's hashable content — a class declaration's own body,
/// a declarator's init, or — for forward-declared vars — the RHS of the
/// first assignment. `None` when the binding has no content (declared,
/// never initialized or assigned).
fn resolve_binding_content<'j>(side: &AlignSide<'_, 'j>, symbol: SymbolId) -> Option<&'j Value> {
    let scoping = side.semantic.scoping();
    let nodes = side.semantic.nodes();
    let decl_id = scoping.symbol_declaration(symbol);
    let decl_node = nodes.get_node(decl_id);
    let declarator_init = match decl_node.kind() {
        AstKind::Class(class) if class.is_declaration() => {
            return find_json_by_span_index(side, class.span(), Some("ClassDeclaration"));
        }
        AstKind::VariableDeclarator(decl) => {
            // Navigate the DECLARATOR's JSON structurally, not the init's
            // span: a parenthesized init (`x = (y)`) carries oxc-only
            // ParenthesizedExpression nodes babel does not have, so a
            // span lookup of the unparen'd AST node would miss (babel has
            // no such node; the TS resolves the init PATH directly).
            find_json_by_span_index(side, decl.span(), Some("VariableDeclarator"))
                .and_then(|json| json.get("init"))
                .filter(|v| !v.is_null())
                .map(unparen_json)
        }
        // TS REFUSES every other declaration KIND here — the
        // `if (!bindingPath.isVariableDeclarator()) return null` guard in
        // `resolveBindingContentPath` fires BEFORE the constantViolations
        // fallback, so the write path below only serves a
        // declared-never-initialized var. A destructured PARAM (an
        // ObjectPattern), a function declaration, an import — the TS
        // returns null and never looks at writes; falling through here
        // snapped hints on body-reassigned params whose assignment RHS
        // hashed identically (8 of round 3's 9 parity flips: 2.1.85,
        // 2.1.197, 2.1.215).
        _ => return None,
    };
    if let Some(init) = declarator_init {
        return Some(init);
    }
    // Not a declarator, or a declarator with a NULL init: the TS falls
    // through to the FIRST constant violation, when it is an assignment —
    // its right side is the content.
    let writes = write_spans(side, symbol);
    let first = writes.first().copied()?;
    let assignment_span = enclosing_assignment_span(side, first)?;
    let assignment = find_json_by_span_index(side, assignment_span, Some("AssignmentExpression"))?;
    assignment.get("right").filter(|v| !v.is_null())
}

/// babel has no paren nodes — strip oxc-only ParenthesizedExpression
/// wrappers at the JSON level.
fn unparen_json(value: &Value) -> &Value {
    let mut value = value;
    while let Value::Object(map) = value
        && map.get("type").and_then(Value::as_str) == Some("ParenthesizedExpression")
        && let Some(inner) = map.get("expression")
        && !inner.is_null()
    {
        value = inner;
    }
    value
}

/// The enclosing AssignmentExpression of a write reference's identifier —
/// the TS violation PATH is the assignment expression itself. Stops
/// (refuses) at an UpdateExpression (`x++` is a violation but not an
/// assignment — TS `t.isAssignmentExpression(first.node)` fails), at any
/// statement boundary and at the program root.
fn enclosing_assignment_span(side: &AlignSide<'_, '_>, write_span: Span) -> Option<Span> {
    let nodes = side.semantic.nodes();
    // The write's identifier node — located by span (identifier spans are
    // unique among arena nodes: parents are strictly wider).
    let mut cur = *side
        .index
        .node_by_span
        .get(&(write_span.start, write_span.end))?;
    loop {
        let parent = nodes.parent_id(cur);
        if parent == cur {
            return None;
        }
        match nodes.get_node(parent).kind() {
            AstKind::AssignmentExpression(assignment) => return Some(assignment.span()),
            AstKind::UpdateExpression(_)
            | AstKind::Function(_)
            | AstKind::ArrowFunctionExpression(_)
            | AstKind::Program(_) => return None,
            kind if kind.is_statement() => return None,
            _ => cur = parent,
        }
    }
}

/// The span index over one side's whole-program ESTree JSON.
type JsonSpanIndex<'j> = HashMap<(u32, u32), Vec<&'j Value>>;

/// One side's whole-program lookup indexes, shared by every close pair of
/// that side. Both are pure functions of the side's program, so they are
/// built ONCE per side by the caller ([`build_side_index`]) — a per-pair
/// build cost 2.5 s × 2 sides × 720 pairs for the JSON index (the close
/// dump's ~2h/pair), and ~0.35 s × 2 × 426 pairs for the node index (the
/// close dump's remaining ~5 min/pair; the alignment itself is
/// sub-millisecond).
pub struct SideIndex<'j> {
    /// (start, end) → the side's JSON nodes at that span, in the same
    /// pre-order the old full-DFS lookup walked (object keys in serde's
    /// BTreeMap order, arrays in order); the type filter picks the first
    /// matching entry, which reproduces `find_json_by_span` exactly.
    json_by_span: JsonSpanIndex<'j>,
    /// Arena node id by span (keep-first: parents precede children in the
    /// arena walk, so a parent that shares a span with a child — an
    /// ExpressionStatement over a bare semicolon-less expression — wins).
    node_by_span: HashMap<(u32, u32), oxc_semantic::NodeId>,
}

/// Build one side's [`SideIndex`] from its semantic and its whole-program
/// ESTree JSON (`ingest::program_estree_json`).
pub fn build_side_index<'j>(semantic: &Semantic<'_>, program_json: &'j Value) -> SideIndex<'j> {
    SideIndex {
        json_by_span: json_span_index(program_json),
        node_by_span: node_span_index(semantic),
    }
}

/// Both sides' [`SideIndex`]: the two JSON indexes (pure) build
/// concurrently beside the two arena sweeps (which read the AST, on this
/// thread).
pub fn build_side_indexes<'j>(
    prior: (&Semantic<'_>, &'j Value),
    fresh: (&Semantic<'_>, &'j Value),
) -> (SideIndex<'j>, SideIndex<'j>) {
    let ((prior_json, fresh_json), (prior_nodes, fresh_nodes)) = crate::par::beside(
        || crate::par::join(|| json_span_index(prior.1), || json_span_index(fresh.1)),
        || (node_span_index(prior.0), node_span_index(fresh.0)),
    );
    (
        SideIndex {
            json_by_span: prior_json,
            node_by_span: prior_nodes,
        },
        SideIndex {
            json_by_span: fresh_json,
            node_by_span: fresh_nodes,
        },
    )
}

fn json_span_index(program_json: &Value) -> JsonSpanIndex<'_> {
    let mut json_by_span = HashMap::new();
    index_json_nodes(program_json, &mut json_by_span);
    json_by_span
}

fn node_span_index(semantic: &Semantic<'_>) -> HashMap<(u32, u32), oxc_semantic::NodeId> {
    let mut node_by_span = HashMap::new();
    for node in semantic.nodes().iter() {
        node_by_span
            .entry((node.span().start, node.span().end))
            .or_insert(node.id());
    }
    node_by_span
}

/// Index every JSON object node by its (start, end) span, in the same
/// deterministic pre-order the old full-DFS lookup walked (object keys in
/// serde's BTreeMap order — a fixed total order, never insertion order —
/// arrays in order). The per-span Vec keeps walk order so a type-filtered
/// lookup reproduces the DFS's "first match" exactly.
fn index_json_nodes<'j>(root: &'j Value, map: &mut HashMap<(u32, u32), Vec<&'j Value>>) {
    match root {
        Value::Object(map_fields) => {
            if let (Some(s), Some(e)) = (
                map_fields.get("start").and_then(Value::as_u64),
                map_fields.get("end").and_then(Value::as_u64),
            ) {
                map.entry((s as u32, e as u32)).or_default().push(root);
            }
            for (_, v) in map_fields.iter() {
                index_json_nodes(v, map);
            }
        }
        Value::Array(items) => {
            for v in items {
                index_json_nodes(v, map);
            }
        }
        _ => {}
    }
}

/// A graph row's own JSON node in the side's program JSON: the first node
/// in pre-order at the row's span whose type the row's kind serializes as
/// (the per-node `crate::graph::entry_subtree_json` output, plus the
/// `range` pairs every walk skips). None for a non-row kind.
pub fn row_json_in<'j>(
    index: &SideIndex<'j>,
    row_span: Span,
    kind: &AstKind<'_>,
) -> Option<&'j Value> {
    let types = crate::graph::entry_json_types(kind);
    index
        .json_by_span
        .get(&(row_span.start, row_span.end))?
        .iter()
        .copied()
        .find(|v| types.contains(&node_type(v)))
}

/// Find a JSON node by its (start, end) span in the side's index —
/// optionally requiring a node type (the
/// ExpressionStatement-over-a-sole-expression collision, when no semicolon
/// follows, is disambiguated by the type). First match in walk order.
fn find_json_by_span_index<'j>(
    side: &AlignSide<'_, 'j>,
    span: Span,
    want_type: Option<&str>,
) -> Option<&'j Value> {
    side.index
        .json_by_span
        .get(&(span.start, span.end))?
        .iter()
        .copied()
        .find(|v| want_type.is_none_or(|w| node_type(v) == w))
}

/// Whether a hint's new binding still plays its prior role (TS
/// `bindingContentAgrees` :446): identical definition modulo names
/// (strongest), or literal-preserving shingle overlap at the same floor
/// the single-vote pin uses. Missing content is a refusal — no snap
/// without positive corroboration.
/// The two bindings' contents for the snap gate ([`resolve_binding_content`]
/// per side; a missing prior symbol has none).
fn binding_contents<'j>(
    prior_side: &AlignSide<'_, 'j>,
    prior_symbol: Option<SymbolId>,
    fresh_side: &AlignSide<'_, 'j>,
    fresh_symbol: SymbolId,
) -> (Option<&'j Value>, Option<&'j Value>) {
    let Some(prior_symbol) = prior_symbol else {
        return (None, None);
    };
    let Some(prior_content) = resolve_binding_content(prior_side, prior_symbol) else {
        return (None, None);
    };
    (
        Some(prior_content),
        resolve_binding_content(fresh_side, fresh_symbol),
    )
}

/// The snap gate's comparison over the two resolved contents (missing
/// content is a refusal).
fn contents_agree(
    prior_content: Option<&Value>,
    prior_tables: &SymbolTables,
    fresh_content: Option<&Value>,
    fresh_tables: &SymbolTables,
) -> bool {
    let (Some(prior_content), Some(fresh_content)) = (prior_content, fresh_content) else {
        return false;
    };
    // The strongest signal: the definitions are IDENTICAL modulo names —
    // the same walk the unit hashes use (blurred literals; TS
    // `hashPathWithMapping` on the content paths).
    if unit_hash(prior_content, prior_tables, &ALIGN_UNIT)
        == unit_hash(fresh_content, fresh_tables, &ALIGN_UNIT)
    {
        return true;
    }
    let prior_shingles = content_shingles(prior_tables, prior_content);
    let fresh_shingles = content_shingles(fresh_tables, fresh_content);
    if prior_shingles.is_empty() || fresh_shingles.is_empty() {
        return false;
    }
    jaccard(&prior_shingles, &fresh_shingles) >= SHINGLE_SIMILARITY_FLOOR
}

/// Slot-blind k-gram shingles over a value's serialized token stream (TS
/// `computeContentShingles`, binding-role.ts :44). Streams shorter than k
/// yield one shingle of the whole stream, so tiny contents (`null`, a
/// single literal) still compare.
pub(crate) fn content_shingles(tables: &SymbolTables, content: &Value) -> BTreeSet<String> {
    content_shingles_capped(tables, content, SHINGLE_CAP)
}

/// [`content_shingles`] with the set's size cap as a parameter (the
/// container pairing reads whole containers: a prefix-capped set would
/// compare only their first few statements).
fn content_shingles_capped(tables: &SymbolTables, content: &Value, cap: usize) -> BTreeSet<String> {
    let form = &ALIGN_CONTENT;
    let mut tokenizer = Tokenizer::new(tables, form);
    tokenizer.serialize_value(content, None, "");
    let tokens: Vec<String> = if form.locals == Locals::SlotsUnnumbered {
        tokenizer
            .parts
            .into_iter()
            .map(blind_slot_ordinal)
            .collect()
    } else {
        tokenizer.parts
    };
    let mut shingles = BTreeSet::new();
    for window in shingle_windows(&tokens, SHINGLE_K) {
        shingles.insert(window.join("\u{0}"));
        if shingles.len() >= cap {
            break;
        }
    }
    shingles
}

/// Binding-slot (`$3`) and label-slot (`L1`) tokens, ordinal-blinded
/// (binding-role.ts `blindSlotOrdinal` :37).
fn blind_slot_ordinal(token: String) -> String {
    if token.len() >= 2 && token.starts_with('$') && token[1..].bytes().all(|b| b.is_ascii_digit())
    {
        return "$".to_string();
    }
    if token.len() >= 2 && token.starts_with('L') && token[1..].bytes().all(|b| b.is_ascii_digit())
    {
        return "L".to_string();
    }
    token
}

// ---------------------------------------------------------------------------
// The content token walk — serializePathTokens(preserveLiterals: true)
// ---------------------------------------------------------------------------
//
// The same walk as `hash::serialize` (structural-hash.ts's), kept as a
// token STREAM (serialize.rs's `parts` string has no token delimiters) in
// babel's field order; the identifier roles, literal classes, block
// unwrap, skip keys and escaping are serialize.rs's own helpers.

struct Tokenizer<'a> {
    parts: Vec<String>,
    /// symbol id → slot (first occurrence wins; the ordinal the token
    /// carries is arbitrary, because `blind_slot_ordinal` erases it —
    /// only the slot IDENTITY per symbol matters).
    slot_by_symbol: HashMap<SymbolId, String>,
    /// (slot, symbol, source name) in FIRST-OCCURRENCE order — the TS
    /// `mapping` Map. Binding slots only (labels and free identifiers
    /// never occupy slots). The order is load-bearing twice: the aligned
    /// pair's `next.mapping` iteration order is the evidence map's
    /// insertion order, so it decides the transfer/hint output order the
    /// frozen probe pins; and equal-hash units on both sides must have
    /// aligned ordinals.
    mapping: Vec<(String, Option<SymbolId>, String)>,
    label_slots: HashMap<String, String>,
    counter: u32,
    /// `preserveLiterals` = the form's `Strings::Exact`: unit hashes and
    /// the snap gate hash BLURRED literals ([`ALIGN_UNIT`]); content
    /// shingles and the switch-case test signature keep them verbatim
    /// ([`ALIGN_CONTENT`], [`ALIGN_EXACT`]).
    keep: bool,
    /// The form's private-name setting, and each private name's slot.
    privates: Privates,
    private_slots: HashMap<String, usize>,
    /// Indices into `parts` of every number/bigint literal token — what
    /// [`UnitWalk::numbers_masked`] masks for the alignment group key.
    number_tokens: Vec<usize>,
    tables: &'a SymbolTables,
    /// Inside an oxc ChainExpression subtree: babel delimits the same nodes
    /// with Optional* types instead of a wrapper, so the walk translates
    /// the chain's links while this is set (see [`chain_link`] for what
    /// counts as a link).
    chain: bool,
}

impl<'a> Tokenizer<'a> {
    fn new(tables: &'a SymbolTables, form: &CanonicalForm) -> Tokenizer<'a> {
        debug_assert!(
            form.walk == Walk::AlignTokens,
            "{} is not a setting of the align walk",
            form.name
        );
        Tokenizer {
            parts: Vec::with_capacity(256),
            slot_by_symbol: HashMap::new(),
            mapping: Vec::with_capacity(16),
            label_slots: HashMap::new(),
            counter: 0,
            keep: form.strings == Strings::Exact,
            privates: form.privates,
            private_slots: HashMap::new(),
            number_tokens: Vec::new(),
            tables,
            chain: false,
        }
    }

    /// A private name's token. Under [`Privates::Slots`] it is a slot
    /// numbered by first occurrence in this walk, keyed by the name alone:
    /// a unit is walked without its class, so a re-lettered member reads
    /// the same on both sides.
    fn private_token(&mut self, name: &str) -> String {
        match self.privates {
            Privates::Slots => {}
            Privates::Blinded => return "P=#".to_string(),
            Privates::Verbatim | Privates::Masked => return format!("P=#{name}"),
        }
        let next = self.private_slots.len();
        let slot = *self.private_slots.entry(name.to_string()).or_insert(next);
        format!("P=#${slot}")
    }

    fn serialize_value(&mut self, value: &Value, parent: Option<&Value>, key: &str) {
        match value {
            Value::Null => self.parts.push("null".to_string()),
            Value::Bool(b) => self
                .parts
                .push(if *b { "true" } else { "false" }.to_string()),
            Value::Number(n) => self.parts.push(n.to_string()),
            Value::String(s) => self.parts.push(json_escape(s)),
            Value::Array(items) => {
                self.parts.push("[".to_string());
                for item in items {
                    self.serialize_value(item, parent, key);
                    self.parts.push(",".to_string());
                }
                self.parts.push("]".to_string());
            }
            Value::Object(_) => self.serialize_node(value, parent, key),
        }
    }

    fn serialize_node(&mut self, node: &Value, parent: Option<&Value>, key: &str) {
        let Some(map) = node.as_object() else {
            self.serialize_value(node, parent, key);
            return;
        };
        let node_type = map
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("<no-type>")
            .to_string();

        if node_type == "Identifier" {
            self.serialize_identifier(map, parent, key);
            return;
        }

        // Private names: member keys, not scope bindings.
        if node_type == "PrivateIdentifier" {
            let name = map.get("name").and_then(Value::as_str).unwrap_or("");
            let token = self.private_token(name);
            self.parts.push(token);
            return;
        }

        if let Some(tokens) = literal_tokens(map, &node_type, self.keep) {
            if let [token] = tokens.as_slice()
                && (token.starts_with("N=") || token.starts_with("B="))
            {
                self.number_tokens.push(self.parts.len());
            }
            self.parts.extend(tokens);
            return;
        }

        // Single-statement blocks at bare-statement positions unwrap.
        if node_type == "BlockStatement"
            && let Some(inner) = unwrappable_block(map, parent, key)
        {
            self.serialize_node(inner, parent, key);
            return;
        }

        // Parens unwrap transparently: babel's parse produces NO
        // ParenthesizedExpression nodes (the pipeline parses without
        // retainParens), so the TS stream never carries the header or the
        // extra nesting level. oxc's ESTree JSON keeps the source's
        // explicit parens (`_ ?? (await fD())`), and carrying them moved
        // k-gram windows across the snap floor in parity testing. The
        // outer parent/key context passes through — the inner node plays
        // the outer node's role.
        if node_type == "ParenthesizedExpression"
            && let Some(inner) = map.get("expression")
        {
            self.serialize_node(inner, parent, key);
            return;
        }

        // oxc omits `directives` when a block has none; babel's parsed
        // Object.keys ALWAYS carries `directives: []` on a BlockStatement
        // (it follows `body` in the parsed order), so every TS block stream
        // closes with that pair. Inject the empty array before the walk.
        if node_type == "BlockStatement" && !map.contains_key("directives") {
            let mut enriched = map.clone();
            enriched.insert("directives".into(), Value::Array(Vec::new()));
            return self.serialize_node(&Value::Object(enriched), parent, key);
        }

        // oxc's ESTree "Property" is NEITHER of babel's two object-member
        // nodes: a plain property is babel's ObjectProperty (whose parsed
        // keys carry NO `kind` — babel's parser leaves it unset) and a
        // method/getter/setter is babel's ObjectMethod, where the function
        // fields (id/generator/async/params/body) sit at the TOP level, not
        // under the FunctionExpression oxc nests in `value`. Carrying oxc's
        // shape emitted the wrong header (`Property{`), an extra
        // `kind: "init"` pair on every plain property and a
        // `value: FunctionExpression{...}` nesting babel never has —
        // shifting k-gram windows and flipping a snap verdict on
        // 2.1.197→198 (TS 29/57 = 0.509 vs Rust 29/60 = 0.483). The
        // method/getter/setter test follows the KIND, not oxc's `method`
        // flag: babel's ObjectMethod carries method:false for getters and
        // setters, and oxc's setter carries method:true.
        if node_type == "Property"
            && let Some(babel) = babel_property_shape(map)
        {
            return self.serialize_node(&babel, parent, key);
        }

        // Optional chains: babel has NO ChainExpression wrapper — it types
        // each link OptionalMemberExpression/OptionalCallExpression and
        // carries a per-link `optional` bool (probe-chain-keys,
        // 2026-09-21). oxc wraps the whole chain in ChainExpression and
        // normalizes the links to plain MemberExpression/CallExpression,
        // which emitted the wrong headers and dropped the per-link
        // scaffolding — shifting k-gram windows across the 0.5 snap floor
        // on the last 2.1.215→216 flip (e|filteredItems,
        // `Snt?.filter(sjc) ?? []`, Rust jaccard exactly 0.5 → snap TRUE
        // where the TS sits below). The wrapper is transparent: the chain
        // context passes through and the links translate (below).
        if node_type == "ChainExpression"
            && let Some(inner) = map.get("expression")
        {
            let outer = self.chain;
            self.chain = true;
            self.serialize_node(inner, parent, key);
            self.chain = outer;
            return;
        }

        // A link ON the chain (its own `optional: true`, or its
        // object/callee spine reaches one — [`chain_link`]) becomes
        // babel's Optional* node; BABEL_CHILD_KEYS already carries babel's
        // parsed orders ([object, computed, property, optional] and
        // [callee, optional, arguments]). Nodes inside the chain's subtree
        // that are NOT links (x9's `a.b` object, a computed property, a
        // call argument) stay plain — chain_link is position-independent,
        // so arguments/properties holding their own genuine chains still
        // translate. A paren-terminated chain (`(a?.b)()`) sits OUTSIDE
        // any ChainExpression here — its callee unwraps to one and the
        // link translates while the enclosing call stays plain (babel x5).
        if self.chain
            && matches!(node_type.as_str(), "MemberExpression" | "CallExpression")
            && chain_link(node)
        {
            let mut translated = map.clone();
            translated.insert(
                "type".into(),
                Value::String(
                    if node_type == "MemberExpression" {
                        "OptionalMemberExpression"
                    } else {
                        "OptionalCallExpression"
                    }
                    .to_string(),
                ),
            );
            return self.serialize_node(&Value::Object(translated), parent, key);
        }

        self.parts.push(format!("{node_type}{{"));
        // Child order is load BEARING, not cosmetic: the slot ordinals are
        // assigned by first occurrence in this walk, and the content
        // shingles are k-grams over the token STREAM — the overlap a
        // changed initializer shares with its prior version depends on
        // WHERE in the stream the change lands, which the key order
        // decides. The TS walks `Object.keys(babelNode)` — babel's field
        // order (callee before arguments); an alphabetical walk reorders
        // the stream and FLIPPED a snap-eligibility verdict in parity
        // testing (14/24 = 0.583 instead of the TS's ~0.36). So the walk
        // follows babel's PARSED field order for every known type
        // ([`BABEL_CHILD_KEYS`] — NOT VISITOR_KEYS, which disagrees
        // wherever the parser slots a non-child scalar between the
        // children); keys oxc carries that babel does not emit (e.g.
        // `optional: false`, already skipped below) follow, alphabetically
        // — the same tail position babel's non-emitted fields land in.
        for k in ordered_child_keys(&node_type, map) {
            if SKIP_KEYS.contains(&k) || k == "innerComments" || k == "shorthand" {
                continue;
            }
            // oxc emits `optional: false` on EVERY call/member expression;
            // babel omits the field entirely for non-optional nodes (pinned
            // by test/parity/wp22-tok-debug.mjs: babel's CallExpression keys
            // are [type, start, end, loc, callee, arguments]). Carrying it
            // inflates both streams' scaffolding and inflated the shared
            // shingle count — an 8/17 TS jaccard read 14/24 here, flipping a
            // snap-eligibility verdict. `optional: true` stays (babel emits
            // it on the Optional* nodes). On a TRANSLATED chain link
            // (OptionalMemberExpression/OptionalCallExpression) babel DOES
            // emit the bool even when false — every babel link in a chain
            // carries its own `optional` — so the skip must not fire there
            // (x4's outer member is optional: false in the TS stream).
            if k == "optional"
                && map[k] == Value::Bool(false)
                && node_type != "OptionalMemberExpression"
                && node_type != "OptionalCallExpression"
            {
                continue;
            }
            // oxc's ArrowFunctionExpression carries the ESTree `expression`
            // flag (bool); THIS babel version leaves the key unset on both
            // bare and block bodies (probe-arrow, 2026-09-21), so the TS
            // stream never carries an `expression:` token for one. Carrying
            // it added ~5 shingles per arrow to the union but not the
            // shared set, holding five 2.1.85→86 module-wrapper hints just
            // above the 0.5 snap floor where the TS sits below. Skip the
            // BOOL only — `expression:` as a child-node key
            // (ExpressionStatement) must stay.
            if k == "expression" && map[k].is_boolean() {
                continue;
            }
            // ONE token, `${k}:` — TS pushes the key and its colon as a
            // single part (`state.parts.push(`${k}:`)`), and the k-gram
            // windows sit on token boundaries: two tokens instead of one
            // shifts every later window and moved a 8/17 jaccard to 10/20,
            // across the 0.5 floor.
            self.parts.push(format!("{k}:"));
            self.serialize_value(&map[k], Some(node), k);
            self.parts.push(";".to_string());
        }
        self.parts.push("}".to_string());
    }

    fn serialize_identifier(
        &mut self,
        node: &serde_json::Map<String, Value>,
        parent: Option<&Value>,
        key: &str,
    ) {
        let name = node.get("name").and_then(Value::as_str).unwrap_or("");
        match identifier_role(parent, key, MemberNodeNames::Babel) {
            "verbatim" => self.parts.push(format!("I={name}")),
            "label" => {
                let size = self.label_slots.len();
                let slot = self
                    .label_slots
                    .entry(name.to_string())
                    .or_insert_with(|| format!("L{size}"));
                self.parts.push(slot.clone());
            }
            _ => {
                let start = node
                    .get("start")
                    .and_then(Value::as_u64)
                    .unwrap_or(u64::MAX) as u32;
                let symbol = self
                    .tables
                    .decl_by_start
                    .get(&start)
                    .or_else(|| self.tables.ref_by_start.get(&start))
                    .copied();
                match symbol {
                    Some(symbol_id) => {
                        let counter = self.counter;
                        let slot = self
                            .slot_by_symbol
                            .entry(symbol_id)
                            .or_insert_with(|| format!("${counter}"))
                            .clone();
                        if slot == format!("${counter}") {
                            self.counter += 1;
                            // First occurrence: the slot is born here, so
                            // this is where the TS `mapping` records
                            // `slot → node.name` — in walk order.
                            self.mapping
                                .push((slot.clone(), Some(symbol_id), name.to_string()));
                        }
                        self.parts.push(slot);
                    }
                    None => {
                        // Free identifier — version-stable content.
                        self.parts.push(format!("I={name}"));
                    }
                }
            }
        }
    }
}

/// Babel's PARSED field order — the order `Object.keys(babelNode)` yields
/// in structural-hash.ts's serializeNode, which is what the TS walk
/// follows. This is NOT @babel/types `VISITOR_KEYS`: the parser assigns
/// non-child scalars between the children (`MemberExpression` parses as
/// object, computed, property; `AssignmentExpression` as operator, left,
/// right; `YieldExpression` as delegate, argument), and for several types
/// the parsed order differs from VISITOR_KEYS outright (`BlockStatement`
/// body before directives, `SwitchCase` consequent before test,
/// `TemplateLiteral` expressions before quasis, `LabeledStatement` body
/// before label, `ExportNamedDeclaration` declaration last). Pinned
/// empirically against @babel/parser (keys-probe, 2026-09-21); entries
/// oxc emits under a different ESTree name (Property, PropertyDefinition,
/// MethodDefinition) carry the matching babel type's parsed order. Keys
/// oxc carries that babel does not emit (`expression` on functions, TS
/// type fields) fall back to alphabetical order — a fixed total order
/// (never oxc's JSON insertion order, which serde_json's BTreeMap has
/// already discarded at parse time).
static BABEL_CHILD_KEYS: &[(&str, &[&str])] = &[
    ("ArrayExpression", &["elements"]),
    ("AssignmentExpression", &["operator", "left", "right"]),
    ("BinaryExpression", &["left", "operator", "right"]),
    ("Directive", &["value"]),
    ("BlockStatement", &["body", "directives"]),
    ("BreakStatement", &["label"]),
    (
        "CallExpression",
        &["callee", "typeParameters", "typeArguments", "arguments"],
    ),
    ("CatchClause", &["param", "body"]),
    (
        "ConditionalExpression",
        &["test", "consequent", "alternate"],
    ),
    ("ContinueStatement", &["label"]),
    ("DoWhileStatement", &["body", "test"]),
    ("ExpressionStatement", &["expression"]),
    ("File", &["program"]),
    ("ForInStatement", &["left", "right", "body"]),
    ("ForStatement", &["init", "test", "update", "body"]),
    (
        "FunctionDeclaration",
        &[
            "id",
            "typeParameters",
            "generator",
            "async",
            "predicate",
            "returnType",
            "params",
            "body",
        ],
    ),
    (
        "FunctionExpression",
        &[
            "id",
            "typeParameters",
            "generator",
            "async",
            "predicate",
            "returnType",
            "params",
            "body",
        ],
    ),
    ("Identifier", &["typeAnnotation", "decorators"]),
    ("IfStatement", &["test", "consequent", "alternate"]),
    ("LabeledStatement", &["body", "label"]),
    ("LogicalExpression", &["left", "operator", "right"]),
    ("MemberExpression", &["object", "computed", "property"]),
    (
        "NewExpression",
        &["callee", "typeParameters", "typeArguments", "arguments"],
    ),
    ("Program", &["body", "directives"]),
    ("ObjectExpression", &["properties"]),
    // Babel's two object-member nodes. oxc's "Property" never reaches this
    // table — `serialize_node` translates it to one of these shapes first
    // (see [`babel_property_shape`]).
    (
        "ObjectMethod",
        &[
            "method",
            "key",
            "computed",
            "kind",
            "id",
            "generator",
            "async",
            "params",
            "body",
        ],
    ),
    // Babel's parsed keys are [type, method, key, computed, shorthand,
    // value]; `shorthand` is skipped by the walk's skip filter, so it is
    // not listed.
    ("ObjectProperty", &["method", "key", "computed", "value"]),
    ("RestElement", &["argument", "typeAnnotation"]),
    ("ReturnStatement", &["argument"]),
    ("SequenceExpression", &["expressions"]),
    ("ParenthesizedExpression", &["expression"]),
    ("SwitchCase", &["consequent", "test"]),
    ("SwitchStatement", &["discriminant", "cases"]),
    ("ThrowStatement", &["argument"]),
    ("TryStatement", &["block", "handler", "finalizer"]),
    ("UnaryExpression", &["operator", "prefix", "argument"]),
    ("UpdateExpression", &["operator", "prefix", "argument"]),
    ("VariableDeclaration", &["declarations"]),
    ("VariableDeclarator", &["id", "init"]),
    ("WhileStatement", &["test", "body"]),
    ("WithStatement", &["object", "body"]),
    ("AssignmentPattern", &["left", "right", "decorators"]),
    ("ArrayPattern", &["elements", "typeAnnotation"]),
    (
        "ArrowFunctionExpression",
        &[
            "id",
            "typeParameters",
            "generator",
            "async",
            "predicate",
            "returnType",
            "params",
            "body",
        ],
    ),
    ("ClassBody", &["body"]),
    (
        "ClassExpression",
        &[
            "decorators",
            "id",
            "typeParameters",
            "superClass",
            "superTypeParameters",
            "mixins",
            "implements",
            "body",
        ],
    ),
    (
        "ClassDeclaration",
        &[
            "decorators",
            "id",
            "typeParameters",
            "superClass",
            "superTypeParameters",
            "mixins",
            "implements",
            "body",
        ],
    ),
    (
        "ExportAllDeclaration",
        &["source", "attributes", "assertions"],
    ),
    ("ExportDefaultDeclaration", &["declaration"]),
    (
        "ExportNamedDeclaration",
        &[
            "specifiers",
            "source",
            "attributes",
            "declaration",
            "assertions",
        ],
    ),
    ("ExportSpecifier", &["local", "exported"]),
    ("ForOfStatement", &["await", "left", "right", "body"]),
    (
        "ImportDeclaration",
        &["specifiers", "source", "attributes", "assertions"],
    ),
    ("ImportDefaultSpecifier", &["local"]),
    ("ImportNamespaceSpecifier", &["local"]),
    ("ImportSpecifier", &["imported", "local"]),
    ("ImportExpression", &["source", "options"]),
    ("MetaProperty", &["meta", "property"]),
    (
        "ClassMethod",
        &[
            "decorators",
            "static",
            "key",
            "computed",
            "kind",
            "id",
            "generator",
            "async",
            "params",
            "returnType",
            "body",
        ],
    ),
    (
        "ObjectPattern",
        &["decorators", "properties", "typeAnnotation"],
    ),
    ("SpreadElement", &["argument"]),
    (
        "TaggedTemplateExpression",
        &["tag", "typeParameters", "quasi"],
    ),
    ("TemplateLiteral", &["expressions", "quasis"]),
    ("YieldExpression", &["delegate", "argument"]),
    ("AwaitExpression", &["argument"]),
    ("ExportNamespaceSpecifier", &["exported"]),
    (
        "OptionalMemberExpression",
        &["object", "computed", "property", "optional"],
    ),
    (
        "OptionalCallExpression",
        &[
            "callee",
            "optional",
            "arguments",
            "typeParameters",
            "typeArguments",
        ],
    ),
    (
        "ClassProperty",
        &[
            "decorators",
            "variance",
            "static",
            "key",
            "computed",
            "typeAnnotation",
            "value",
        ],
    ),
    (
        "ClassAccessorProperty",
        &[
            "decorators",
            "variance",
            "static",
            "key",
            "computed",
            "typeAnnotation",
            "value",
        ],
    ),
    (
        "ClassPrivateProperty",
        &[
            "decorators",
            "variance",
            "static",
            "key",
            "typeAnnotation",
            "value",
        ],
    ),
    (
        "ClassPrivateMethod",
        &[
            "decorators",
            "static",
            "key",
            "kind",
            "id",
            "generator",
            "async",
            "params",
            "returnType",
            "body",
        ],
    ),
    ("PrivateName", &["id"]),
    ("StaticBlock", &["body"]),
    ("ImportAttribute", &["key", "value"]),
    // oxc's names for class members (babel: ClassMethod /
    // ClassPrivateMethod, ClassProperty / ClassPrivateProperty) — the
    // function nests under `value` here, babel carries params/body
    // directly, so the walk descends the function at `value`'s position
    // (after params in babel's order).
    (
        "MethodDefinition",
        &[
            "decorators",
            "static",
            "key",
            "computed",
            "kind",
            "id",
            "generator",
            "async",
            "params",
            "value",
        ],
    ),
    (
        "PropertyDefinition",
        &[
            "decorators",
            "variance",
            "static",
            "key",
            "computed",
            "typeAnnotation",
            "value",
        ],
    ),
];

/// A node's child keys in the walk order: the babel parsed field order it
/// carries ([`BABEL_CHILD_KEYS`]), then any remaining keys alphabetically
/// (oxc extras such as `optional` — babel's non-emitted fields sit in the
/// same tail).
pub(crate) fn ordered_child_keys<'m>(
    node_type: &str,
    map: &'m serde_json::Map<String, Value>,
) -> Vec<&'m str> {
    let mut keys: Vec<&'m str> = Vec::with_capacity(map.len());
    let visitor = BABEL_CHILD_KEYS
        .iter()
        .find(|(t, _)| *t == node_type)
        .map(|(_, ks)| *ks);
    let mut remaining: Vec<&'m str> = map.keys().map(|k| k.as_str()).collect();
    if let Some(ks) = visitor {
        for k in ks {
            if map.contains_key(*k) {
                keys.push(k);
            }
            remaining.retain(|r| r != k);
        }
    }
    keys.extend(remaining);
    keys
}

/// oxc's ESTree "Property" translated into the babel node it represents —
/// [`ObjectMethod`] when the property IS a function (oxc's `method: true`,
/// or a getter/setter whose `kind` is get/set — oxc nests the function
/// under `value`, babel lays its fields flat), [`ObjectProperty`] otherwise
/// (no `kind` — babel's parser leaves the field unset on ObjectProperty).
/// The method flag is derived from the KIND: babel's ObjectMethod carries
/// `method: false` for getters and setters, while oxc's setter carries
/// `method: true`.
/// Is `node` a link ON an optional chain — itself `optional: true`, or its
/// object/callee spine reaches a link that is? babel's Optional* set is
/// exactly these nodes; oxc delimits the same set with a ChainExpression
/// wrapper, and nodes inside that wrapper that fail this test (an object
/// BEFORE the first `?.`, a computed property, a call argument) are plain
/// in babel too. Chain-neutral wrappers pass through: oxc keeps
/// ParenthesizedExpression on a paren-terminated chain and can wrap a
/// nested chain in its own ChainExpression.
pub(crate) fn chain_link(node: &Value) -> bool {
    let Some(map) = node.as_object() else {
        return false;
    };
    match map.get("type").and_then(Value::as_str) {
        Some("ParenthesizedExpression" | "ChainExpression") => {
            map.get("expression").is_some_and(chain_link)
        }
        Some("MemberExpression" | "CallExpression") => {
            if map.get("optional").and_then(Value::as_bool) == Some(true) {
                return true;
            }
            ["object", "callee"]
                .into_iter()
                .any(|k| map.get(k).is_some_and(chain_link))
        }
        _ => false,
    }
}

fn babel_property_shape(map: &serde_json::Map<String, Value>) -> Option<Value> {
    let kind = map.get("kind").and_then(Value::as_str).unwrap_or("init");
    let is_function = map.get("method").and_then(Value::as_bool).unwrap_or(false)
        || matches!(kind, "get" | "set");
    let mut out = serde_json::Map::new();
    if is_function {
        let value = map.get("value")?.as_object()?;
        out.insert("type".into(), Value::String("ObjectMethod".into()));
        out.insert(
            "method".into(),
            Value::Bool(kind == "init" || kind == "method"),
        );
        for key in ["key", "computed"] {
            out.insert(key.into(), map.get(key)?.clone());
        }
        out.insert(
            "kind".into(),
            Value::String(if kind == "init" { "method" } else { kind }.into()),
        );
        for key in ["id", "generator", "async", "params", "body"] {
            out.insert(key.into(), value.get(key).cloned().unwrap_or(Value::Null));
        }
    } else {
        out.insert("type".into(), Value::String("ObjectProperty".into()));
        for key in ["method", "key", "computed", "value"] {
            out.insert(key.into(), map.get(key)?.clone());
        }
    }
    Some(Value::Object(out))
}

/// The literal tokens: the shared [`literal_class`] (the canonical
/// serializer's owner — numbers and bigints exact under every mode since
/// exp093, only the STRING classes follow `keep`) spelled as this walk's
/// token stream: a TemplateElement keeps the TS's TWO parts
/// (`templateElementToken(...)` then `,tail=${node.tail}`) — the k-gram
/// windows sit on that boundary, where the hash walk concatenates — and
/// the boolean / null literals the class leaves out are emitted in
/// BABEL's node shapes (below).
fn literal_tokens(
    map: &serde_json::Map<String, Value>,
    node_type: &str,
    keep: bool,
) -> Option<Vec<String>> {
    if let Some(class) = literal_class(map, node_type, keep) {
        return Some(match class {
            LiteralClass::One(token) => vec![token],
            LiteralClass::Template { element, tail } => vec![element, format!(",tail={tail}")],
        });
    }
    if node_type != "Literal" {
        return None;
    }
    // oxc's ESTree emits "Literal" for booleans and null too. They are NOT
    // literal-classed in the TS either — babel's BooleanLiteral/NullLiteral
    // fall through to the generic walk. But the generic walk must run over
    // BABEL's node, not oxc's "Literal": NullLiteral has no keys at all and
    // BooleanLiteral carries only `value` (no raw), while oxc emits
    // raw+value on every Literal. The generic walk over oxc's shape emitted
    // 4 scaffolding tokens where TS emits 0-3, shifting every k-gram window
    // after the literal (a snap verdict flipped on the real 2.1.118→119
    // pair). So emit the babel shapes directly.
    match map.get("value") {
        Some(Value::Bool(b)) => Some(vec![
            "BooleanLiteral{".to_string(),
            "value:".to_string(),
            if *b { "true" } else { "false" }.to_string(),
            ";".to_string(),
            "}".to_string(),
        ]),
        Some(Value::Null) | None => Some(vec!["NullLiteral{".to_string(), "}".to_string()]),
        _ => None,
    }
}

#[cfg(test)]
mod statement_align_test;

/// What [`unit_forms_for_pin`] returns: (blurred unit hash, numbers-masked
/// group hash, literal-keeping hash, placeholder table).
#[cfg(test)]
pub(crate) type UnitFormsForPin = (
    String,
    String,
    String,
    Vec<(String, Option<SymbolId>, String)>,
);

/// The hash-forms pin (`hash_forms_pin_test`): one unit's align-walk
/// outputs — the blurred unit hash, the numbers-masked group hash, the
/// literal-keeping hash and the placeholder table.
#[cfg(test)]
pub(crate) fn unit_forms_for_pin(value: &Value, tables: &SymbolTables) -> UnitFormsForPin {
    let walk = walk_unit(value, tables, &ALIGN_UNIT);
    (
        sha256_16(walk.stream(&ALIGN_UNIT).as_bytes()),
        sha256_16(walk.stream(&ALIGN_GROUP).as_bytes()),
        unit_hash(value, tables, &ALIGN_EXACT),
        walk.mapping,
    )
}
