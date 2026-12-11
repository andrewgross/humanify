//! What a call made while the tree loads needs to be loaded.
//!
//! A hoisted function is readable while its file is still running its
//! header requires, so the load simulation ([`Plan::load_order_hazard`])
//! lets a load-time read of one pass. A load-time CALL of one runs its
//! body then, and the body needs two things the header has not given yet:
//! the file's own require bindings (a read of another file's binding goes
//! through one; before its line runs the read throws), and every value
//! the body reads (a `var` of a file whose body has not run is
//! `undefined`). Both are counted here, through the functions that body
//! calls in turn, and handed to the simulation as files the calling file
//! needs loaded.
//!
//! A call is a binding in callee position (`f()`, `new F()`, a tagged
//! template) and it runs the functions written one level deep in the
//! statement that declares the binding. A function stored at load and
//! called later, a method called through its object and a callback
//! handed to another function are not followed.

use super::babel::{function_depth, is_called};
use super::{BindingKind, OrderedSets, Plan, SiteType, stmt_index_of};
use oxc_semantic::NodeId;
use oxc_span::Span;

/// A use of a wrapper-scope binding one function deep in a statement.
struct BodyUse {
    /// The statement that declares the binding.
    decl: usize,
    /// The file the use is written in.
    reader: usize,
    /// The binding holds a value its file's body assigns (anything but a
    /// hoisted function).
    value: bool,
    called: bool,
}

struct CallFacts {
    /// statement → the declaring statements of what it calls at load.
    load_calls: Vec<Vec<usize>>,
    /// statement → the uses inside its functions, one function deep.
    body_uses: Vec<Vec<BodyUse>>,
}

/// A set of file ids.
#[derive(Clone)]
struct FileSet(Vec<u64>);

impl FileSet {
    fn new(files: usize) -> Self {
        FileSet(vec![0; files.div_ceil(64)])
    }

    fn insert(&mut self, file: usize) {
        self.0[file / 64] |= 1 << (file % 64);
    }

    /// Add every file of `other`; true when any was new.
    fn extend(&mut self, other: &FileSet) -> bool {
        let mut grew = false;
        for (word, more) in self.0.iter_mut().zip(&other.0) {
            grew |= *more & !*word != 0;
            *word |= *more;
        }
        grew
    }

    fn files(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.0.len() * 64).filter(|f| self.0[f / 64] & (1 << (f % 64)) != 0)
    }
}

impl Plan<'_, '_> {
    fn record_use(&self, facts: &mut CallFacts, decl: usize, value: bool, id: NodeId, span: Span) {
        let Some((stmt, reader)) = self.file_at(span.start) else {
            return;
        };
        let called = is_called(self.nodes, id, span);
        match function_depth(self.nodes, id, self.input.wrapper.node) {
            Some(0) if called => facts.load_calls[stmt].push(decl),
            Some(1) => facts.body_uses[stmt].push(BodyUse {
                decl,
                reader,
                value,
                called,
            }),
            _ => {}
        }
    }

    fn call_facts(&self) -> CallFacts {
        let count = self.statements.len();
        let mut facts = CallFacts {
            load_calls: vec![Vec::new(); count],
            body_uses: (0..count).map(|_| Vec::new()).collect(),
        };
        for (_, bid) in self.wrapper_scope_bindings() {
            let binding = self.input.scopes.binding(*bid);
            if binding.kind == BindingKind::Param {
                continue;
            }
            let Some(decl) = stmt_index_of(&self.ranges, binding.id_span.start) else {
                continue;
            };
            let value = binding.kind != BindingKind::Hoisted;
            for site in binding.refs.iter().filter(|s| s.ty == SiteType::Identifier) {
                self.record_use(&mut facts, decl, value, site.node, site.span);
            }
            // A write goes through the require binding and reads no value.
            for span in binding.violation_targets.iter().flatten() {
                if let Some(id) = self.ident(*span) {
                    self.record_use(&mut facts, decl, false, id, *span);
                }
            }
        }
        facts
    }

    /// What calling statement `stmt`'s binding needs from its own body:
    /// the file a use is written in past its header for any read of
    /// another file (a call of a piece in another file is one), and the
    /// declaring file's body run for any value.
    fn own_needs(&self, uses: &[BodyUse], stmt: usize) -> FileSet {
        let mut own = FileSet::new(self.input.files.len());
        for used in uses {
            let decl_file = self.stmt_file[used.decl];
            if decl_file != used.reader {
                own.insert(used.reader);
            }
            if used.value {
                own.insert(decl_file);
            }
        }
        for call in self.part_calls.iter().filter(|c| c.stmt == stmt) {
            own.insert(call.from);
        }
        own
    }

    /// statement → the files a call of its binding needs loaded, through
    /// every call its functions make; None for a statement no load-time
    /// call reaches.
    fn needs_by_callee(&self, facts: &CallFacts) -> Vec<Option<FileSet>> {
        let mut needs: Vec<Option<FileSet>> = vec![None; facts.body_uses.len()];
        let mut callers: Vec<Vec<usize>> = vec![Vec::new(); facts.body_uses.len()];
        let mut pending: Vec<usize> = facts.load_calls.iter().flatten().copied().collect();
        let mut reached = Vec::new();
        while let Some(stmt) = pending.pop() {
            if needs[stmt].is_some() {
                continue;
            }
            needs[stmt] = Some(self.own_needs(&facts.body_uses[stmt], stmt));
            reached.push(stmt);
            for used in facts.body_uses[stmt].iter().filter(|u| u.called) {
                callers[used.decl].push(stmt);
                pending.push(used.decl);
            }
        }
        // A callee's needs are its callers' needs: repeat until none grows.
        while let Some(stmt) = reached.pop() {
            let Some(from) = needs[stmt].clone() else {
                continue;
            };
            for &caller in &callers[stmt] {
                if needs[caller].as_mut().is_some_and(|n| n.extend(&from)) {
                    reached.push(caller);
                }
            }
        }
        needs
    }

    /// file → the other files its load-time calls need loaded.
    pub(super) fn load_time_call_needs(&self) -> OrderedSets {
        let facts = self.call_facts();
        let needs = self.needs_by_callee(&facts);
        let mut out = OrderedSets::default();
        for (stmt, calls) in facts.load_calls.iter().enumerate() {
            let reader = self.stmt_file[stmt];
            for file in calls
                .iter()
                .filter_map(|&callee| needs[callee].as_ref())
                .flat_map(FileSet::files)
                .filter(|&file| file != reader)
            {
                out.add(reader, file);
            }
        }
        out
    }
}
