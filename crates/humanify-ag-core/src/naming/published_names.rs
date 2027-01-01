//! Names the source published, given before the model is asked anything.
//!
//! A minifier shortens bindings and leaves property names alone, because
//! other code may read a property by its name. So where a module hands a
//! function to other code under a name, the name the author wrote is in
//! the text beside the shortened one. Three shapes say so, whichever tool
//! wrote them:
//!
//! - an export table, `{ parseConfig: () => a, … }`, every value a getter
//!   of one binding;
//! - `Object.defineProperty(ns, "parseConfig", { get: () => a })`;
//! - `exports.parseConfig = a`, `module.exports.parseConfig = a`, and the
//!   same on a parameter of a module factory.
//!
//! A plain object (`{ name: a }`) is not one of them: its key says what
//! the value is for there, which is often not what the function is called.
//!
//! Only functions and classes are named. Left to the other namers:
//!
//! - a name that is short, generic, or looks minified itself;
//! - a function published under two names;
//! - a name two functions are published under;
//! - a rename the validated applier refuses.

use std::collections::{BTreeMap, BTreeSet};

use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, ArrowFunctionBody, AssignmentTarget, Expression, FunctionBody, ObjectExpression,
    ObjectPropertyKind, PropertyKey, PropertyKind, Statement,
};
use oxc_semantic::{NodeId, Semantic, SymbolId};
use oxc_syntax::symbol::SymbolFlags;

use super::plumbing::PlumbingNames;
use crate::babel_view::unparen;
use crate::rename::eligibility::Eligibility;
use crate::rename::validated::scopes::BindingId;
use crate::rename::validated::target::is_valid_rename_target;
use crate::rename::validated::{RenameRequest, RenameState, TrailSpec};
use crate::trail::Tier;

#[cfg(test)]
mod published_names_test;

/// Shorter names are as likely a minifier's as an author's.
const MIN_NAME_CHARS: usize = 4;

/// Names many modules publish, which say nothing outside their module.
const GENERIC: &[&str] = &[
    "call",
    "constructor",
    "create",
    "default",
    "execute",
    "exports",
    "handler",
    "init",
    "load",
    "main",
    "module",
    "prototype",
    "register",
    "render",
    "start",
    "stop",
];

/// A module factory takes at most `(module, exports, require)`.
const MAX_FACTORY_PARAMS: usize = 3;

/// Every function's or class's published name, in source order of its
/// declaration.
pub fn published_names(semantic: &Semantic<'_>) -> Vec<(SymbolId, String)> {
    let mut found = Published::default();
    for node in semantic.nodes().iter() {
        match node.kind() {
            AstKind::ObjectExpression(o) => found.export_table(semantic, o),
            AstKind::CallExpression(call) => found.defined_property(semantic, call),
            AstKind::AssignmentExpression(a) if a.operator.is_assign() => {
                found.exports_member(semantic, a);
            }
            _ => {}
        }
    }
    found.settled()
}

/// Give every binding its published name. Returns the bindings named.
pub fn name_published(
    semantic: &Semantic<'_>,
    state: &mut RenameState,
    eligible: &Eligibility,
) -> (PlumbingNames, Vec<(BindingId, String)>) {
    let mut out = PlumbingNames::default();
    let mut named = Vec::new();
    for (symbol, name) in published_names(semantic) {
        let written = semantic.scoping().symbol_name(symbol);
        let Some(binding) = state.view().binding_of_symbol(symbol) else {
            continue;
        };
        if !eligible.is_eligible(written) {
            continue;
        }
        let current = state.name_of(binding).to_string();
        if current != name {
            let attempt = state.attempt_validated_rename(
                RenameRequest {
                    scope: state.scope_of_binding(binding),
                    old_name: &current,
                    new_name: &name,
                    expected: Some(binding),
                },
                // Over a name the transfer carried, it is a later row.
                TrailSpec::Standard {
                    tier: Tier::PublishedName,
                    post_pass: current != written,
                },
            );
            if !attempt.applied {
                let why = attempt.reason.map_or("unknown", |r| r.as_str());
                out.declined.push((name, why.to_string()));
                continue;
            }
            out.named.push((current, name.clone()));
        }
        named.push((binding, name));
    }
    (out, named)
}

