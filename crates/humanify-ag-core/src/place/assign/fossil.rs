//! Fossil-guided statement assignment:
//! emit the file layout the bundle RECORDS instead of
//! approximating one.
//!
//! - each fossil module ([`crate::twins::fossil`]) becomes ONE file;
//! - a statement with one prior statement is written to that statement's
//!   file ([`prior_home`]): a module goes where its own init was, a
//!   statement glued to another module this release stays where it was,
//!   and a library claim that comes, goes or changes package moves no such
//!   statement ([`keep_prior_places`]);
//! - a module whose init has no prior place and that is matched to the
//!   prior release ([`super::fossil_match`]) inherits its prior file path
//!   VERBATIM;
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

use super::bundler_helpers::{BUNDLER_HELPERS_FILE, bundler_helpers};
use super::cold_files::{LONG_FILE_BYTES, LongFile, references_among};
use super::fossil_match::{FossilSignature, INIT_PAIR_TIER, match_fossil_modules};
use crate::modules::vendor_names::package_of_vendor_path;
use crate::place::ledger::{FossilLedgerModule, StableSplitLedger};
use crate::place::library_layout::is_synthetic_vendor_path;
use crate::place::prior_moves::{HeldBack, ModuleChange, NewCode, PriorPair};
use crate::place::stems::{module_stem_of_wrapper, stem_of};
use crate::place::trail::{PlacementTrail, TrailEntry};
use crate::twins::fossil::{
    FossilExtract, FossilMapError, FossilModule, declared_names, export_registration_getters,
    export_registration_target, extract_known_modules, is_init_call_statement, pair_inits_by_code,
};
use crate::twins::init_pair::{InitClaim, init_evidence, same_module};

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
    /// Modules filed where their own init statement was in the prior
    /// ([`prior_home`]).
    pub init_kept_files: usize,
    /// Modules filed in the file of the prior module the matcher paired
    /// them with.
    pub inherited_files: usize,
    /// Unmatched modules that kept the one prior file their carried
    /// statements lived in ([`kept_prior_file`]).
    pub kept_files: usize,
    /// Paired statements filed in their prior file although their module
    /// or their library region went elsewhere ([`keep_prior_places`]).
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
    /// Per statement: the file its library claim names, when the statement
    /// was kept in its prior file instead (the load-time cycle guard may
    /// release it there).
    pub claimed: Vec<Option<String>>,
    /// What keeping prior places cost the library placement.
    pub held_back: HeldBack,
    /// Where the statements with no prior statement went
    /// ([`place_new_statements`]).
    pub new_code: NewCode,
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
    if let Some(stem) = declared_stem(&module.own_statements, &module.declared, body) {
        return stem;
    }
    match module.hashes.first() {
        Some(h) => format!("module-{}", crate::detect::js_text::js_prefix(h, 8)),
        None => "module-empty".to_string(),
    }
}

/// The stem a group of statements gets from what it declares: its first
/// function or class, else the first declared name that is not a library
/// import. The ONE reading of "what do these statements call themselves":
/// a module's mechanical stem and a new run's file ([`run_file`]).
fn declared_stem(statements: &[usize], declared: &[String], body: &[Value]) -> Option<String> {
    for &i in statements {
        let stmt = &body[i];
        if matches!(node_type(stmt), "FunctionDeclaration" | "ClassDeclaration")
            && let Some(name) = stmt
                .get("id")
                .and_then(|id| id.get("name"))
                .and_then(Value::as_str)
        {
            return Some(stem_of(name));
        }
    }
    // A library import does not name a file: `pathModule23 =
    // require("path")` says nothing about what the module is for, and its
    // number is the bundle's, not the file's.
    let mut imports = HashSet::new();
    for &i in statements {
        collect_library_imports(&body[i], &mut imports);
    }
    declared
        .iter()
        .find(|n| !imports.contains(*n))
        .map(|first| stem_of(first))
}

