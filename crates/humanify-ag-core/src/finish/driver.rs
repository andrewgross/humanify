//! The finishing stage over the output tree, in order: the finish
//! passes (the Bun re-link among them), the post-split reconcile, the
//! bundle carry.
//!
//! The tree, the ledger and `.humanify/humanified.js` are already in the
//! [`OutputTree`]; everything here rewrites
//! the tree's files in memory, and the shell writes the result once.
//! [`finish_split_output`] then [`reconcile_post_split`] — the reconcile
//! runs only when the finish succeeded (an error ends the stage). The
//! reconcile's renames are settled with the bundle before a file is
//! written: one name per binding in the files, the bundle and the ledger.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::error::FileError;
use crate::modules::vendor_names::BunModulesManifest;
use crate::output_tree::{OutputTree, TreeFile};
use crate::place::layout::METADATA_DIR;
use crate::rename::eligibility::{Eligibility, NeverRename};
use crate::rename::name_profile::NameProfile;
use crate::rename::prior_names::PriorNameRule;
use crate::unpack::bun::{BUN_MODULES_MANIFEST, VENDOR_DIR};

use super::carry::{CarryResult, carry_renames_into_bundle};
use super::export_names::exports_under_old_key;
use super::reconcile::{
    Denied, ExportKey, FileReads, PostSplitResult, Reconciled, reconcile_files,
};

use super::relink::{
    FactoryLookup, RelinkError, VendorBridge, relink_factory_references, wrap_extracted_factory,
};
use super::scaffold::{detect_external_packages, write_runnable_scaffold};
use super::using::UsingTreeError;
use super::vendor_inherit::{SignedText, VendorBodyInheritor};

#[cfg(test)]
mod driver_test;

/// The finishing kill switches (`--disable` names).
#[derive(Clone, Copy, Debug, Default)]
pub struct FinishSwitches {
    /// `vendor-inherit`.
    pub vendor_inherit_disabled: bool,
    /// `post-split-reconcile`.
    pub post_split_reconcile_disabled: bool,
}

/// What the stage is given.
pub struct FinishInput<'a> {
    /// The runnable emit's file map keys, in emission order — None when the
    /// review tree was written instead (`--split-pure` or a decline).
    pub runnable: Option<&'a [String]>,
    /// The prior release's tree (`--prior-version`), read by the shell.
    pub prior: Option<&'a crate::prior_tree::PriorTree>,
    /// Bundle name to the previous release's files that declared it.
    pub prior_names: Option<&'a std::collections::HashMap<String, Vec<String>>>,
    /// The input bundle (its directory resolves installed versions).
    pub input_file: &'a Path,
    /// The working directory the shell read: a relative `input_file`
    /// resolves against it.
    pub working_dir: &'a Path,
    pub switches: FinishSwitches,
    /// The run's resolved vendor bridges: the vendor bodies'
    /// app-scope reads as (raw name → owner file + live accessor), which
    /// the split computed from the manifest's capture records. Empty for
    /// review trees, declines and bundles without captures.
    pub bridges: Vec<VendorBridge>,
    /// The run's minifier name profile (the post-split reconcile's
    /// shape questions; `rename::name_profile`).
    pub name_profile: NameProfile,
    /// The run's never-rename lists (the post-split reconcile's
    /// eligibility — the SAME lists the naming stage used;
    /// docs/plugin-spec.md I21).
    pub never_rename: NeverRename,
    /// The run's interop helpers (the relink's helper file —
    /// `toolchain::InteropHelpers`, P8).
    pub interop: crate::toolchain::InteropHelpers,
    /// The run's bundle layout (the bundle carry's wrapper body —
    /// `toolchain::BundleLayout`, P9).
    pub layout: crate::toolchain::BundleLayout,
    /// The vendor record THIS run's unpack adapter wrote (None when it
    /// wrote none) — the re-link's only source (toolchain review R6).
    pub vendor_record: Option<&'a BunModulesManifest>,
    /// Every path the split wrote (the tree), so a vendor-folder file the
    /// split placed is never mistaken for an earlier run's leftover.
    pub split_files: Vec<&'a str>,
    /// The embedded files the linked input reads by path (a Bun
    /// code-split app's `file` imports): a runnable tree carries
    /// each under `embedded/`. Empty for every other input.
    pub embedded_files: &'a [crate::unpack::chunk_link::EmbeddedFile],
    /// The system `diff` the post-split reconcile aligns with, handed in
    /// by the shell (`humanify_ag_io::diff`): core runs no process.
    pub differ: &'a dyn crate::naming::reconcile::hunks::Differ,
    /// What the files that hold a startup function in pieces hold
    /// (`reconcile::written_statements`): the post-split reconcile
    /// locates a rename in such a file by them.
    pub pieces: std::collections::HashMap<String, Vec<super::reconcile::WrittenStatement>>,
}