/// Hold every binding of a named text that wears its published name. A
/// pass that parses the text again and brings names back from the
/// previous release would otherwise put an older guess in its place.
pub fn hold_published(semantic: &Semantic<'_>, state: &mut RenameState) {
    for (symbol, name) in published_names(semantic) {
        if let Some(binding) = state.view().binding_of_symbol(symbol)
            && state.name_of(binding) == name
        {
            state.mark_library_held(binding);
        }
    }
}

#[derive(Default)]
struct Published {
    names: BTreeMap<SymbolId, BTreeSet<String>>,
}

impl Published {
    fn add(&mut self, semantic: &Semantic<'_>, value: &Expression<'_>, name: &str) {
        let Expression::Identifier(id) = unparen(value) else {
            return;
        };
        let symbol =
            (id.reference_id.get()).and_then(|r| semantic.scoping().get_reference(r).symbol_id());
        if let Some(symbol) = symbol.filter(|&s| is_function_or_class(semantic, s)) {
            self.names
                .entry(symbol)
                .or_default()
                .insert(name.to_string());
        }
    }

    /// `{ parseConfig: () => a, … }`.
    fn export_table(&mut self, semantic: &Semantic<'_>, object: &ObjectExpression<'_>) {
        let rows: Option<Vec<_>> = (object.properties.iter())
            .map(|p| match p {
                ObjectPropertyKind::ObjectProperty(p) if p.kind == PropertyKind::Init => {
                    Some((key_name(&p.key, p.computed)?, returned_by(&p.value)?))
                }
                _ => None,
            })
            .collect();
        for (name, value) in rows.unwrap_or_default() {
            self.add(semantic, value, name);
        }
    }

    /// `Object.defineProperty(ns, "parseConfig", { get: () => a })`.
    fn defined_property(
        &mut self,
        semantic: &Semantic<'_>,
        call: &oxc_ast::ast::CallExpression<'_>,
    ) {
        let Expression::StaticMemberExpression(callee) = unparen(&call.callee) else {
            return;
        };
        let [
            _,
            Argument::StringLiteral(name),
            Argument::ObjectExpression(descriptor),
        ] = call.arguments.as_slice()
        else {
            return;
        };
        if callee.property.name != "defineProperty" {
            return;
        }
        for p in &descriptor.properties {
            if let ObjectPropertyKind::ObjectProperty(p) = p
                && key_name(&p.key, p.computed) == Some("get")
                && let Some(value) = returned_by(&p.value)
            {
                self.add(semantic, value, &name.value);
            }
        }
    }

    /// `exports.parseConfig = a`; in `exports.a = exports.b = f` every
    /// member is a name of `f`.
    fn exports_member(
        &mut self,
        semantic: &Semantic<'_>,
        a: &oxc_ast::ast::AssignmentExpression<'_>,
    ) {
        let AssignmentTarget::StaticMemberExpression(member) = &a.left else {
            return;
        };
        if !is_exports_object(semantic, &member.object) {
            return;
        }
        let mut value = unparen(&a.right);
        while let Expression::AssignmentExpression(inner) = value {
            value = unparen(&inner.right);
        }
        self.add(semantic, value, &member.property.name);
    }

    /// The bindings with one usable name that no other binding has.
    fn settled(self) -> Vec<(SymbolId, String)> {
        let one: Vec<(SymbolId, String)> = (self.names.into_iter())
            .filter_map(|(symbol, names)| {
                let mut names = names.into_iter();
                let name = names.next()?;
                (names.next().is_none() && is_telling(&name)).then_some((symbol, name))
            })
            .collect();
        let mut wanted: BTreeMap<String, usize> = BTreeMap::new();
        for (_, name) in &one {
            *wanted.entry(name.clone()).or_default() += 1;
        }
        one.into_iter().filter(|(_, n)| wanted[n] == 1).collect()
    }
}

/// Does `name` say what a function is, outside its module?
fn is_telling(name: &str) -> bool {
    name.chars().count() >= MIN_NAME_CHARS
        && !GENERIC.contains(&name)
        && is_valid_rename_target(name)
}

