//! The React compiler's cache slots, printed by name.
//!
//! The compiler keeps a component's values in an array and numbers the
//! slots in written order (`if (cache[22] !== onDone) … cache[23] = close`),
//! so one more value renumbers every later slot. The written files hold a
//! table of names on the line that creates the array and read each slot
//! through it: `let slot = { close_onDone: 22, close: 23 }, cache = …`.
//! The numbers are the compiler's, so the program does what it did.
//!
//! No line is added, and [`number_slots`] gives the numbered text back
//! exactly: [`name_slots`] leaves a text alone when it does not. Names go
//! on after every step that reads the files ([`name_tree_slots`]) and come
//! off when a tree is read as the previous release.

use std::collections::{BTreeMap, HashMap, HashSet};

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    BindingPattern, Expression, ObjectPropertyKind, PropertyKey, VariableDeclaration,
    VariableDeclarator,
};
use oxc_semantic::NodeId;
use oxc_span::{GetSpan, Span};
use oxc_syntax::operator::BinaryOperator;
use oxc_syntax::symbol::SymbolId;

use crate::ingest::Ingest;
use crate::output_tree::{OutputTree, TreeFile};
use crate::place::layout::METADATA_DIR;

#[cfg(test)]
mod cache_slots_test;

/// What the table is called: the first name the function does not use.
const TABLE_NAMES: [&str; 3] = ["slot", "cacheSlot", "memoSlot"];

/// The longest part of a slot's name taken from the value it is compared
/// with.
const VALUE_NAME_MAX: usize = 40;

/// Replace `span` of the text with the string.
type Edit = (Span, String);

fn apply(text: &str, mut edits: Vec<Edit>) -> String {
    edits.sort_by_key(|(span, _)| span.start);
    let mut out = String::with_capacity(text.len() + 64 * edits.len());
    let mut at = 0;
    for (span, new) in edits {
        out.push_str(&text[at..span.start as usize]);
        out.push_str(&new);
        at = span.end as usize;
    }
    out.push_str(&text[at..]);
    out
}

/// A whole number written plainly.
fn whole_number(e: &Expression<'_>, text: &str) -> Option<usize> {
    let Expression::NumericLiteral(n) = e else {
        return None;
    };
    let written = n.span.source_text(text);
    let plain = written == "0" || !written.starts_with('0');
    // Four digits hold any cache there is.
    if !plain || written.len() > 4 {
        return None;
    }
    written.bytes().try_fold(0, |value, digit| {
        (digit.is_ascii_digit()).then(|| value * 10 + usize::from(digit - b'0'))
    })
}

/// `name = call(38)`: the array's symbol and its size.
fn sized_call(d: &VariableDeclarator<'_>, text: &str) -> Option<(SymbolId, usize)> {
    let BindingPattern::BindingIdentifier(id) = &d.id else {
        return None;
    };
    let Some(Expression::CallExpression(call)) = &d.init else {
        return None;
    };
    let [argument] = call.arguments.as_slice() else {
        return None;
    };
    Some((
        id.symbol_id(),
        whole_number(argument.as_expression()?, text)?,
    ))
}

/// What one use of a slot says about it.
#[derive(Default)]
struct Slot {
    /// The variable the slot is read into.
    read_into: Option<String>,
    /// The value it is compared with (`cache[0] !== value`).
    compared: Option<String>,
    /// The value stored in it.
    stored: Option<String>,
    tested: bool,
}

/// An array whose every use is a slot of a cache.
struct Cache {
    declared: u32,
    function: Span,
    slots: BTreeMap<usize, Slot>,
    /// Every use: the number's span and the slot.
    uses: Vec<(Span, usize)>,
}

/// The text of a value as part of a name.
fn value_name(span: Span, text: &str) -> String {
    let mut out = String::new();
    for c in span.source_text(text).chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '$' {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
        if out.len() >= VALUE_NAME_MAX {
            break;
        }
    }
    out.trim_end_matches('_').to_string()
}

struct Reader<'t, 'a> {
    text: &'t str,
    ingest: &'t Ingest<'a>,
}