/// The vendor record as the finish reads it (`BunModulesManifest`).
struct Manifest {
    runtime_file: Option<String>,
    /// (fileName, runtimeIdentifier), manifest order.
    factories: Vec<(String, Option<String>)>,
}

/// The vendor record THIS run's adapter wrote, as the re-link reads it:
/// None when the run wrote none, when its stamp is not a registered
/// vendor-record adapter's (`UnpackAdapter::of_vendor_record_stamp` — a new
/// vendor-extracting adapter is accepted by registering it, never by
/// editing a list here; docs/plugin-spec.md I14), or when it is
/// factory-less.
///
/// The record comes from the run, never from the output folder: the finish
/// used to read whatever `vendor/_bun-modules.json` sat there, and nothing
/// clears that folder, so a run into the folder of an EARLIER run re-linked
/// the earlier run's vendor files (toolchain review R6).
fn this_runs_manifest(record: Option<&BunModulesManifest>) -> Option<Manifest> {
    let record = record?;
    crate::unpack::UnpackAdapter::of_vendor_record_stamp(&record.adapter)?;
    let factories: Vec<(String, Option<String>)> = record
        .factories
        .iter()
        .map(|e| (e.file_name.clone(), e.runtime_identifier.clone()))
        .collect();
    if factories.is_empty() {
        return None;
    }
    Some(Manifest {
        runtime_file: record.runtime_file.clone(),
        factories,
    })
}

/// Files under the output folder's `vendor/` that THIS run did not write —
/// neither its vendor record (and the files it lists) nor the split's
/// tree. They can only be left from an earlier run into the same folder.
/// The finish never re-links, rewrites or deletes them (they may be the
/// user's); it names them so nobody mistakes them for this run's output.
/// A folder that cannot be listed is skipped.
fn leftover_vendor_files(
    tree: &OutputTree,
    record: Option<&BunModulesManifest>,
    split_files: &[&str],
) -> Vec<String> {
    let output_dir = tree.root();
    let mut written: HashSet<String> = split_files.iter().map(|f| (*f).to_string()).collect();
    if let Some(r) = record {
        written.insert(format!("{VENDOR_DIR}/{BUN_MODULES_MANIFEST}"));
        written.extend(r.factories.iter().map(|e| e.file_name.clone()));
    }
    let mut leftovers = Vec::new();
    let mut stack = vec![output_dir.join(VENDOR_DIR)];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = tree.list(&dir) else {
            continue;
        };
        for entry in entries {
            let path = dir.join(&entry.name);
            if entry.leads_to_dir {
                stack.push(path);
                continue;
            }
            let rel = crate::libdetect::relative_posix(output_dir, &path);
            if !written.contains(&rel) {
                leftovers.push(rel);
            }
        }
    }
    leftovers.sort();
    leftovers
}

/// The loud line for [`leftover_vendor_files`].
fn leftover_warning(leftovers: &[String]) -> String {
    let shown: Vec<&str> = leftovers.iter().take(5).map(String::as_str).collect();
    format!(
        "WARNING — {} file(s) under {VENDOR_DIR}/ were not written by this run (left from an \
         earlier run into this output folder?); they are not part of this tree and were left \
         untouched, not re-linked — use an empty output folder for a clean tree: {}{}",
        leftovers.len(),
        shown.join(", "),
        if leftovers.len() > shown.len() {
            ", …"
        } else {
            ""
        }
    )
}

/// `runnableEntryFile(files)`: the first key matching `/^_*index\.js$/`.
pub fn runnable_entry_file(keys: &[String]) -> String {
    keys.iter()
        .find(|k| {
            k.strip_suffix("index.js")
                .is_some_and(|lead| lead.bytes().all(|b| b == b'_'))
        })
        .cloned()
        .unwrap_or_else(|| "index.js".into())
}

