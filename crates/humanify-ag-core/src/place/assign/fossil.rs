//! Fossil-guided statement assignment:
//! emit the file layout the bundle RECORDS instead of
//! approximating one.
//!
//! - each fossil module ([`crate::twins::fossil`]) becomes ONE file;
//! - a module matched to the prior release ([`super::fossil_match`])
//!   inherits its prior file path VERBATIM;
//! - an unmatched module is named by its MODULE NAME, read back from its
//!   lazy-init wrapper (`initColorUtils` → `color-utils.js`): the naming
//!   stage's module step (`naming::module_names`) asked the model what the
//!   file is for and named the wrapper so, and the wrapper's name is the
//!   single record of it ([`module_stem_of_wrapper`]). A wrapper that does
//!   not carry one (a barrel's, a refused answer's) falls back to the
//!   mechanical [`module_stem`] — never a guess and never a position. The
//!   same stems name the inferred folders.
//! - the eager zone (entry tail, no fossil) goes to `src/index.js`.
//!
//! Folder hierarchy is INFERRED from the import DAG ([`infer_fossil_placements`]):
//! barrels, dominant-importer nesting, co-importer groups, importer
//! consensus, then small-folder collapse — each pass sequential in module
//! order, mutating the one placement array.

use crate::ingest::{node_type, unparen_json};
use humanify_ag_model::ordered::bump;
use std::collections::{HashMap, HashSet};

use humanify_ag_model::js::{cmp_utf16, utf16_len};
use serde_json::Value;

use super::fossil_match::{FossilSignature, match_fossil_modules};
use crate::place::ledger::{FossilLedgerModule, StableSplitLedger};
use crate::place::library_layout::is_synthetic_vendor_path;
use crate::place::prior_moves::{ModuleChange, PriorPair};
use crate::place::stems::{module_stem_of_wrapper, stem_of};
use crate::place::trail::{PlacementTrail, TrailEntry};
use crate::twins::fossil::{
    FossilExtract, FossilMapError, FossilModule, declared_names, export_registration_target,
    extract_fossil_modules,
};

/// The eager zone's file: the program's entry file.
pub const FOSSIL_BOOTSTRAP_FILE: &str = "src/index.js";

/// Files-per-folder below which a folder dissolves into its parent.
pub const MIN_FOLDER_FILES: usize = 2;
/// Share of a file's importers that must agree on a folder to move it.
const CONSENSUS: f64 = 0.5;
/// Consensus passes: a moved file becomes evidence for its own importers.
const CONSENSUS_PASSES: usize = 3;

/// `FossilFolderSignal`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FossilFolderSignal {
    Barrel,
    Anchor,
    DominantImporter,
    CoImporter,
    Flat,
}

/// `FossilPlacement`: a module's proposed folder + file before collision
/// resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FossilPlacement {
    pub folder: String,
    pub file: String,
    pub signal: FossilFolderSignal,
}

/// `FossilAssignment.stats` (the counters the run log prints).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FossilStats {
    pub modules: usize,
    pub inherited_files: usize,
    /// Unmatched modules that kept the one prior file their carried
    /// statements lived in ([`kept_prior_file`]).
    pub kept_files: usize,
    /// Carried statements filed in their prior file although their module
    /// went elsewhere ([`keep_carried_statements`]).
    pub kept_statements: usize,
    pub fresh_named_files: usize,
    /// Fresh files named by their module name (read back from the
    /// wrapper), not the mechanical stem.
    pub module_named_files: usize,
    pub eager_statements: usize,
    pub match_tiers: Vec<(String, usize)>,
    pub hoisted_singletons: usize,
}

/// `FossilAssignment`.
#[derive(Clone, Debug, Default)]
pub struct FossilAssignment {
    /// File per wrapper statement, parallel to the body.
    pub assignment: Vec<String>,
    /// Every fresh module with its final file — the next hop's match targets.
    pub fossil_modules: Vec<FossilLedgerModule>,
    pub stats: FossilStats,
    /// Per statement: its one prior statement, when it has exactly one
    /// (empty without a prior).
    pub prior_pairs: Vec<Option<PriorPair>>,
}

/// A set of strings that also records insertion order (the `used` path
/// set, which decides `claim_path` collisions).
#[derive(Default)]
struct OrderedSet {
    order: Vec<String>,
    set: HashSet<String>,
}

impl OrderedSet {
    fn has(&self, s: &str) -> bool {
        self.set.contains(s)
    }
    fn add(&mut self, s: &str) {
        if self.set.insert(s.to_string()) {
            self.order.push(s.to_string());
        }
    }
}

/// `moduleStem`: the first hoisted declaration's stem (function/class lead
/// the segment by construction), else the first declared var that is not
/// the init itself (the init def is always the LAST declaration).
pub fn module_stem(module: &FossilModule, body: &[Value]) -> String {
    for &i in &module.statements {
        let stmt = &body[i];
        if matches!(node_type(stmt), "FunctionDeclaration" | "ClassDeclaration")
            && let Some(name) = stmt
                .get("id")
                .and_then(|id| id.get("name"))
                .and_then(Value::as_str)
        {
            return stem_of(name);
        }
    }
    // A library import does not name a file: `pathModule23 =
    // require("path")` says nothing about what the module is for, and its
    // number is the bundle's, not the file's.
    let imports = library_import_names(module, body);
    if let Some(first) = module.declared.iter().find(|n| !imports.contains(*n)) {
        return stem_of(first);
    }
    match module.hashes.first() {
        Some(h) => format!("module-{}", crate::detect::js_text::js_prefix(h, 8)),
        None => "module-empty".to_string(),
    }
}

/// The names the module's statements bind to a library import — a
/// declarator or plain `=` assignment whose value is `require("<package>")`
/// (`naming::plumbing::is_library_specifier`). Any such write counts: a
/// stem skip only needs "this name came from an import".
pub(crate) fn library_import_names(module: &FossilModule, body: &[Value]) -> HashSet<String> {
    let mut out = HashSet::new();
    for &i in &module.statements {
        collect_library_imports(&body[i], &mut out);
    }
    out
}