impl<'a> Reader<'_, 'a> {
    fn parent(&self, id: NodeId) -> (NodeId, AstKind<'a>) {
        let nodes = self.ingest.semantic().nodes();
        let parent = nodes.parent_id(id);
        (parent, nodes.kind(parent))
    }

    /// Record what the use `cache[n]` at `member` says about the slot.
    fn note(&self, member: NodeId, slot: &mut Slot) {
        let nodes = self.ingest.semantic().nodes();
        let here = nodes.kind(member).span();
        match self.parent(member).1 {
            AstKind::BinaryExpression(b) if b.operator.is_equality() => {
                slot.tested = true;
                if b.left.span() == here && b.operator == BinaryOperator::StrictInequality {
                    slot.compared = Some(value_name(b.right.span(), self.text));
                }
            }
            AstKind::AssignmentExpression(a) if a.left.span() == here => {
                slot.stored
                    .get_or_insert_with(|| value_name(a.right.span(), self.text));
            }
            AstKind::AssignmentExpression(a) => {
                if slot.read_into.is_none()
                    && let Some(id) = a.left.get_identifier_name()
                {
                    slot.read_into = Some(id.to_string());
                }
            }
            AstKind::VariableDeclarator(d) => {
                if slot.read_into.is_none()
                    && let BindingPattern::BindingIdentifier(id) = &d.id
                {
                    slot.read_into = Some(id.name.to_string());
                }
            }
            _ => {}
        }
    }

    fn enclosing_function(&self, id: NodeId) -> Option<Span> {
        let nodes = self.ingest.semantic().nodes();
        nodes.ancestor_kinds(id).find_map(|kind| match kind {
            AstKind::Function(f) => Some(f.span),
            AstKind::ArrowFunctionExpression(f) => Some(f.span),
            _ => None,
        })
    }

    /// The array `d` declares, when every use of it is a numbered slot, one
    /// is tested and one is stored.
    fn cache(&self, at: NodeId, d: &VariableDeclarator<'_>) -> Option<Cache> {
        let (symbol, size) = sized_call(d, self.text)?;
        let mut cache = Cache {
            declared: d.span.start,
            function: self.enclosing_function(at)?,
            slots: BTreeMap::new(),
            uses: Vec::new(),
        };
        for reference in self.ingest.semantic().symbol_references(symbol) {
            let (member, kind) = self.parent(reference.node_id());
            let AstKind::ComputedMemberExpression(m) = kind else {
                return None;
            };
            let n = whole_number(&m.expression, self.text).filter(|n| *n < size)?;
            cache.uses.push((m.expression.span(), n));
            self.note(member, cache.slots.entry(n).or_default());
        }
        let slots = || cache.slots.values();
        (slots().any(|s| s.tested) && slots().any(|s| s.stored.is_some())).then_some(cache)
    }

    /// Where each table name is an identifier of the text already.
    fn taken(&self) -> Vec<(u32, &'static str)> {
        let nodes = self.ingest.semantic().nodes();
        let mut out = Vec::new();
        for node in nodes.iter() {
            let (name, span) = match node.kind() {
                AstKind::IdentifierReference(id) => (id.name.as_str(), id.span),
                AstKind::BindingIdentifier(id) => (id.name.as_str(), id.span),
                _ => continue,
            };
            if let Some(table) = TABLE_NAMES.iter().find(|t| **t == name) {
                out.push((span.start, *table));
            }
        }
        out
    }
}