/// The names the module's statements bind to a library import — a
/// declarator or plain `=` assignment whose value is `require("<package>")`
/// (`naming::plumbing::is_library_specifier`). Any such write counts: a
/// stem skip only needs "this name came from an import".
pub(crate) fn library_import_names(module: &FossilModule, body: &[Value]) -> HashSet<String> {
    let mut out = HashSet::new();
    for &i in &module.own_statements {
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
            hashes: m.code.clone(),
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
            hashes: m.code.clone(),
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
    /// The names mode's placed modules: `(module index, vendor path)`. The
    /// path is where the module's statements go unless they have a prior
    /// place ([`prior_home`]); it seeds `used` so no fresh name claims it.
    pub library: &'t [(usize, String)],
    /// The names mode's neighbour runs: `(statement index, vendor path)`
    /// per statement that leaves a module which stays.
    pub library_statements: &'t [(usize, String)],
    /// Per statement, its source module (empty: none is known).
    pub module_of: &'t [usize],
}

impl Default for FossilOptions<'_> {
    fn default() -> Self {
        FossilOptions {
            min_folder_files: MIN_FOLDER_FILES,
            trail: None,
            library: &[],
            library_statements: &[],
            module_of: &[],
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
    let extract = extract_known_modules(body, hashes, options.module_of)?;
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
    let prior_layout = prior.filter(|p| p.hashes_current());
    let prior_files = prior_hash_files(prior_layout, prior_modules);
    // Names are read from the same per-statement layout as the hashes:
    // a ledger whose layout is not usable gives no name evidence either.
    let name_layout = prior_layout.filter(|p| layout_is_usable(p, prior_modules));
    let mut evidence = CarriedEvidence::new(body, hashes, &prior_files, name_layout);
    evidence.module_files = prior_modules.iter().map(|m| m.file.as_str()).collect();
    let PriorHomes { homes, init_pairs } = prior_homes(&evidence, body, &extract, prior_modules);
    // The module match starts from the init pairs: a prior module whose
    // init lives on in a module of this bundle is no other module's match.
    let matched = match_fossil_modules(
        &prior_signatures(prior_modules),
        &fresh_signatures(&extract, &mechanical_stems, &fresh_tokens),
        &init_pairs,
    );
    let regions = library_regions(&extract, options.library, options.library_statements, body)?;
    let region_files = region_files(&regions, &homes);

    let PriorPlaces {
        mut used,
        mut file_of_module,
        kept_tiers,
        init_kept,
        inherited,
        kept_files,
    } = prior_places(&PriorPlacesInput {
        extract: &extract,
        homes: &homes,
        library: options.library,
        region_files: &region_files,
        matched: &matched,
        prior_modules,
        evidence: &evidence,
    });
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
    let mut final_file: Vec<String> = file_of_module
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
    let vanished = vanished_neighbours(name_layout, &evidence.fresh_hash_count);
    let places = PlacesInput {
        extract: &extract,
        body,
        evidence: &evidence,
        homes: &homes,
        regions: &regions,
        region_files: &region_files,
        vanished: &vanished,
    };
    let kept = keep_prior_places(&places, &mut assignment);
    let kept_statements = kept.kept;
    let run_statements: HashSet<usize> = regions[options.library.len()..]
        .iter()
        .flat_map(|r| r.members.iter().copied())
        .collect();
    let helpers = file_bundler_helpers(body, &mut assignment);
    let mut new_places = if evidence.prior_files.is_empty() {
        let mut tiers = HashMap::new();
        cut_long_files(&places, spans, &mut used, &mut assignment, &mut tiers);
        file_stand_ins(&places, &mut assignment, &mut final_file, &mut tiers);
        NewPlaces {
            tiers,
            counts: NewCode::default(),
        }
    } else {
        place_new_statements(&places, spans, &mut used, &mut assignment)
    };
    (new_places.tiers).extend(helpers.into_iter().map(|s| (s, BUNDLER_HELPER)));
    repeats_follow_the_first(&evidence, &mut assignment);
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
                runs: &run_statements,
                held: &kept.claimed,
                new_tiers: &new_places.tiers,
                final_file: &final_file,
                assignment: &assignment,
            },
        );
    }
    let prior_pairs = prior_pairs(&extract, &evidence, &homes, prior_modules);
    Ok(FossilAssignment {
        assignment,
        prior_pairs,
        claimed: kept.claimed,
        held_back: kept.held_back,
        new_code: new_places.counts,
        fossil_modules: extract
            .modules
            .iter()
            .zip(fresh_tokens)
            .enumerate()
            .map(|(i, (m, tokens))| FossilLedgerModule {
                file: final_file[i].clone(),
                hashes: m.hashes.clone(),
                code: m.code.clone(),
                init_code: m.init_code.clone(),
                imports: m.imports.clone(),
                declared: m.declared.clone(),
                tokens,
                source_path: m.source_path.clone(),
                mechanical_stem: mechanical_stems[i].clone(),
            })
            .collect(),
        stats: FossilStats {
            modules: extract.modules.len(),
            init_kept_files: init_kept,
            inherited_files: inherited,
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

/// What [`prior_places`] reads.
struct PriorPlacesInput<'a, 'p> {
    extract: &'a FossilExtract,
    homes: &'a [Option<&'p str>],
    library: &'a [(usize, String)],
    region_files: &'a [String],
    matched: &'a super::fossil_match::FossilMatchResult,
    prior_modules: &'p [FossilLedgerModule],
    evidence: &'a CarriedEvidence<'a, 'p>,
}

/// The modules filed by what the prior or the library placement says,
/// before any fresh name.
struct PriorPlaces {
    used: OrderedSet,
    file_of_module: Vec<Option<String>>,
    /// Module → the trail tier that placed it.
    kept_tiers: HashMap<usize, &'static str>,
    init_kept: usize,
    inherited: usize,
    kept_files: usize,
}

/// Each module's file from the prior, in this order: where its own init
/// was ([`prior_homes`]); a claimed module's region file; the matched
/// prior module's file (the match starts from the init pairs, so a prior
/// module whose init lives on elsewhere is in no tier's pool); the file the
/// code its init runs was in ([`kept_init_file`]); the file its
/// carried statements name ([`kept_prior_file`]). `None` is left for a
/// fresh name.
fn prior_places(input: &PriorPlacesInput) -> PriorPlaces {
    let modules = &input.extract.modules;
    let mut out = PriorPlaces {
        used: OrderedSet::default(),
        file_of_module: vec![None; modules.len()],
        kept_tiers: input.matched.pair_tiers.clone(),
        init_kept: 0,
        inherited: 0,
        kept_files: 0,
    };
    out.used.add(FOSSIL_BOOTSTRAP_FILE);
    out.used.add(BUNDLER_HELPERS_FILE);
    // A module goes where its own init statement was: the init is the
    // module, so its one prior statement outranks the module match's
    // tiers (which pair small modules by weak signals) and a library
    // claim.
    for (i, module) in modules.iter().enumerate() {
        if let Some(home) = input.homes[module.init_index] {
            out.used.add(home);
            out.file_of_module[i] = Some(home.to_string());
            out.init_kept += 1;
        }
    }
    // The names mode's placed modules next: a claimed module with no
    // prior place takes its region's file.
    for file in input.region_files {
        out.used.add(file);
    }
    for (region, &(i, _)) in input.library.iter().enumerate() {
        if out.file_of_module[i].is_none() {
            out.file_of_module[i] = Some(input.region_files[region].clone());
        }
    }
    place_matched(input, &mut out);
    // An init broken off another stays with the code it runs: its module's
    // statements have places of their own, that code has only the init's.
    let run_files = prior_run_files(input.prior_modules);
    for (i, module) in modules.iter().enumerate() {
        if out.file_of_module[i].is_none()
            && let Some(file) = kept_init_file(module, &run_files)
        {
            out.used.add(file);
            out.file_of_module[i] = Some(file.to_string());
            out.kept_tiers.insert(i, KEPT_BY_CONTENT);
            out.kept_files += 1;
        }
    }
    // A module the matcher left unpaired whose carried statements all
    // lived in ONE prior file keeps that file: upstream split a
    // prior module in two (an init-less group, glued to the next module,
    // got its own init), the matcher pairs the prior with one half, and
    // the other half — unchanged code — would otherwise move to a new file.
    for (i, module) in modules.iter().enumerate() {
        if out.file_of_module[i].is_some() {
            continue;
        }
        if let Some(file) = kept_prior_file(module, input.evidence) {
            out.used.add(file);
            out.file_of_module[i] = Some(file.to_string());
            out.kept_tiers.insert(i, KEPT_BY_CONTENT);
            out.kept_files += 1;
        }
    }
    out
}

/// The module match's part of [`prior_places`]: a matched module with no
/// file yet takes the prior module's.
fn place_matched(input: &PriorPlacesInput<'_, '_>, out: &mut PriorPlaces) {
    for &(fresh_idx, prior_idx) in &input.matched.matches {
        let file = input.prior_modules[prior_idx].file.as_str();
        if let Some(placed) = &out.file_of_module[fresh_idx] {
            if placed != file {
                out.kept_tiers.insert(fresh_idx, INIT_PAIR_TIER);
            }
            continue;
        }
        out.used.add(file);
        out.file_of_module[fresh_idx] = Some(file.to_string());
        out.inherited += 1;
    }
    for (i, placed) in out.file_of_module.iter().enumerate() {
        if placed.is_some() && !out.kept_tiers.contains_key(&i) {
            out.kept_tiers.insert(i, INIT_PAIR_TIER);
        }
    }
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
                if same_module(&fresh.code, &prior_modules[prior].code) {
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

/// The file a statement with one prior statement is written to: that
/// statement's. The ONE answer to "does this statement keep its prior
/// place" — a module's file (through its init, [`prior_homes`]), a
/// library region's file (through its members) and every single statement
/// read it here. The
/// entry file is no home: it is the eager zone's, and code that left the
/// eager zone runs when its module does. An export registration has no
/// home of its own either: its shape repeats for every module with the
/// same number of exports, so its hash pairs it with another module's,
/// and it goes where its namespace goes ([`follow_namespaces`]).
fn prior_home<'p>(evidence: &CarriedEvidence<'_, 'p>, body: &[Value], s: usize) -> Option<&'p str> {
    if export_registration_target(&body[s]).is_some() {
        return None;
    }
    evidence
        .prior_file(s, true)
        .filter(|file| *file != FOSSIL_BOOTSTRAP_FILE)
}

/// Every statement's prior home, and the module pairs the init homes make.
struct PriorHomes<'p> {
    /// Per statement: [`prior_home`], less the init homes
    /// [`init_prior_module`] does not confirm.
    homes: Vec<Option<&'p str>>,
    /// `(fresh module, prior module)` per init whose prior module is
    /// known, in module order: the module matcher's seeds.
    init_pairs: Vec<(usize, usize)>,
}

/// [`prior_home`] for every statement. An init stands for its module, so
/// its home is also the answer to "which prior module does this module
/// continue": the pair is handed to the module matcher, and an init paired
/// by its NAME alone keeps its home only when the modules agree.
fn prior_homes<'p>(
    evidence: &CarriedEvidence<'_, 'p>,
    body: &[Value],
    extract: &FossilExtract,
    prior_modules: &'p [FossilLedgerModule],
) -> PriorHomes<'p> {
    let mut homes: Vec<Option<&'p str>> = (0..body.len())
        .map(|s| prior_home(evidence, body, s))
        .collect();
    let mut in_file: HashMap<&str, Vec<usize>> = HashMap::new();
    for (j, m) in prior_modules.iter().enumerate() {
        in_file.entry(m.file.as_str()).or_default().push(j);
    }
    let mut by_init_name: HashMap<&str, Option<usize>> = HashMap::new();
    for (j, m) in prior_modules.iter().enumerate() {
        if let Some(name) = m.declared.last() {
            (by_init_name.entry(name.as_str()))
                .and_modify(|held| *held = None)
                .or_insert(Some(j));
        }
    }
    let by_code = pair_inits_by_code(
        extract.modules.iter().map(|m| m.init_code.as_str()),
        prior_modules.iter().map(|m| m.init_code.as_str()),
    );
    let mut init_pairs = Vec::new();
    for (i, module) in extract.modules.iter().enumerate() {
        let s = module.init_index;
        // The init statement itself, then the code it runs, then its
        // name. A statement that only starts other modules is a count of
        // calls and pairs by its name alone.
        let same_statement = (!module.init_code.is_empty() && evidence.hash_is_unique(s))
            .then(|| evidence.by_hash(s))
            .flatten();
        let by_code = by_code[i].filter(|_| same_statement.is_none());
        homes[s] = same_statement
            .or_else(|| by_code.map(|j| prior_modules[j].file.as_str()))
            .or_else(|| evidence.by_name(s))
            .filter(|file| *file != FOSSIL_BOOTSTRAP_FILE);
        let Some(mut home) = homes[s] else {
            continue;
        };
        let by_name = by_init_name
            .get(module.init_name.as_str())
            .copied()
            .flatten();
        let in_home = |file: &str| in_file.get(file).map_or(&[][..], Vec::as_slice);
        if same_statement.is_some() || by_code.is_some() {
            let paired = by_code.or_else(|| {
                let mut holders = (in_home(home).iter().copied())
                    .filter(|&j| prior_modules[j].hashes.contains(&evidence.hashes[s]));
                holders.next().filter(|_| holders.next().is_none())
            });
            let named = by_name.and_then(|j| {
                let paired = paired.map(|k| &prior_modules[k]);
                named_home(module, &homes, (home, paired), &prior_modules[j])
            });
            let Some(file) = named else {
                init_pairs.extend(paired.map(|j| (i, j)));
                continue;
            };
            home = file;
            homes[s] = Some(file);
        }
        match init_prior_module(evidence, module, home, in_home(home), prior_modules) {
            InitPair::Module(j) => init_pairs.push((i, j)),
            InitPair::Statement => {}
            InitPair::Refused => homes[s] = None,
        }
    }
    PriorHomes { homes, init_pairs }
}

/// The file of the prior module an init's NAME pairs it with (`named`), in
/// place of `home`, the one its code gives (that of `paired`). An init's code can be one
/// assignment of a shape many modules have, and an edited init can take
/// another module's prior shape. The name wins when the module shares half
/// its code with the prior module of that name and not with the module
/// whose shape it took, and more of its other statements lived in that
/// module's file than in the other's.
fn named_home<'p>(
    module: &FossilModule,
    homes: &[Option<&'p str>],
    (home, paired): (&str, Option<&FossilLedgerModule>),
    named: &'p FossilLedgerModule,
) -> Option<&'p str> {
    if named.file == home
        || !same_module(&module.code, &named.code)
        || paired.is_some_and(|p| same_module(&module.code, &p.code))
    {
        return None;
    }
    let lived_in = |file: &str| {
        (module.own_statements.iter())
            .filter(|&&t| t != module.init_index && homes[t] == Some(file))
            .count()
    };
    (lived_in(&named.file) > lived_in(home)).then_some(named.file.as_str())
}

