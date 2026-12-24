//! A file's import alias goes back to the one its previous copy used.
//!
//! The emit picks each alias while the file's locals still have the names
//! the naming stage gave them (`emit::import_alias`); the post-split
//! reconcile then gives many locals their previous names back, and an
//! alias that made way for such a local has no reason left. This pass
//! runs after the reconcile and renames the alias back wherever the
//! validated rename allows it. A top-level binding the file does not
//! export, holding the name the previous copy gave the import, is new
//! to that name and makes way for the alias; so does a local of that
//! name in a function that reads the import.
//!
//! The alias is the file's own name. A binding that made way is not:
//! the bundle has it too, so its new name is carried there
//! ([`super::carry`]) and into the ledger, and when the bundle refuses
//! it the file is done again with nothing making way.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

use oxc_allocator::Allocator;

use crate::babel_view::DiffLines;
use crate::emit::import_alias::parse_require_aliases;
use crate::error::FileError;
use crate::naming::validation::resolve_conflict;
use crate::output_tree::OutputTree;
use crate::place::layout::METADATA_DIR;
use crate::place::ledger::SplitLedger;
use crate::prior_tree::PriorFiles;
use crate::rename::eligibility::{Eligibility, NeverRename};
use crate::rename::name_profile::NameProfile;
use crate::rename::validated::scopes::{BScopeId, BindingId};
use crate::rename::validated::{RenameRequest, RenameState, TrailSpec};
use crate::trail::Anchor;

use super::carry::carry_renames_into_bundle;
use super::library_names::{may_keep, names_in_use, split_js_files};
use super::reconcile::{
    ExportKey, PostSplitRename, Written, WrittenStatement, locate_declaration, patch_ledger,
    rewrite_renamed_text,
};
use super::relink::parse_or_err;
use super::vendor_inherit::{SignedText, file_signature};

#[cfg(test)]
mod alias_restore_test;

/// A binding that made way: where the file's text declares it, its
/// name there and its new name.
struct MadeWay {
    start: u32,
    from: String,
    to: String,
    top_level: bool,
}

/// Rename the binding `name` of `scope` to a name the file does not
/// use; false when the rename was refused.
fn make_way(
    state: &mut RenameState,
    scope: BScopeId,
    name: &str,
    taken: &mut HashSet<String>,
    moved_away: &mut Vec<MadeWay>,
) -> bool {
    let away = resolve_conflict(name, |c| taken.contains(c));
    let start = state
        .get_binding(scope, name)
        .map(|b| state.view().binding(b).id_span.start);
    let request = RenameRequest {
        scope,
        old_name: name,
        new_name: &away,
        expected: None,
    };
    let why = TrailSpec::Untrailed {
        why: "alias-restore",
    };
    let moved = state.attempt_validated_rename(request, why).applied;
    if let (true, Some(start)) = (moved, start) {
        moved_away.push(MadeWay {
            start,
            from: name.to_string(),
            to: away.clone(),
            top_level: scope == state.view().program_scope(),
        });
        taken.insert(away);
    }
    moved
}

/// The scopes below the program that bind `was` and hold a read of the
/// import `alias`: there the previous alias would name the local.
fn shadowing_locals(
    state: &RenameState,
    program: BScopeId,
    alias: &str,
    was: &str,
) -> Vec<BScopeId> {
    let view = state.view();
    let Some(import) = state.get_binding(program, alias) else {
        return Vec::new();
    };
    let holds_a_read = |owner: BScopeId| {
        view.binding(import).refs.iter().any(|site| {
            let mut at = Some(site.scope);
            std::iter::from_fn(|| {
                let here = at?;
                at = view.scopes[here.0 as usize].parent;
                Some(here)
            })
            .any(|scope| scope == owner)
        })
    };
    let mut owners: Vec<BScopeId> = (0..view.bindings.len())
        .map(|i| BindingId(i as u32))
        .filter(|b| state.name_of(*b) == was)
        .map(|b| view.binding(b).owner)
        .filter(|owner| *owner != program && holds_a_read(*owner))
        .collect();
    owners.sort_unstable_by_key(|o| o.0);
    owners.dedup();
    owners
}

/// A file with its previous aliases back.
#[derive(Debug, PartialEq, Eq)]
pub struct Restored {
    pub text: String,
    /// The bindings that made way for an alias, as renames the bundle
    /// and the ledger are to follow.
    pub made_way: Vec<PostSplitRename>,
}