fn collect_library_imports(v: &Value, out: &mut HashSet<String>) {
    match v {
        Value::Array(items) => items.iter().for_each(|i| collect_library_imports(i, out)),
        Value::Object(o) => {
            let target = match node_type(v) {
                "VariableDeclarator" => o.get("id").zip(o.get("init")),
                "AssignmentExpression"
                    if o.get("operator").and_then(Value::as_str) == Some("=") =>
                {
                    o.get("left").zip(o.get("right"))
                }
                _ => None,
            };
            if let Some((id, value)) = target
                && node_type(id) == "Identifier"
                && is_library_require(value)
                && let Some(name) = id.get("name").and_then(Value::as_str)
            {
                out.insert(name.to_string());
            }
            o.values().for_each(|c| collect_library_imports(c, out));
        }
        _ => {}
    }
}

/// `require("<package>")` in the ESTree JSON.
fn is_library_require(v: &Value) -> bool {
    let v = unparen_json(v);
    let callee_is_require = v
        .get("callee")
        .map(unparen_json)
        .is_some_and(|c| node_type(c) == "Identifier" && c.get("name") == Some(&"require".into()));
    let spec = match v
        .get("arguments")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    {
        Some([arg]) if node_type(arg) == "Literal" => arg.get("value").and_then(Value::as_str),
        _ => None,
    };
    node_type(v) == "CallExpression"
        && callee_is_require
        && spec.is_some_and(crate::naming::plumbing::is_library_specifier)
}

/// Statements of a Babel block body: the ESTree JSON puts directive
/// prologues in `body` (a `directive` field); Babel keeps them apart.
fn babel_block_statements(block: &Value) -> Vec<&Value> {
    block
        .get("body")
        .and_then(Value::as_array)
        .map(|b| b.iter().filter(|s| s.get("directive").is_none()).collect())
        .unwrap_or_default()
}

/// A zero-arg call of a plain identifier, as an expression statement.
fn is_init_call_statement(s: &Value) -> bool {
    if node_type(s) != "ExpressionStatement" {
        return false;
    }
    let Some(e) = s.get("expression").map(unparen_json) else {
        return false;
    };
    node_type(e) == "CallExpression"
        && e.get("arguments")
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
        && e.get("callee")
            .map(unparen_json)
            .is_some_and(|c| node_type(c) == "Identifier")
}

/// Is the init body only init calls? The first declarator whose
/// init is a call taking a block-bodied function decides — a non-empty
/// body of nothing but zero-arg init calls (a barrel's re-export index).
pub fn init_body_is_only_init_calls(stmt: &Value) -> bool {
    if node_type(stmt) != "VariableDeclaration" {
        return false;
    }
    let declarations = stmt
        .get("declarations")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    for d in declarations {
        let Some(init) = d.get("init").filter(|v| !v.is_null()).map(unparen_json) else {
            continue;
        };
        if node_type(init) != "CallExpression" {
            continue;
        }
        let Some(func) = init
            .get("arguments")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .map(unparen_json)
        else {
            continue;
        };
        let is_fn = matches!(
            node_type(func),
            "ArrowFunctionExpression" | "FunctionExpression"
        );
        let Some(block) = func
            .get("body")
            .filter(|b| node_type(b) == "BlockStatement")
        else {
            continue;
        };
        if !is_fn {
            continue;
        }
        let stmts = babel_block_statements(block);
        return !stmts.is_empty() && stmts.iter().all(|s| is_init_call_statement(s));
    }
    false
}

/// `[...new Set(list)]` over module indexes.
fn dedup_usize(list: &[usize]) -> Vec<usize> {
    let mut seen = HashSet::new();
    list.iter().copied().filter(|x| seen.insert(*x)).collect()
}

/// `computeImporters`: module → the (deduplicated) modules importing it,
/// self-imports skipped, in module order.
fn compute_importers(modules: &[FossilModule]) -> Vec<Vec<usize>> {
    let mut rev: Vec<Vec<usize>> = vec![Vec::new(); modules.len()];
    for (i, m) in modules.iter().enumerate() {
        for &imp in &m.imports {
            if imp == i {
                continue;
            }
            if let Some(list) = rev.get_mut(imp)
                && list.last() != Some(&i)
            {
                list.push(i);
            }
        }
    }
    rev
}

fn placed(folder: String, file: String, signal: FossilFolderSignal) -> Option<FossilPlacement> {
    Some(FossilPlacement {
        folder,
        file,
        signal,
    })
}

/// Signal 1 (`placeBarrels`): barrels anchor folders; fan-out members
/// whose importers all sit inside the barrel's reach join them.
fn place_barrels(
    modules: &[FossilModule],
    body: &[Value],
    stems: &[String],
    importers: &[Vec<usize>],
    placements: &mut [Option<FossilPlacement>],
) {
    for (b, m) in modules.iter().enumerate() {
        let fan_out: Vec<usize> = dedup_usize(&m.imports)
            .into_iter()
            .filter(|&x| x != b)
            .collect();
        if fan_out.len() < 2
            || m.declared.len() > 2
            || !init_body_is_only_init_calls(&body[m.init_index])
            || placements[b].is_some()
        {
            continue;
        }
        let folder = format!("src/{}", stems[b]);
        placements[b] = placed(
            folder.clone(),
            format!("{}.js", stems[b]),
            FossilFolderSignal::Barrel,
        );
        let mut reach: HashSet<usize> = fan_out.iter().copied().collect();
        reach.insert(b);
        for &member in &fan_out {
            if placements[member].is_some() {
                continue;
            }
            let contained = importers[member].iter().all(|imp| reach.contains(imp));
            if contained {
                placements[member] = placed(
                    folder.clone(),
                    format!("{}.js", stems[member]),
                    FossilFolderSignal::Barrel,
                );
            }
        }
    }
}

/// `dominantImporterParents`: `parent[i]` = the unique importer of i (else
/// none), cycles broken in module order.
fn dominant_importer_parents(modules: &[FossilModule]) -> Vec<Option<usize>> {
    let n = modules.len();
    let mut importers: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, m) in modules.iter().enumerate() {
        for &imp in &m.imports {
            if let Some(list) = importers.get_mut(imp) {
                list.push(i);
            }
        }
    }
    let mut parent: Vec<Option<usize>> = (0..n)
        .map(|i| {
            let imps: Vec<usize> = dedup_usize(&importers[i])
                .into_iter()
                .filter(|&x| x != i)
                .collect();
            (imps.len() == 1).then(|| imps[0])
        })
        .collect();
    for i in 0..n {
        let mut seen: HashSet<usize> = HashSet::from([i]);
        let mut p = parent[i];
        while let Some(cur) = p {
            if !seen.insert(cur) {
                parent[i] = None;
                break;
            }
            p = parent[cur];
        }
    }
    parent
}