/// What an init's prior home says about its module.
enum InitPair {
    /// The module continues this prior module.
    Module(usize),
    /// The init keeps its prior file, but no single prior module of that
    /// file is known to have held it.
    Statement,
    /// The init is paired by name alone and nothing else says its module
    /// lived there: no pair.
    Refused,
}

/// The prior module an init with the home `home` continues, among the
/// prior modules filed there (`candidates`), when its code pairs it with
/// none ([`pair_inits_by_code`]). It is paired by its name, and the
/// naming stage names an init from its setup body's shape, which
/// look-alike modules share. Such a name says which module this is only
/// when something of the module itself agrees: the module and the prior
/// module that init closed share at least half their statements
/// ([`same_module`]), or another statement of the module is, by its own
/// hash, one that file held (upstream regrouped the module; its code was
/// there). The rule is [`init_evidence`]'s, which the naming stage asks
/// too before a wrapper carries a prior init name.
fn init_prior_module(
    evidence: &CarriedEvidence<'_, '_>,
    module: &FossilModule,
    home: &str,
    candidates: &[usize],
    prior_modules: &[FossilLedgerModule],
) -> InitPair {
    let s = module.init_index;
    let one_to_one = |t: usize| evidence.hash_is_unique(t) && evidence.by_hash(t) == Some(home);
    let mut holders = (candidates.iter().copied())
        .filter(|&j| prior_modules[j].declared.last() == Some(&module.init_name));
    let only = match (holders.next(), holders.next()) {
        (Some(j), None) => Some(j),
        _ => None,
    };
    let claim = InitClaim {
        init_is_prior_statement: false,
        module: &module.code,
        prior_module: only.map(|j| prior_modules[j].code.as_slice()),
    };
    let confirmed = init_evidence(&claim, || {
        module
            .own_statements
            .iter()
            .any(|&t| t != s && one_to_one(t))
    })
    .is_some();
    match only {
        _ if !confirmed => InitPair::Refused,
        Some(j) => InitPair::Module(j),
        None => InitPair::Statement,
    }
}

/// One library region of this run: a wholly claimed module or a
/// neighbour run, with the path the planner gave it (a name made from its
/// content unless the index named the file).
struct Region<'a> {
    path: &'a str,
    /// Statement order.
    members: Vec<usize>,
}

/// The run's regions: the placed modules in `library` order, then the
/// neighbour runs by path. A run of bare declarations alone is no region:
/// it holds no library code, and what sets them is elsewhere.
fn library_regions<'a>(
    extract: &FossilExtract,
    library: &'a [(usize, String)],
    statements: &'a [(usize, String)],
    body: &[Value],
) -> Result<Vec<Region<'a>>, FossilSplitError> {
    let mut regions = Vec::with_capacity(library.len());
    for (module, path) in library {
        let Some(found) = extract.modules.get(*module) else {
            return Err(FossilSplitError::LibraryOutside { module: *module });
        };
        regions.push(Region {
            path,
            members: found.statements.clone(),
        });
    }
    if let Some(&(statement, _)) = statements.iter().find(|(s, _)| *s >= body.len()) {
        return Err(FossilSplitError::RunOutside { statement });
    }
    let mut by_path: std::collections::BTreeMap<&str, Vec<usize>> =
        std::collections::BTreeMap::new();
    for (s, path) in statements {
        by_path.entry(path.as_str()).or_default().push(*s);
    }
    for (path, mut members) in by_path {
        if members.iter().all(|&s| is_bare_declaration(&body[s])) {
            continue;
        }
        members.sort_unstable();
        regions.push(Region { path, members });
    }
    Ok(regions)
}

