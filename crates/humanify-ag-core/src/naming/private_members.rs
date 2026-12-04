//! Class-private member names: every minted `#name` gets a real name.
//!
//! A minifier re-letters private members on every build (`#a` in one
//! release is `#w` in the next). A private member is a binding of its
//! class's scope in the rename state (`BindingKind::Private`, named
//! `#name`); no wave asks about it: this pass decides its name.
//!
//! In order: the name its uses had in the previous version; a word the
//! class itself implies; the model's answer; a number. The implied word
//! is a pure function of what the class says about the member in
//! spellings a minifier keeps — property keys, public member names,
//! global constructors — so it is the same in every release with no
//! prior needed. In order, the first source that applies:
//!
//! 1. a public accessor that only returns it or only writes it
//!    (`get size() { return this.#a }` → `#size`);
//!    then a public method with no parameter that only returns it
//!    (`size() { return this.#a }` → `#size`);
//! 2. an object key whose value reads it (`{ keyMap: c.#a }` → `#keyMap`);
//! 3. an assignment from a property read (`this.#a = o.timeout ?? 5` →
//!    `#timeout`);
//! 4. a GLOBAL constructor it is built from (`#a = new Map()` → `#map`);
//!    a local class's name is the model's answer and can change, so it
//!    is not a source;
//!
//! A member none of these names is handed to the caller's ask (the
//! sweep's member groups, `naming::passes::sweep`), which shows the model
//! its declaration, assignments and uses. A member the model does not
//! name gets its kind and ordinal among the class's private members of
//! that kind, in declaration order (`#field2`, `#method1`,
//! `#accessor1`).
//!
//! With a previous version, a member first takes the name its uses had
//! there: the uses inside functions matched exactly and inside the
//! unchanged lines of edited functions, when they all had one name and
//! no other unnamed member of the class had it. A model-named or
//! numbered member therefore keeps its name in the next version.
//!
//! Within each source the first occurrence in source order wins. A
//! derived word that is not a legal rename target
//! (`rename::validated::target::is_valid_rename_target`), is
//! `constructor` (an early error as a private name) or is itself minted
//! falls through to the next source; a word already taken in the class
//! gets a numeric suffix (`#map2`).
//!
//! Only a member whose current name is minted (`rename::floor::
//! is_minifier_token` under the run's profile) is renamed: the author's
//! names, a library's restored names and a statement twin's carried
//! spelling are kept, and every kept name is taken. A private name is
//! invisible outside its class, so the only collisions are within the
//! class and with the classes nested in it: an inner class never takes a
//! name an enclosing class ends with (it would capture the outer
//! member's uses inside it), and an outer class never takes a name an
//! inner class keeps.
//!
//! The statement twins' carried spellings count as the member's name
//! here. Every decided name is applied through the validated rename, so
//! the render prints it like any other binding's.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use oxc_ast::AstKind;
use oxc_ast::ast::{ClassElement, Expression, MethodDefinitionKind, PropertyKey};
use oxc_semantic::{NodeId, Semantic};
use oxc_span::{GetSpan, Span};

use crate::naming::waves::render::private_rename_edits;
use crate::rename::floor::is_minifier_token;
use crate::rename::name_profile::NameProfile;
use crate::rename::validated::scopes::{BindingId, BindingKind};
use crate::rename::validated::target::is_valid_rename_target;
use crate::rename::validated::{RenameRequest, RenameState, TrailSpec};
use crate::trail::Tier;
use crate::twins::gates::PrivateRenameSet;

#[cfg(test)]
mod private_members_test;

/// What the pass did, per private member (a getter/setter pair is one
/// member).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PrivateNameCounts {
    /// Private members declared by any class.
    pub members: usize,
    /// Kept: the current name is not minted.
    pub kept: usize,
    /// Renamed from a derivation source (accessor, key, read, constructor).
    pub derived: usize,
    /// Renamed by kind and ordinal.
    pub numbered: usize,
    /// Renamed to the model's answer.
    pub asked: usize,
    /// Renamed to the name the previous version had.
    pub carried: usize,
    /// Decided names the validated rename refused.
    pub refused: usize,
}