fn key_name<'a>(key: &'a PropertyKey<'a>, computed: bool) -> Option<&'a str> {
    match key {
        PropertyKey::StaticIdentifier(id) if !computed => Some(id.name.as_str()),
        PropertyKey::StringLiteral(s) => Some(s.value.as_str()),
        _ => None,
    }
}

/// The expression a getter without parameters returns.
fn returned_by<'a>(value: &'a Expression<'a>) -> Option<&'a Expression<'a>> {
    match unparen(value) {
        Expression::ArrowFunctionExpression(f) if f.params.items.is_empty() => match &f.body {
            ArrowFunctionBody::FunctionBody(body) => only_return(body),
            body => body.as_expression(),
        },
        Expression::FunctionExpression(f) if f.params.items.is_empty() => {
            only_return(f.body.as_deref()?)
        }
        _ => None,
    }
}

fn only_return<'a>(body: &'a FunctionBody<'a>) -> Option<&'a Expression<'a>> {
    match body.statements.as_slice() {
        [Statement::ReturnStatement(r)] => r.argument.as_ref(),
        _ => None,
    }
}

fn is_function_or_class(semantic: &Semantic<'_>, symbol: SymbolId) -> bool {
    let flags = semantic.scoping().symbol_flags(symbol);
    if flags.intersects(SymbolFlags::Function | SymbolFlags::Class) {
        return true;
    }
    let node = semantic.scoping().symbol_declaration(symbol);
    let AstKind::VariableDeclarator(d) = semantic.nodes().kind(node) else {
        return false;
    };
    d.init.as_ref().is_some_and(|init| {
        matches!(
            unparen(init),
            Expression::FunctionExpression(_)
                | Expression::ArrowFunctionExpression(_)
                | Expression::ClassExpression(_)
        )
    })
}

/// `exports`, `module.exports`, or the parameter of a module factory that
/// stands for one of them.
fn is_exports_object(semantic: &Semantic<'_>, object: &Expression<'_>) -> bool {
    match unparen(object) {
        Expression::StaticMemberExpression(m) => {
            m.property.name == "exports"
                && matches!(unparen(&m.object), Expression::Identifier(id) if id.name == "module")
        }
        Expression::Identifier(id) => {
            let symbol = (id.reference_id.get())
                .and_then(|r| semantic.scoping().get_reference(r).symbol_id());
            match symbol {
                None => id.name == "exports",
                Some(symbol) => is_factory_parameter(semantic, symbol),
            }
        }
        _ => false,
    }
}

fn is_factory_parameter(semantic: &Semantic<'_>, symbol: SymbolId) -> bool {
    let nodes = semantic.nodes();
    let scope = semantic.scoping().symbol_scope_id(symbol);
    let function = semantic.scoping().get_node_id(scope);
    let params = match nodes.kind(function) {
        AstKind::Function(f) => &f.params,
        AstKind::ArrowFunctionExpression(f) => &f.params,
        _ => return false,
    };
    let is_parameter = (params.items.iter())
        .filter_map(|p| p.pattern.get_binding_identifier())
        .any(|id| id.symbol_id.get() == Some(symbol));
    is_parameter && params.items.len() <= MAX_FACTORY_PARAMS && is_factory(semantic, function)
}

/// Where a bundler writes a module's function: a value of its table of
/// modules, the one argument of the helper that makes a module, or a
/// statement of its own.
fn is_factory(semantic: &Semantic<'_>, function: NodeId) -> bool {
    let nodes = semantic.nodes();
    let mut at = nodes.parent_id(function);
    while matches!(nodes.kind(at), AstKind::ParenthesizedExpression(_)) {
        at = nodes.parent_id(at);
    }
    match nodes.kind(at) {
        AstKind::ObjectProperty(_) | AstKind::ExpressionStatement(_) => true,
        AstKind::CallExpression(call) => {
            call.arguments.len() == 1
                && matches!(unparen(&call.callee), Expression::Identifier(_))
                && matches!(nodes.parent_kind(at), AstKind::VariableDeclarator(_))
        }
        _ => false,
    }
}
