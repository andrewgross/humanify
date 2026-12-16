//! Cutting a chunk back into the source modules Bun pasted into it.
//!
//! Bun writes a chunk as whole source modules in source order. What marks
//! where one ends and the next starts, read from the chunk alone:
//!
//! - a module's export table (`var ns = {}; __export(ns, {…})`) is the
//!   first thing Bun writes for it;
//! - a module without one starts at its first import of something that
//!   is not a chunk (a Node built-in, a package), which Bun keeps in
//!   place;
//! - a module Bun wrapped in its own `__esm` init ends with that init.
//!
//! A module with none of these marks stays joined to the one before it.
//! A cut is made only on a mark: two modules kept as one cost nothing
//! as long as they stay together, a wrong cut does.

use super::analyse::{Boundary, Chunk, ModuleHelper, StmtKind};
use super::graph::{Target, resolve_sym};

/// A chunk's modules: which one each statement belongs to, and each
/// module's key.
pub(super) struct Modules {
    /// Per statement, its module (0 for the first).
    pub of: Vec<usize>,
    /// Per module, the hash of its statements' keys in order (imports and
    /// exports left out): equal for one module of two builds wherever
    /// Bun put it.
    pub keys: Vec<[u8; 32]>,
}

/// A lazy chunk whose init is written as one init per module: more than
/// one of its modules has code that runs in the init.
pub(super) struct Split {
    pub modules: Modules,
    /// The modules with code that runs in the init, in order.
    pub with_init: Vec<usize>,
}

/// Per chunk, its [`Split`] when it has an init (`needs_init`) and more
/// than one module runs code in it (`moved`, per statement).
pub(super) fn splits(
    chunks: &[Chunk],
    needs_init: &[bool],
    moved: &[Vec<bool>],
) -> Vec<Option<Split>> {
    (0..chunks.len())
        .map(|c| {
            if !needs_init[c] {
                return None;
            }
            let modules = cut(chunks, c);
            let mut with_init: Vec<usize> = modules
                .of
                .iter()
                .zip(&moved[c])
                .filter(|(_, m)| **m)
                .map(|(of, _)| *of)
                .collect();
            with_init.dedup();
            (with_init.len() > 1).then_some(Split { modules, with_init })
        })
        .collect()
}

/// Cut chunk `c` into modules (see the module doc).
fn cut(chunks: &[Chunk], c: usize) -> Modules {
    let chunk = &chunks[c];
    let mut of = Vec::with_capacity(chunk.stmts.len());
    let mut module = 0usize;
    // Statements of code (not imports or exports) in the current module,
    // and whether they are only its export table.
    let mut code = 0usize;
    let mut only_table = false;
    let mut after_wrapper = false;
    let mut prev_removed = false;
    for st in &chunk.stmts {
        let removed = matches!(st.kind, StmtKind::Removed);
        let starts = code > 0
            && match st.boundary {
                Boundary::ExportTable => true,
                Boundary::ExternalImport => !prev_removed && !only_table,
                Boundary::None => after_wrapper && !removed,
            };
        if starts {
            module += 1;
            code = 0;
            only_table = false;
        }
        if st.boundary == Boundary::ExportTable {
            only_table = code == 0;
        } else if !removed && code > 1 {
            only_table = false;
        }
        if !removed {
            code += 1;
            after_wrapper = is_wrapper(chunks, c, &st.kind);
        }
        prev_removed = removed;
        of.push(module);
    }
    let keys = (0..=module)
        .map(|m| {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            chunk
                .stmts
                .iter()
                .zip(&of)
                .filter(|(st, at)| **at == m && !matches!(st.kind, StmtKind::Removed))
                .for_each(|(st, _)| h.update(st.key));
            h.finalize().into()
        })
        .collect();
    Modules { of, keys }
}

/// Statements, over every chunk, that are a module Bun wrapped with
/// `helper`.
pub(super) fn wrapper_count(chunks: &[Chunk], helper: ModuleHelper) -> usize {
    (0..chunks.len())
        .map(|c| {
            chunks[c]
                .stmts
                .iter()
                .filter(|st| wrapped_by(chunks, c, &st.kind) == Some(helper))
                .count()
        })
        .sum()
}

/// `var x = h(…)` with `h` Bun's `__esm` or `__commonJS` helper: a
/// module Bun wrapped in its own init, which ends there.
fn is_wrapper(chunks: &[Chunk], c: usize, kind: &StmtKind) -> bool {
    wrapped_by(chunks, c, kind).is_some()
}

/// The Bun helper a `var x = h(…)` statement wraps a module with.
fn wrapped_by(chunks: &[Chunk], c: usize, kind: &StmtKind) -> Option<ModuleHelper> {
    let StmtKind::Var(ds) = kind else {
        return None;
    };
    ds.iter().filter_map(|d| d.factory_call).find_map(|helper| {
        let Ok(Target::Sym(hc, hs)) = resolve_sym(chunks, c, helper) else {
            return None;
        };
        chunks[hc].stmts.iter().find_map(|st| match &st.kind {
            StmtKind::Var(hd) => hd
                .iter()
                .find(|d| d.names.contains(&hs))
                .and_then(|d| d.module_helper),
            _ => None,
        })
    })
}