/// The name one use of a private member had in the previous version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorSpelling {
    /// The `#name` node in this version's text.
    pub span: Span,
    /// The previous name, without the `#`.
    pub name: String,
}

/// A member's kind, which names its ordinal fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Field,
    Method,
    Accessor,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Field => "field",
            Kind::Method => "method",
            Kind::Accessor => "accessor",
        }
    }
}

/// A name source, strongest first (the module doc's order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    Accessor,
    Getter,
    ObjectKey,
    ReadKey,
    Constructs,
}

/// One private member of one class.
struct Member {
    /// The current name (after the twins' rewrites).
    name: String,
    /// Where its first declaration's `#name` starts.
    declared_at: u32,
    kind: Kind,
    /// 1-based ordinal among the class's members of this kind.
    ordinal: usize,
    /// Candidate words: (source, source position, word).
    evidence: Vec<(Source, u32, String)>,
    /// The previous names its uses had.
    previous: BTreeSet<String>,
    /// The final name, once decided.
    fin: Option<String>,
}

struct Class {
    span: Span,
    /// Members in declaration order.
    members: Vec<Member>,
    by_name: HashMap<String, usize>,
    /// The enclosing class, if any.
    parent: Option<usize>,
}

/// Name every private member of the text `state` was built over: the
/// twins' carried spellings, the previous names, each class's own
/// derivation, then `ask` for the members still unnamed (it renames the
/// ones it can in `state`), and a number for whatever is left. Every
/// name is applied through the validated rename.
pub fn name_private_members(
    semantic: &Semantic<'_>,
    state: &mut RenameState,
    twins: &[PrivateRenameSet],
    spellings: &[PriorSpelling],
    ask: impl FnOnce(&mut RenameState, &[BindingId]),
) -> PrivateNameCounts {
    let profile = state.name_profile();
    let text = semantic.source_text();
    let twin_edits = private_rename_edits(text, twins);
    let current: HashMap<u32, String> = twin_edits
        .iter()
        .map(|r| (r.span.start, r.text[1..].to_string()))
        .collect();
    let name_at = |span: Span, name: &str| -> String {
        current
            .get(&span.start)
            .cloned()
            .unwrap_or_else(|| name.to_string())
    };
    let (mut classes, body_class) = collect_classes(semantic, &name_at);
    let occurrences = resolve_occurrences(semantic, &classes, &body_class, &name_at);
    for occ in &occurrences {
        if let Some(ev) = evidence_at(semantic, occ.node) {
            classes[occ.class].members[occ.member].evidence.push(ev);
        }
    }
    let said = spellings_by_start(spellings);
    for occ in &occurrences {
        if let Some(names) = said.get(&occ.span.start) {
            let member = &mut classes[occ.class].members[occ.member];
            member.previous.extend(names.iter().map(|n| (*n).clone()));
        }
    }
    collect_initializer_evidence(semantic, &mut classes, &body_class, &name_at);
    let mut counts = decide_known(&mut classes, profile);
    let bindings = bindings_by_declaration(state);
    counts.refused = apply_names(state, &classes, &bindings);
    let unnamed: Vec<BindingId> = classes
        .iter()
        .flat_map(|c| &c.members)
        .filter(|m| m.fin.is_none())
        .filter_map(|m| bindings.get(&m.declared_at).copied())
        .collect();
    if !unnamed.is_empty() {
        ask(state, &unnamed);
    }
    counts.asked = take_answers(state, &mut classes, &bindings);
    counts.numbered = number_rest(&mut classes, profile);
    counts.refused += apply_names(state, &classes, &bindings);
    counts
}

/// Each private member's binding, by where its declaration's `#name`
/// starts.
fn bindings_by_declaration(state: &RenameState) -> HashMap<u32, BindingId> {
    let view = state.view();
    (0..view.bindings.len() as u32)
        .map(BindingId)
        .filter(|b| view.binding(*b).kind == BindingKind::Private)
        .map(|b| (view.binding(b).id_span.start, b))
        .collect()
}