/// Each slot's name: the variable an output is read into; for a slot that
/// is compared, that of the output it belongs to (the next one) and the
/// value it is compared with. A name taken twice gets a number.
fn slot_names(slots: &BTreeMap<usize, Slot>) -> Vec<(usize, String)> {
    let output = |s: &Slot| {
        s.read_into
            .clone()
            .or_else(|| s.stored.clone().filter(|_| s.compared.is_none()))
            .filter(|name| !name.is_empty())
    };
    let mut used: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for (&n, slot) in slots {
        let own = output(slot).or_else(|| {
            let value = (slot.compared.as_ref()).or(slot.stored.as_ref())?;
            let next = slots.range(n + 1..).find_map(|(_, s)| output(s));
            match next {
                Some(next) if value.is_empty() => Some(next),
                Some(next) => Some(format!("{next}_{value}")),
                None => Some(value.clone()).filter(|v| !v.is_empty()),
            }
        });
        let Some(mut name) = own else { continue };
        if name.starts_with(|c: char| c.is_ascii_digit()) || name == "__proto__" {
            name.insert_str(0, "slot_");
        }
        let numbered = (2..).map(|i| format!("{name}_{i}"));
        let free = std::iter::once(name.clone())
            .chain(numbered)
            .find(|name| !used.contains(name));
        let name = free.unwrap_or(name);
        used.insert(name.clone());
        out.push((n, name));
    }
    out
}

fn contains(outer: Span, inner: u32) -> bool {
    outer.start <= inner && inner < outer.end
}

/// The text with each cache's slots named; `None` when it holds no cache
/// or the numbers could not be read back.
pub fn name_slots(text: &str) -> Option<String> {
    if !text.contains("[0]") {
        return None;
    }
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    if !ingest.errors.is_empty() {
        return None;
    }
    let reader = Reader {
        text,
        ingest: &ingest,
    };
    let caches: Vec<Cache> = (ingest.semantic().nodes().iter())
        .filter_map(|node| match node.kind() {
            AstKind::VariableDeclarator(d) => reader.cache(node.id(), d),
            _ => None,
        })
        .collect();
    let mut taken = reader.taken();
    let mut edits: Vec<Edit> = Vec::new();
    for cache in &caches {
        // A table inside a function would hide the outer one's name there.
        let nested = caches.iter().any(|other| {
            other.function != cache.function
                && contains(cache.function, other.function.start)
                && (cache.uses.iter()).any(|(span, _)| contains(other.function, span.start))
        });
        let free = (TABLE_NAMES.iter()).find(|name| {
            !(taken.iter()).any(|(at, used)| used == *name && contains(cache.function, *at))
        });
        let (Some(table), false) = (free, nested) else {
            continue;
        };
        let names = slot_names(&cache.slots);
        let rows: Vec<String> = (names.iter())
            .map(|(n, name)| format!("{name}: {n}"))
            .collect();
        let by_slot: HashMap<usize, &str> = names.iter().map(|(n, s)| (*n, s.as_str())).collect();
        let at = Span::new(cache.declared, cache.declared);
        edits.push((at, format!("{table} = {{ {} }}, ", rows.join(", "))));
        for (span, n) in &cache.uses {
            if let Some(name) = by_slot.get(n) {
                edits.push((*span, format!("{table}.{name}")));
            }
        }
        // Two caches of one function need two names; those of two
        // functions side by side may share one.
        if (caches.iter()).any(|c| c.declared != cache.declared && c.function == cache.function) {
            taken.push((cache.declared, *table));
        }
    }
    if edits.is_empty() {
        return None;
    }
    let named = apply(text, edits);
    (number_slots(&named).as_deref() == Some(text)).then_some(named)
}

/// The rows of a slot table.
fn table_rows(d: &VariableDeclarator<'_>, text: &str) -> Option<HashMap<String, usize>> {
    let BindingPattern::BindingIdentifier(id) = &d.id else {
        return None;
    };
    let Some(Expression::ObjectExpression(table)) = &d.init else {
        return None;
    };
    if !TABLE_NAMES.contains(&id.name.as_str()) {
        return None;
    }
    let row = |p: &ObjectPropertyKind<'_>| match p {
        ObjectPropertyKind::ObjectProperty(p) => match &p.key {
            PropertyKey::StaticIdentifier(key) => {
                Some((key.name.to_string(), whole_number(&p.value, text)?))
            }
            _ => None,
        },
        ObjectPropertyKind::SpreadProperty(_) => None,
    };
    table.properties.iter().map(row).collect()
}