/// Signal 2 (`placeByDominantImporter`): unique-importer nesting under
/// stem-named anchor folders.
fn place_by_dominant_importer(
    modules: &[FossilModule],
    stems: &[String],
    placements: &mut [Option<FossilPlacement>],
) {
    let parent = dominant_importer_parents(modules);
    let has_children: HashSet<usize> = parent.iter().flatten().copied().collect();
    let anchor_of = |i: usize| {
        let mut cur = i;
        while let Some(p) = parent[cur] {
            cur = p;
        }
        cur
    };
    for i in 0..modules.len() {
        if placements[i].is_some() {
            continue;
        }
        let anchor = anchor_of(i);
        if !(has_children.contains(&anchor) || anchor != i) {
            continue;
        }
        let file = format!("{}.js", stems[i]);
        placements[i] = if anchor == i {
            placed(
                format!("src/{}", stems[anchor]),
                file,
                FossilFolderSignal::Anchor,
            )
        } else {
            let p = parent[i].expect("a non-anchor has a parent");
            let sub = if p == anchor {
                String::new()
            } else {
                format!("/{}", stems[p])
            };
            placed(
                format!("src/{}{sub}", stems[anchor]),
                file,
                FossilFolderSignal::DominantImporter,
            )
        };
    }
}

/// Signal 3 (`placeCoImporterGroups`): identical importer sets group; the
/// folder is named by the first member in stem order.
fn place_co_importer_groups(
    stems: &[String],
    importers: &[Vec<usize>],
    placements: &mut [Option<FossilPlacement>],
) {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut at: HashMap<Vec<usize>, usize> = HashMap::new();
    for i in 0..stems.len() {
        if placements[i].is_some() {
            continue;
        }
        let mut set = importers[i].clone();
        set.sort_unstable();
        if set.len() < 2 {
            continue;
        }
        match at.get(&set) {
            Some(&slot) => groups[slot].push(i),
            None => {
                at.insert(set, groups.len());
                groups.push(vec![i]);
            }
        }
    }
    for members in groups.iter().filter(|m| m.len() >= 2) {
        let lead = *members
            .iter()
            .min_by(|&&a, &&b| cmp_utf16(&stems[a], &stems[b]).then(a.cmp(&b)))
            .expect("a group has members");
        let folder = format!("src/{}-shared", stems[lead]);
        for &i in members {
            placements[i] = placed(
                folder.clone(),
                format!("{}.js", stems[i]),
                FossilFolderSignal::CoImporter,
            );
        }
    }
}

/// `consensusFolder`: the folder a flat file's importers agree on — ties
/// break by folder name so the outcome never depends on walk order.
fn consensus_folder(
    i: usize,
    placements: &[FossilPlacement],
    importers: &[Vec<usize>],
) -> Option<String> {
    if placements[i].folder != "src" {
        return None;
    }
    let ups = &importers[i];
    if ups.is_empty() {
        return None;
    }
    let mut votes: Vec<(&str, usize)> = Vec::new();
    for &u in ups {
        let f = placements[u].folder.as_str();
        if f == "src" {
            continue;
        }
        bump(&mut votes, &f);
    }
    // `b[1] - a[1] || (a[0] < b[0] ? -1 : 1)`: the keys are distinct, so
    // the name order is total.
    votes.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| cmp_utf16(a.0, b.0)));
    let (folder, count) = votes.first()?;
    (*count as f64 / ups.len() as f64 >= CONSENSUS).then(|| folder.to_string())
}

/// Signal 4 (`placeByImporterConsensus`): a flat-root file whose importers
/// mostly live in one folder moves in with them.
fn place_by_importer_consensus(placements: &mut [FossilPlacement], importers: &[Vec<usize>]) {
    for _ in 0..CONSENSUS_PASSES {
        let mut moved = 0;
        for i in 0..placements.len() {
            if let Some(folder) = consensus_folder(i, placements, importers) {
                placements[i].folder = folder;
                placements[i].signal = FossilFolderSignal::CoImporter;
                moved += 1;
            }
        }
        if moved == 0 {
            break;
        }
    }
}

/// `folder.slice(0, folder.lastIndexOf("/"))` — with JS's `-1` meaning
/// "drop the last UTF-16 unit" when there is no slash.
fn js_parent_slice(folder: &str) -> String {
    match folder.rfind('/') {
        Some(cut) => folder[..cut].to_string(),
        None => {
            let mut s = folder.to_string();
            s.pop();
            s
        }
    }
}

/// `collapseSmallFolders`: dissolve folders under the floor into their
/// parent, twice, so single-child chains unwind.
fn collapse_small_folders(placements: Vec<FossilPlacement>, min: usize) -> Vec<FossilPlacement> {
    let mut current = placements;
    for _ in 0..2 {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for p in &current {
            *counts.entry(p.folder.clone()).or_default() += 1;
        }
        for p in &mut current {
            if counts.get(&p.folder).copied().unwrap_or(0) >= min {
                continue;
            }
            let parent = js_parent_slice(&p.folder);
            p.folder = if utf16_len(&parent) >= 3 {
                parent
            } else {
                "src".to_string()
            };
        }
    }
    current
}

/// A module's file stem: its module name read back from its wrapper
/// (`initColorUtils` → `color-utils`, [`module_stem_of_wrapper`]) — the
/// flag says so — else the mechanical [`module_stem`].
pub fn named_module_stem(module: &FossilModule, body: &[Value]) -> (String, bool) {
    match module_stem_of_wrapper(&module.init_name) {
        Some(stem) => (stem, true),
        None => (module_stem(module, body), false),
    }
}