/// The file's text with its previous aliases back; None when none moved.
/// `make_way_in`: the file's written statements when a binding may make
/// way for an alias, None when none may (an alias that needs one stays).
fn restore_aliases_in_file(
    file: &str,
    text: &str,
    prior_text: &str,
    (eligible, profile): (&Eligibility, NameProfile),
    make_way_in: Option<Written<'_>>,
) -> Option<Restored> {
    let mut before: HashMap<String, String> = HashMap::new();
    for (module, alias) in parse_require_aliases(file, prior_text) {
        before.entry(module).or_insert(alias);
    }
    let wanted: Vec<(String, &String)> = parse_require_aliases(file, text)
        .into_iter()
        .filter_map(|(module, alias)| Some((alias, before.get(&module)?)))
        .filter(|(alias, was)| alias != *was)
        .collect();
    if wanted.is_empty() {
        return None;
    }
    let allocator = Allocator::default();
    let Ok(ingest) = parse_or_err(&allocator, text) else {
        return None;
    };
    let semantic = ingest.semantic();
    let mut state = RenameState::new(semantic, Anchor::Generated, profile);
    let scope = state.view().program_scope();
    let mut taken = names_in_use(semantic);
    let mut moved_away = Vec::new();
    let mut restored = 0usize;
    for (alias, was) in &wanted {
        if !may_keep(was, semantic, eligible) {
            continue;
        }
        let top_level = state.get_binding(scope, was).is_some() && !exports_binding(text, was);
        let in_the_way = shadowing_locals(&state, scope, alias, was);
        if make_way_in.is_none() && (top_level || !in_the_way.is_empty()) {
            continue;
        }
        if top_level && !make_way(&mut state, scope, was, &mut taken, &mut moved_away) {
            continue;
        }
        for owner in in_the_way {
            make_way(&mut state, owner, was, &mut taken, &mut moved_away);
        }
        let attempt = state.attempt_validated_rename(
            RenameRequest {
                scope,
                old_name: alias,
                new_name: was,
                expected: None,
            },
            TrailSpec::Untrailed {
                why: "alias-restore",
            },
        );
        restored += usize::from(attempt.applied);
    }
    if restored == 0 {
        return None;
    }
    let lines = DiffLines::new(text);
    let rewritten = rewrite_renamed_text(semantic, &state, text, &lines);
    if file_signature(&rewritten).is_none_or(|s| Some(s) != file_signature(text)) {
        return None;
    }
    let locate =
        |start: u32| locate_declaration(state.view(), ingest.program, &lines, start, make_way_in?);
    let located = |m: MadeWay| PostSplitRename {
        file: file.to_string(),
        locator: locate(m.start),
        from_name: m.from,
        to_name: m.to,
        kind: "alias-restore",
        votes: 0,
        top_level: m.top_level,
        key: ExportKey::NotExported,
        per_file: false,
    };
    Some(Restored {
        text: rewritten,
        made_way: moved_away.into_iter().map(located).collect(),
    })
}

/// Does the file export the top-level binding `name`?
fn exports_binding(text: &str, name: &str) -> bool {
    let getter = format!("get: () => {name},");
    text.lines()
        .any(|l| l.starts_with("Object.defineProperty(module.exports, ") && l.contains(&getter))
}

/// The tree's split ledger and bundle, as the pass reads and rewrites
/// them when a binding made way.
struct NamedSide {
    ledger_path: PathBuf,
    ledger: SplitLedger,
    bundle_path: PathBuf,
    bundle: SignedText,
    layout: crate::toolchain::BundleLayout,
}

impl NamedSide {
    /// None when the tree has no ledger or no bundle to follow a
    /// binding that made way: then none makes way.
    // default: a tree without a readable ledger and bundle is one where
    // no binding may make way
    #[allow(clippy::disallowed_methods)]
    fn of(
        tree: &OutputTree,
        layout: crate::toolchain::BundleLayout,
        signed: Option<&SignedText>,
    ) -> Option<NamedSide> {
        let ledger_path = tree.root().join(METADATA_DIR).join("split-ledger.json");
        let bundle_path = tree.root().join(METADATA_DIR).join("humanified.js");
        let ledger = serde_json::from_str(&tree.read_lossy(&ledger_path).ok()?).ok()?;
        let text = tree.read_lossy(&bundle_path).ok()?;
        let signed = signed.filter(|s| s.text() == text).cloned();
        Some(NamedSide {
            bundle: signed.unwrap_or_else(|| SignedText::new(text)),
            ledger_path,
            ledger,
            bundle_path,
            layout,
        })
    }