/// The file of each region's statements that have no prior place. A
/// region is named by its own content, so one edited or added statement
/// renames it; a region whose members lived in a prior file that is also
/// a content name in the same package folder is that file's successor and
/// takes its path (the one most of those members lived in). One region per
/// prior file — the one with the most members from it — and no path the
/// planner gave a region of this run.
fn region_files(regions: &[Region<'_>], homes: &[Option<&str>]) -> Vec<String> {
    let planned: HashSet<&str> = regions.iter().map(|r| r.path).collect();
    let wants: Vec<Option<(&str, usize)>> = regions
        .iter()
        .map(|region| predecessor(region, homes).filter(|(file, _)| !planned.contains(file)))
        .collect();
    let mut winner: HashMap<&str, (usize, usize)> = HashMap::new();
    for (i, want) in wants.iter().enumerate() {
        let Some((file, votes)) = *want else { continue };
        if winner.get(file).is_none_or(|&(most, _)| votes > most) {
            winner.insert(file, (votes, i));
        }
    }
    regions
        .iter()
        .zip(&wants)
        .enumerate()
        .map(|(i, (region, want))| match want {
            Some((file, _)) if winner[file].1 == i => file.to_string(),
            _ => region.path.to_string(),
        })
        .collect()
}

/// The prior content-named file of the region's package folder that most
/// of its placed members lived in (the first such file on a tie), with
/// how many did.
fn predecessor<'p>(region: &Region<'_>, homes: &[Option<&'p str>]) -> Option<(&'p str, usize)> {
    if !is_synthetic_vendor_path(region.path) {
        return None;
    }
    let folder = folder_of_path(region.path);
    let mut votes: Vec<(&'p str, usize)> = Vec::new();
    for &s in &region.members {
        if let Some(home) = homes[s]
            && home != region.path
            && is_synthetic_vendor_path(home)
            && folder_of_path(home) == folder
        {
            bump(&mut votes, &home);
        }
    }
    let most = votes.iter().map(|&(_, n)| n).max()?;
    votes.into_iter().find(|&(_, n)| n == most)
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

/// Which prior file a fresh statement came from, read two ways:
/// its HASH (the prior held that exact statement in one file) or,
/// when the hash gives no evidence, its NAMES (every name it declares is
/// declared by this one statement of the bundle and by one statement of
/// the prior, all in the same prior file). A name is the prior's when the
/// naming stage carried it — an edited function keeps its prior name, and
/// of two statements with one shape, only the carried one has it.
///
/// A bare declaration (`var a, b;`) has the shape of every other one of
/// its length, so its names alone say where it was: the file that all
/// its names the prior declared name, when they name one. A name the
/// prior did not declare says nothing. That holds when a binding of it took a new name, and
/// when upstream added a name to it or took one away.
struct CarriedEvidence<'a, 'p> {
    hashes: &'a [String],
    prior_files: &'a HashMap<&'p str, Option<&'p str>>,
    fresh_hash_count: HashMap<&'a str, usize>,
    names: Vec<Vec<String>>,
    fresh_name_count: HashMap<String, usize>,
    prior_names: Option<&'p HashMap<String, Vec<String>>>,
    /// Hash → every prior file that held a statement with it.
    prior_shape_files: HashMap<&'p str, HashSet<&'p str>>,
    /// Name → the hash of the one prior statement declaring it (`None`
    /// when several did), from the prior's emitted layout.
    prior_name_hash: HashMap<&'p str, Option<&'p str>>,
    /// [`prior_declarers`].
    prior_declarer: PriorDeclarers<'p>,
    /// The files the prior's modules were filed in. A vendor file that is
    /// none of them held a neighbour run's statements only.
    module_files: HashSet<&'p str>,
    /// Per statement: it is a bare declaration.
    bare: Vec<bool>,
    /// The hashes of this bundle's bare declarations.
    bare_hashes: HashSet<&'a str>,
}

/// Hash → every prior file that held a statement with it.
fn prior_shape_files(prior: Option<&StableSplitLedger>) -> HashMap<&str, HashSet<&str>> {
    let mut out: HashMap<&str, HashSet<&str>> = HashMap::new();
    if let Some((p, hashes)) = prior.and_then(|p| Some((p, p.hashes.as_ref()?))) {
        for (hash, file) in hashes.iter().zip(&p.order) {
            out.entry(hash).or_default().insert(file);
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

/// The prior statements that declare each name. The record lists every
/// name a statement binds, parameters included; a prior statement this
/// bundle holds once, unchanged and no bare declaration, whose own
/// declarations lack the name only bound it inside, and does not count.
#[derive(Default)]
struct PriorDeclarers<'p> {
    /// Name → the hash of the one prior statement that counts.
    one: HashMap<&'p str, Option<&'p str>>,
    /// Name → the files of the prior statements left out of `one`.
    inside: HashMap<&'p str, Vec<&'p str>>,
    /// Name → the file of the one prior declaration of a bare shape
    /// (`var a, b;`) that lists it: such a statement lists only what it
    /// declares.
    bare: HashMap<&'p str, Option<&'p str>>,
}

impl PriorDeclarers<'_> {
    /// The one file of `files` (the prior's files of the name) that a
    /// counted statement stands in.
    fn file_of<'f>(&self, name: &str, files: &'f [String]) -> Option<&'f str> {
        let mut inside = self.inside.get(name).cloned().unwrap_or_default();
        let mut left = files
            .iter()
            .filter(|f| match inside.iter().position(|g| g == f) {
                Some(k) => {
                    inside.swap_remove(k);
                    false
                }
                None => true,
            });
        match (left.next(), left.next()) {
            (Some(f), None) => Some(f.as_str()),
            _ => None,
        }
    }
}

fn prior_declarers<'p>(
    prior: Option<&'p StableSplitLedger>,
    fresh_names: &HashMap<&str, Option<&[String]>>,
    bare_hashes: &HashSet<&str>,
) -> PriorDeclarers<'p> {
    let mut out = PriorDeclarers::default();
    let Some(p) = prior else {
        return out;
    };
    let (Some(names), Some(hashes)) = (p.emit_names.as_ref(), p.emit_hashes.as_ref()) else {
        return out;
    };
    for (slot, (slot_names, h)) in names.iter().zip(hashes).enumerate() {
        let at = match p.emit_indexes.as_ref().map(|ix| ix.get(slot)) {
            None => slot,
            Some(Some(&n)) => match usize::try_from(n) {
                Ok(n) => n,
                Err(_) => continue,
            },
            Some(None) => continue,
        };
        let Some(file) = p.order.get(at) else {
            continue;
        };
        let kept = fresh_names.get(h.as_str()).copied().flatten();
        let bare = bare_hashes.contains(h.as_str());
        for n in (slot_names.as_deref().unwrap_or("").split(',')).filter(|n| !n.is_empty()) {
            if bare {
                (out.bare.entry(n))
                    .and_modify(|cur| *cur = None)
                    .or_insert(Some(file.as_str()));
            }
            if kept.is_some_and(|own| !own.iter().any(|o| o == n)) {
                out.inside.entry(n).or_default().push(file.as_str());
                continue;
            }
            (out.one.entry(n))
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
        let mut fresh_names: HashMap<&str, Option<&[String]>> = HashMap::new();
        let bare: Vec<bool> = body.iter().map(is_bare_declaration).collect();
        for ((h, own), bare) in hashes.iter().zip(&names).zip(&bare) {
            let own = (!bare).then_some(own.as_slice());
            (fresh_names.entry(h.as_str()))
                .and_modify(|cur| *cur = None)
                .or_insert(own);
        }
        let bare_hashes = (hashes.iter().zip(&bare))
            .filter(|(_, bare)| **bare)
            .map(|(h, _)| h.as_str())
            .collect();
        let prior_declarer = prior_declarers(prior, &fresh_names, &bare_hashes);
        CarriedEvidence {
            bare,
            bare_hashes,
            hashes,
            prior_files,
            fresh_hash_count,
            names,
            fresh_name_count,
            prior_names: prior.map(|p| &p.name_to_files),
            prior_shape_files: prior_shape_files(prior),
            prior_name_hash: prior_name_hashes(prior),
            prior_declarer,
            module_files: HashSet::new(),
        }
    }

    /// Every prior file that held a statement of this shape or of one of
    /// its names.
    fn prior_files_of(&self, s: usize) -> HashSet<&'p str> {
        let shape = self.prior_shape_files.get(self.hashes[s].as_str());
        let named = (self.names[s].iter()).filter_map(|n| self.prior_names?.get(n));
        (shape.into_iter().flatten().copied())
            .chain(named.flatten().map(String::as_str))
            .collect()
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
    /// this bundle still holds under a new name. For a bare declaration
    /// the prior's bare declarations are no such statement (their shape
    /// is every declaration's), and a name the prior does not know is
    /// passed over.
    fn by_name(&self, s: usize) -> Option<&'p str> {
        let prior_names = self.prior_names?;
        let mut file: Option<&'p str> = None;
        for n in &self.names[s] {
            if self.fresh_name_count[n] != 1 {
                return None;
            }
            let known = self.prior_name_hash.get(n.as_str());
            if self.bare[s] && known.is_none() && !prior_names.contains_key(n) {
                continue;
            }
            let declaration = self.bare[s]
                .then(|| self.prior_declarer.bare.get(n.as_str()).copied().flatten())
                .flatten();
            let f = match declaration {
                Some(f) => f,
                None => self.file_by_name(s, n, prior_names)?,
            };
            if file.is_some_and(|g| g != f) {
                return None;
            }
            file = Some(f);
        }
        file
    }

    /// Is the statement code the prior cannot have held: none of its
    /// declared names is the name of a prior statement that is gone from
    /// this bundle or is this one, and the prior holds no
    /// statement of its shape. A bare declaration (`var x;`) has every
    /// other one's shape, so its names alone decide. A statement with no
    /// pair is not new by that alone: the prior may hold it under a name
    /// two of its files declare, or under another name.
    fn is_new(&self, body: &[Value], s: usize) -> bool {
        let Some(prior_names) = self.prior_names else {
            return false;
        };
        // A prior name on this statement says nothing when the prior
        // statement that declared it is still in this bundle as another
        // statement (the rule `by_name` reads a name by).
        let is_priors = |n: &String| match self.prior_name_hash.get(n.as_str()) {
            Some(Some(h)) => *h == self.hashes[s] || !self.fresh_hash_count.contains_key(h),
            Some(None) => true,
            None => prior_names.contains_key(n),
        };
        let names = &self.names[s];
        if names.is_empty() || names.iter().any(is_priors) {
            return false;
        }
        is_bare_declaration(&body[s]) || !self.prior_files.contains_key(self.hashes[s].as_str())
    }

    /// The prior file of the one prior statement declaring `n`, when
    /// that statement is gone from this bundle, is this one, or is a
    /// declaration of a bare shape.
    fn file_by_name(
        &self,
        s: usize,
        n: &str,
        prior_names: &'p HashMap<String, Vec<String>>,
    ) -> Option<&'p str> {
        let prior_hash = self.prior_declarer.one.get(n).copied().flatten()?;
        let f = (self.prior_declarer).file_of(n, prior_names.get(n)?)?;
        let any_declaration = self.bare[s] && self.bare_hashes.contains(prior_hash);
        let elsewhere = self.fresh_hash_count.contains_key(prior_hash) && !any_declaration;
        (prior_hash == self.hashes[s] || !elsewhere).then_some(f)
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

/// `var a, b;`: a declaration that sets nothing.
fn is_bare_declaration(stmt: &Value) -> bool {
    node_type(stmt) == "VariableDeclaration"
        && stmt
            .get("declarations")
            .and_then(Value::as_array)
            .is_some_and(|ds| ds.iter().all(|d| d.get("init").is_none_or(Value::is_null)))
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

/// Per piece of code, the files of the inits of the prior modules that
/// held it, in module order.
fn prior_run_files(prior_modules: &[FossilLedgerModule]) -> HashMap<&str, Vec<&str>> {
    let mut files: HashMap<&str, Vec<&str>> = HashMap::new();
    for m in prior_modules {
        for run in &m.code {
            let held = files.entry(run.as_str()).or_default();
            if !held.contains(&m.file.as_str()) {
                held.push(&m.file);
            }
        }
    }
    files
}

/// The prior app file most of what the module's init runs was in: it held
/// more than half of all of it, and more than half of what only one file
/// held. Code of a shape several files hold names none of them.
fn kept_init_file<'p>(
    module: &FossilModule,
    run_files: &HashMap<&'p str, Vec<&'p str>>,
) -> Option<&'p str> {
    let held: Vec<&[&'p str]> = (module.init_runs.iter())
        .map(|run| run_files.get(run.as_str()).map_or(&[][..], Vec::as_slice))
        .collect();
    let mut votes: Vec<(&'p str, usize)> = Vec::new();
    for files in &held {
        if let [only] = files {
            bump(&mut votes, only);
        }
    }
    let decided: usize = votes.iter().map(|&(_, n)| n).sum();
    let (file, _) = *votes.iter().find(|&&(_, n)| n * 2 > decided)?;
    let in_file = held.iter().filter(|files| files.contains(&file)).count();
    (in_file * 2 > held.len() && app_module_file(file)).then_some(file)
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
/// ambiguous ones (several) have no vote, nor have the bundler's helpers,
/// which are not the module's. None otherwise — the module is named fresh.
fn kept_prior_file<'p>(
    module: &FossilModule,
    evidence: &CarriedEvidence<'_, 'p>,
) -> Option<&'p str> {
    // Prior file → carried statements naming it, in first-seen order (no
    // hash-map order reaches the decision).
    let mut votes: Vec<(&'p str, usize)> = Vec::new();
    let mut statements = 0;
    for &s in &module.own_statements {
        let file = evidence.prior_file(s, false);
        if file == Some(BUNDLER_HELPERS_FILE) {
            continue;
        }
        statements += 1;
        if let Some(f) = file {
            bump(&mut votes, &f);
        }
    }
    let carried: usize = votes.iter().map(|&(_, n)| n).sum();
    if carried * 2 <= statements {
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

/// What [`keep_prior_places`] reads.
struct PlacesInput<'a, 'p> {
    extract: &'a FossilExtract,
    body: &'a [Value],
    evidence: &'a CarriedEvidence<'a, 'p>,
    homes: &'a [Option<&'p str>],
    regions: &'a [Region<'a>],
    region_files: &'a [String],
    vanished: &'a VanishedNeighbours<'p>,
}

/// What stood beside a prior statement and is gone: by the statement's
/// hash, each hash once in the prior, the file the vanished neighbour was
/// in.
#[derive(Default)]
struct VanishedNeighbours<'p> {
    /// The next statement vanished.
    next: HashMap<&'p str, &'p str>,
    /// The previous statement vanished.
    prev: HashMap<&'p str, &'p str>,
}

fn vanished_neighbours<'p>(
    prior: Option<&'p StableSplitLedger>,
    fresh: &HashMap<&str, usize>,
) -> VanishedNeighbours<'p> {
    let mut out = VanishedNeighbours::default();
    let Some((hashes, order)) = prior.and_then(|p| p.hashes.as_deref().map(|h| (h, &p.order)))
    else {
        return out;
    };
    let mut count: HashMap<&str, usize> = HashMap::new();
    for h in hashes {
        *count.entry(h.as_str()).or_default() += 1;
    }
    let gone = |k: usize| !fresh.contains_key(hashes[k].as_str());
    for k in 1..hashes.len().min(order.len()) {
        let (a, b) = (hashes[k - 1].as_str(), hashes[k].as_str());
        if gone(k) && count[a] == 1 {
            out.next.insert(a, &order[k]);
        }
        if gone(k - 1) && count[b] == 1 {
            out.prev.insert(b, &order[k - 1]);
        }
    }
    out
}