/// `inferFossilPlacements`: the folder hierarchy inferred from the import
/// DAG, one placement per module, over each module's file stem
/// ([`named_module_stem`]).
fn infer_fossil_placements(
    modules: &[FossilModule],
    body: &[Value],
    stems: &[String],
    min_folder_files: usize,
) -> Vec<FossilPlacement> {
    let importers = compute_importers(modules);
    let mut placements: Vec<Option<FossilPlacement>> = vec![None; modules.len()];
    place_barrels(modules, body, stems, &importers, &mut placements);
    place_by_dominant_importer(modules, stems, &mut placements);
    place_co_importer_groups(stems, &importers, &mut placements);
    let mut settled: Vec<FossilPlacement> = placements
        .into_iter()
        .zip(stems)
        .map(|(p, stem)| {
            p.unwrap_or_else(|| FossilPlacement {
                folder: "src".to_string(),
                file: format!("{stem}.js"),
                signal: FossilFolderSignal::Flat,
            })
        })
        .collect();
    place_by_importer_consensus(&mut settled, &importers);
    collapse_small_folders(settled, min_folder_files)
}

/// `folderOfPath`: `src/a/b/foo.js` → `src/a/b`; the root for a bare name.
fn folder_of_path(file: &str) -> String {
    match file.rfind('/') {
        Some(cut) if cut > 0 => file[..cut].to_string(),
        _ => "src".to_string(),
    }
}

/// `hoistSingletonFolders`: a fresh file alone in its folder —
/// counting the FINAL tree, inherited paths included — moves up a level,
/// unless the hoist would collide. Returns the number hoisted.
fn hoist_singleton_folders(
    file_of_module: &[Option<String>],
    placements: &mut [FossilPlacement],
    used: &OrderedSet,
) -> usize {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for (i, file) in file_of_module.iter().enumerate() {
        let folder = match file {
            Some(f) => folder_of_path(f),
            None => placements[i].folder.clone(),
        };
        *counts.entry(folder).or_default() += 1;
    }
    let mut hoisted = 0;
    for (i, file) in file_of_module.iter().enumerate() {
        if file.is_some() {
            continue;
        }
        let folder = placements[i].folder.clone();
        if folder == "src" || counts.get(&folder).copied() != Some(1) {
            continue;
        }
        let parent = folder_of_path(&folder);
        let target = format!("{parent}/{}", placements[i].file);
        if used.has(&target) {
            continue;
        }
        placements[i].folder = parent.clone();
        counts.insert(folder, 0);
        *counts.entry(parent).or_default() += 1;
        hoisted += 1;
    }
    hoisted
}

/// `claimPath`: the first free variant of a path — base, then -2, -3…
fn claim_path(base: &str, used: &mut OrderedSet) -> String {
    if !used.has(base) {
        used.add(base);
        return base.to_string();
    }
    // `base.lastIndexOf(".js")` — every base here ends in `.js`.
    let stem = &base[..base.rfind(".js").unwrap_or(base.len())];
    let mut n = 2;
    loop {
        let candidate = format!("{stem}-{n}.js");
        if !used.has(&candidate) {
            used.add(&candidate);
            return candidate;
        }
        n += 1;
    }
}

/// The per-module inputs the matcher reads, fresh side.
fn fresh_signatures(
    extract: &FossilExtract,
    stems: &[String],
    tokens: &[Vec<String>],
) -> Vec<FossilSignature> {
    extract
        .modules
        .iter()
        .enumerate()
        .map(|(i, m)| FossilSignature {
            hashes: m.hashes.clone(),
            imports: m.imports.clone(),
            stem: stems[i].clone(),
            tokens: tokens[i].clone(),
            declared: m.declared.clone(),
        })
        .collect()
}

/// The prior side's signatures. The stem the same-file-name tier compares
/// is the prior module's RECORDED mechanical stem — its file carries the
/// module's name, which a fresh mechanical stem does not equal.
fn prior_signatures(prior_modules: &[FossilLedgerModule]) -> Vec<FossilSignature> {
    prior_modules
        .iter()
        .map(|m| FossilSignature {
            hashes: m.hashes.clone(),
            imports: m.imports.clone(),
            stem: m.mechanical_stem.clone(),
            tokens: m.tokens.clone(),
            declared: m.declared.clone(),
        })
        .collect()
}

/// What [`assign_fossil`] needs beside the body.
pub struct FossilOptions<'t> {
    pub min_folder_files: usize,
    /// The placement trail to record into (`--diagnostics`), if armed.
    pub trail: Option<&'t mut PlacementTrail>,
    /// The names mode's placed modules: `(module index, vendor path)` pre-filled before the
    /// prior match — the index's path wins over anything the prior or a
    /// fresh name would say, and seeds `used` so nothing claims it.
    pub library: &'t [(usize, String)],
    /// The names mode's neighbour runs: `(statement index, vendor path)`
    /// per statement that leaves a module which stays.
    pub library_statements: &'t [(usize, String)],
}

impl Default for FossilOptions<'_> {
    fn default() -> Self {
        FossilOptions {
            min_folder_files: MIN_FOLDER_FILES,
            trail: None,
            library: &[],
            library_statements: &[],
        }
    }
}

/// Why the fossil split could not place the bundle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FossilSplitError {
    /// The fossil map's inputs disagree.
    #[error(transparent)]
    Map(#[from] FossilMapError),
    /// The bundle records no module fossils.
    #[error(
        "fossil split: the bundle records no module fossils (no __esm init definitions) — fix detection or run with --disable fossil-split"
    )]
    NoFossils,
    /// A placed library module is not one of the bundle's fossils.
    #[error("library placement: module {module} is outside this bundle's fossils")]
    LibraryOutside { module: usize },
    /// A neighbour run names a statement the bundle does not have.
    #[error("library placement: statement {statement} of a run is outside this bundle")]
    RunOutside { statement: usize },
    /// A module ended without a file.
    #[error("fossil split: module {module} was never assigned a file")]
    Unassigned { module: usize },
}

