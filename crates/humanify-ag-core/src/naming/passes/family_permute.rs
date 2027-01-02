//! The post-render family permutation: the pure bucket assignment, and
//! the step around it (members, buckets, the atomic vacate-then-fill
//! apply).
//!
//! Top-level bindings (the wrapper function's scope, then the program's)
//! bucket by the statement hash of their declaring statement; within a
//! bucket, a fresh member takes the prior name whose MASKED usage contexts
//! (reference lines with the member's own name blanked) it shares most —
//! only when that strictly beats staying on its own name's counterpart,
//! whichever bucket the prior's declaration of that name is in.
//! Greedy by (support desc, fresh index asc, prior index asc) over members
//! in declaration order: deterministic, so the pass is self-hop stable.
//!
//! Of the statement hash,
//! only the partition is read here (bucket equality across the two texts),
//! plus the first 8 hex digits in the swap temporaries' names, which never
//! ship and cannot collide with a program name.

use std::collections::{HashMap, HashSet};

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_semantic::Semantic;
use oxc_span::{GetSpan, Span};
use serde_json::Value;

use crate::babel_view::DiffLines;
use crate::babel_view::{is_babel_statement, statement_parent};
use crate::hash::statement_hash::statement_hash;
use crate::ingest::{Ingest, program_estree_json};
use crate::naming::waves::render::render_program;
use crate::rename::eligibility::Eligibility;
use crate::rename::floor::{is_decorated_descriptive, is_minifier_token};
use crate::rename::name_profile::NameProfile;
use crate::rename::prior_names::InitNameHold;
use crate::rename::validated::scopes::{BScopeId, BindingId};
use crate::rename::validated::{RenameRequest, RenameState, TrailSpec};
use crate::toolchain::BundleLayout;
use crate::trail::{Anchor, StrategyTrail};

/// A bucket member (`BucketMember`): its name and masked usage contexts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BucketMember {
    pub name: String,
    pub contexts: Vec<String>,
}

/// A planned move (`ContextAssignment`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextAssignment {
    pub from_name: String,
    pub to_name: String,
    pub support: usize,
}

/// `isRestorableTarget`: a real descriptive word, never a mint.
fn is_restorable_target(profile: NameProfile, name: &str) -> bool {
    if name.encode_utf16().count() <= 2 || name.starts_with("__") {
        return false;
    }
    if is_minifier_token(profile, name) && !is_decorated_descriptive(profile, name) {
        return false;
    }
    let b = name.as_bytes();
    b.windows(3).any(|w| w.iter().all(u8::is_ascii_lowercase))
        || b.windows(2)
            .any(|w| w[0].is_ascii_uppercase() && w[1].is_ascii_lowercase())
}

/// `assignBucket`. `counterpart(name)` is the prior member of that name
/// in any bucket: a build can declare the same variable alone or beside
/// others, which is another bucket. `may_take(fresh name, prior name)`
/// says whether the fresh member may carry that prior name at all.
pub fn assign_bucket<'p>(
    fresh: &[BucketMember],
    prior: &[BucketMember],
    counterpart: &dyn Fn(&str) -> Option<&'p BucketMember>,
    is_eligible: &dyn Fn(&str) -> bool,
    may_take: &dyn Fn(&str, &str) -> bool,
    profile: NameProfile,
) -> Vec<ContextAssignment> {
    let fresh_ctx: Vec<HashSet<&str>> = fresh
        .iter()
        .map(|m| m.contexts.iter().map(String::as_str).collect())
        .collect();
    let prior_ctx: Vec<HashSet<&str>> = prior
        .iter()
        .map(|m| m.contexts.iter().map(String::as_str).collect())
        .collect();
    let support = |fi: usize, pi: usize| {
        fresh_ctx[fi]
            .iter()
            .filter(|c| prior_ctx[pi].contains(*c))
            .count()
    };
    let mut candidates: Vec<(usize, usize, usize)> = Vec::new();
    for (fi, f) in fresh.iter().enumerate() {
        if !is_eligible(&f.name) {
            continue;
        }
        let bar = counterpart(&f.name).map_or(0, |own| {
            let own: HashSet<&str> = own.contexts.iter().map(String::as_str).collect();
            fresh_ctx[fi].intersection(&own).count()
        });
        for (pi, p) in prior.iter().enumerate() {
            if !is_restorable_target(profile, &p.name) || !may_take(&f.name, &p.name) {
                continue;
            }
            let w = support(fi, pi);
            if w >= 1 && w > bar {
                candidates.push((fi, pi, w));
            }
        }
    }
    candidates.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1)));
    let mut used_fresh = HashSet::new();
    let mut used_prior = HashSet::new();
    let mut out = Vec::new();
    for (fi, pi, w) in candidates {
        if used_fresh.contains(&fi) || used_prior.contains(&pi) {
            continue;
        }
        used_fresh.insert(fi);
        used_prior.insert(pi);
        if fresh[fi].name != prior[pi].name {
            out.push(ContextAssignment {
                from_name: fresh[fi].name.clone(),
                to_name: prior[pi].name.clone(),
                support: w,
            });
        }
    }
    out
}