/// What [`keep_prior_places`] did.
struct KeptPlaces {
    /// Statements filed in their prior file instead of their module's or
    /// their region's.
    kept: usize,
    claimed: Vec<Option<String>>,
    held_back: HeldBack,
}

/// Is `file` one that says where app code beside its statements belongs?
/// Library paths are the library placement's to give, the entry file is
/// the eager zone's, and the helpers' file holds the helpers alone.
fn app_module_file(file: &str) -> bool {
    !file.starts_with("vendor/") && file != FOSSIL_BOOTSTRAP_FILE && file != BUNDLER_HELPERS_FILE
}

/// The per-statement half of the placement, over an `assignment` that
/// holds each module's file: a library region's statements go to the
/// region's file, and then every statement with a prior place
/// ([`prior_home`]) goes back to it — whatever module the markers glue it
/// to this release (an init-less run of declarations joins whichever
/// module the bundler emits next), and whatever the library index now
/// claims it for (a claim that comes, goes or changes package between
/// releases moves no unchanged code). A module's init is the module's
/// file and is left alone. New and changed statements have no prior place
/// and stay where the module or the region put them.
fn keep_prior_places(input: &PlacesInput, assignment: &mut [String]) -> KeptPlaces {
    let mut claimed: Vec<Option<String>> = vec![None; assignment.len()];
    let mut is_init = vec![false; assignment.len()];
    for module in &input.extract.modules {
        is_init[module.init_index] = true;
    }
    for (region, file) in input.regions.iter().zip(input.region_files) {
        for &s in &region.members {
            claimed[s] = Some(file.clone());
            if !is_init[s] {
                assignment[s] = file.clone();
            }
        }
    }
    let mut kept = 0;
    for module in &input.extract.modules {
        let file = assignment[module.init_index].clone();
        for &s in &module.statements {
            if let Some(home) = input.homes[s].filter(|home| !is_init[s] && *home != assignment[s])
            {
                assignment[s] = home.to_string();
                kept += 1;
            }
        }
        kept += follow_namespaces(input, module, &file, assignment);
    }
    let mut held_back = HeldBack::default();
    for (s, file) in assignment.iter().enumerate() {
        match claimed[s].take() {
            Some(region) if region != *file => {
                match (
                    package_of_vendor_path(file),
                    package_of_vendor_path(&region),
                ) {
                    (None, _) => held_back.in_app += 1,
                    (Some(at), Some(wanted)) if at == wanted => held_back.in_prior_vendor_file += 1,
                    _ => held_back.in_other_package += 1,
                }
                claimed[s] = Some(region);
            }
            Some(_) => {}
            None if file.starts_with("vendor/") => held_back.vendor_unclaimed += 1,
            None => {}
        }
    }
    KeptPlaces {
        kept,
        claimed,
        held_back,
    }
}