/// `assignFossil`.
pub fn assign_fossil(
    body: &[Value],
    spans: &[(u32, u32)],
    hashes: &[String],
    prior: Option<&StableSplitLedger>,
    options: FossilOptions,
) -> Result<FossilAssignment, FossilSplitError> {
    let extract = extract_fossil_modules(body, hashes)?;
    if extract.modules.is_empty() {
        return Err(FossilSplitError::NoFossils);
    }
    // A module's identity is its hash multiset: a ledger hashed by another
    // function has no modules this run can match.
    let prior_modules: &[FossilLedgerModule] = prior
        .filter(|p| p.hashes_current())
        .and_then(|p| p.fossil_modules.as_deref())
        .unwrap_or(&[]);
    // The matcher's stems are MECHANICAL on both sides (the prior's are
    // recorded in its ledger); the files and folders take module names.
    let mechanical_stems: Vec<String> = extract
        .modules
        .iter()
        .map(|m| module_stem(m, body))
        .collect();
    let (file_stems, module_named): (Vec<String>, Vec<bool>) = extract
        .modules
        .iter()
        .map(|m| named_module_stem(m, body))
        .unzip();
    let fresh_tokens: Vec<Vec<String>> = extract
        .modules
        .iter()
        .map(|m| super::tokens::module_tokens(m, body))
        .collect();
    let matched = match_fossil_modules(
        &prior_signatures(prior_modules),
        &fresh_signatures(&extract, &mechanical_stems, &fresh_tokens),
    );

    let mut used = OrderedSet::default();
    used.add(FOSSIL_BOOTSTRAP_FILE);
    let mut file_of_module: Vec<Option<String>> = vec![None; extract.modules.len()];
    // The names mode's placed modules first: their vendor paths
    // are the index's spelling, decided upstream of any match — the prior
    // hop's ledger inherited the same path, so the two mechanisms agree;
    // on a disagreement the index wins, never the model's fresh name.
    for &(i, ref path) in options.library {
        if i >= extract.modules.len() {
            return Err(FossilSplitError::LibraryOutside { module: i });
        }
        let path = carried_content_name(i, path, &matched.matches, prior_modules, options.library)
            .unwrap_or(path);
        used.add(path);
        file_of_module[i] = Some(path.to_string());
    }
    for &(fresh_idx, prior_idx) in &matched.matches {
        if file_of_module[fresh_idx].is_some() {
            continue;
        }
        let file = prior_modules[prior_idx].file.clone();
        used.add(&file);
        file_of_module[fresh_idx] = Some(file);
    }
    // A module the matcher left unpaired whose carried statements all
    // lived in ONE prior file keeps that file: upstream split a
    // prior module in two (an init-less group, glued to the next module,
    // got its own init), the matcher pairs the prior with one half, and
    // the other half — unchanged code — would otherwise move to a new file.
    let prior_layout = prior.filter(|p| p.hashes_current());
    let prior_files = prior_hash_files(prior_layout, prior_modules);
    // Names are read from the same per-statement layout as the hashes:
    // a ledger whose layout is not usable gives no name evidence either.
    let name_layout = prior_layout.filter(|p| layout_is_usable(p, prior_modules));
    let mut evidence = CarriedEvidence::new(body, hashes, &prior_files, name_layout);
    evidence.module_files = prior_modules.iter().map(|m| m.file.as_str()).collect();
    let run_files = run_files(options.library_statements, options.library, &evidence, body)?;
    for (_, path) in &run_files {
        used.add(path);
    }
    let mut kept_tiers = matched.pair_tiers.clone();
    let mut kept_files = 0;
    for (i, module) in extract.modules.iter().enumerate() {
        if file_of_module[i].is_some() {
            continue;
        }
        if let Some(file) = kept_prior_file(module, &evidence) {
            used.add(file);
            file_of_module[i] = Some(file.to_string());
            kept_tiers.insert(i, KEPT_BY_CONTENT);
            kept_files += 1;
        }
    }
    let mut placements = infer_fossil_placements(
        &extract.modules,
        body,
        &file_stems,
        options.min_folder_files,
    );
    let hoisted = hoist_singleton_folders(&file_of_module, &mut placements, &used);
    let mut fresh_named = 0;
    let mut module_named_files = 0;
    for i in 0..extract.modules.len() {
        if file_of_module[i].is_some() {
            continue;
        }
        let file = claim_path(
            &format!("{}/{}", placements[i].folder, placements[i].file),
            &mut used,
        );
        file_of_module[i] = Some(file);
        fresh_named += 1;
        module_named_files += usize::from(module_named[i]);
    }
    let final_file: Vec<String> = file_of_module
        .into_iter()
        .enumerate()
        .map(|(i, f)| f.ok_or(FossilSplitError::Unassigned { module: i }))
        .collect::<Result<_, _>>()?;

    let mut assignment = vec![String::new(); body.len()];
    for (i, module) in extract.modules.iter().enumerate() {
        for &s in &module.statements {
            assignment[s] = final_file[i].clone();
        }
    }
    for &s in &extract.eager_zone {
        assignment[s] = FOSSIL_BOOTSTRAP_FILE.to_string();
    }
    let kept_statements = keep_carried_statements(
        &CarriedInput {
            extract: &extract,
            body,
            evidence: &evidence,
            final_file: &final_file,
            library: options.library,
        },
        &mut assignment,
    );
    // A run's statements leave their module last: the index's claim
    // outranks the file a statement lived in before.
    for (s, path) in &run_files {
        assignment[*s] = path.clone();
    }
    if let Some(trail) = options.trail {
        record_fossil_trail(
            trail,
            &FossilTrailInput {
                extract: &extract,
                body,
                spans,
                hashes,
                prior_files: &prior_files,
                matched: &kept_tiers,
                library: options.library,
                runs: &run_files.iter().map(|(s, _)| *s).collect(),
                final_file: &final_file,
                assignment: &assignment,
            },
        );
    }
    let homes: Vec<Option<&str>> = (0..body.len())
        .map(|s| prior_home(&evidence, body, s))
        .collect();
    let prior_pairs = prior_pairs(&extract, &evidence, &homes, prior_modules);
    Ok(FossilAssignment {
        assignment,
        prior_pairs,
        fossil_modules: extract
            .modules
            .iter()
            .zip(fresh_tokens)
            .enumerate()
            .map(|(i, (m, tokens))| FossilLedgerModule {
                file: final_file[i].clone(),
                hashes: m.hashes.clone(),
                imports: m.imports.clone(),
                declared: m.declared.clone(),
                tokens,
                source_path: m.source_path.clone(),
                mechanical_stem: mechanical_stems[i].clone(),
            })
            .collect(),
        stats: FossilStats {
            modules: extract.modules.len(),
            inherited_files: matched.matches.len(),
            kept_files,
            kept_statements,
            fresh_named_files: fresh_named,
            module_named_files,
            eager_statements: extract.eager_zone.len(),
            match_tiers: matched.tiers,
            hoisted_singletons: hoisted,
        },
    })
}