/// Why the finishing stage failed (the CLI's "Post-split step failed").
#[derive(Debug, thiserror::Error)]
pub enum FinishError {
    /// Reading, writing or making a file or directory failed.
    #[error(transparent)]
    File(#[from] FileError),
    /// One file of the tree could not be re-linked.
    #[error("{file}: {source}")]
    Relink { file: String, source: RelinkError },
    /// The `using` desugar failed.
    #[error(transparent)]
    Using(#[from] UsingTreeError),
    /// The split ledger is not valid JSON.
    #[error("{}: {source}", path.display())]
    Ledger {
        path: PathBuf,
        source: serde_json::Error,
    },
}

/// What the stage did (its progress lines, in order).
#[derive(Debug, Default)]
pub struct FinishReport {
    pub messages: Vec<String>,
    /// The per-file library-import names.
    pub library_names: Option<super::library_names::LibraryNamesReport>,
}

impl FinishInput<'_> {
    /// Which of the prior tree's names the finish brings back nowhere:
    /// the naming stage's own rule, read from the same record.
    fn prior_name_rule(&self) -> PriorNameRule {
        match self.prior {
            None => PriorNameRule::NoPrior,
            Some(prior) => PriorNameRule::of_previous_tree(
                prior.files.text(crate::layout_record::LAYOUT_PATH),
                self.name_profile,
            ),
        }
    }
}

/// `relinkBunModules(outputDir, manifest, splitFiles, { priorRoot })`.
fn relink_bun_modules(
    tree: &mut OutputTree,
    manifest: &Manifest,
    split_files: &[String],
    prior: Option<(&crate::prior_tree::PriorFiles, &PriorNameRule)>,
    bridges: &[VendorBridge],
    interop: crate::toolchain::InteropHelpers,
    report: &mut FinishReport,
) -> Result<(), FinishError> {
    let lookup: FactoryLookup = manifest
        .factories
        .iter()
        .filter_map(|(file, id)| id.clone().map(|id| (id, file.clone())))
        .collect();
    tree.put_rel(&interop.runtime_file(), interop.relink_runtime());
    let mut inherit = prior.map(|(files, rule)| VendorBodyInheritor::new(files, rule));
    let mut bridged_reads = 0usize;
    for (file_name, _) in &manifest.factories {
        let abs = tree.root().join(file_name);
        let body = tree.read_lossy(&abs)?;
        let (rendered, bridged) = wrap_extracted_factory(
            &body, file_name, &lookup, bridges, interop,
        )
        .map_err(|source| FinishError::Relink {
            file: file_name.clone(),
            source,
        })?;
        bridged_reads += bridged;
        let bytes = match inherit.as_mut() {
            Some(i) => i.bytes_for(file_name, rendered),
            None => rendered,
        };
        tree.put(abs, bytes);
    }
    if bridged_reads > 0 {
        report.messages.push(format!(
            "Vendor bridge: {bridged_reads} app-scope read{} resolved through {} owner binding{}",
            if bridged_reads == 1 { "" } else { "s" },
            bridges.len(),
            if bridges.len() == 1 { "" } else { "s" },
        ));
    }
    if let Some(i) = &inherit {
        let s = i.stats();
        let refused = match s.refused {
            0 => String::new(),
            n => format!("; {n} not inherited: the prior file holds a name left minified"),
        };
        report.messages.push(format!(
            "vendor bodies: inherited {}/{} unchanged libraries from the prior release{refused}",
            s.inherited, s.considered
        ));
    }
    for rel in split_files {
        let abs = tree.root().join(rel);
        let code = tree.read_lossy(&abs)?;
        let out =
            relink_factory_references(&code, rel, &lookup).map_err(|e| FinishError::Relink {
                file: rel.clone(),
                source: e.into(),
            })?;
        tree.put(abs, out);
    }
    if let Some(runtime) = &manifest.runtime_file {
        let path = tree.root().join(runtime);
        tree.remove(&path);
    }
    Ok(())
}

/// `finishSplitOutput`: re-link, then (runnable only) the `using`
/// desugar and the scaffold. Returns whether a Bun re-link ran.
pub fn finish_split_output(
    input: &FinishInput<'_>,
    tree: &mut OutputTree,
    report: &mut FinishReport,
) -> Result<bool, FinishError> {
    let manifest = this_runs_manifest(input.vendor_record);
    let leftovers = leftover_vendor_files(tree, input.vendor_record, &input.split_files);
    if !leftovers.is_empty() {
        report.messages.push(leftover_warning(&leftovers));
    }
    if let (Some(runnable), Some(manifest)) = (input.runnable, manifest.as_ref()) {
        // The inherit reads a prior tree that has a vendor manifest.
        let inherit_from = if input.switches.vendor_inherit_disabled {
            None
        } else {
            input
                .prior
                .filter(|p| p.has_vendor_manifest())
                .map(|p| &p.files)
        };
        let prior_rule = input.prior_name_rule();
        let inherit_from = inherit_from.map(|files| (files, &prior_rule));
        {
            // The finish's constituents were dark (docs/perf-inventory.md
            // item 3: 40 s serial per with-prior hop, no internal spans) —
            // a span each for relink, the using desugar, the scaffold,
            // then (in reconcile_post_split) the ledger read, the
            // per-file reconcile, the apply and the carry.
            let _ph = crate::profiling::phase("split:finish:relink");
            relink_bun_modules(
                tree,
                manifest,
                runnable,
                inherit_from,
                &input.bridges,
                input.interop,
                report,
            )?;
        }
        report.messages.push(format!(
            "Re-linked {} Bun factory module(s) into the runnable graph",
            manifest.factories.len()
        ));
    }
    if input.runnable.is_none()
        && let Some(runtime) = manifest.as_ref().and_then(|m| m.runtime_file.as_ref())
    {
        let path = tree.root().join(runtime);
        tree.remove(&path);
    }
    if let Some(runnable) = input.runnable {
        let desugared = {
            let _ph = crate::profiling::phase("split:finish:desugar-using");
            super::using::desugar_using_in_tree(tree)?
        };
        report
            .messages
            .push(super::using::desugar_summary(tree.root(), desugared));
        let entry = runnable_entry_file(runnable);
        let externals = {
            let _ph = crate::profiling::phase("split:finish:scaffold");
            let externals = detect_external_packages(tree)?;
            write_runnable_scaffold(
                tree,
                &entry,
                &externals,
                input.input_file.parent(),
                input.working_dir,
            );
            externals
        };
        if !input.embedded_files.is_empty() {
            let copied = super::scaffold::write_embedded_files(tree, input.embedded_files);
            report.messages.push(format!(
                "Embedded files: {copied} copied to {}/ (the linked program reads them by path)",
                crate::unpack::chunk_link::EMBEDDED_DIR
            ));
        }
        let deps = if externals.is_empty() {
            "no external deps".to_string()
        } else {
            let shown: Vec<&str> = externals.iter().take(6).map(String::as_str).collect();
            format!(
                "{} external dep(s): {}{}",
                externals.len(),
                shown.join(", "),
                if externals.len() > 6 { ", …" } else { "" }
            )
        };
        report.messages.push(format!(
            "Runnable scaffold: run.cjs + package.json ({deps}) — `npm install && node run.cjs [arguments]`"
        ));
    }
    Ok(input.runnable.is_some() && manifest.is_some())
}

/// The finishing stage, in order:
/// [`finish_split_output`], then — only when it succeeded — the post-split
/// reconcile + bundle carry. Returns whether a Bun re-link ran; an Err is
/// the CLI's "Post-split step failed" (the tree stays on disk). The ONE
/// owner of this order: the pipeline and the `finish` verb both call it.
pub fn finish_stage(
    input: &FinishInput<'_>,
    tree: &mut OutputTree,
    report: &mut FinishReport,
) -> Result<(bool, Option<ReconcileReport>), FinishError> {
    let relinked = finish_split_output(input, tree, report)?;
    // Each split file names its own library imports (`path`, not the
    // bundle-wide `pathModule54`) on the FINAL text, before
    // the reconcile reads it against a prior tree that went through the
    // same pass.
    let library_names = {
        let _ph = crate::profiling::phase("split:finish:library-names");
        super::library_names::name_library_imports_in_tree(
            tree,
            &input.split_files,
            prior_names(input),
            input.never_rename,
            input.name_profile,
        )?
    };
    report.messages.push(library_names.message());
    report.library_names = Some(library_names);
    let prior_rule = input.prior_name_rule();
    let reconciled = reconcile_post_split(
        tree,
        input.prior.map(|p| &p.files),
        input.switches,
        PostSplitRules {
            name_profile: input.name_profile,
            prior_names: &prior_rule,
            never_rename: input.never_rename,
            differ: input.differ,
            pieces: &input.pieces,
        },
        input.layout,
        report,
    )?;
    if let Some(prior) = input.prior {
        let _ph = crate::profiling::phase("split:finish:alias-restore");
        let carried = reconciled.as_ref().and_then(|r| r.carry.as_ref());
        let restored = super::alias_restore::restore_import_aliases(
            tree,
            &input.split_files,
            &prior.files,
            (input.never_rename, input.name_profile),
            (input.layout, carried.and_then(|c| c.code.as_ref())),
            &input.pieces,
        )?;
        report.messages.push(restored.message());
    }
    Ok((relinked, reconciled))
}

// ---------------------------------------------------------------------------
// The post-split reconcile + bundle carry (`reconcilePostSplit`,
// `carryIntoBundle`)
// ---------------------------------------------------------------------------

/// The previous tree as the library-import pass reads it.
fn prior_names<'a>(input: &FinishInput<'a>) -> Option<super::library_names::PriorNames<'a>> {
    Some(super::library_names::PriorNames {
        files: &input.prior?.files,
        name_to_files: input.prior_names?,
    })
}

