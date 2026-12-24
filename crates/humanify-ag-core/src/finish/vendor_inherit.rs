//! Cross-release reuse of vendored library bodies.
//!
//! humanify does not name vendored library files, so Bun's minifier reroll
//! of every local reaches the emitted tree unchanged. When the prior
//! release's file at the same path is the SAME PROGRAM, its bytes are
//! written instead, and the file leaves the diff.
//!
//! The key is the whole safety argument: the literal-PRESERVING,
//! rename-invariant structural signature of the whole file (the canonical
//! serializer under `hash::forms::IDENTITY_KEY`), not
//! the manifest's blurred `structuralHash`. Require paths stay IN the key,
//! so a match is drop-in bytes. A file that does not parse is never
//! inherited.
//!
//! Kill switch: `--disable vendor-inherit` (the caller passes no prior
//! tree).

use std::cell::OnceCell;

use oxc_allocator::Allocator;

use crate::hash::forms::IDENTITY_KEY;
use crate::hash::serialize::{SymbolTables, canonical_serialize};
use crate::ingest::{Ingest, program_estree_json};
use crate::prior_tree::PriorFiles;
use crate::rename::prior_names::PriorNameRule;

/// The kill-switch name (`VENDOR_INHERIT_SWITCH`).
pub const VENDOR_INHERIT_SWITCH: &str = "vendor-inherit";

/// `VendorInheritStats`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VendorInheritStats {
    /// Files that had a prior counterpart and were compared.
    pub considered: usize,
    /// Files written with the prior release's bytes.
    pub inherited: usize,
    /// Files that are the prior's program but whose prior text declares a
    /// name the previous run left as the minifier wrote it
    /// (`rename::prior_names`): this run's text is written.
    pub refused: usize,
}

/// The rename-invariant, literal-preserving signature of a whole file, or
/// None when it does not parse.
pub(crate) fn file_signature(code: &str) -> Option<String> {
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, code);
    if !ingest.errors.is_empty() {
        return None;
    }
    let tables = SymbolTables::build(ingest.semantic());
    let json = program_estree_json(ingest.program);
    Some(canonical_serialize(&json, &tables, &IDENTITY_KEY).hash)
}

/// A text and its signature, worked out when first asked for. Signing a
/// whole bundle takes seconds, so a text that several steps check is
/// handed on with its signature.
#[derive(Clone, Debug)]
pub struct SignedText {
    text: String,
    signature: OnceCell<Option<String>>,
}

impl SignedText {
    pub fn new(text: String) -> SignedText {
        SignedText {
            text,
            signature: OnceCell::new(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// `rewritten`, signed, when it is this text's program; None when it
    /// is another one or either text does not parse.
    pub(crate) fn same_program_in(&self, rewritten: String) -> Option<SignedText> {
        let (known, text) = (self.signature.get().cloned(), self.text.as_str());
        let (before, after) = crate::par::join(
            || known.unwrap_or_else(|| file_signature(text)),
            || file_signature(&rewritten),
        );
        let before = self.signature.get_or_init(|| before);
        (before.is_some() && after == *before).then(|| SignedText {
            text: rewritten,
            signature: OnceCell::from(after),
        })
    }
}

/// The text with every identifier-shaped run removed (`skeleton`): a
/// rename rewrites only such runs, so differing skeletons can never be
/// reconciled by one — the cheap necessary condition before two parses.
fn skeleton(code: &str) -> String {
    let bytes = code.as_bytes();
    let mut out = String::with_capacity(code.len());
    let mut i = 0;
    let is_start = |b: u8| b.is_ascii_alphabetic() || b == b'_' || b == b'$';
    let is_part = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$';
    let mut run_from = 0;
    while i < bytes.len() {
        if is_start(bytes[i]) {
            out.push_str(&code[run_from..i]);
            while i < bytes.len() && is_part(bytes[i]) {
                i += 1;
            }
            run_from = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&code[run_from..]);
    out
}

/// Whether `prior` may replace `fresh`: identical, or the same program
/// under a renaming of its bindings.
pub fn same_program(prior: &str, fresh: &str) -> bool {
    if prior == fresh {
        return true;
    }
    if skeleton(prior) != skeleton(fresh) {
        return false;
    }
    match file_signature(prior) {
        None => false,
        Some(sig) => file_signature(fresh).is_some_and(|f| f == sig),
    }
}

/// `createVendorBodyInheritor(priorRoot)` — over the prior release's
/// tree (the one holding `vendor/`).
pub struct VendorBodyInheritor<'p> {
    prior: &'p PriorFiles,
    rule: &'p PriorNameRule,
    stats: VendorInheritStats,
}

/// Whether a text declares a binding under a name the rule refuses.
fn declares_refused_name(code: &str, rule: &PriorNameRule) -> bool {
    if *rule == PriorNameRule::NoPrior {
        return false;
    }
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, code);
    ingest
        .semantic()
        .scoping()
        .symbol_names()
        .any(|name| rule.refuses(name))
}

impl<'p> VendorBodyInheritor<'p> {
    pub fn new(prior: &'p PriorFiles, rule: &'p PriorNameRule) -> VendorBodyInheritor<'p> {
        VendorBodyInheritor {
            prior,
            rule,
            stats: VendorInheritStats::default(),
        }
    }

    /// `bytesFor(relPath, fresh)`: the prior bytes when the prior tree holds
    /// the same program at the same path, else `fresh`.
    pub fn bytes_for(&mut self, rel_path: &str, fresh: String) -> String {
        // readFileSync(…, "utf-8"): invalid sequences become U+FFFD.
        let Some(prior) = self.prior.text_lossy(rel_path) else {
            return fresh;
        };
        let prior = prior.into_owned();
        self.stats.considered += 1;
        if prior == fresh {
            return fresh;
        }
        if same_program(&prior, &fresh) {
            // The prior's bytes would bring its leftover names back
            // whatever this run named them.
            if declares_refused_name(&prior, self.rule) {
                self.stats.refused += 1;
                return fresh;
            }
            self.stats.inherited += 1;
            return prior;
        }
        fresh
    }

    pub fn stats(&self) -> VendorInheritStats {
        self.stats
    }
}

#[cfg(test)]
mod vendor_inherit_test;