/// One top-level binding as a member (`MemberInfo`).
#[derive(Clone, Debug)]
struct MemberInfo {
    member: BucketMember,
    hash: String,
    decl_start: u32,
    binding: BindingId,
}

/// `maskName`: every whole-word occurrence of `name` blanked to `\x00`.
fn mask_name(line: &str, name: &str) -> String {
    let b = line.as_bytes();
    let start = |c: u8| c.is_ascii_alphabetic() || c == b'_' || c == b'$';
    let cont = |c: u8| start(c) || c.is_ascii_digit();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    let mut last = 0;
    while i < b.len() {
        if start(b[i]) {
            let s = i;
            i += 1;
            while i < b.len() && cont(b[i]) {
                i += 1;
            }
            if &line[s..i] == name {
                out.push_str(&line[last..s]);
                out.push('\0');
                last = i;
            }
        } else {
            i += 1;
        }
    }
    out.push_str(&line[last..]);
    out
}

/// The statement node types the ESTree index accepts.
fn is_statement_type(ty: &str) -> bool {
    ty.ends_with("Statement") || ty.ends_with("Declaration")
}

/// Statement JSON by span (the outermost statement node with that span).
fn statement_json_index<'v>(
    root: &'v Value,
    wanted: &HashSet<(u64, u64)>,
) -> HashMap<(u64, u64), &'v Value> {
    let mut out = HashMap::new();
    let mut stack: Vec<&Value> = vec![root];
    while let Some(v) = stack.pop() {
        match v {
            Value::Object(map) => {
                if let (Some(ty), Some(s), Some(e)) = (
                    map.get("type").and_then(Value::as_str),
                    map.get("start").and_then(Value::as_u64),
                    map.get("end").and_then(Value::as_u64),
                ) && is_statement_type(ty)
                    && wanted.contains(&(s, e))
                {
                    out.entry((s, e)).or_insert(v);
                }
                for c in map.values() {
                    if c.is_object() || c.is_array() {
                        stack.push(c);
                    }
                }
            }
            Value::Array(items) => stack.extend(items.iter()),
            _ => {}
        }
    }
    out
}

/// The wrapper function's Babel scope when its body is a block — the
/// wrapper the run's bundle `layout` finds.
pub(crate) fn wrapper_scope(
    semantic: &Semantic<'_>,
    state: &RenameState,
    layout: BundleLayout,
) -> Option<BScopeId> {
    let program = semantic.nodes().program();
    let wrapper = layout.find_wrapper(program, semantic)?;
    let view = state.view();
    let node = semantic.nodes().iter().find(|n| {
        n.kind().span() == wrapper.span
            && matches!(
                n.kind(),
                AstKind::Function(_) | AstKind::ArrowFunctionExpression(_)
            )
    })?;
    if let AstKind::ArrowFunctionExpression(a) = node.kind()
        && !matches!(a.body, oxc_ast::ast::ArrowFunctionBody::FunctionBody(_))
    {
        return None;
    }
    (0..view.scopes.len())
        .map(|i| BScopeId(i as u32))
        .find(|&s| view.scope(s).node == node.id())
}

/// Why the family permute did not run (the caller ships its input).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PermuteError {
    /// The prior text does not parse: the parser's first diagnostic.
    #[error("prior text does not parse: {0}")]
    PriorParse(String),
    /// The text does not parse: the parser's first diagnostic.
    #[error("text does not parse: {0}")]
    Parse(String),
    /// A member's declaring statement is not in the ESTree JSON.
    #[error("declaring statement {start}..{end} is absent from the estree json")]
    Absent { start: u64, end: u64 },
}

