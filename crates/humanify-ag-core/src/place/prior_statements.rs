//! The previous release's statements, by hash and by name, as its split
//! ledger records them. The naming stage and the marker split both ask.

use std::collections::{HashMap, HashSet};

use crate::place::ledger::{FossilLedgerModule, StableSplitLedger};

/// Statement hash → `Some(the one prior file holding it)`, or `None` when
/// the prior held it in different files (no evidence). The ONE reading of
/// "which prior file did this statement live in" in the marker split: the
/// trail's `priorFile`, the keep-module step and the keep-statement step
/// share it. It reads the prior's per-statement layout (`hashes` +
/// `order`, the files the statements were actually written to).
/// A ledger without that layout, or whose layout never wrote a file one
/// of its modules names (the split always writes a module's init to the
/// module's file, so only a hand-edited ledger reads so), falls back to
/// its modules' files.
pub(crate) fn prior_hash_files<'p>(
    prior: Option<&'p StableSplitLedger>,
    prior_modules: &'p [FossilLedgerModule],
) -> HashMap<&'p str, Option<&'p str>> {
    let mut out: HashMap<&str, Option<&str>> = HashMap::new();
    let mut note = |h: &'p str, file: &'p str| match out.get(h) {
        None => {
            out.insert(h, Some(file));
        }
        Some(Some(cur)) if *cur != file => {
            out.insert(h, None);
        }
        Some(_) => {}
    };
    let layout = prior
        .filter(|p| layout_is_usable(p, prior_modules))
        .and_then(|p| p.hashes.as_deref().map(|h| (h, p.order.as_slice())));
    match layout {
        Some((hashes, order)) => {
            for (h, file) in hashes.iter().zip(order) {
                note(h, file);
            }
        }
        None => {
            for m in prior_modules {
                for h in &m.hashes {
                    note(h, &m.file);
                }
            }
        }
    }
    out
}

/// Name → the hash of the one prior statement that declares it, read from
/// the prior ledger's emitted layout (`emitNames` + `emitHashes`, the
/// names as shipped).
pub(crate) fn prior_name_hashes(prior: Option<&StableSplitLedger>) -> HashMap<&str, Option<&str>> {
    let mut out: HashMap<&str, Option<&str>> = HashMap::new();
    let Some((names, hashes)) =
        prior.and_then(|p| p.emit_names.as_ref().zip(p.emit_hashes.as_ref()))
    else {
        return out;
    };
    if names.len() != hashes.len() {
        return out;
    }
    for (slot, h) in names.iter().zip(hashes) {
        for n in slot
            .as_deref()
            .unwrap_or("")
            .split(',')
            .filter(|n| !n.is_empty())
        {
            out.entry(n)
                .and_modify(|cur| *cur = None)
                .or_insert(Some(h.as_str()));
        }
    }
    out
}

/// Does the prior ledger carry a per-statement layout this run can read:
/// a hash per statement, and every file its modules name actually written?
pub(crate) fn layout_is_usable(
    prior: &StableSplitLedger,
    prior_modules: &[FossilLedgerModule],
) -> bool {
    let Some(hashes) = prior.hashes.as_deref() else {
        return false;
    };
    if hashes.is_empty() || hashes.len() != prior.order.len() {
        return false;
    }
    let written: HashSet<&str> = prior.order.iter().map(String::as_str).collect();
    prior_modules
        .iter()
        .all(|m| written.contains(m.file.as_str()))
}
