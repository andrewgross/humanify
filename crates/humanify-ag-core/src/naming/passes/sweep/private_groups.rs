//! The sweep's groups for class-private members. A member is used all
//! over its class, so no one code window frames it: each member is shown
//! by its declaration, the statements that assign it and the statements
//! that use it, and a class's members are asked together.

use std::collections::HashSet;
use std::sync::Arc;

use humanify_ag_model::llm::StrMap;
use oxc_ast::AstKind;
use oxc_semantic::{AstNodes, NodeId, Semantic};
use oxc_span::{GetSpan, Span};

use super::{SweepGroup, VisibleNames};
use crate::naming::passes::census::{MintedBinding, MintedFamily};
use crate::naming::prompts::{ArrayRecord, AskSubject, ModuleLevelInput, module_shown_text};
use crate::naming::waves::generate::TextView;
use crate::naming::waves::graph_ext::{
    MAX_CONTEXT_SNIPPETS, is_babel_statement, statement_snippet,
};
use crate::naming::waves::prompt_text::{Cap, Snippet};
use crate::naming::waves::render::Occurrences;
use crate::rename::floor::is_minifier_token;
use crate::rename::validated::RenameState;
use crate::rename::validated::scopes::{BScopeId, BindingId};

/// Members one request asks about.
const MEMBERS_PER_ASK: usize = 10;

/// Whether the private member is still unnamed: its name is minted.
pub(super) fn is_unnamed(state: &RenameState, binding: BindingId) -> bool {
    is_minifier_token(state.name_profile(), &state.name_of(binding)[1..])
}

/// The sweep's private-member targets: every member still unnamed that
/// is not library-held, classes in scope order, members as declared.
pub(super) fn member_targets(state: &RenameState) -> Vec<MintedBinding> {
    let view = state.view();
    view.private_maps
        .iter()
        .flatten()
        .map(|&(_, binding)| binding)
        .filter(|&b| is_unnamed(state, b) && !state.is_library_held(b))
        .map(|binding| MintedBinding {
            name: state.name_of(binding).to_string(),
            family: MintedFamily::VarOther,
            derived_from: None,
            ref_count: view.binding(binding).refs.len(),
            binding,
        })
        .collect()
}

/// One group per class (split every [`MEMBERS_PER_ASK`] members), classes
/// in the order their first target arrives.
pub(super) fn build_private_groups(
    semantic: &Semantic<'_>,
    state: &RenameState,
    view: &TextView<'_>,
    occ: &Occurrences,
    targets: Vec<MintedBinding>,
) -> Vec<SweepGroup> {
    let mut classes: Vec<(BScopeId, Vec<MintedBinding>)> = Vec::new();
    for t in targets {
        let scope = state.scope_of_binding(t.binding);
        match classes.iter_mut().find(|(s, _)| *s == scope) {
            Some((_, members)) => members.push(t),
            None => classes.push((scope, vec![t])),
        }
    }
    let mut groups = Vec::new();
    for (scope, members) in classes {
        let used_names = names_in_use(state, scope);
        for batch in members.chunks(MEMBERS_PER_ASK) {
            let profile = profile_of(semantic, state, view, occ, batch);
            let code: Vec<String> = profile
                .identifiers
                .iter()
                .map(|id| module_shown_text(&profile, id))
                .collect();
            groups.push(SweepGroup {
                code: code.join("\n"),
                targets: batch.to_vec(),
                used_names: used_names.clone(),
                profile: Some(profile),
            });
        }
    }
    groups
}

/// The private names a member of the class at `scope` may not take: the
/// named members of the class and of every class around it.
fn names_in_use(state: &RenameState, scope: BScopeId) -> VisibleNames {
    let profile = state.name_profile();
    let mut chain = Vec::new();
    let mut cur = Some(scope);
    while let Some(s) = cur {
        let names: Vec<String> = state
            .private_members_in(s)
            .into_iter()
            .map(|(name, _)| name)
            .filter(|name| !is_minifier_token(profile, &name[1..]))
            .collect();
        if !names.is_empty() {
            chain.push(Arc::from(names));
        }
        cur = state.view().scope(s).parent;
    }
    VisibleNames(chain)
}