/// `collectMembers`: the wrapper scope's bindings, then the program's, each
/// once, with their declaring statement's hash and masked contexts.
fn collect_members(
    semantic: &Semantic<'_>,
    state: &RenameState,
    layout: BundleLayout,
) -> Result<Vec<MemberInfo>, PermuteError> {
    let text = semantic.source_text();
    let lines: Vec<&str> = text.split('\n').collect();
    let diff_lines = DiffLines::new(text);
    let view = state.view();
    let nodes = semantic.nodes();
    let mut scopes = Vec::new();
    if let Some(w) = wrapper_scope(semantic, state, layout) {
        scopes.push(w);
    }
    scopes.push(view.program_scope());
    let mut seen = HashSet::new();
    let mut raw: Vec<(String, BindingId, Span)> = Vec::new();
    for scope in scopes {
        for (name, binding) in state.bindings_in(scope) {
            if !seen.insert(binding) {
                continue;
            }
            let path = view.binding(binding).path_node;
            let stmt = if is_babel_statement(nodes.kind(path)) {
                Some(path)
            } else {
                statement_parent(nodes, path)
            };
            let Some(stmt) = stmt else { continue };
            raw.push((name, binding, nodes.get_node(stmt).span()));
        }
    }
    let wanted: HashSet<(u64, u64)> = raw
        .iter()
        .map(|(_, _, s)| (u64::from(s.start), u64::from(s.end)))
        .collect();
    let program_json = program_estree_json(semantic.nodes().program());
    let index = statement_json_index(&program_json, &wanted);
    let mut spans: Vec<(u64, u64)> = wanted.into_iter().collect();
    spans.sort_unstable();
    if let Some(missing) = spans.iter().find(|k| !index.contains_key(*k)) {
        return Err(PermuteError::Absent {
            start: missing.0,
            end: missing.1,
        });
    }
    let hashes = crate::par::map_ordered(&spans, |k| statement_hash(index[k]));
    let hash_of: HashMap<(u64, u64), String> = spans.into_iter().zip(hashes).collect();
    Ok(raw
        .into_iter()
        .map(|(name, binding, stmt)| {
            let contexts = view
                .binding(binding)
                .refs
                .iter()
                .filter_map(|r| {
                    let ln = diff_lines.line(r.span.start);
                    lines.get(ln - 1).map(|l| mask_name(l, &name))
                })
                .collect();
            MemberInfo {
                hash: hash_of[&(u64::from(stmt.start), u64::from(stmt.end))].clone(),
                decl_start: stmt.start,
                binding,
                member: BucketMember { name, contexts },
            }
        })
        .collect())
}

/// `byHash`: members grouped by hash, in first-appearance order.
fn by_hash(members: Vec<MemberInfo>) -> Vec<(String, Vec<MemberInfo>)> {
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<(String, Vec<MemberInfo>)> = Vec::new();
    for m in members {
        let i = *index.entry(m.hash.clone()).or_insert_with(|| {
            out.push((m.hash.clone(), Vec::new()));
            out.len() - 1
        });
        out[i].1.push(m);
    }
    out
}

/// `byDeclOrder` (a stable sort by declaration start).
fn by_decl_order(members: &[MemberInfo]) -> Vec<BucketMember> {
    let mut sorted: Vec<&MemberInfo> = members.iter().collect();
    sorted.sort_by_key(|m| m.decl_start);
    sorted.into_iter().map(|m| m.member.clone()).collect()
}

/// One applied (or planned) move with its evidence (`AppliedMove`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedMove {
    pub from: String,
    pub to: String,
    pub support: usize,
    /// The bucket's hash (Rust bytes — a partition label only).
    pub bucket: String,
}

#[derive(Clone)]
struct PlannedMove {
    binding: BindingId,
    mv: AppliedMove,
}

