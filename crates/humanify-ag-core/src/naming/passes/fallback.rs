//! The fallback names: a binding that still wears the minifier's name
//! after every pass that could name it gets a name made from what the
//! binding is.
//!
//! Which bindings: the ones [`super::leftovers::worn_input_name`] calls
//! unnamed, when the model was asked (the sweep targets every one of
//! them) and gave no name that could be applied. When a request of
//! that sweep failed, or no sweep ran, nothing is named by rule and
//! the bindings stay counted as leftovers: the next run would carry
//! the rule's names and the model would not be asked.
//!
//! The name is read off the declaration alone, so the same declaration
//! gets the same name in every version:
//!
//! - a destructured variable or parameter takes its property key
//!   (`{ timeout: Kq1 }` gives `timeout`);
//! - a parameter takes its place in the list (`arg1`, `arg2`), a rest
//!   parameter `rest`, a catch parameter `error`;
//! - a variable takes its initializer's shape: the called function or
//!   method (`readFileResult`), the constructed class
//!   (`mapInstance`), the property read (`length`), the aliased
//!   variable (`optionsAlias`), or the kind of literal (`text`,
//!   `number`, `flag`, `list`, `record`, `pattern`, `callback`);
//! - a loop variable is `key` (for-in) or `item` (for-of);
//! - a function is `helperFunction`, a class `LocalClass`, an import
//!   its imported name or `imported`; anything else is `value`.
//!
//! A name the scope cannot take (another binding wears it there, a
//! global, a reserved word) gets the first free number from 2 up. The
//! number counts only clashes inside what the binding's scope sees, so
//! a variable added elsewhere moves no name.
//!
//! The top level of the bundle is one scope for every module, and a
//! number there would count the whole program's clashes. A top-level
//! binding's name therefore always ends in a mark of its own
//! declaration (`record_3fa2`): four hex digits of a hash of the
//! declaration's text with every binding's name blinded, and of its
//! first assignment's text when it has no initializer. Only two
//! declarations of one shape share a mark, and only they are numbered.
//!
//! The next run carries a fallback name like any other name.

use std::collections::BTreeMap;

use oxc_ast::AstKind;
use oxc_ast::ast::{BindingPattern, Expression, FormalParameters, PropertyKey};
use oxc_semantic::{NodeId, Semantic};
use oxc_span::{GetSpan, Span};

use super::census::collect_eligible_bindings;
use super::family_permute::wrapper_scope;
use super::leftovers::{WornInputName, worn_input_name};
use crate::modules::soundness::EvalWithTaint;
use crate::rename::eligibility::Eligibility;
use crate::rename::floor::{is_minifier_token, is_short_renamer_name};
use crate::rename::name_profile::NameProfile;
use crate::rename::validated::scopes::{BScopeId, BindingId};
use crate::rename::validated::{RenameRequest, RenameState, TrailSpec};
use crate::trail::Tier;

#[cfg(test)]
mod fallback_test;

/// How many numbered names are tried before a binding is left.
const LADDER: usize = 99;
/// How many renames the record lists.
const EXAMPLES: usize = 20;

/// What the pass did.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct FallbackNames {
    /// Bindings given a fallback name.
    pub named: usize,
    /// Bindings no name of the ladder could be applied to.
    pub refused: usize,
    /// Unnamed bindings left alone because the sweep before did not
    /// get every request answered (the model could not be reached).
    pub not_asked: usize,
    /// Named bindings per rule.
    pub by_rule: BTreeMap<&'static str, usize>,
    /// The first renames, `old -> new`.
    pub examples: Vec<String>,
}

impl FallbackNames {
    /// Both passes' counts as one.
    pub fn plus(mut self, other: &FallbackNames) -> FallbackNames {
        self.named += other.named;
        self.refused += other.refused;
        self.not_asked += other.not_asked;
        for (rule, n) in &other.by_rule {
            *self.by_rule.entry(rule).or_default() += n;
        }
        let room = EXAMPLES.saturating_sub(self.examples.len());
        self.examples
            .extend(other.examples.iter().take(room).cloned());
        self
    }

    /// The stats file's `fallbackNames` block.
    pub fn record(&self) -> serde_json::Value {
        serde_json::json!({
            "named": self.named,
            "refused": self.refused,
            "notAsked": self.not_asked,
            "byRule": self.by_rule,
            "examples": self.examples,
        })
    }
}