/// Every statement's one prior statement ([`prior_home`]: the hash this
/// bundle holds once, else the names), with what upstream did to its
/// module: the prior module is the one module holding the statement's
/// hash. Empty without prior evidence.
fn prior_pairs(
    extract: &FossilExtract,
    evidence: &CarriedEvidence<'_, '_>,
    homes: &[Option<&str>],
    prior_modules: &[FossilLedgerModule],
) -> Vec<Option<PriorPair>> {
    if evidence.prior_files.is_empty() {
        return Vec::new();
    }
    let mut prior_module: HashMap<&str, Option<usize>> = HashMap::new();
    for (i, m) in prior_modules.iter().enumerate() {
        for h in &m.hashes {
            prior_module
                .entry(h.as_str())
                .and_modify(|held| *held = held.filter(|&j| j == i))
                .or_insert(Some(i));
        }
    }
    let mut out = vec![None; evidence.hashes.len()];
    let mut pair = |s: usize, fresh: Option<&FossilModule>| {
        let Some(file) = homes[s] else {
            return;
        };
        let by_hash = evidence.by_hash(s).is_some() && evidence.hash_is_unique(s);
        let prior = prior_module
            .get(evidence.hashes[s].as_str())
            .copied()
            .flatten()
            .filter(|_| by_hash);
        let module = match (fresh, prior) {
            (Some(fresh), Some(prior)) => {
                if same_module(&fresh.hashes, &prior_modules[prior].hashes) {
                    ModuleChange::Same
                } else {
                    ModuleChange::Regrouped
                }
            }
            _ => ModuleChange::Unknown,
        };
        out[s] = Some(PriorPair {
            file: file.to_string(),
            module,
        });
    };
    for module in &extract.modules {
        for &s in &module.statements {
            pair(s, Some(module));
        }
    }
    for &s in &extract.eager_zone {
        pair(s, None);
    }
    out
}

/// Do two modules share at least half their statement hashes (multiset
/// Jaccard over the two SORTED hash lists)?
fn same_module(fresh: &[String], prior: &[String]) -> bool {
    crate::similarity::sorted_jaccard(fresh, prior) >= 0.5
}

/// The prior file of a statement with one prior statement
/// ([`CarriedEvidence::prior_file`]). The entry file is none: it is the
/// eager zone's. An export registration has none either: its shape
/// repeats for every module with the same number of exports, so its hash
/// pairs it with another module's ([`follow_namespaces`]).
fn prior_home<'p>(evidence: &CarriedEvidence<'_, 'p>, body: &[Value], s: usize) -> Option<&'p str> {
    if export_registration_target(&body[s]).is_some() {
        return None;
    }
    evidence
        .prior_file(s, true)
        .filter(|file| *file != FOSSIL_BOOTSTRAP_FILE)
}

/// The prior path a library module keeps instead of its synthetic one.
/// A synthetic vendor name is the module's own content key
/// ([`is_synthetic_vendor_path`]), so one edit to the module renames its
/// file, and every app file that loads it changes its `require` line and
/// its module alias. When the matcher pairs the module with a prior
/// module whose file is ALSO a synthetic name in the SAME package folder,
/// and no other library module of this run claims that path, the module
/// keeps it. An index-composed path (the index named the file) always
/// wins, as does any path in another package.
fn carried_content_name<'p>(
    module: usize,
    path: &str,
    matches: &[(usize, usize)],
    prior_modules: &'p [FossilLedgerModule],
    library: &[(usize, String)],
) -> Option<&'p str> {
    if !is_synthetic_vendor_path(path) {
        return None;
    }
    let &(_, prior) = matches.iter().find(|&&(fresh, _)| fresh == module)?;
    let prior_path = prior_modules.get(prior)?.file.as_str();
    (prior_path != path
        && is_synthetic_vendor_path(prior_path)
        && folder_of_path(prior_path) == folder_of_path(path)
        && !library.iter().any(|(_, p)| p == prior_path))
    .then_some(prior_path)
}

/// The trail tier of a module placed by [`kept_prior_file`].
const KEPT_BY_CONTENT: &str = "kept-by-content";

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
fn prior_hash_files<'p>(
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

/// Which prior file a fresh statement came from, read two ways:
/// its HASH (the prior held that exact statement in one file) or,
/// when the hash gives no evidence, its NAMES (every name it declares is
/// declared by this one statement of the bundle and by one statement of
/// the prior, all in the same prior file). A name is the prior's when the
/// naming stage carried it — an edited function keeps its prior name, and
/// of two statements with one shape, only the carried one has it.
struct CarriedEvidence<'a, 'p> {
    hashes: &'a [String],
    prior_files: &'a HashMap<&'p str, Option<&'p str>>,
    fresh_hash_count: HashMap<&'a str, usize>,
    names: Vec<Vec<String>>,
    fresh_name_count: HashMap<String, usize>,
    prior_names: Option<&'p HashMap<String, Vec<String>>>,
    /// Name → the hash of the one prior statement declaring it (`None`
    /// when several did), from the prior's emitted layout.
    prior_name_hash: HashMap<&'p str, Option<&'p str>>,
    /// The files the prior's modules were filed in. A vendor file that is
    /// none of them held a neighbour run's statements only.
    module_files: HashSet<&'p str>,
}