fn plan_bucket_moves(
    fresh: &[(String, Vec<MemberInfo>)],
    prior: &HashMap<String, Vec<MemberInfo>>,
    eligible: &Eligibility,
    profile: NameProfile,
    inits: &InitNameHold,
) -> (Vec<PlannedMove>, usize) {
    let mut to_apply = Vec::new();
    let mut buckets = 0;
    let mut by_prior_name: HashMap<&str, &MemberInfo> = HashMap::new();
    for m in prior.values().flatten() {
        // Of two scopes' bindings with one name, the later declaration.
        by_prior_name
            .entry(m.member.name.as_str())
            .and_modify(|held| {
                if m.decl_start > held.decl_start {
                    *held = m;
                }
            })
            .or_insert(m);
    }
    let counterpart = |n: &str| by_prior_name.get(n).map(|m| &m.member);
    let is_eligible = |n: &str| eligible.is_eligible(n);
    // A lazy-init wrapper takes a prior init name only when its module
    // vouches for it: two empty setup bodies are one bucket, and every
    // call of an init is the same masked line.
    let may_take = |fresh: &str, prior: &str| {
        (inits.by_name.get(fresh)).is_none_or(|&module| !inits.refuses(module, prior))
    };
    for (hash, fresh_members) in fresh {
        let Some(prior_members) = prior.get(hash) else {
            continue;
        };
        if prior_members.len() < 2 {
            continue;
        }
        let moves = assign_bucket(
            &by_decl_order(fresh_members),
            &by_decl_order(prior_members),
            &counterpart,
            &is_eligible,
            &may_take,
            profile,
        );
        if moves.is_empty() {
            continue;
        }
        buckets += 1;
        // `new Map(freshMembers.map(m => [m.name, m.binding]))` — last wins.
        let mut by_name: HashMap<&str, BindingId> = HashMap::new();
        for m in fresh_members {
            by_name.insert(m.member.name.as_str(), m.binding);
        }
        for mv in moves {
            if let Some(&binding) = by_name.get(mv.from_name.as_str()) {
                to_apply.push(PlannedMove {
                    binding,
                    mv: AppliedMove {
                        from: mv.from_name,
                        to: mv.to_name,
                        support: mv.support,
                        bucket: hash.clone(),
                    },
                });
            }
        }
    }
    (to_apply, buckets)
}

/// `landableMoves`: drop moves whose target is held by a binding that is
/// not itself moving away, to a fixpoint. A held binding does not move.
fn landable_moves(state: &RenameState, plan: &[PlannedMove]) -> Vec<PlannedMove> {
    let mut live: Vec<PlannedMove> = (plan.iter())
        .filter(|m| !state.is_library_held(m.binding))
        .cloned()
        .collect();
    loop {
        let moving: HashSet<BindingId> = live.iter().map(|m| m.binding).collect();
        let next: Vec<PlannedMove> = live
            .iter()
            .filter(|m| {
                let scope = state.scope_of_binding(m.binding);
                state
                    .get_binding(scope, &m.mv.to)
                    .is_none_or(|holder| moving.contains(&holder))
            })
            .cloned()
            .collect();
        if next.len() == live.len() {
            return live;
        }
        live = next;
    }
}

fn rename(state: &mut RenameState, binding: BindingId, from: &str, to: &str) -> bool {
    state
        .attempt_validated_rename(
            RenameRequest {
                scope: state.scope_of_binding(binding),
                old_name: from,
                new_name: to,
                expected: None,
            },
            TrailSpec::Untrailed {
                why: "family-permute",
            },
        )
        .applied
}

/// `applyBucketPlan`: vacate every source to a unique temporary, then fill
/// each target; a failing fill reverts the whole bucket.
fn apply_bucket_plan(state: &mut RenameState, plan: &[PlannedMove]) -> Vec<AppliedMove> {
    let mut staged: Vec<(PlannedMove, String)> = Vec::new();
    for (i, m) in landable_moves(state, plan).into_iter().enumerate() {
        let prefix: String = m.mv.bucket.chars().take(8).collect();
        let temp = format!("__familyPermuteSwap{i}${prefix}");
        if rename(state, m.binding, &m.mv.from, &temp) {
            staged.push((m, temp));
        }
    }
    let mut filled: Vec<usize> = Vec::new();
    for (k, (m, temp)) in staged.iter().enumerate() {
        if rename(state, m.binding, temp, &m.mv.to) {
            filled.push(k);
        } else {
            for &f in &filled {
                let (fm, ft) = &staged[f];
                rename(state, fm.binding, &fm.mv.to, ft);
            }
            for (sm, st) in &staged {
                rename(state, sm.binding, st, &sm.mv.from);
            }
            return Vec::new();
        }
    }
    filled.into_iter().map(|k| staged[k].0.mv.clone()).collect()
}

/// `applyPlan`: buckets in plan order, each independently.
fn apply_plan(state: &mut RenameState, plan: &[PlannedMove]) -> Vec<AppliedMove> {
    let mut order: Vec<String> = Vec::new();
    let mut by_bucket: HashMap<String, Vec<PlannedMove>> = HashMap::new();
    for m in plan {
        by_bucket
            .entry(m.mv.bucket.clone())
            .or_insert_with(|| {
                order.push(m.mv.bucket.clone());
                Vec::new()
            })
            .push(m.clone());
    }
    let mut applied = Vec::new();
    for bucket in order {
        applied.extend(apply_bucket_plan(state, &by_bucket[&bucket]));
    }
    applied
}