/// Give every unnamed binding its fallback name, in walk order. `layout`
/// finds the bundle's wrapper function, whose scope is top level too.
/// `sweep_answered`: the sweep that ran before on this state asked about
/// every unnamed binding and every one of its requests was answered;
/// when it is false no binding is named.
pub fn name_unnamed_bindings(
    semantic: &Semantic<'_>,
    state: &mut RenameState,
    eligible: &Eligibility,
    taint: &EvalWithTaint,
    layout: crate::toolchain::BundleLayout,
    sweep_answered: bool,
) -> FallbackNames {
    let unnamed: Vec<BindingId> = collect_eligible_bindings(semantic, state, eligible)
        .entries
        .into_iter()
        .map(|e| e.binding)
        .filter(|&b| worn_input_name(state, taint, eligible, b) == Some(WornInputName::Unnamed))
        .collect();
    let mut out = FallbackNames::default();
    // The model has its say first.
    if !sweep_answered {
        out.not_asked = unnamed.len();
        return out;
    }
    if unnamed.is_empty() {
        return out;
    }
    let top_level: Vec<BScopeId> = wrapper_scope(semantic, state, layout)
        .into_iter()
        .chain([state.view().program_scope()])
        .collect();
    let mut shapes = Shapes::default();
    for binding in unnamed {
        let (rule, mut stem) = fallback_stem(semantic, state, binding);
        if top_level.contains(&state.view().binding(binding).owner) {
            stem = format!("{stem}_{}", shapes.mark(semantic, state, binding));
        }
        let old_name = state.name_of(binding).to_string();
        match apply_first_free(state, binding, &old_name, &stem) {
            Some(new_name) => {
                out.named += 1;
                *out.by_rule.entry(rule).or_default() += 1;
                if out.examples.len() < EXAMPLES {
                    out.examples.push(format!("{old_name} -> {new_name}"));
                }
            }
            None => out.refused += 1,
        }
    }
    out
}

/// Every place the text names a binding, by start: what a shape's mark
/// blinds. Read once, for the first top-level binding that needs it.
#[derive(Default)]
struct Shapes {
    names: Option<Vec<Span>>,
}

impl Shapes {
    /// The mark of `binding`'s declaration (module doc).
    fn mark(&mut self, semantic: &Semantic<'_>, state: &RenameState, binding: BindingId) -> String {
        let names = self
            .names
            .get_or_insert_with(|| binding_name_spans(semantic));
        let b = state.view().binding(binding);
        let nodes = semantic.nodes();
        let mut shape = blinded(
            semantic.source_text(),
            nodes.kind(b.path_node).span(),
            names,
        );
        let bare =
            matches!(nodes.kind(b.path_node), AstKind::VariableDeclarator(d) if d.init.is_none());
        if let (true, Some(write)) = (bare, b.violations.first()) {
            shape.push('\n');
            shape.push_str(&blinded(semantic.source_text(), write.span, names));
        }
        let hash = crate::rename::validated::ledger::sha256_hex(&shape);
        hash[..4].to_string()
    }
}

/// The spans of every declaration's identifier and of every reference
/// that resolves to a declaration, by start.
fn binding_name_spans(semantic: &Semantic<'_>) -> Vec<Span> {
    let scoping = semantic.scoping();
    let nodes = semantic.nodes();
    let mut spans: Vec<Span> = Vec::new();
    for symbol in scoping.symbol_ids() {
        spans.push(scoping.symbol_span(symbol));
        for reference in scoping.get_resolved_reference_ids(symbol) {
            let node = scoping.get_reference(*reference).node_id();
            spans.push(nodes.get_node(node).span());
        }
    }
    spans.sort_unstable_by_key(|s| (s.start, s.end));
    spans
}

/// `text[span]` with every span of `names` inside it written as `_`.
fn blinded(text: &str, span: Span, names: &[Span]) -> String {
    let mut out = String::new();
    let mut at = span.start;
    let first = names.partition_point(|n| n.start < span.start);
    for name in names[first..].iter().take_while(|n| n.end <= span.end) {
        if name.start < at {
            continue;
        }
        out.push_str(&text[at as usize..name.start as usize]);
        out.push('_');
        at = name.end;
    }
    out.push_str(&text[at as usize..span.end as usize]);
    out
}