/// What the reconcile stage did, for the gate's report.
#[derive(Debug, Default)]
pub struct ReconcileReport {
    pub result: PostSplitResult,
    pub carry: Option<CarryResult>,
}

// default: a file the folder does not hold (or cannot read) is absent
// to the reconcile, which skips it
#[allow(clippy::disallowed_methods)]
fn read_opt(tree: &OutputTree, file: &str) -> Option<String> {
    tree.read(&tree.root().join(file))
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// What the post-split reconcile renames with: the run's minifier name
/// profile and its lists of names left alone (the SAME the naming stage
/// used), and the system `diff` the shell hands in.
#[derive(Clone, Copy)]
pub struct PostSplitRules<'r> {
    pub name_profile: NameProfile,
    /// Which of the prior tree's names the pass restores nowhere.
    pub prior_names: &'r PriorNameRule,
    pub never_rename: NeverRename,
    pub differ: &'r dyn crate::naming::reconcile::hunks::Differ,
    /// What the files that hold a startup function in pieces hold.
    pub pieces: &'r std::collections::HashMap<String, Vec<super::reconcile::WrittenStatement>>,
}

/// How many times the files with a refused rename are reconciled again
/// before they ship as the split wrote them.
const DENY_ROUNDS: usize = 3;

/// One attempt to put a proposal's names into the named text.
#[derive(Default)]
struct Settling {
    followed: super::export_names::Followed,
    carry: Option<CarryResult>,
    /// `(file, from, to)` of each rename the named text refused.
    refused: Vec<(String, String, String)>,
}