/// The edits that take the tables of one declaration off.
fn numbering(declaration: &VariableDeclaration<'_>, ingest: &Ingest<'_>, text: &str) -> Vec<Edit> {
    let nodes = ingest.semantic().nodes();
    let mut out = Vec::new();
    for pair in declaration.declarations.windows(2) {
        let (table, array) = (&pair[0], &pair[1]);
        let (Some(rows), Some((array_symbol, _)), BindingPattern::BindingIdentifier(id)) =
            (table_rows(table, text), sized_call(array, text), &table.id)
        else {
            continue;
        };
        let arrays: HashSet<NodeId> = (ingest.semantic().symbol_references(array_symbol))
            .map(|r| r.node_id())
            .collect();
        // `cache[slot.name]`, and nothing else.
        let number = |reference: NodeId| -> Option<Edit> {
            let read = nodes.parent_id(reference);
            let AstKind::StaticMemberExpression(m) = nodes.kind(read) else {
                return None;
            };
            let AstKind::ComputedMemberExpression(slot) = nodes.kind(nodes.parent_id(read)) else {
                return None;
            };
            let Expression::Identifier(object) = &slot.object else {
                return None;
            };
            let n = rows.get(m.property.name.as_str())?;
            (arrays.contains(&object.node_id()) && slot.expression.span() == m.span)
                .then(|| (m.span, n.to_string()))
        };
        let uses: Option<Vec<Edit>> = (ingest.semantic().symbol_references(id.symbol_id()))
            .map(|r| number(r.node_id()))
            .collect();
        if let Some(uses) = uses.filter(|uses| !uses.is_empty()) {
            out.push((Span::new(table.span.start, array.span.start), String::new()));
            out.extend(uses);
        }
    }
    out
}

/// The text with the numbers back; `None` when it holds no slot table.
pub fn number_slots(text: &str) -> Option<String> {
    let held = |name: &&str| text.contains(&format!("{name} = {{ "));
    if !TABLE_NAMES.iter().any(held) {
        return None;
    }
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, text);
    if !ingest.errors.is_empty() {
        return None;
    }
    let edits: Vec<Edit> = (ingest.semantic().nodes().iter())
        .filter_map(|node| match node.kind() {
            AstKind::VariableDeclaration(d) => Some(numbering(d, &ingest, text)),
            _ => None,
        })
        .flatten()
        .collect();
    (!edits.is_empty()).then(|| apply(text, edits))
}

/// [`number_slots`] over a file's bytes.
pub fn numbered_bytes(bytes: &[u8]) -> Option<Vec<u8>> {
    // A file that is not UTF-8 holds no table of ours.
    let Ok(text) = std::str::from_utf8(bytes) else {
        return None;
    };
    number_slots(text).map(String::into_bytes)
}

/// Whether a tree's file is one whose slots are named: program text the
/// split or the unpack wrote.
pub fn holds_program_text(rel: &str) -> bool {
    rel.ends_with(".js") && !rel.starts_with(&format!("{METADATA_DIR}/"))
}

/// Name the slots of every program file of the tree; the number of files
/// changed.
pub fn name_tree_slots(tree: &mut OutputTree) -> usize {
    let root = tree.root().to_path_buf();
    let named: Vec<Option<(std::path::PathBuf, String)>> = {
        let files: Vec<(&std::path::Path, &str)> = (tree.files())
            .filter_map(|(path, file)| {
                let Ok(rel) = path.strip_prefix(&root) else {
                    return None;
                };
                let rel = rel.to_string_lossy();
                let TreeFile::Bytes(bytes) = file else {
                    return None;
                };
                // A file that is not UTF-8 is not program text.
                let Ok(text) = std::str::from_utf8(bytes) else {
                    return None;
                };
                holds_program_text(&rel.replace('\\', "/")).then_some((path, text))
            })
            .collect();
        crate::par::map_ordered(&files, |(path, text)| {
            name_slots(text).map(|named| (path.to_path_buf(), named))
        })
    };
    let named: Vec<_> = named.into_iter().flatten().collect();
    let count = named.len();
    for (path, text) in named {
        tree.put(path, text);
    }
    count
}