/// A bare declaration that only repeats names earlier statements declare
/// goes to the file those went to. It declares nothing of its own, and in
/// another file it would name a variable that file does not hold. One whose
/// names were first declared in several files stays where it is.
fn repeats_follow_the_first(evidence: &CarriedEvidence<'_, '_>, assignment: &mut [String]) {
    let mut first: HashMap<&str, usize> = HashMap::new();
    for (s, names) in evidence.names.iter().enumerate() {
        if evidence.bare[s] {
            let mut files = names
                .iter()
                .map(|n| first.get(n.as_str()).map(|&f| assignment[f].as_str()));
            if let Some(Some(file)) = files.next()
                && files.all(|other| other == Some(file))
            {
                assignment[s] = file.to_string();
            }
        }
        for n in names {
            first.entry(n).or_insert(s);
        }
    }
}

/// An export registration (`register(ns, { name: () => binding })`) goes
/// where the statement declaring its namespace went, when that statement
/// is in the same module and was refiled: its shape repeats for
/// every module with the same number of exports, so its hash never says
/// which file it came from. Returns how many were refiled.
fn follow_namespaces(
    input: &PlacesInput,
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

/// Bytes of new code between two files from which the run is a file of
/// its own (about fifty formatted lines). Below it a run joins a neighbour.
pub const NEW_FILE_MIN_BYTES: u32 = 2_000;

/// The trail tier of a new statement filed with its neighbours.
const BESIDE_NEIGHBOURS: &str = "fossil:beside-neighbours";

/// The trail tier of a new statement filed in its run's own file.
const NEW_RUN_FILE: &str = "fossil:new-run-file";

/// The trail tier of a statement of the bundler's helpers.
const BUNDLER_HELPER: &str = "fossil:bundler-helper";

/// The trail tier of a statement in a file cut off a long one.
const CUT_FILE: &str = "fossil:cut-file";

/// The trail tier of code filed with the module it stands for.
const STAND_IN: &str = "fossil:stand-in";

/// What [`place_new_statements`] did.
#[derive(Default)]
struct NewPlaces {
    /// Statement → the tier that filed it (its module's file included,
    /// when that is where its neighbours are).
    tiers: HashMap<usize, &'static str>,
    counts: NewCode,
}

/// A stretch of new statements of one module, with the files of the
/// nearest paired statement on each side.
struct NewRun<'f> {
    members: Vec<usize>,
    before: Option<&'f str>,
    after: Option<&'f str>,
    /// The nearest paired statements themselves.
    before_at: Option<usize>,
    after_at: Option<usize>,
}