/// Name → the hash of the one prior statement that declares it, read from
/// the prior ledger's emitted layout (`emitNames` + `emitHashes`, the
/// names as shipped).
fn prior_name_hashes(prior: Option<&StableSplitLedger>) -> HashMap<&str, Option<&str>> {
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

impl<'a, 'p> CarriedEvidence<'a, 'p> {
    fn new(
        body: &[Value],
        hashes: &'a [String],
        prior_files: &'a HashMap<&'p str, Option<&'p str>>,
        prior: Option<&'p StableSplitLedger>,
    ) -> Self {
        let mut fresh_hash_count: HashMap<&str, usize> = HashMap::new();
        for h in hashes {
            *fresh_hash_count.entry(h.as_str()).or_default() += 1;
        }
        let names: Vec<Vec<String>> = body.iter().map(declared_names).collect();
        let mut fresh_name_count: HashMap<String, usize> = HashMap::new();
        for n in names.iter().flatten() {
            *fresh_name_count.entry(n.clone()).or_default() += 1;
        }
        CarriedEvidence {
            hashes,
            prior_files,
            fresh_hash_count,
            names,
            fresh_name_count,
            prior_names: prior.map(|p| &p.name_to_files),
            prior_name_hash: prior_name_hashes(prior),
            module_files: HashSet::new(),
        }
    }

    /// The prior file the statement's hash names, if any.
    fn by_hash(&self, s: usize) -> Option<&'p str> {
        self.prior_files
            .get(self.hashes[s].as_str())
            .copied()
            .flatten()
    }

    fn hash_is_unique(&self, s: usize) -> bool {
        self.fresh_hash_count[self.hashes[s].as_str()] == 1
    }

    /// The prior file the statement's names name, if any. A name is
    /// evidence only when the prior statement that declared it is not
    /// still in this bundle as ANOTHER statement: before the per-file
    /// reconcile, a new statement can wear a name the prior gave code
    /// this bundle still holds under a new name.
    fn by_name(&self, s: usize) -> Option<&'p str> {
        let prior_names = self.prior_names?;
        let mut file: Option<&'p str> = None;
        for n in &self.names[s] {
            if self.fresh_name_count[n] != 1 {
                return None;
            }
            let prior_hash = self.prior_name_hash.get(n.as_str()).copied().flatten()?;
            if prior_hash != self.hashes[s] && self.fresh_hash_count.contains_key(prior_hash) {
                return None;
            }
            let [f] = prior_names.get(n)?.as_slice() else {
                return None;
            };
            if file.is_some_and(|g| g != f.as_str()) {
                return None;
            }
            file = Some(f.as_str());
        }
        file
    }

    /// Did the prior file hold a neighbour run's statements: a content
    /// name under `vendor/` that is no prior module's file?
    fn is_run_file(&self, prior: &str) -> bool {
        is_synthetic_vendor_path(prior) && !self.module_files.contains(prior)
    }

    /// The statement's prior file: its hash when the prior held it in one
    /// file (and, with `unique_hash`, this bundle holds it once), else
    /// its names.
    fn prior_file(&self, s: usize, unique_hash: bool) -> Option<&'p str> {
        match self.by_hash(s) {
            Some(f) if !unique_hash || self.hash_is_unique(s) => Some(f),
            _ => self.by_name(s),
        }
    }
}

/// Does the prior ledger carry a per-statement layout this run can read:
/// a hash per statement, and every file its modules name actually written?
fn layout_is_usable(prior: &StableSplitLedger, prior_modules: &[FossilLedgerModule]) -> bool {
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

/// The prior file an unmatched module keeps. Its carried statements (those
/// with a prior file, [`CarriedEvidence::prior_file`]) must be more than
/// half the module, and then either all name the SAME file, or
/// more than half of them name one APP file (upstream carved a new
/// module out of prior modules — a new chunk, a new init — and most of its
/// code came from one file; its carried statements stay where they were
/// either way, so the choice only decides where the module's init
/// and its new statements go, and a fresh file there is a new file every
/// importer of the init must require). New statements (no prior file) and
/// ambiguous ones (several) do not vote. None otherwise — the module is
/// named fresh.
fn kept_prior_file<'p>(
    module: &FossilModule,
    evidence: &CarriedEvidence<'_, 'p>,
) -> Option<&'p str> {
    // Prior file → carried statements naming it, in first-seen order (no
    // hash-map order reaches the decision).
    let mut votes: Vec<(&'p str, usize)> = Vec::new();
    for &s in &module.statements {
        let Some(f) = evidence.prior_file(s, false) else {
            continue;
        };
        bump(&mut votes, &f);
    }
    let carried: usize = votes.iter().map(|&(_, n)| n).sum();
    if carried * 2 <= module.statements.len() {
        return None;
    }
    match votes.as_slice() {
        // A neighbour run's file is no module's: a module made of
        // statements that came from one gets a file of its own.
        [(only, _)] => {
            Some(*only).filter(|f| app_module_file(f) || evidence.module_files.contains(f))
        }
        _ => votes
            .iter()
            .find(|&&(f, n)| n * 2 > carried && app_module_file(f))
            .map(|&(f, _)| f),
    }
}

/// What [`keep_carried_statements`] reads.
struct CarriedInput<'a, 'p> {
    extract: &'a FossilExtract,
    body: &'a [Value],
    evidence: &'a CarriedEvidence<'a, 'p>,
    final_file: &'a [String],
    library: &'a [(usize, String)],
}

/// Is `file` a path a carried statement may be filed back into? Library
/// paths belong to the library placement (the index decides them), and
/// the entry file to the eager zone.
fn app_module_file(file: &str) -> bool {
    !file.starts_with("vendor/") && file != FOSSIL_BOOTSTRAP_FILE
}

/// Every carried statement — a hash this bundle holds once and the prior
/// held in exactly ONE file — goes back to that file when its module went
/// to another. The
/// markers cut a module at its init, so an init-less run of declarations
/// is glued to whichever module the bundler emits next; when the bundler
/// emits another module in between, or a new init appears, the run joins
/// a different module and would change file although no statement in it
/// changed. The module's own init stays with the module, as do library
/// modules and statements whose prior file was a library module's path or
/// the entry. A statement the prior held in a neighbour run's file goes
/// back there too: a claim that comes and goes between releases moves no
/// unchanged code. Returns how many statements were refiled.
fn keep_carried_statements(input: &CarriedInput, assignment: &mut [String]) -> usize {
    // The hash is rename-blind, so small shapes collide: a statement is
    // the prior's by hash only when this bundle holds its hash once, and
    // otherwise by its names.
    let mut kept = 0;
    for (i, module) in input.extract.modules.iter().enumerate() {
        let file = input.final_file[i].as_str();
        if !app_module_file(file) || input.library.iter().any(|&(lib, _)| lib == i) {
            continue;
        }
        for &s in &module.statements {
            if s == module.init_index {
                continue;
            }
            let Some(prior) = input.evidence.prior_file(s, true) else {
                continue;
            };
            if prior != file && (app_module_file(prior) || input.evidence.is_run_file(prior)) {
                assignment[s] = prior.to_string();
                kept += 1;
            }
        }
        kept += follow_namespaces(input, module, file, assignment);
    }
    kept
}