    /// The files whose made-way renames the bundle refuses, and the
    /// bundle with the others carried (None: nothing to carry).
    // default: a bundle that fails to parse takes no rename
    #[allow(clippy::disallowed_methods)]
    fn carry(&self, renames: &[PostSplitRename]) -> (BTreeSet<String>, Option<SignedText>) {
        let all = || renames.iter().map(|r| r.file.clone()).collect();
        match carry_renames_into_bundle(&self.bundle, &self.ledger, renames, self.layout) {
            Err(_) => (all(), None),
            Ok(carried) => {
                let refused = carried.refused.iter();
                let files = refused.map(|(i, _)| renames[*i].file.clone()).collect();
                (files, carried.code)
            }
        }
    }
}

/// What the alias pass did over a tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AliasesRestored {
    /// Files that took a previous alias back.
    pub files: usize,
    /// Bindings that made way for one, renamed in the bundle too.
    pub made_way: usize,
    /// Files done again with nothing making way: the bundle refused a
    /// binding's new name.
    pub refused: usize,
}

impl AliasesRestored {
    /// The run report's line.
    pub fn message(&self) -> String {
        format!(
            "Import aliases: {} file(s) took a previous alias back; {} binding(s) made way; \
             {} file(s) done again with none making way (the bundle refused)",
            self.files, self.made_way, self.refused
        )
    }
}

/// Restore the aliases of every split file that has a previous copy.
/// A binding that made way for an alias
/// is renamed in the bundle and the ledger as well; a file whose
/// binding the bundle refuses is done again with nothing making way.
/// `pieces`: per file that holds a startup function in pieces, its
/// written statements. `signed`: the bundle as the previous step wrote it,
/// used when the tree still holds that text.
pub fn restore_import_aliases(
    tree: &mut OutputTree,
    files: &[&str],
    prior: &PriorFiles,
    (never_rename, profile): (NeverRename, NameProfile),
    (layout, signed): (crate::toolchain::BundleLayout, Option<&SignedText>),
    pieces: &HashMap<String, Vec<WrittenStatement>>,
) -> Result<AliasesRestored, FileError> {
    let eligible = Eligibility::new(never_rename);
    let files = split_js_files(files);
    let mut named = NamedSide::of(tree, layout, signed);
    let ledger = named.as_ref().map(|side| &side.ledger);
    let written = |file: &str| {
        let ledger = ledger?;
        Some(Written {
            ledger_statements: ledger.order.iter().filter(|f| *f == file).count(),
            pieces: pieces.get(file).map(Vec::as_slice),
        })
    };
    let reading: &OutputTree = tree;
    let one = |file: &&str, make_way: bool| {
        let Some(prior_text) = prior.text_lossy(file) else {
            return Ok(None);
        };
        let text = reading.read_lossy(&reading.root().join(file))?;
        let make_way = written(file).filter(|_| make_way);
        let rules = (&eligible, profile);
        Ok::<_, FileError>(restore_aliases_in_file(
            file,
            &text,
            &prior_text,
            rules,
            make_way,
        ))
    };
    let mut works = Vec::with_capacity(files.len());
    for work in crate::par::map_ordered(&files, |file| one(file, true)) {
        works.push(work?);
    }
    let mut carried = None;
    let mut done = AliasesRestored::default();
    loop {
        let made = works.iter().flatten().flat_map(|w| w.made_way.clone());
        let renames: Vec<PostSplitRename> = made.collect();
        let Some(side) = named.as_ref().filter(|_| !renames.is_empty()) else {
            break;
        };
        let (refused, code) = side.carry(&renames);
        if refused.is_empty() {
            carried = code;
            break;
        }
        done.refused += refused.len();
        for (file, work) in files.iter().zip(works.iter_mut()) {
            if refused.contains(*file) {
                *work = one(file, false)?;
            }
        }
    }
    for (file, work) in files.iter().zip(works) {
        let Some(work) = work else {
            continue;
        };
        if let Some(side) = named.as_mut() {
            patch_ledger(&mut side.ledger, file, &work.made_way);
        }
        tree.put_rel(file, work.text);
        done.files += 1;
        done.made_way += work.made_way.len();
    }
    if let (Some(side), Some(code)) = (named, carried) {
        tree.put(side.bundle_path, code.text());
        tree.put(side.ledger_path, side.ledger.to_json());
    }
    Ok(done)
}