/// Every JavaScript file of the tree a moved export key can touch: the
/// split files and the load-order file, by path from the tree root.
fn linked_files(tree: &OutputTree) -> std::collections::BTreeMap<String, String> {
    let root = tree.root().to_path_buf();
    let load_order = root
        .join(METADATA_DIR)
        .join(crate::emit::cjs::LOAD_ORDER_FILE);
    tree.files()
        .filter_map(|(path, file)| {
            let TreeFile::Bytes(bytes) = file else {
                return None;
            };
            let Ok(rel) = path.strip_prefix(&root) else {
                return None;
            };
            let rel = rel.to_str()?;
            (rel.ends_with(".js") && (!rel.starts_with(METADATA_DIR) || *path == load_order))
                .then(|| (rel.to_string(), String::from_utf8_lossy(bytes).into_owned()))
        })
        .collect()
}

/// Try the proposal against the tree's export keys and the named text.
/// Nothing is written.
// default: a named text that does not parse takes no name, so every
// rename is refused and the files ship as the split wrote them
#[allow(clippy::disallowed_methods)]
fn settle(
    proposal: &mut Reconciled,
    files: &std::collections::BTreeMap<String, String>,
    bundle: Option<&SignedText>,
    ledger: &crate::place::ledger::SplitLedger,
    layout: crate::toolchain::BundleLayout,
) -> Settling {
    let mut files = files.clone();
    for (file, text) in proposal.texts() {
        files.insert(file.to_string(), text.to_string());
    }
    let followed = super::export_names::follow_export_renames(&proposal.renames(), &files);
    proposal.set_keys(&|r| {
        let text = files.get(&r.file).map_or("", String::as_str);
        if !r.top_level {
            ExportKey::NotExported
        } else if followed
            .moved
            .contains(&(r.file.clone(), r.from_name.clone()))
        {
            ExportKey::Moved
        } else if exports_under_old_key(text, &r.from_name, &r.to_name) {
            ExportKey::Stuck
        } else {
            ExportKey::NotExported
        }
    });
    let renames = proposal.renames();
    let carry = bundle.and_then(|b| carry_renames_into_bundle(b, ledger, &renames, layout).ok());
    let refused: Vec<usize> = match &carry {
        Some(carry) => carry.refused.iter().map(|(index, _)| *index).collect(),
        None => (0..renames.len())
            .filter(|&i| !renames[i].per_file)
            .collect(),
    };
    let named = |i: usize| {
        let r = &renames[i];
        (r.file.clone(), r.from_name.clone(), r.to_name.clone())
    };
    Settling {
        followed,
        carry,
        refused: refused.into_iter().map(named).collect(),
    }
}