/// What the ask shows for each member of `batch`.
fn profile_of(
    semantic: &Semantic<'_>,
    state: &RenameState,
    view: &TextView<'_>,
    occ: &Occurrences,
    batch: &[MintedBinding],
) -> ModuleLevelInput {
    let nodes = semantic.nodes();
    let render = |snippets: &[Snippet]| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in snippets {
            let code = s.render_in(view, occ, state, &[]);
            if !code.is_empty() && !out.contains(&code) {
                out.push(code);
            }
        }
        out
    };
    let mut input = ModuleLevelInput {
        subject: AskSubject::PrivateMembers,
        ..ModuleLevelInput::default()
    };
    let (mut declarations, mut assignments, mut usages) = (Vec::new(), Vec::new(), Vec::new());
    for t in batch {
        let sites = member_sites(nodes, state, t.binding);
        let declared = render(std::slice::from_ref(&sites.declaration));
        declarations.push((t.name.clone(), declared.concat()));
        assignments.push((t.name.clone(), render(&sites.assignments)));
        usages.push((t.name.clone(), render(&sites.usages)));
        input.identifiers.push(t.name.clone());
    }
    input.declarations = StrMap(declarations);
    input.assignment_context = ArrayRecord(assignments);
    input.usage_examples = ArrayRecord(usages);
    input
}

/// Where one member is declared, assigned and used.
struct MemberSites {
    declaration: Snippet,
    assignments: Vec<Snippet>,
    usages: Vec<Snippet>,
}

/// A member's declaration, then the statements around its occurrences in
/// source order: writes as assignments, the rest as usages, one snippet
/// per statement, [`MAX_CONTEXT_SNIPPETS`] in all.
fn member_sites(nodes: &AstNodes<'_>, state: &RenameState, binding: BindingId) -> MemberSites {
    let b = state.view().binding(binding);
    let mention = |span: Span| Some((span.start, span.size()));
    let mut sites = MemberSites {
        declaration: Snippet {
            span: nodes.get_node(nodes.parent_id(b.path_node)).span(),
            layout: Vec::new(),
            semicolon: false,
            mention: mention(b.id_span),
            cap: Cap::Declaration,
        },
        assignments: Vec::new(),
        usages: Vec::new(),
    };
    let mut refs: Vec<(Span, NodeId)> = b.refs.iter().map(|r| (r.span, r.node)).collect();
    refs.sort_by_key(|(span, _)| span.start);
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut reads = Vec::new();
    for (span, node) in refs {
        let unit = enclosing_unit(nodes, node);
        let snippet = statement_snippet(nodes, unit, mention(span), Cap::Snippet);
        if !seen.insert((snippet.span.start, snippet.span.end)) {
            continue;
        }
        if is_written(nodes, node) {
            sites.assignments.push(snippet);
        } else {
            reads.push(snippet);
        }
    }
    sites.assignments.truncate(MAX_CONTEXT_SNIPPETS);
    reads.truncate(MAX_CONTEXT_SNIPPETS - sites.assignments.len());
    sites.usages = reads;
    sites
}

/// The statement around a `#name` occurrence, or the class element when
/// it sits in none (a field initializer, an accessor's own key).
fn enclosing_unit(nodes: &AstNodes<'_>, private: NodeId) -> NodeId {
    nodes
        .ancestor_ids(private)
        .find(|&a| {
            is_babel_statement(nodes, a)
                || matches!(
                    nodes.kind(a),
                    AstKind::PropertyDefinition(_)
                        | AstKind::MethodDefinition(_)
                        | AstKind::AccessorProperty(_)
                        | AstKind::StaticBlock(_)
                )
        })
        .unwrap_or(private)
}

/// Whether the occurrence is the target of an assignment (`this.#a = …`).
fn is_written(nodes: &AstNodes<'_>, private: NodeId) -> bool {
    let field = nodes.parent_id(private);
    matches!(nodes.kind(field), AstKind::PrivateFieldExpression(_))
        && matches!(
            nodes.kind(nodes.parent_id(field)),
            AstKind::AssignmentExpression(a) if a.left.span() == nodes.get_node(field).span()
        )
}
