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
//! A module with none of these marks stays joined to the one before it,
//! unless the previous release's run kept the two apart: a statement
//! whose prior module is certain is cut from the statements before it when
//! the prior put it in another module than the nearest such statement
//! before it ([`Carry`]). A start-up call and Bun's own
//! module wrapper are not a module's code: one build writes them, the
//! next does not. The glue between modules is only
//! their order in the chunk, so without that, deleting a marked module
//! upstream glues what followed it onto another module.
//!
//! A cut is made only on a mark or a prior's cut: two modules kept as
//! one cost nothing as long as they stay together, a wrong cut does.

use std::collections::{BTreeMap, BTreeSet};

use super::InputModules;
use super::analyse::{Boundary, Chunk, ModuleHelper, Stmt, StmtKind};
use super::graph::{Target, resolve_sym};

/// A statement key as the record spells it: its first 8 bytes in hex.
pub(super) fn record_key(key: &[u8; 32]) -> String {
    key[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// The previous release's modules, read by statement key.
pub(super) struct Carry {
    /// The prior modules that hold each key.
    holders: BTreeMap<String, BTreeSet<usize>>,
    /// The keys that stand once in the prior and once in this input.
    once: BTreeSet<String>,
}

impl Carry {
    /// `prior`'s modules over `chunks`' statements (none without a prior).
    pub(super) fn new(chunks: &[Chunk], prior: Option<&InputModules>) -> Carry {
        let mut holders: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
        let mut once = BTreeSet::new();
        let Some(prior) = prior else {
            return Carry { holders, once };
        };
        let mut here: BTreeMap<String, usize> = BTreeMap::new();
        for (c, chunk) in chunks.iter().enumerate() {
            for key in chunk.stmts.iter().flat_map(|st| code_of(chunks, c, st)) {
                *here.entry(record_key(key)).or_default() += 1;
            }
        }
        for (m, keys) in prior.modules.iter().enumerate() {
            for k in keys.iter().filter(|k| here.contains_key(*k)) {
                let first = !holders.contains_key(k);
                holders.entry(k.clone()).or_default().insert(m);
                if first && here[k] == 1 {
                    once.insert(k.clone());
                } else {
                    once.remove(k);
                }
            }
        }
        Carry { holders, once }
    }

    /// Per statement of chunk `c`, the prior module its code was in, when
    /// that is certain. Code that stands once in both releases names its
    /// module: that of every such key of the statement. Code that repeats
    /// names several; it was in the one of them that stands, in the
    /// prior's order, between the modules of the nearest settled
    /// statements before and after it, when only one does.
    fn prior_modules(&self, chunks: &[Chunk], c: usize) -> Vec<Option<usize>> {
        let keys: Vec<Vec<String>> = (chunks[c].stmts.iter())
            .map(|st| code_of(chunks, c, st).iter().map(record_key).collect())
            .collect();
        let mut settled: Vec<Option<usize>> = keys.iter().map(|k| self.by_unique_code(k)).collect();
        loop {
            let after = nearest(settled.iter().rev());
            let mut found = Vec::new();
            for (i, before) in nearest(settled.iter()).into_iter().enumerate() {
                if settled[i].is_none()
                    && let (Some(lo), Some(hi)) = (before, after[settled.len() - 1 - i])
                    && let Some(m) = self.only_holder_within(&keys[i], lo, hi)
                {
                    found.push((i, m));
                }
            }
            if found.is_empty() {
                return settled;
            }
            for (i, m) in found {
                settled[i] = Some(m);
            }
        }
    }

    fn by_unique_code(&self, keys: &[String]) -> Option<usize> {
        let mut known = (keys.iter())
            .filter(|k| self.once.contains(*k))
            .filter_map(|k| self.holders[k].first().copied());
        let first = known.next()?;
        known.all(|m| m == first).then_some(first)
    }

    /// The one prior module of `lo..=hi` that holds every key of `keys`
    /// the prior knows.
    fn only_holder_within(&self, keys: &[String], lo: usize, hi: usize) -> Option<usize> {
        if lo > hi {
            return None;
        }
        let mut known = keys.iter().filter_map(|k| self.holders.get(k));
        let first = known.next()?;
        let rest: Vec<&BTreeSet<usize>> = known.collect();
        let mut fits = (first.range(lo..=hi)).filter(|m| rest.iter().all(|held| held.contains(m)));
        let only = fits.next()?;
        fits.next().is_none().then_some(*only)
    }
}

/// Per statement, the nearest settled one's module up to and with it.
fn nearest<'s>(settled: impl Iterator<Item = &'s Option<usize>>) -> Vec<Option<usize>> {
    settled
        .scan(None, |last, now| {
            *last = now.or(*last);
            Some(*last)
        })
        .collect()
}

/// The keys of a statement's own code: of the statements inside a module
/// Bun wrapped in its own init, else of the statement
/// ([`Stmt::code`]).
fn code_of<'c>(chunks: &'c [Chunk], c: usize, st: &'c Stmt) -> &'c [[u8; 32]] {
    match &st.wrapped {
        Some(inside) if wrapped_by(chunks, c, &st.kind) == Some(ModuleHelper::Esm) => inside,
        _ => &st.code,
    }
}

/// A chunk's modules: which one each statement belongs to, and each
/// module's key.
pub(super) struct Modules {
    /// Per statement, its module (0 for the first).
    pub of: Vec<usize>,
    /// Per module, the hash of its statements' keys in order (imports and
    /// exports left out): equal for one module of two builds wherever
    /// Bun put it.
    pub keys: Vec<[u8; 32]>,
    /// Cuts made because the prior kept two modules apart.
    pub carried: usize,
}

/// A lazy chunk whose init is written as one init per module: it holds
/// more than one module and one of them has code that runs in the init.
pub(super) struct Split {
    pub modules: Modules,
    /// The modules with code that runs in the init, in order.
    pub with_init: Vec<usize>,
}

/// Every chunk cut into modules.
pub(super) fn cut_all(chunks: &[Chunk], carry: &Carry) -> Vec<Modules> {
    (0..chunks.len()).map(|c| cut(chunks, c, carry)).collect()
}

/// The record of `cuts`: per module, the keys of its own code
/// ([`code_of`]), chunk by chunk.
pub(super) fn record(chunks: &[Chunk], cuts: &[Modules]) -> InputModules {
    let mut modules = Vec::new();
    for (c, (chunk, cut)) in chunks.iter().zip(cuts).enumerate() {
        let mut keys: Vec<Vec<String>> = vec![Vec::new(); cut.keys.len()];
        for (st, m) in chunk.stmts.iter().zip(&cut.of) {
            keys[*m].extend(code_of(chunks, c, st).iter().map(record_key));
        }
        modules.extend(keys.into_iter().filter(|k| !k.is_empty()));
    }
    InputModules { modules }
}

/// Per chunk, its [`Split`] when it has an init (`needs_init`) and more
/// than one module runs code in it (`moved`, per statement).
pub(super) fn splits(
    cuts: Vec<Modules>,
    needs_init: &[bool],
    moved: &[Vec<bool>],
) -> Vec<Option<Split>> {
    cuts.into_iter()
        .enumerate()
        .map(|(c, modules)| {
            if !needs_init[c] {
                return None;
            }
            let mut with_init: Vec<usize> = modules
                .of
                .iter()
                .zip(&moved[c])
                .filter(|(_, m)| **m)
                .map(|(of, _)| *of)
                .collect();
            with_init.dedup();
            (modules.keys.len() > 1 && !with_init.is_empty())
                .then_some(Split { modules, with_init })
        })
        .collect()
}

/// Cut chunk `c` into modules (see the module doc).
fn cut(chunks: &[Chunk], c: usize, carry: &Carry) -> Modules {
    let chunk = &chunks[c];
    let mut of = Vec::with_capacity(chunk.stmts.len());
    let mut module = 0usize;
    // Statements of code (not imports or exports) in the current module,
    // and whether they are only its export table.
    let mut code = 0usize;
    let mut only_table = false;
    let mut after_wrapper = false;
    let mut prev_removed = false;
    // The prior module of the nearest statement before, in this module,
    // that the prior knows.
    let mut last_prior: Option<usize> = None;
    let mut carried = 0usize;
    let priors = carry.prior_modules(chunks, c);
    for (st, prior) in chunk.stmts.iter().zip(priors) {
        let removed = matches!(st.kind, StmtKind::Removed);
        let marked = code > 0
            && match st.boundary {
                Boundary::ExportTable => true,
                Boundary::ExternalImport => !prev_removed && !only_table,
                Boundary::None => after_wrapper && !removed,
            };
        let kept_apart = code > 0 && matches!((last_prior, prior), (Some(a), Some(b)) if a != b);
        if marked || kept_apart {
            carried += usize::from(!marked);
            module += 1;
            code = 0;
            only_table = false;
            last_prior = None;
        }
        if prior.is_some() {
            last_prior = prior;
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
    Modules { of, keys, carried }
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