/// Settle the proposal with the named text: a rename it refuses is
/// denied to its file, which is reconciled again without it; a file
/// still refused after [`DENY_ROUNDS`] ships as the split wrote it. Ends
/// when the named text takes every rename left. Returns the last attempt
/// and, by reason, how many renames were taken back out.
// default: a bundle that cannot be read takes no name, so every rename
// is refused and the files ship as the split wrote them
#[allow(clippy::disallowed_methods)]
fn settle_with_named_text(
    proposal: &mut Reconciled,
    reads: &FileReads<'_>,
    tree: &OutputTree,
    ledger: &crate::place::ledger::SplitLedger,
    layout: crate::toolchain::BundleLayout,
) -> (Settling, Vec<(String, usize)>) {
    let bundle_path = tree.root().join(METADATA_DIR).join("humanified.js");
    let bundle = tree.read_lossy(&bundle_path).ok().map(SignedText::new);
    let files = linked_files(tree);
    let mut denied = Denied::new();
    let mut taken_back: Vec<(String, usize)> = Vec::new();
    let mut round = 0;
    loop {
        round += 1;
        let settling = settle(proposal, &files, bundle.as_ref(), ledger, layout);
        if settling.refused.is_empty() {
            return (settling, taken_back);
        }
        let reasons = settling.carry.as_ref().map(|c| c.refused.as_slice());
        for (_, reason) in reasons.unwrap_or_default() {
            humanify_ag_model::ordered::bump(&mut taken_back, reason);
        }
        if settling.carry.is_none() {
            let count = settling.refused.len();
            taken_back.push(("named-text-unreadable".to_string(), count));
        }
        let again: std::collections::BTreeSet<String> =
            settling.refused.iter().map(|r| r.0.clone()).collect();
        if round > DENY_ROUNDS {
            for file in &again {
                proposal.drop_renames(file);
            }
            continue;
        }
        for (file, from, to) in settling.refused {
            denied.entry(file).or_default().insert((from, to));
        }
        proposal.redo(reads, &denied, &again);
    }
}