/// Apply the stem, else the first numbered name the scope takes.
fn apply_first_free(
    state: &mut RenameState,
    binding: BindingId,
    old_name: &str,
    stem: &str,
) -> Option<String> {
    // A digit after a digit would read as one number.
    let joint = if stem.ends_with(|c: char| c.is_ascii_digit()) {
        "_"
    } else {
        ""
    };
    let numbered = (2..=LADDER).map(|k| format!("{stem}{joint}{k}"));
    for candidate in std::iter::once(stem.to_string()).chain(numbered) {
        let request = RenameRequest {
            scope: state.scope_of_binding(binding),
            old_name,
            new_name: &candidate,
            expected: Some(binding),
        };
        let spec = TrailSpec::post_pass(Tier::FallbackName);
        if state.attempt_validated_rename(request, spec).applied {
            return Some(candidate);
        }
    }
    None
}

/// The rule that names `binding` and the name it gives.
pub fn fallback_stem(
    semantic: &Semantic<'_>,
    state: &RenameState,
    binding: BindingId,
) -> (&'static str, String) {
    let nodes = semantic.nodes();
    let b = state.view().binding(binding);
    let named = Namer { semantic, state };
    match nodes.kind(b.path_node) {
        AstKind::VariableDeclarator(d) => {
            if let Some(key) = pattern_key(&d.id, b.id_span) {
                return named.usable("property", &key, "value");
            }
            if !matches!(d.id, BindingPattern::BindingIdentifier(_)) {
                return ("element", "item".to_string());
            }
            match &d.init {
                Some(init) => named.of_expression(init),
                None => ("loop", loop_stem(semantic, b.path_node).to_string()),
            }
        }
        AstKind::Function(_) => ("function", "helperFunction".to_string()),
        AstKind::Class(_) => ("class", "LocalClass".to_string()),
        AstKind::CatchClause(_) | AstKind::CatchParameter(_) => ("catch", "error".to_string()),
        AstKind::FormalParameterRest(_) | AstKind::BindingRestElement(_) => {
            ("rest", "rest".to_string())
        }
        AstKind::FormalParameter(p) => {
            if let Some(key) = pattern_key(&p.pattern, b.id_span) {
                return named.usable("property", &key, "value");
            }
            let place = match nodes.kind(nodes.parent_id(b.path_node)) {
                AstKind::FormalParameters(list) => place_in(list, b.id_span),
                _ => None,
            };
            parameter_stem(place)
        }
        AstKind::FormalParameters(list) => parameter_stem(place_in(list, b.id_span)),
        AstKind::ImportSpecifier(s) => {
            named.usable("import", s.imported.name().as_str(), "imported")
        }
        _ => ("other", "value".to_string()),
    }
}

/// `arg<place>`, places counted from 1.
fn parameter_stem(place: Option<usize>) -> (&'static str, String) {
    match place {
        Some(i) => ("parameter", format!("arg{}", i + 1)),
        None => ("parameter", "arg".to_string()),
    }
}

/// Which parameter of `list` holds the identifier at `id`.
fn place_in(list: &FormalParameters<'_>, id: Span) -> Option<usize> {
    list.items.iter().position(|p| holds(p.span, id))
}

