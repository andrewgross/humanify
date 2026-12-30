//! Entry files that only hand on another module: `module.exports = other()`.
//!
//! A package's `index.js` is often this one line, so every such file has one
//! structural hash, whatever package it is of. What sets it apart is the
//! module it hands on, so its hash is made from that module's, and its
//! package is that module's package.

use std::collections::HashMap;

use super::vendor_names::package_of_vendor_path;
use super::{FactoryRecord, NameSource, sha256_hex_prefix};
use crate::place::layout::VENDOR_DIR;

/// Per factory, the one its module hands on.
fn targets(factories: &[FactoryRecord]) -> Vec<Option<usize>> {
    let at: HashMap<&str, usize> = (factories.iter().enumerate())
        .map(|(i, f)| (f.factory_var.as_str(), i))
        .collect();
    (factories.iter().enumerate())
        .map(|(i, f)| {
            let target = at.get(f.hands_on.as_deref()?).copied()?;
            (target != i).then_some(target)
        })
        .collect()
}

/// The factories from `start` to the module at the end of the chain; None
/// when `start` hands on nothing, or the chain is a circle.
fn chain(targets: &[Option<usize>], start: usize) -> Option<Vec<usize>> {
    let mut out = vec![start];
    let mut at = start;
    while let Some(next) = targets[at] {
        if out.contains(&next) {
            return None;
        }
        out.push(next);
        at = next;
    }
    (out.len() > 1).then_some(out)
}

/// Give each entry file a hash made from the module it hands on.
pub(super) fn hash_by_target(factories: &mut [FactoryRecord]) {
    let targets = targets(factories);
    let hashes: Vec<Option<String>> = (0..factories.len())
        .map(|i| {
            let chain = chain(&targets, i)?;
            let (&end, entries) = chain.split_last()?;
            let end = factories[end].structural_hash.clone();
            Some(entries.iter().fold(end, |hash, _| {
                sha256_hex_prefix(format!("hands on {hash}"), 8)
            }))
        })
        .collect();
    for (factory, hash) in factories.iter_mut().zip(hashes) {
        if let Some(hash) = hash {
            factory.structural_hash = hash;
        }
    }
}

/// Name each entry file nothing but the model could name after the package
/// of the module it hands on. Returns how many had no name before.
pub fn name_by_target(factories: &mut [FactoryRecord]) -> usize {
    let targets = targets(factories);
    let mut named = 0;
    for i in 0..factories.len() {
        let source = factories[i].name_source;
        if !matches!(source, Some(NameSource::Fallback | NameSource::Llm)) {
            continue;
        }
        let Some(end) = chain(&targets, i).and_then(|c| c.last().copied()) else {
            continue;
        };
        let end = &factories[end];
        if matches!(
            end.name_source,
            None | Some(NameSource::Fallback | NameSource::Asset)
        ) {
            continue;
        }
        // A name can be a folder inside the package.
        let package = (end.name.as_deref())
            .and_then(|name| package_of_vendor_path(&format!("{VENDOR_DIR}/{name}/index.js")));
        if package.is_none() {
            continue;
        }
        named += usize::from(source == Some(NameSource::Fallback));
        let entry = &mut factories[i];
        entry.name = package;
        entry.name_source = Some(NameSource::Declared);
        entry.name_origin = Some(NameSource::Declared);
    }
    named
}

#[cfg(test)]
mod forwarders_test;