/// The names the ask gave: an undecided member whose binding now has a
/// name that is not minted ends with it. Returns how many did.
fn take_answers(
    state: &RenameState,
    classes: &mut [Class],
    bindings: &HashMap<u32, BindingId>,
) -> usize {
    let profile = state.name_profile();
    let mut asked = 0;
    for member in classes.iter_mut().flat_map(|c| &mut c.members) {
        let Some(&binding) = bindings.get(&member.declared_at) else {
            continue;
        };
        let word = &state.name_of(binding)[1..];
        if member.fin.is_none() && !is_minifier_token(profile, word) {
            member.fin = Some(word.to_string());
            asked += 1;
        }
    }
    asked
}

/// Rename each decided member's binding to its name. Returns how many
/// renames the validated rename refused.
fn apply_names(
    state: &mut RenameState,
    classes: &[Class],
    bindings: &HashMap<u32, BindingId>,
) -> usize {
    let mut refused = 0;
    for member in classes.iter().flat_map(|c| &c.members) {
        let Some(fin) = member.fin.as_deref() else {
            continue;
        };
        let Some(&binding) = bindings.get(&member.declared_at) else {
            continue;
        };
        let (old_name, new_name) = (state.name_of(binding).to_string(), format!("#{fin}"));
        if old_name == new_name {
            continue;
        }
        let request = RenameRequest {
            scope: state.scope_of_binding(binding),
            old_name: &old_name,
            new_name: &new_name,
            expected: Some(binding),
        };
        let spec = TrailSpec::settling(Tier::PrivateMember);
        if !state.attempt_validated_rename(request, spec).applied {
            refused += 1;
        }
    }
    refused
}

/// The previous names said of each `#name` node, by the node's start.
fn spellings_by_start(spellings: &[PriorSpelling]) -> HashMap<u32, BTreeSet<&String>> {
    let mut said: HashMap<u32, BTreeSet<&String>> = HashMap::new();
    for spelling in spellings {
        said.entry(spelling.span.start)
            .or_default()
            .insert(&spelling.name);
    }
    said
}

/// Give each undecided member the one previous name all its uses had,
/// when no other undecided member of the class has that name and the
/// class may take it. Returns how many members took one.
fn carry_previous(class: &mut Class, taken: &mut HashSet<String>, profile: NameProfile) -> usize {
    let only = |m: &Member| -> Option<String> {
        let mut names = m.previous.iter();
        match (names.next(), names.next()) {
            (Some(name), None) if m.fin.is_none() => Some(name.clone()),
            _ => None,
        }
    };
    let mut claims: BTreeMap<String, usize> = BTreeMap::new();
    for m in &class.members {
        if m.fin.is_none() {
            for name in &m.previous {
                *claims.entry(name.clone()).or_default() += 1;
            }
        }
    }
    let mut carried = 0;
    for m in &mut class.members {
        let Some(name) = only(m) else { continue };
        if claims[&name] == 1 && !taken.contains(&name) && usable_word(&name, profile) {
            taken.insert(name.clone());
            m.fin = Some(name);
            carried += 1;
        }
    }
    carried
}

/// A class's private member declarations: (current name, kind), in order.
type Declared = Vec<(String, Kind, u32)>;