/// `reconcilePostSplit(opts, ledger, isEligible)` over the output tree:
/// the ledger is `.humanify/split-ledger.json` (rewritten when a file
/// changed), the bundle `.humanify/humanified.js`. A file's rename is
/// written only when the bundle took it too.
pub fn reconcile_post_split(
    tree: &mut OutputTree,
    prior: Option<&crate::prior_tree::PriorFiles>,
    switches: FinishSwitches,
    rules: PostSplitRules<'_>,
    layout: crate::toolchain::BundleLayout,
    report: &mut FinishReport,
) -> Result<Option<ReconcileReport>, FinishError> {
    let PostSplitRules {
        name_profile,
        prior_names,
        never_rename,
        differ,
        pieces,
    } = rules;
    let Some(prior) = prior else {
        return Ok(None);
    };
    let ledger_path = tree.root().join(METADATA_DIR).join("split-ledger.json");
    let (mut ledger, eligible) = {
        let _ph = crate::profiling::phase("split:finish:reconcile-ledger");
        (
            serde_json::from_str::<crate::place::ledger::SplitLedger>(
                &tree.read_lossy(&ledger_path)?,
            )
            .map_err(|source| FinishError::Ledger {
                path: ledger_path.clone(),
                source,
            })?,
            Eligibility::new(never_rename),
        )
    };
    if switches.post_split_reconcile_disabled {
        report
            .messages
            .push("Post-split reconcile: no changes (considered 0 file(s))".to_string());
        return Ok(Some(ReconcileReport::default()));
    }
    let (proposal, settling, taken_back) = {
        let reading: &OutputTree = tree;
        let read_fresh = |f: &str| read_opt(reading, f);
        let read_prior = |f: &str| prior.text_lossy(f).map(std::borrow::Cow::into_owned);
        let mut reads = FileReads::of(
            &ledger,
            (&read_fresh, &read_prior),
            &eligible,
            (name_profile, prior_names),
            differ,
        );
        reads.pieces = Some(pieces);
        let mut proposal = {
            // The per-file read + compute bulk (the reads interleave with
            // the diffing — one span spans it all).
            let _ph = crate::profiling::phase("split:finish:reconcile");
            reconcile_files(&reads, &Denied::new())
        };
        let _ph = crate::profiling::phase("split:finish:carry");
        let (settling, taken_back) =
            settle_with_named_text(&mut proposal, &reads, reading, &ledger, layout);
        (proposal, settling, taken_back)
    };
    let result = proposal.join(&mut ledger);
    if let Some(warning) = super::reconcile::diff_failure_warning(&result) {
        report.messages.push(warning);
    }
    if !taken_back.is_empty() {
        report.messages.push(taken_back_message(&taken_back));
    }
    if result.changed.is_empty() {
        report.messages.push(format!(
            "Post-split reconcile: no changes (considered {} file(s))",
            result.stats.considered
        ));
        return Ok(Some(ReconcileReport {
            result,
            carry: None,
        }));
    }
    {
        let _ph = crate::profiling::phase("split:finish:reconcile-apply");
        for (file, text) in &result.changed {
            tree.put_rel(file, text.as_str());
        }
        for (file, text) in settling.followed.changed {
            tree.put_rel(&file, text);
        }
        tree.put(ledger_path, ledger.to_json());
        if let Some(code) = settling.carry.as_ref().and_then(CarryResult::text) {
            let bundle_path = tree.root().join(METADATA_DIR).join("humanified.js");
            tree.put(bundle_path, code);
        }
    }
    let carried = settling.carry.as_ref().map_or(0, |c| c.carried);
    let per_file = settling.carry.as_ref().map_or(0, |c| c.per_file);
    report.messages.push(format!(
        "Post-split reconcile: carried {carried}/{} name(s) into the bundle for the next release{}",
        result.renames.len(),
        if per_file > 0 {
            format!(" ({per_file} named per file)")
        } else {
            String::new()
        }
    ));
    report.messages.push(format!(
        "Post-split reconcile: restored {} prior name(s) across {} of {} file(s){}",
        result.renames.len(),
        result.stats.changed,
        result.stats.considered,
        if result.stats.discarded > 0 {
            format!(" ({} discarded)", result.stats.discarded)
        } else {
            String::new()
        }
    ));
    if result.stats.incoherent > 0 {
        report.messages.push(format!(
            "Post-split reconcile: WARNING — {} ledger entr(ies) still name a binding this pass renamed away",
            result.stats.incoherent
        ));
    }
    Ok(Some(ReconcileReport {
        result,
        carry: settling.carry,
    }))
}

/// The line for the renames the named text refused.
fn taken_back_message(taken_back: &[(String, usize)]) -> String {
    let total: usize = taken_back.iter().map(|(_, n)| n).sum();
    let mut by_reason = taken_back.to_vec();
    by_reason.sort_by_key(|x| std::cmp::Reverse(x.1));
    let reasons: Vec<String> = by_reason.iter().map(|(r, n)| format!("{r} x{n}")).collect();
    format!(
        "Post-split reconcile: {total} prior name(s) not restored, the bundle could not take them ({})",
        reasons.join(", ")
    )
}