/// An export registration (`register(ns, { name: () => binding })`) goes
/// where the statement declaring its namespace went, when that statement
/// is in the same module and was refiled: its shape repeats for
/// every module with the same number of exports, so its hash never says
/// which file it came from. Returns how many were refiled.
fn follow_namespaces(
    input: &CarriedInput,
    module: &FossilModule,
    file: &str,
    assignment: &mut [String],
) -> usize {
    let mut kept = 0;
    for &s in &module.statements {
        let Some(target) = export_registration_target(&input.body[s]) else {
            continue;
        };
        let home = module
            .statements
            .iter()
            .find(|&&d| input.evidence.names[d].iter().any(|n| n == target));
        let Some(&home) = home else { continue };
        if assignment[home] != assignment[s] {
            assignment[s] = assignment[home].clone();
            kept += usize::from(assignment[s] != file);
        }
    }
    kept
}

/// The trail tier of a statement placed by [`keep_carried_statements`].
const KEPT_STATEMENT: &str = "fossil:kept-statement";

/// The trail tier of a statement a neighbour run moved.
const RUN_STATEMENT: &str = "library-run";

/// The file of every statement a neighbour run moves, statement order.
/// A run is named by its own content, so one edit renames its file; when
/// more than half of its statements lived in ONE prior file that is also
/// a content name in the same package folder, and no library placement of
/// this run takes that path, the run keeps it (as an edited library
/// module does, [`carried_content_name`]).
fn run_files(
    statements: &[(usize, String)],
    library: &[(usize, String)],
    evidence: &CarriedEvidence<'_, '_>,
    body: &[Value],
) -> Result<Vec<(usize, String)>, FossilSplitError> {
    if let Some(&(statement, _)) = statements.iter().find(|(s, _)| *s >= body.len()) {
        return Err(FossilSplitError::RunOutside { statement });
    }
    let mut by_path: std::collections::BTreeMap<&str, Vec<usize>> =
        std::collections::BTreeMap::new();
    for (s, path) in statements {
        by_path.entry(path.as_str()).or_default().push(*s);
    }
    let taken =
        |prior: &str| by_path.contains_key(prior) || library.iter().any(|(_, p)| p == prior);
    let mut out: Vec<(usize, String)> = Vec::new();
    for (path, members) in &by_path {
        let kept = carried_run_name(path, members, evidence).filter(|prior| !taken(prior));
        let file = kept.unwrap_or(path);
        out.extend(members.iter().map(|&s| (s, file.to_string())));
    }
    out.sort();
    Ok(out)
}

/// The one prior file more than half of a run's statements lived in, when
/// it is a content name in the run's package folder.
fn carried_run_name<'p>(
    path: &str,
    members: &[usize],
    evidence: &CarriedEvidence<'_, 'p>,
) -> Option<&'p str> {
    if !is_synthetic_vendor_path(path) {
        return None;
    }
    let mut votes: Vec<(&'p str, usize)> = Vec::new();
    for &s in members {
        let Some(f) = evidence.prior_file(s, true) else {
            continue;
        };
        bump(&mut votes, &f);
    }
    let &(prior, n) = votes.iter().max_by_key(|&&(_, n)| n)?;
    (n * 2 > members.len()
        && prior != path
        && is_synthetic_vendor_path(prior)
        && folder_of_path(prior) == folder_of_path(path))
    .then_some(prior)
}

struct FossilTrailInput<'a> {
    extract: &'a FossilExtract,
    body: &'a [Value],
    spans: &'a [(u32, u32)],
    hashes: &'a [String],
    prior_files: &'a HashMap<&'a str, Option<&'a str>>,
    matched: &'a HashMap<usize, &'static str>,
    /// The names mode's pre-filled modules: they record their
    /// own tier so the trail is the one record of what the index moved.
    library: &'a [(usize, String)],
    /// The statements a neighbour run moved.
    runs: &'a HashSet<usize>,
    final_file: &'a [String],
    /// The per-statement files, kept statements included.
    assignment: &'a [String],
}

/// `recordFossilTrail`: every wrapper statement into the placement trail.
/// `priorFile` is hash-keyed: the ONE prior module file holding this
/// statement's hash (ambiguous = no evidence).
fn record_fossil_trail(trail: &mut PlacementTrail, input: &FossilTrailInput) {
    for (i, module) in input.extract.modules.iter().enumerate() {
        let placed_by = if input.library.iter().any(|&(lib, _)| lib == i) {
            "library-index".to_string()
        } else {
            match input.matched.get(&i) {
                Some(tier) => format!("fossil:{tier}"),
                None => "fossil-fresh".to_string(),
            }
        };
        for &s in &module.statements {
            let prior_file = input
                .prior_files
                .get(input.hashes[s].as_str())
                .copied()
                .flatten()
                .map(str::to_string);
            let from = prior_file.as_ref().map(|_| "hash");
            trail.record(TrailEntry {
                index: s,
                span: Some(input.spans[s]),
                names: declared_names(&input.body[s]),
                placed_by: if input.runs.contains(&s) {
                    RUN_STATEMENT.to_string()
                } else if input.assignment[s] == input.final_file[i] {
                    placed_by.clone()
                } else {
                    KEPT_STATEMENT.to_string()
                },
                file: input.assignment[s].clone(),
                prior_file,
                prior_file_from: from,
                ..TrailEntry::default()
            });
        }
    }
    for &s in &input.extract.eager_zone {
        trail.record(TrailEntry {
            index: s,
            span: Some(input.spans[s]),
            names: declared_names(&input.body[s]),
            placed_by: "fossil-eager".to_string(),
            file: FOSSIL_BOOTSTRAP_FILE.to_string(),
            ..TrailEntry::default()
        });
    }
}

#[cfg(test)]
mod fossil_test;