/// The file of each NEW statement ([`CarriedEvidence::is_new`]: code the
/// prior cannot have held), when its module has paired statements in more
/// than one file. A statement with no pair that the prior may have held is
/// left where its module puts it, as before. A bundler writes a
/// source file's statements together, so where a new statement stands
/// among the paired ones says which file it belongs to:
///
/// - both nearest paired statements (before and after it, in the module's
///   order) are in one file: that file;
/// - they are in two files and the run of new statements between them is
///   at least [`NEW_FILE_MIN_BYTES`]: most likely a new source file, so
///   the run is a file of its own, named by what it declares
///   ([`run_file`]);
/// - a shorter run joins the one of the two files it reads more names of,
///   the file before it when that does not decide.
///
/// A run is filed whole. The module's init counts as a paired statement of
/// the module's file. A paired statement under `vendor/` or in the
/// helpers' file is no evidence ([`app_module_file`]). Statements a library region
/// holds, export registrations and paired statements are left as they are
/// ([`prior_home`] answered for a paired one).
fn place_new_statements(
    input: &PlacesInput,
    spans: &[(u32, u32)],
    used: &mut OrderedSet,
    assignment: &mut [String],
) -> NewPlaces {
    let mut out = NewPlaces::default();
    let mut in_region = vec![false; assignment.len()];
    for region in input.regions {
        for &s in &region.members {
            in_region[s] = true;
        }
    }
    for file in assignment.iter() {
        used.add(file);
    }
    let declared_in = declaring_statements(input.evidence);
    for module in &input.extract.modules {
        let own = assignment[module.init_index].clone();
        let is_new = |s: usize| {
            s != module.init_index
                && input.homes[s].is_none()
                && input.evidence.is_new(input.body, s)
                && !in_region[s]
                && assignment[s] == own
                && export_registration_target(&input.body[s]).is_none()
        };
        let paired = |s: usize| s == module.init_index || input.homes[s].is_some();
        let mut filed: Vec<(usize, String, &'static str)> = Vec::new();
        for run in new_runs(module, &is_new, &paired, assignment) {
            out.counts.statements += run.members.len() as u64;
            let target = continued(&run, input).map_or_else(|| run_target(&run), RunTarget::Join);
            let (file, tier) = match target {
                RunTarget::Stay => (own.clone(), None),
                RunTarget::Join(file) => (file.to_string(), Some(BESIDE_NEIGHBOURS)),
                RunTarget::Between(first, second) => {
                    let bytes: u32 = run.members.iter().map(|&s| spans[s].1 - spans[s].0).sum();
                    let fresh = (bytes >= NEW_FILE_MIN_BYTES)
                        .then(|| run_file(&run, input, used))
                        .flatten();
                    match fresh {
                        Some(file) => {
                            out.counts.new_files += 1;
                            (file, Some(NEW_RUN_FILE))
                        }
                        None => {
                            let file = file_read_more(&run, input, &declared_in, assignment)
                                .or(first)
                                .or(second)
                                .unwrap_or(&own);
                            (file.to_string(), Some(BESIDE_NEIGHBOURS))
                        }
                    }
                }
            };
            for &s in &run.members {
                match tier.filter(|_| file != own) {
                    Some(NEW_RUN_FILE) => out.counts.in_new_files += 1,
                    Some(_) => out.counts.joined += 1,
                    None => out.counts.stayed += 1,
                }
                if let Some(tier) = tier {
                    filed.push((s, file.clone(), tier));
                }
            }
        }
        // No pair, and no new code: the prior held it, or one just like it,
        // in more than one file.
        let is_ambiguous = |s: usize| {
            !paired(s)
                && !input.evidence.is_new(input.body, s)
                && !in_region[s]
                && assignment[s] == own
                && export_registration_target(&input.body[s]).is_none()
        };
        for run in new_runs(module, &is_ambiguous, &paired, assignment) {
            for &s in &run.members {
                let held_it = input.evidence.prior_files_of(s);
                let beside = [run.before, run.after].into_iter().flatten();
                if let Some(file) = (beside.filter(|f| app_module_file(f)))
                    .find(|f| held_it.contains(f))
                    .filter(|_| !held_it.contains(own.as_str()))
                {
                    filed.push((s, file.to_string(), BESIDE_NEIGHBOURS));
                }
            }
        }
        for (s, file, tier) in filed {
            assignment[s] = file;
            out.tiers.insert(s, tier);
        }
    }
    out
}

/// The bundler's helpers go in a file of their own ([`bundler_helpers`]).
/// Returns the statements filed there.
fn file_bundler_helpers(body: &[Value], assignment: &mut [String]) -> Vec<usize> {
    let helpers: Vec<usize> = (bundler_helpers(body).into_iter())
        .filter(|&s| assignment[s].starts_with("src/"))
        .collect();
    for &s in &helpers {
        assignment[s] = BUNDLER_HELPERS_FILE.to_string();
    }
    helpers
}

/// Without a previous tree: code that only stands for one other module
/// goes in that module's file. An export table and its namespace object go
/// where everything the table exports is declared (a dynamic `import()` of
/// a module leaves such a table alone in a chunk); a module left with an
/// init that only starts others follows its table, and with no table goes
/// to the one module it starts.
fn file_stand_ins(
    input: &PlacesInput,
    assignment: &mut [String],
    final_file: &mut [String],
    tiers: &mut HashMap<usize, &'static str>,
) {
    let declared_in = declaring_statements(input.evidence);
    let app_file = app_module_file;
    let modules = &input.extract.modules;
    for (i, module) in modules.iter().enumerate() {
        let own = final_file[i].clone();
        if !app_file(&own) {
            continue;
        }
        let mut homes: Vec<String> = Vec::new();
        for &s in &module.statements {
            let Some((namespace, home)) = table_home(input, s, &declared_in, assignment) else {
                continue;
            };
            if home != own && app_file(&home) {
                assignment[s].clone_from(&home);
                assignment[namespace].clone_from(&home);
                tiers.extend([(s, STAND_IN), (namespace, STAND_IN)]);
                homes.push(home);
            }
        }
        let rest = (module.statements.iter()).filter(|&&s| assignment[s] == own);
        if rest.count() != 1 || !init_body_is_only_init_calls(&input.body[module.init_index]) {
            continue;
        }
        if homes.is_empty() {
            homes.extend(
                dedup_usize(&module.imports)
                    .into_iter()
                    .filter(|&m| m != i)
                    .map(|m| assignment[modules[m].init_index].clone()),
            );
        } else {
            homes.dedup();
        }
        if let [home] = homes.as_slice()
            && app_file(home)
        {
            assignment[module.init_index].clone_from(home);
            final_file[i].clone_from(home);
            tiers.insert(module.init_index, STAND_IN);
        }
    }
}

/// For an export registration: the statement declaring its namespace
/// object, and the one file that declares everything it exports.
fn table_home(
    input: &PlacesInput,
    s: usize,
    declared_in: &HashMap<&str, usize>,
    assignment: &[String],
) -> Option<(usize, String)> {
    let table = export_registration_target(&input.body[s])?;
    let namespace = *declared_in.get(table)?;
    if input.evidence.names[namespace].len() != 1 {
        return None;
    }
    let mut exported = Vec::new();
    for getter in export_registration_getters(&input.body[s]) {
        identifier_names(getter, &mut exported);
    }
    let mut files =
        (exported.iter()).map(|name| declared_in.get(name).map(|&d| assignment[d].as_str()));
    let home = files.next()??;
    files
        .all(|file| file == Some(home))
        .then(|| (namespace, home.to_string()))
}

/// Without a previous tree: a module whose file is too long to read is
/// written as several, each a run of its statements ([`LongFile`]), in a
/// folder named as the file. The run that holds the init keeps the
/// module's file; the others are named by what they declare first.
fn cut_long_files(
    input: &PlacesInput,
    spans: &[(u32, u32)],
    used: &mut OrderedSet,
    assignment: &mut [String],
    tiers: &mut HashMap<usize, &'static str>,
) {
    let declared_in = declaring_statements(input.evidence);
    let mentioned = |s: usize| {
        let mut names = Vec::new();
        identifier_names(&input.body[s], &mut names);
        names
    };
    for module in &input.extract.modules {
        let own = assignment[module.init_index].clone();
        if !own.starts_with("src/") {
            continue;
        }
        let members: Vec<usize> = (module.statements.iter().copied())
            .filter(|&s| assignment[s] == own)
            .collect();
        let sizes: Vec<u32> = members.iter().map(|&s| spans[s].1 - spans[s].0).collect();
        if sizes.iter().sum::<u32>() <= LONG_FILE_BYTES {
            continue;
        }
        // An export table is filled where its namespace object stands.
        let joined = (members.iter().enumerate())
            .filter_map(|(k, &s)| {
                let table = export_registration_target(&input.body[s])?;
                let declared = declared_in.get(table)?;
                let at = members.iter().position(|m| m == declared)?;
                Some((at, k))
            })
            .collect();
        let file = LongFile {
            sizes,
            references: references_among(&members, mentioned, &declared_in),
            joined,
        };
        let cuts = file.cuts();
        let folder = own.strip_suffix(".js").unwrap_or(&own);
        let starts = std::iter::once(0).chain(cuts.iter().copied());
        for (start, end) in starts.zip(cuts.iter().copied()) {
            let run = &members[start..end];
            let Some(stem) = readable_stem(run, input) else {
                continue;
            };
            let path = claim_path(&format!("{folder}/{stem}.js"), used);
            for &s in run {
                assignment[s].clone_from(&path);
                tiers.insert(s, CUT_FILE);
            }
        }
    }
}

/// The file a run continues: it stands where prior statements vanished,
/// so it is those statements edited. That is the neighbour's file when the
/// vanished one was in it, else the file all that vanished between the two
/// neighbours stood in.
fn continued<'p>(run: &NewRun<'_>, input: &PlacesInput<'_, 'p>) -> Option<&'p str> {
    let hash = |s: usize| input.evidence.hashes[s].as_str();
    let next = (run.before_at).and_then(|s| input.vanished.next.get(hash(s)).copied());
    let prev = (run.after_at).and_then(|s| input.vanished.prev.get(hash(s)).copied());
    (next.filter(|f| run.before == Some(*f)))
        .or(prev.filter(|f| run.after == Some(*f)))
        .or(next.filter(|f| prev == Some(*f)))
        .filter(|f| app_module_file(f))
}