/// Every class with its private members, in source order, and the map
/// from a class BODY node to its class index.
fn collect_classes(
    semantic: &Semantic<'_>,
    name_at: &dyn Fn(Span, &str) -> String,
) -> (Vec<Class>, HashMap<NodeId, usize>) {
    let nodes = semantic.nodes();
    let mut found: Vec<(Span, NodeId, Declared)> = Vec::new();
    for node in nodes.iter() {
        let AstKind::Class(class) = node.kind() else {
            continue;
        };
        let mut members: Declared = Vec::new();
        for element in &class.body.body {
            let (key, kind) = match element {
                ClassElement::MethodDefinition(m) => (
                    &m.key,
                    match m.kind {
                        MethodDefinitionKind::Get | MethodDefinitionKind::Set => Kind::Accessor,
                        _ => Kind::Method,
                    },
                ),
                ClassElement::PropertyDefinition(p) => (&p.key, Kind::Field),
                ClassElement::AccessorProperty(a) => (&a.key, Kind::Accessor),
                _ => continue,
            };
            if let PropertyKey::PrivateIdentifier(p) = key {
                members.push((name_at(p.span, &p.name), kind, p.span.start));
            }
        }
        found.push((class.span, class.body.node_id(), members));
    }
    found.sort_by_key(|(span, _, _)| (span.start, std::cmp::Reverse(span.end)));
    let mut classes: Vec<Class> = Vec::with_capacity(found.len());
    let mut body_class: HashMap<NodeId, usize> = HashMap::new();
    let mut stack: Vec<usize> = Vec::new();
    for (span, body, declared) in found {
        while stack
            .last()
            .is_some_and(|&top| classes[top].span.end <= span.start)
        {
            stack.pop();
        }
        let mut class = Class {
            span,
            members: Vec::new(),
            by_name: HashMap::new(),
            parent: stack.last().copied(),
        };
        let mut per_kind: HashMap<&'static str, usize> = HashMap::new();
        for (name, kind, declared_at) in declared {
            if class.by_name.contains_key(&name) {
                continue; // the second half of a getter/setter pair
            }
            let ordinal = per_kind.entry(kind.word()).or_default();
            *ordinal += 1;
            class.by_name.insert(name.clone(), class.members.len());
            class.members.push(Member {
                name,
                declared_at,
                kind,
                ordinal: *ordinal,
                evidence: Vec::new(),
                previous: BTreeSet::new(),
                fin: None,
            });
        }
        body_class.insert(body, classes.len());
        stack.push(classes.len());
        classes.push(class);
    }
    (classes, body_class)
}

/// One `#name` node resolved to the member it names.
struct Occurrence {
    node: NodeId,
    span: Span,
    class: usize,
    member: usize,
}

/// Resolve every private identifier to the innermost enclosing class body
/// that declares its (current) name. An unresolved one (no declaring
/// class: not valid JavaScript) is left alone.
fn resolve_occurrences(
    semantic: &Semantic<'_>,
    classes: &[Class],
    body_class: &HashMap<NodeId, usize>,
    name_at: &dyn Fn(Span, &str) -> String,
) -> Vec<Occurrence> {
    let nodes = semantic.nodes();
    let mut out = Vec::new();
    for node in nodes.iter() {
        let AstKind::PrivateIdentifier(p) = node.kind() else {
            continue;
        };
        let name = name_at(p.span, &p.name);
        let resolved = nodes.ancestor_ids(node.id()).find_map(|id| {
            let class = *body_class.get(&id)?;
            classes[class]
                .by_name
                .get(&name)
                .map(|&member| (class, member))
        });
        if let Some((class, member)) = resolved {
            out.push(Occurrence {
                node: node.id(),
                span: p.span,
                class,
                member,
            });
        }
    }
    out
}

/// The name source a USE of a private member offers, if any.
fn evidence_at(semantic: &Semantic<'_>, private: NodeId) -> Option<(Source, u32, String)> {
    let nodes = semantic.nodes();
    let field_id = nodes.parent_id(private);
    let AstKind::PrivateFieldExpression(field) = nodes.kind(field_id) else {
        return None;
    };
    let field_span = field.span;
    let on_this = matches!(field.object, Expression::ThisExpression(_));
    let parent_id = nodes.parent_id(field_id);
    match nodes.kind(parent_id) {
        AstKind::ObjectProperty(op) if !op.computed && op.value.span() == field_span => {
            static_key(&op.key).map(|k| (Source::ObjectKey, op.span.start, k))
        }
        AstKind::ReturnStatement(_) if on_this => {
            let named = |kind, source| {
                accessor_name(semantic, parent_id, kind).map(|k| (source, field_span.start, k))
            };
            named(MethodDefinitionKind::Get, Source::Accessor)
                .or_else(|| named(MethodDefinitionKind::Method, Source::Getter))
        }
        AstKind::AssignmentExpression(a) if on_this && a.left.span() == field_span => {
            if a.operator.is_assign() {
                let statement = nodes.parent_id(parent_id);
                if matches!(nodes.kind(statement), AstKind::ExpressionStatement(_))
                    && let Some(k) = accessor_name(semantic, statement, MethodDefinitionKind::Set)
                {
                    return Some((Source::Accessor, field_span.start, k));
                }
            }
            value_evidence(semantic, &a.right).map(|(s, k)| (s, a.span.start, k))
        }
        _ => None,
    }
}