/// `FamilyPermuteOutcome`.
#[derive(Clone, Debug, Default)]
pub struct FamilyPermuteOutcome {
    pub applied: usize,
    pub buckets: usize,
    pub skipped: usize,
    pub moves: Vec<AppliedMove>,
    /// The re-rendered text — set only when a move applied.
    pub code: Option<String>,
    /// The validated-rename claims the moves recorded.
    pub claims: crate::rename::validated::RenameClaimStats,
}

/// The prior side's members by hash (plain data; the prior parse is
/// dropped before the fresh side is built).
/// The prior text's members by structural hash — depends on the prior
/// alone, so it is built beside the naming era
/// ([`PriorMembers::of`]) instead of after it.
pub struct PriorMembers(Result<HashMap<String, Vec<MemberInfo>>, PermuteError>);

impl PriorMembers {
    pub fn of(prior_text: &str, profile: NameProfile, layout: BundleLayout) -> PriorMembers {
        PriorMembers(prior_by_hash(prior_text, profile, layout))
    }
}

fn prior_by_hash(
    prior_text: &str,
    profile: NameProfile,
    layout: BundleLayout,
) -> Result<HashMap<String, Vec<MemberInfo>>, PermuteError> {
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, prior_text);
    if !ingest.errors.is_empty() {
        return Err(PermuteError::PriorParse(ingest.errors[0].clone()));
    }
    let semantic = ingest.semantic();
    let state =
        RenameState::with_trail(semantic, Anchor::Shipped, StrategyTrail::default(), profile);
    Ok(by_hash(collect_members(semantic, &state, layout)?)
        .into_iter()
        .collect())
}

/// The family permute over `code` against the prior. Err when either
/// text does not parse (the caller ships its input).
pub fn run_family_permute(
    code: &str,
    prior_text: &str,
    eligible: &Eligibility,
    profile: NameProfile,
    layout: BundleLayout,
    inits: &InitNameHold,
) -> Result<FamilyPermuteOutcome, PermuteError> {
    let ph = crate::profiling::phase("permute:prior-by-hash");
    let prior = PriorMembers::of(prior_text, profile, layout);
    drop(ph);
    run_family_permute_with(code, prior, eligible, profile, layout, inits)
}

/// [`run_family_permute`] over a prior index built beforehand (the same
/// value: [`PriorMembers::of`] the same prior text). `inits` holds the
/// lazy-init wrappers by the names `code` gives them.
pub fn run_family_permute_with(
    code: &str,
    prior: PriorMembers,
    eligible: &Eligibility,
    profile: NameProfile,
    layout: BundleLayout,
    inits: &InitNameHold,
) -> Result<FamilyPermuteOutcome, PermuteError> {
    let prior = prior.0?;
    let ph = crate::profiling::phase("permute:fresh-members");
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, code);
    if !ingest.errors.is_empty() {
        return Err(PermuteError::Parse(ingest.errors[0].clone()));
    }
    let semantic = ingest.semantic();
    let mut state =
        RenameState::with_trail(semantic, Anchor::Shipped, StrategyTrail::default(), profile);
    crate::naming::published_names::hold_published(semantic, &mut state);
    let fresh = by_hash(collect_members(semantic, &state, layout)?);
    drop(ph);
    let ph = crate::profiling::phase("permute:plan+apply");
    let (to_apply, buckets) = plan_bucket_moves(&fresh, &prior, eligible, profile, inits);
    if to_apply.is_empty() {
        return Ok(FamilyPermuteOutcome {
            buckets,
            ..FamilyPermuteOutcome::default()
        });
    }
    let moves = apply_plan(&mut state, &to_apply);
    if moves.is_empty() {
        return Ok(FamilyPermuteOutcome {
            buckets,
            skipped: to_apply.len(),
            ..FamilyPermuteOutcome::default()
        });
    }
    drop(ph);
    let _ph = crate::profiling::phase("permute:render");
    Ok(FamilyPermuteOutcome {
        applied: moves.len(),
        buckets,
        skipped: to_apply.len() - moves.len(),
        code: Some(render_program(semantic, &state)),
        claims: state.claim_stats(),
        moves,
    })
}

#[cfg(test)]
mod family_permute_test;