/// What the files on a run's two sides say.
enum RunTarget<'f> {
    /// No app file on either side: the module's file, as before.
    Stay,
    /// One file on both sides (the module's own included).
    Join(&'f str),
    /// Two files, or an app file on one side only (before, after).
    Between(Option<&'f str>, Option<&'f str>),
}

fn run_target<'f>(run: &NewRun<'f>) -> RunTarget<'f> {
    let app = |file: Option<&'f str>| file.filter(|f| app_module_file(f));
    match (app(run.before), app(run.after)) {
        (None, None) => RunTarget::Stay,
        (Some(a), Some(b)) if a == b => RunTarget::Join(a),
        (before, after) => RunTarget::Between(before, after),
    }
}

/// The module's runs of new statements, in order, each with the file of
/// the nearest paired statement before and after it.
fn new_runs<'f>(
    module: &FossilModule,
    is_new: &dyn Fn(usize) -> bool,
    paired: &dyn Fn(usize) -> bool,
    assignment: &'f [String],
) -> Vec<NewRun<'f>> {
    let mut runs: Vec<NewRun<'f>> = Vec::new();
    let mut before: Option<&'f str> = None;
    let mut before_at: Option<usize> = None;
    let mut open = false;
    for &s in &module.statements {
        if paired(s) {
            let file = assignment[s].as_str();
            if open && let Some(run) = runs.last_mut() {
                run.after = Some(file);
                run.after_at = Some(s);
            }
            open = false;
            before = Some(file);
            before_at = Some(s);
        } else if is_new(s) {
            if !open {
                runs.push(NewRun {
                    members: Vec::new(),
                    before,
                    after: None,
                    before_at,
                    after_at: None,
                });
                open = true;
            }
            if let Some(run) = runs.last_mut() {
                run.members.push(s);
            }
        }
    }
    runs
}

/// A new path for a run that is a file of its own: `src/<stem>.js` from
/// its first function or class, else its first declared name
/// ([`declared_stem`]). None when the run declares nothing, or only names
/// the minifier made: a file is not named by a leftover.
fn run_file(run: &NewRun<'_>, input: &PlacesInput, used: &mut OrderedSet) -> Option<String> {
    let stem = readable_stem(&run.members, input)?;
    Some(claim_path(&format!("src/{stem}.js"), used))
}

/// The stem `statements` get from what they declare ([`declared_stem`]),
/// names the minifier made left out.
fn readable_stem(statements: &[usize], input: &PlacesInput) -> Option<String> {
    let readable = |s: usize| input.evidence.names[s].iter().any(|n| !is_leftover_name(n));
    let members: Vec<usize> = (statements.iter().copied())
        .filter(|&s| readable(s))
        .collect();
    let declared: Vec<String> = (members.iter())
        .flat_map(|&s| input.evidence.names[s].iter())
        .filter(|n| !is_leftover_name(n))
        .cloned()
        .collect();
    declared_stem(&members, &declared, input.body)
}

/// A name the minifier made, with or without the `$<number>` the chunk
/// linker adds to keep two chunks' names apart.
fn is_leftover_name(name: &str) -> bool {
    let bare = match name.rsplit_once('$') {
        Some((head, digits))
            if !head.is_empty()
                && !digits.is_empty()
                && digits.bytes().all(|b| b.is_ascii_digit()) =>
        {
            head
        }
        _ => name,
    };
    crate::rename::floor::is_renamer_token(bare)
}

/// Name → the one statement of the bundle that declares it.
fn declaring_statements<'a>(evidence: &'a CarriedEvidence<'_, '_>) -> HashMap<&'a str, usize> {
    let mut out = HashMap::new();
    for (s, names) in evidence.names.iter().enumerate() {
        for n in names {
            if evidence.fresh_name_count[n] == 1 {
                out.insert(n.as_str(), s);
            }
        }
    }
    out
}

/// Of the two files beside a run, the one whose declared names the run's
/// statements mention more often. None on a tie or with one file.
fn file_read_more<'f>(
    run: &NewRun<'f>,
    input: &PlacesInput,
    declared_in: &HashMap<&str, usize>,
    assignment: &[String],
) -> Option<&'f str> {
    let (before, after) = (run.before?, run.after?);
    let mut names = Vec::new();
    for &s in &run.members {
        identifier_names(&input.body[s], &mut names);
    }
    let (mut first, mut second) = (0usize, 0usize);
    for name in names {
        match declared_in.get(name).map(|&d| assignment[d].as_str()) {
            Some(file) if file == before => first += 1,
            Some(file) if file == after => second += 1,
            _ => {}
        }
    }
    match first.cmp(&second) {
        std::cmp::Ordering::Greater => Some(before),
        std::cmp::Ordering::Less => Some(after),
        std::cmp::Ordering::Equal => None,
    }
}

/// Every identifier a statement mentions, property names and object keys
/// that are not computed left out.
pub(super) fn identifier_names<'v>(v: &'v Value, out: &mut Vec<&'v str>) {
    match v {
        Value::Array(items) => items.iter().for_each(|i| identifier_names(i, out)),
        Value::Object(o) => {
            if node_type(v) == "Identifier" {
                out.extend(o.get("name").and_then(Value::as_str));
                return;
            }
            let computed = o.get("computed").and_then(Value::as_bool).unwrap_or(false);
            let skipped = match node_type(v) {
                "MemberExpression" if !computed => "property",
                "Property" | "MethodDefinition" | "PropertyDefinition" if !computed => "key",
                _ => "",
            };
            for (key, child) in o {
                if key != skipped {
                    identifier_names(child, out);
                }
            }
        }
        _ => {}
    }
}

/// The trail tier of a statement placed by [`keep_prior_places`].
const KEPT_STATEMENT: &str = "fossil:kept-statement";

/// The trail tier of a statement a neighbour run moved.
const RUN_STATEMENT: &str = "library-run";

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
    /// The statements of neighbour runs.
    runs: &'a HashSet<usize>,
    /// Per statement: the claimed file it was kept out of, if any.
    held: &'a [Option<String>],
    /// The tier of each statement filed by a rule of its own.
    new_tiers: &'a HashMap<usize, &'static str>,
    final_file: &'a [String],
    /// The per-statement files, kept statements included.
    assignment: &'a [String],
}

/// `recordFossilTrail`: every wrapper statement into the placement trail.
/// `priorFile` is hash-keyed: the ONE prior module file holding this
/// statement's hash (ambiguous = no evidence).
fn record_fossil_trail(trail: &mut PlacementTrail, input: &FossilTrailInput) {
    for (i, module) in input.extract.modules.iter().enumerate() {
        let library = input.library.iter().any(|&(lib, _)| lib == i);
        let placed_by = if library && input.final_file[i].starts_with("vendor/") {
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
                placed_by: if let Some(tier) = input.new_tiers.get(&s) {
                    tier.to_string()
                } else if input.runs.contains(&s) && input.held[s].is_none() {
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