/// The public accessor of `kind` whose body is exactly the statement
/// `statement` (`get size() { return this.#a }`), if any. A plain method
/// counts when it takes no parameter (`size() { return this.#a }`).
fn accessor_name(
    semantic: &Semantic<'_>,
    statement: NodeId,
    kind: MethodDefinitionKind,
) -> Option<String> {
    let nodes = semantic.nodes();
    let body_id = nodes.parent_id(statement);
    let AstKind::FunctionBody(body) = nodes.kind(body_id) else {
        return None;
    };
    if body.statements.len() != 1 {
        return None;
    }
    let function_id = nodes.parent_id(body_id);
    let AstKind::Function(function) = nodes.kind(function_id) else {
        return None;
    };
    if kind == MethodDefinitionKind::Method && function.params.parameters_count() > 0 {
        return None;
    }
    match nodes.kind(nodes.parent_id(function_id)) {
        AstKind::MethodDefinition(m) if m.kind == kind && !m.computed => static_key(&m.key),
        _ => None,
    }
}

/// What an assigned value says: a property read (`o.timeout`, also behind
/// `??` / `||` / `&&`) names it by the property; a global constructor by
/// the constructor.
fn value_evidence(semantic: &Semantic<'_>, value: &Expression<'_>) -> Option<(Source, String)> {
    match value.without_parentheses() {
        Expression::StaticMemberExpression(m) => {
            Some((Source::ReadKey, m.property.name.to_string()))
        }
        Expression::LogicalExpression(l) => match l.left.without_parentheses() {
            Expression::StaticMemberExpression(m) => {
                Some((Source::ReadKey, m.property.name.to_string()))
            }
            _ => None,
        },
        Expression::NewExpression(n) => {
            let Expression::Identifier(callee) = &n.callee else {
                return None;
            };
            let reference = semantic.scoping().get_reference(callee.reference_id());
            if reference.symbol_id().is_some() {
                return None;
            }
            Some((Source::Constructs, lower_camel(&callee.name)))
        }
        _ => None,
    }
}

/// A field initializer is evidence too (`#a = new Map()`).
fn collect_initializer_evidence(
    semantic: &Semantic<'_>,
    classes: &mut [Class],
    body_class: &HashMap<NodeId, usize>,
    name_at: &dyn Fn(Span, &str) -> String,
) {
    for node in semantic.nodes().iter() {
        let AstKind::ClassBody(body) = node.kind() else {
            continue;
        };
        let Some(&class) = body_class.get(&node.id()) else {
            continue;
        };
        for element in &body.body {
            let ClassElement::PropertyDefinition(p) = element else {
                continue;
            };
            let (PropertyKey::PrivateIdentifier(key), Some(value)) = (&p.key, &p.value) else {
                continue;
            };
            let name = name_at(key.span, &key.name);
            let Some(&member) = classes[class].by_name.get(&name) else {
                continue;
            };
            if let Some((source, word)) = value_evidence(semantic, value) {
                classes[class].members[member]
                    .evidence
                    .push((source, p.span.start, word));
            }
        }
    }
}

/// A non-computed key's spelling (`foo` or `"foo"`).
fn static_key(key: &PropertyKey<'_>) -> Option<String> {
    match key {
        PropertyKey::StaticIdentifier(id) => Some(id.name.to_string()),
        PropertyKey::StringLiteral(s) => Some(s.value.to_string()),
        _ => None,
    }
}