fn holds(outer: Span, inner: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// `key` for a for-in variable, `item` for a for-of variable, `value` for
/// any other declarator with no initializer.
fn loop_stem(semantic: &Semantic<'_>, declarator: NodeId) -> &'static str {
    let nodes = semantic.nodes();
    let declaration = nodes.parent_id(declarator);
    match nodes.kind(nodes.parent_id(declaration)) {
        AstKind::ForInStatement(_) => "key",
        AstKind::ForOfStatement(_) => "item",
        _ => "value",
    }
}

/// The plain identifier a pattern is, a default value aside.
fn plain_identifier(pattern: &BindingPattern<'_>) -> Option<Span> {
    match pattern {
        BindingPattern::BindingIdentifier(id) => Some(id.span),
        BindingPattern::AssignmentPattern(a) => plain_identifier(&a.left),
        _ => None,
    }
}

/// The property key a destructuring pattern reads into the identifier at
/// `id`; None when the identifier is the whole pattern, an array element
/// or under a computed key.
fn pattern_key(pattern: &BindingPattern<'_>, id: Span) -> Option<String> {
    match pattern {
        BindingPattern::ObjectPattern(object) => object.properties.iter().find_map(|p| {
            if !holds(p.value.span(), id) {
                return None;
            }
            if plain_identifier(&p.value) != Some(id) {
                return pattern_key(&p.value, id);
            }
            match &p.key {
                PropertyKey::StaticIdentifier(key) if !p.computed => Some(key.name.to_string()),
                _ => None,
            }
        }),
        BindingPattern::ArrayPattern(array) => (array.elements.iter().flatten())
            .filter(|e| holds(e.span(), id))
            .find_map(|e| pattern_key(e, id)),
        BindingPattern::AssignmentPattern(a) => pattern_key(&a.left, id),
        BindingPattern::BindingIdentifier(_) => None,
    }
}

/// The reads the stems are made from.
struct Namer<'s, 'a> {
    semantic: &'s Semantic<'a>,
    state: &'s RenameState,
}

impl Namer<'_, '_> {
    fn profile(&self) -> NameProfile {
        self.state.name_profile()
    }

    /// Whether `word` can stand in a name: a plain identifier that is no
    /// minified name itself.
    fn is_word(&self, word: &str) -> bool {
        let plain = word.len() > 1
            && word
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
            && word.bytes().next().is_some_and(|b| b.is_ascii_alphabetic());
        plain
            && !is_short_renamer_name(self.profile(), word)
            && !is_minifier_token(self.profile(), word)
    }

    /// `word` under `rule` when it can stand as a name, else `otherwise`.
    fn usable(&self, rule: &'static str, word: &str, otherwise: &str) -> (&'static str, String) {
        if self.is_word(word) {
            (rule, word.to_string())
        } else {
            (rule, otherwise.to_string())
        }
    }

    /// `word` + `tail` when the word can stand in a name, else `otherwise`.
    fn with_tail(
        &self,
        rule: &'static str,
        word: Option<String>,
        tail: &str,
        otherwise: &str,
    ) -> (&'static str, String) {
        match word.filter(|w| self.is_word(w)) {
            Some(word) => (rule, format!("{}{tail}", lower_first(&word))),
            None => (rule, otherwise.to_string()),
        }
    }

    /// The current name an identifier or a property read ends in.
    fn last_word(&self, expression: &Expression<'_>) -> Option<String> {
        match crate::babel_view::unparen(expression) {
            Expression::Identifier(id) => {
                let reference = self.semantic.scoping().get_reference(id.reference_id());
                let current = reference
                    .symbol_id()
                    .and_then(|s| self.state.name_of_symbol(s));
                Some(current.unwrap_or(id.name.as_str()).to_string())
            }
            Expression::StaticMemberExpression(m) => Some(m.property.name.to_string()),
            _ => None,
        }
    }

    /// The stem an initializer gives.
    fn of_expression(&self, expression: &Expression<'_>) -> (&'static str, String) {
        match crate::babel_view::unparen(expression) {
            Expression::AwaitExpression(a) => self.of_expression(&a.argument),
            Expression::CallExpression(c) => {
                self.with_tail("call", self.last_word(&c.callee), "Result", "result")
            }
            Expression::NewExpression(n) => {
                self.with_tail("new", self.last_word(&n.callee), "Instance", "instance")
            }
            Expression::StaticMemberExpression(m) => {
                self.usable("member", m.property.name.as_str(), "value")
            }
            e @ Expression::Identifier(_) => {
                self.with_tail("alias", self.last_word(e), "Alias", "value")
            }
            Expression::LogicalExpression(l) if !l.operator.is_and() => self.of_expression(&l.left),
            other => ("literal", literal_stem(other).to_string()),
        }
    }
}

/// The stem of an initializer that names nothing.
fn literal_stem(expression: &Expression<'_>) -> &'static str {
    match expression {
        Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_) => "callback",
        Expression::ClassExpression(_) => "LocalClass",
        Expression::ObjectExpression(_) => "record",
        Expression::ArrayExpression(_) => "list",
        Expression::StringLiteral(_) | Expression::TemplateLiteral(_) => "text",
        Expression::NumericLiteral(_) | Expression::BigIntLiteral(_) => "number",
        Expression::BooleanLiteral(_) => "flag",
        Expression::RegExpLiteral(_) => "pattern",
        _ => "value",
    }
}

/// `word` with a lower-case first letter.
fn lower_first(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_ascii_lowercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}