/// `Map` → `map`, `AbortController` → `abortController`, `URL` → `url`,
/// `URLSearchParams` → `urlSearchParams`.
fn lower_camel(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let upper_run = chars.iter().take_while(|c| c.is_ascii_uppercase()).count();
    let lower_to = if upper_run == chars.len() || upper_run <= 1 {
        upper_run
    } else {
        upper_run - 1
    };
    chars
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if i < lower_to {
                c.to_ascii_lowercase()
            } else {
                *c
            }
        })
        .collect()
}

/// May `word` be a derived private name?
fn usable_word(word: &str, profile: NameProfile) -> bool {
    word != "constructor" && is_valid_rename_target(word) && !is_minifier_token(profile, word)
}

/// The names class `c` may not take: every name an enclosing class has,
/// every name a class nested in it has or keeps, and its own.
fn taken_names(classes: &[Class], c: usize, profile: NameProfile) -> HashSet<String> {
    let mut taken: HashSet<String> = HashSet::new();
    let mut ancestor = classes[c].parent;
    while let Some(a) = ancestor {
        taken.extend(classes[a].members.iter().filter_map(|m| m.fin.clone()));
        ancestor = classes[a].parent;
    }
    let span = classes[c].span;
    let nested = classes[c + 1..]
        .iter()
        .take_while(|k| k.span.start < span.end);
    for m in nested.flat_map(|k| &k.members) {
        match &m.fin {
            Some(fin) => taken.insert(fin.clone()),
            None if !is_minifier_token(profile, &m.name) => taken.insert(m.name.clone()),
            None => false,
        };
    }
    taken.extend(classes[c].members.iter().filter_map(|m| m.fin.clone()));
    taken
}

/// `word`, or `word` with the first number from `from` up that makes it
/// free of `taken` (`word` alone when `from` is None and it is free).
fn free_name(word: &str, from: Option<usize>, taken: &HashSet<String>) -> String {
    if from.is_none() && !taken.contains(word) {
        return word.to_string();
    }
    (from.unwrap_or(2)..)
        .map(|n| format!("{word}{n}"))
        .find(|candidate| !taken.contains(candidate))
        .expect("an unbounded count reaches a free name")
}

/// Decide what needs no model: classes outermost first, a kept name, the
/// previous name, then the word the class implies.
fn decide_known(classes: &mut [Class], profile: NameProfile) -> PrivateNameCounts {
    let mut counts = PrivateNameCounts::default();
    for c in 0..classes.len() {
        let mut taken = taken_names(classes, c, profile);
        let class = &mut classes[c];
        for m in &mut class.members {
            counts.members += 1;
            if !is_minifier_token(profile, &m.name) {
                counts.kept += 1;
                taken.insert(m.name.clone());
                m.fin = Some(m.name.clone());
            }
        }
        counts.carried += carry_previous(class, &mut taken, profile);
        for m in &mut class.members {
            if m.fin.is_some() {
                continue;
            }
            m.evidence.sort();
            let word = m
                .evidence
                .iter()
                .map(|(_, _, w)| w.as_str())
                .find(|w| usable_word(w, profile));
            if let Some(word) = word {
                counts.derived += 1;
                let name = free_name(word, None, &taken);
                taken.insert(name.clone());
                m.fin = Some(name);
            }
        }
    }
    counts
}

/// Number every member still undecided by its kind and ordinal, classes
/// outermost first. Returns how many were numbered.
fn number_rest(classes: &mut [Class], profile: NameProfile) -> usize {
    let mut numbered = 0;
    for c in 0..classes.len() {
        let mut taken = taken_names(classes, c, profile);
        for m in &mut classes[c].members {
            if m.fin.is_some() {
                continue;
            }
            numbered += 1;
            let name = free_name(m.kind.word(), Some(m.ordinal), &taken);
            taken.insert(name.clone());
            m.fin = Some(name);
        }
    }
    numbered
}
