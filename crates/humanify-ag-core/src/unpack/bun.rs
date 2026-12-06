//! The Bun unpack adapter (`src/unpack/adapters/bun.ts` `BunUnpackAdapter`):
//! every `var X = HELPER((exports, module) => {...})` CJS factory body is
//! set aside as a vendored file under `vendor/`, every reference to a
//! factory var is rewritten to a content-derived identifier, what is left
//! becomes `runtime.js`, and `vendor/_bun-modules.json` records the naming.
//!
//! Classification is `crate::modules` (WP1.5); naming — the deterministic
//! cascade, the file names, the LLM fallback pass, the manifest shape and
//! order — is `crate::modules::vendor_names`. This file is the adapter: the
//! extraction ranges, the stable-identifier rewrite plan, the text edits,
//! and the tree write.
//!
//! Offsets: the TS works in UTF-16 code units and this port in UTF-8 bytes;
//! every range here is a node span or a match position over the SAME text,
//! so the sliced strings are identical.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_span::GetSpan;
use oxc_syntax::reference::ReferenceFlags;

use crate::detect::js_text::{is_js_space, is_word_boundary, skip_js_space};
use crate::hash::forms::{CARRY_CONTENT, MATCH_KEY, VENDOR_CONTENT};
use crate::hash::serialize::SymbolTables;
use crate::ingest::Ingest;
use crate::modules::identity::{declare, name_from_declared_identity};
use crate::modules::vendor_content::{
    RekeyStats, StaleEraEntry, fresh_content_keys, prior_factory_text, prior_file_content_key,
    rekey_prior_by_content,
};
use crate::modules::vendor_names::{
    BunModulesManifest, FileNameChooser, ManifestCapture, ManifestEntry, NameLookup, PriorManifest,
    PriorManifestEntry, VendorNamer, annotate_hash_ordinals, load_prior_manifest_factories,
    load_prior_vendor_names, name_fallback_factories_with_llm, order_by_prior_manifest,
    stable_stem,
};
use crate::modules::vendor_pairing::{
    Carried, ContentCarry, DeclaredCarry, ModuleFeatures, PriorModule, apply_content_pairs,
    blind_module_features, carry_by_declared_identity, is_content_candidate, leftover_priors,
    literal_idf, module_features, pair_by_content,
};
use crate::modules::{
    BunModuleClassification, CarriedName, FactoryNameCounts, FactoryRecord, NameSource,
    hash_fallback_name, name_cjs_factories, text_assets,
};
use crate::output_tree::OutputTree;

use super::{UnpackResult, UnpackedFile, write_passthrough};

pub(crate) mod scope;

/// The vendor folder (`split/layout.ts VENDOR_DIR`).
pub const VENDOR_DIR: &str = "vendor";

/// The sidecar manifest's file name, inside `vendor/` (`BUN_MODULES_MANIFEST`).
pub const BUN_MODULES_MANIFEST: &str = "_bun-modules.json";

/// The runtime file's name (the leftover code outside every factory).
pub const RUNTIME_FILE: &str = "runtime.js";

/// The run's vendor capture records (finding #60), from the vendor record
/// THIS run's adapter wrote (handed down in memory — never read back from
/// the output folder, which may hold an earlier run's record: toolchain
/// review R6) — the split resolves them against its own (renamed)
/// statements and placement. No record reads as "no captures".
pub fn vendor_captures(record: Option<&BunModulesManifest>) -> Vec<ManifestCapture> {
    record
        .into_iter()
        .flat_map(|m| &m.factories)
        .flat_map(|e| e.captures.iter().cloned())
        .collect()
}

/// The manifest's path within an output tree (`bunManifestPath`).
pub fn bun_manifest_path(output_dir: &Path) -> PathBuf {
    output_dir.join(VENDOR_DIR).join(BUN_MODULES_MANIFEST)
}

/// What the prior release's vendor manifest offers this run.
#[derive(Clone, Debug, Default)]
pub struct PriorVendor {
    /// `loadPriorVendorNames`: structuralHash → the names its factories
    /// carried, in bundle order (the carry-over, ahead of the LLM). Keyed by
    /// THIS run's hash bytes: set for a current manifest, or after the
    /// content re-key of a stale-era one.
    pub names: Option<HashMap<String, Vec<CarriedName>>>,
    /// `loadPriorManifestFactories`: the entries in the order that release
    /// emitted them (the ordering pass).
    pub factories: Option<Vec<PriorManifestEntry>>,
    /// A stale-era manifest (a `hashVersion` other than
    /// [`MATCH_KEY`]'s version — an older hash era): its
    /// entries with their vendor files' content keys, for the unpack to
    /// re-key against the fresh classification. `names` / `factories` are
    /// then None — that era's bytes never join this run's.
    pub stale_era: Option<Vec<StaleEraEntry>>,
    /// Every prior manifest entry with its file and identifier, for the
    /// content carry.
    pub modules: Vec<PriorModule>,
    /// The prior tree's module files, when the record was read from a
    /// tree (None for a record built from names alone).
    pub tree: Option<PriorVendorFiles>,
}

/// The prior tree's side of a vendor record: each manifest entry's file
/// text, and whether the tree's vendored bodies were named.
#[derive(Clone, Debug, Default)]
pub struct PriorVendorFiles {
    /// Per [`PriorVendor::modules`] entry, in order: its file's text, None
    /// when the tree does not hold the file or it is not UTF-8.
    pub texts: Vec<Option<String>>,
    /// The tree holds the named vendor bodies' joined source
    /// (`naming::vendor_bodies::VENDOR_NAMING_SOURCE`): the content carry
    /// then pairs blind to binding spellings.
    pub bodies_named: bool,
}

impl PriorVendor {
    /// A current-era prior from its names alone (tests, the gate verbs).
    pub fn from_names(names: HashMap<String, Vec<CarriedName>>) -> PriorVendor {
        PriorVendor {
            names: Some(names),
            ..PriorVendor::default()
        }
    }

    /// Prior entries the carry can use (the verbose line's count).
    pub fn carried_entries(&self) -> usize {
        match (&self.names, &self.stale_era) {
            (Some(names), _) => names.values().map(Vec::len).sum(),
            (None, Some(entries)) => entries.len(),
            (None, None) => 0,
        }
    }
}

impl PriorVendor {
    /// Read the prior release's vendor manifest (`loadPriorVendorNames` +
    /// `loadPriorManifestFactories`), era-aware: a manifest stamped with
    /// this run's `hashVersion` is read by hash; one stamped with another
    /// version is stale-era and every entry's vendor file (from `files`)
    /// is keyed by content instead ([`crate::modules::vendor_content`]).
    /// `Ok(None)` for a stale-era manifest without entries; Err for a
    /// manifest this binary does not read (not UTF-8, unparseable, no
    /// `hashVersion`, an entry missing a field it always writes) — refused
    /// here, at the edge, not half-read.
    pub fn parse(
        manifest: &[u8],
        files: &crate::prior_tree::PriorFiles,
        bodies_named: bool,
    ) -> Result<Option<PriorVendor>, crate::prior_tree::PriorTreeError> {
        let refuse = |why: String| crate::prior_tree::PriorTreeError::VendorManifest { why };
        let text = std::str::from_utf8(manifest).map_err(|e| refuse(e.to_string()))?;
        let manifest = PriorManifest::parse(text).map_err(|e| refuse(e.to_string()))?;
        let rows = &manifest.factories;
        let modules: Vec<PriorModule> = rows
            .iter()
            .map(|r| PriorModule {
                name: r.name.clone(),
                structural_hash: r.structural_hash.clone(),
                file_name: r.file_name.clone(),
                origin: NameSource::of_prior_label(Some(r.name_source.as_str())),
                runtime_identifier: r.runtime_identifier.clone(),
                identity: r.identity.clone(),
            })
            .collect();
        let tree = PriorVendorFiles {
            texts: rows
                .iter()
                .map(|r| files.text(&r.file_name).map(str::to_string))
                .collect(),
            bodies_named,
        };
        if manifest.hash_version == MATCH_KEY.version {
            return Ok(Some(PriorVendor {
                names: load_prior_vendor_names(rows),
                factories: load_prior_manifest_factories(rows),
                stale_era: None,
                modules,
                tree: Some(tree),
            }));
        }
        if rows.is_empty() {
            return Ok(None);
        }
        let indexed: Vec<usize> = (0..rows.len()).collect();
        let keyed = crate::par::map_ordered(&indexed, |&i| {
            let r = &rows[i];
            StaleEraEntry {
                name: r.name.clone(),
                origin: NameSource::of_prior_label(Some(r.name_source.as_str())),
                era_hash: r.structural_hash.clone(),
                ordinal: r.hash_ordinal.unwrap_or(usize::MAX),
                key: tree.texts[i].as_deref().and_then(prior_file_content_key),
                // The entry's file and identifier ride with its name through
                // the re-key, as the exact carry's do.
                identity: crate::modules::vendor_pairing::prior_identity(
                    Some(r.file_name.as_str()),
                    r.runtime_identifier.as_deref(),
                    VENDOR_DIR,
                ),
            }
        });
        Ok(Some(PriorVendor {
            names: None,
            factories: None,
            stale_era: Some(keyed),
            modules,
            tree: Some(tree),
        }))
    }
}

/// The unpack options (`UnpackOptions`) — shared by the Bun and esbuild
/// adapters (the vendor-extraction flow is one implementation; only the
/// manifest's `adapter` stamp differs).
pub struct BunUnpackOptions<'n> {
    /// The LLM namer for hash-named factories — None skips the pass, as the
    /// TS does when no `vendorNamer` is wired.
    pub namer: Option<&'n mut dyn VendorNamer>,
    /// The prior release's vendor manifest ([`PriorVendor::parse`]).
    pub prior: Option<PriorVendor>,
    /// `--disable manifest-prior-order` (exp047's kill switch): no
    /// `hashOrdinal` stamps and no prior-order reorder — the manifest in
    /// bundle order, as before exp047.
    pub manifest_prior_order_disabled: bool,
    /// The adapter running this flow — its vendor-record stamp is the
    /// manifest's `adapter` field (`UnpackAdapter::vendor_record_stamp`).
    pub adapter: crate::unpack::UnpackAdapter,
    /// The run's bundle layout (the toolchain's P9 piece): the container
    /// the factory classification scans.
    pub layout: crate::toolchain::BundleLayout,
    /// The run's module wrapper grammar (the toolchain's P3 piece): the
    /// module helper, the factory classification and the factory
    /// argument's forms.
    pub module_wrappers: crate::toolchain::ModuleWrapperGrammar,
    /// The run's interop helpers (the toolchain's P8 piece): which bundle
    /// bindings are interop helpers, and the names a vendored body's
    /// references to them are rewritten to.
    pub interop: crate::toolchain::InteropHelpers,
    /// The run's module identity source (the toolchain's P17 piece): what
    /// the bundler kept about each module, for the declared identity.
    pub module_identity: crate::toolchain::ModuleIdentitySource,
    /// Run library discovery over the app code, report-only
    /// (`libdetect::discovery`; the CLI asks for it with `--diagnostics`).
    pub library_discovery: Option<crate::libdetect::discovery::DiscoveryRequest<'n>>,
}

impl Default for BunUnpackOptions<'_> {
    /// The Bun adapter's own pieces (the tests' and standalone owners'
    /// default; the pipeline passes the run's toolchain).
    fn default() -> Self {
        BunUnpackOptions {
            namer: None,
            prior: None,
            manifest_prior_order_disabled: false,
            adapter: crate::unpack::UnpackAdapter::Bun,
            layout: crate::toolchain::BundleLayout::SingleWrapperFunction,
            module_wrappers: crate::toolchain::ModuleWrapperGrammar::BunAndEsbuild,
            interop: crate::toolchain::InteropHelpers::Bun,
            module_identity: crate::toolchain::ModuleIdentitySource::Bun,
            library_discovery: None,
        }
    }
}

/// Where the unpacked files' bytes sit in the text the adapter read.
pub struct UnpackOrigins {
    /// Runtime-file offsets back to that text.
    pub runtime: EditMap,
    /// Each vendored factory's declaration span in that text, and its file.
    pub vendor: Vec<((u32, u32), String)>,
}

/// What the Bun adapter did, beyond the files.
pub struct BunUnpackOutcome {
    pub result: UnpackResult,
    /// `None`: the one-file floor, whose file is the text itself.
    pub origins: Option<UnpackOrigins>,
    /// The written manifest — None when the adapter fell back to a single
    /// `index.js` (no factory helper, or no extractable factory).
    pub manifest: Option<BunModulesManifest>,
    /// The deterministic cascade's per-source counts (the verbose "Vendor
    /// name sources" line) — None when the AST classifier did not run.
    pub name_counts: Option<FactoryNameCounts>,
    /// How many factories the LLM pass renamed.
    pub llm_renamed: usize,
    /// The content re-key of a stale-era prior manifest, when one ran.
    pub rekey: Option<RekeyStats>,
    /// Every extracted module in BUNDLE order (the manifest is written in
    /// the prior release's order and drops the factory var).
    pub bundle_order: Vec<BundleOrderRow>,
    /// Factories left in the app because their body reaches a bundle-scope
    /// binding a vendor file cannot resolve (finding #51), closure included.
    pub kept_in_app: usize,
    /// Bun runtime-helper references rewritten to the shim's names.
    pub helper_refs: usize,
    /// The content carry (finding #90), when a prior was given.
    pub content_carry: Option<ContentCarryReport>,
    /// The declared-identity carry (finding #95), when a prior was given:
    /// one entry per pair, with the key both sides declared.
    pub declared_carry: Option<Vec<DeclaredCarry>>,
    /// Library declarations read in APP code (finding #95, exp095) —
    /// report-only, for the diagnostics: nothing is named or moved by them.
    pub app_declarations: Vec<crate::modules::identity::AppDeclaration>,
    /// Library discovery over the app code (exp095), when asked for —
    /// report-only: nothing is named, moved or renamed by it.
    pub library_discovery: Option<crate::libdetect::discovery::DiscoveryReport>,
    /// The vendored bodies' restoration (exp160 Site B), when the capture
    /// found answers — the totals for the run's restored-identifier line.
    pub body_restoration: Option<crate::naming::restore::BodyRestorationReport>,
    /// The CommonJS factories kept in the app as the app's own modules
    /// (exp172, `modules::app_factories`), in bundle order. Empty when
    /// none is.
    pub app_modules: Vec<AppModuleRow>,
    /// The names mode's claimed placement groups (library-names plan step
    /// 4, exp156), already converted to the naming era's wrapper-body
    /// ordinals — the CLI threads them into the naming stage, whose
    /// layout the split reads. Empty in every other mode.
    pub claimed_module_regions: Vec<crate::naming::module_names::ClaimedRegion>,
    /// The raw-to-era bridge (exp166) — names mode only (None whenever no
    /// claimed region was asked for), so every other run is inert.
    pub era_bridge: Option<crate::naming::module_names::EraBridge>,
}

/// One factory kept in the app as the app's own module (exp172).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppModuleRow {
    pub factory_var: String,
    /// The declarator's raw bundle span.
    pub start: u32,
    pub end: u32,
    pub reason: crate::modules::app_factories::AppReason,
}

/// What the content carry did: how many modules it could pair, against
/// how many prior leftovers, and every carry with its evidence.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContentCarryReport {
    pub candidates: usize,
    pub leftovers: usize,
    pub carries: Vec<ContentCarry>,
}

/// One extracted module, in bundle order.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct BundleOrderRow {
    #[serde(rename = "factoryVar")]
    pub factory_var: String,
    #[serde(rename = "fileName")]
    pub file_name: String,
    #[serde(rename = "runtimeIdentifier")]
    pub runtime_identifier: Option<String>,
    /// The names-mode placement answer, when the planner moved the module
    /// (exp157's `discover --bundle-order` instrument). None otherwise.
    #[serde(rename = "indexPath", skip_serializing_if = "Option::is_none")]
    pub index_path: Option<String>,
    /// Why the planner left the module in place, when it did. None otherwise.
    #[serde(rename = "indexLeave", skip_serializing_if = "Option::is_none")]
    pub index_leave: Option<String>,
    /// The whole-module vendor content key the planner read the index by
    /// (`modules::vendor_content`), when the module has one. None otherwise.
    #[serde(rename = "moduleKey", skip_serializing_if = "Option::is_none")]
    pub module_key: Option<String>,
}

/// One factory's extraction ranges (`ExtractedModule`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedModule {
    /// The factory var.
    pub name: String,
    /// The factory BODY range (the helper call's first argument's
    /// function).
    pub body_start: usize,
    pub body_end: usize,
    /// The range spliced out of the runtime: the whole declaration past one
    /// trailing `;` when the factory is its only declarator, else the
    /// declarator and one comma (`declarator_removal`).
    pub decl_start: usize,
    pub decl_end: usize,
    /// esbuild's object-METHOD form: the function's span carries no
    /// `function` keyword, so the vendored body needs one supplied to be a
    /// complete expression.
    pub object_method: bool,
}

/// A byte-precise source substitution ("" = splice the range out).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

/// Pass 1's per-module plan (`ModulePlan`).
pub struct ModulePlan {
    pub naming: NameLookup,
    pub identifier: Option<String>,
}

/// Pass 1 of unpack (`planModules`): file names + the stable-identifier
/// rewrite, per extracted module, and the edits both passes apply.
pub struct UnpackPlan {
    pub plans: Vec<ModulePlan>,
    pub decl_edits: Vec<TextEdit>,
    pub ref_edits: Vec<TextEdit>,
}

/// Why the Bun (or esbuild) adapter could not unpack the bundle.
#[derive(Debug, thiserror::Error)]
pub enum BunError {
    /// The run asked for something this adapter cannot do.
    #[error("{0}")]
    Refused(&'static str),
    /// The library index's module answers could not be read.
    #[error(transparent)]
    Answers(#[from] crate::libindex::module_answers::AnswersError),
}

/// The Bun adapter (`BunUnpackAdapter.unpack`) — also the esbuild
/// adapter's flow: the two readers share the whole vendor-extraction
/// pipeline, differing only in the wrapper shapes the classification
/// accepts ([`crate::modules::factory_arg_function`]) and the manifest's
/// `adapter` stamp.
pub fn unpack_bun(
    code: &str,
    tree: &mut OutputTree,
    mut options: BunUnpackOptions<'_>,
) -> Result<BunUnpackOutcome, BunError> {
    // The one-file floor still runs library discovery when asked (exp105):
    // a bundle no module helper wraps is still a bundle of statements.
    let floor_pieces = crate::libdetect::discovery::BundlePieces {
        layout: options.layout,
        grammar: options.module_wrappers,
        interop: options.interop,
    };
    let floor_request = options.library_discovery;
    let floor = |code: &str, tree: &mut OutputTree| -> Result<BunUnpackOutcome, BunError> {
        Ok(BunUnpackOutcome {
            result: write_passthrough(code, tree),
            origins: None,
            manifest: None,
            name_counts: None,
            llm_renamed: 0,
            rekey: None,
            bundle_order: Vec::new(),
            kept_in_app: 0,
            helper_refs: 0,
            content_carry: None,
            declared_carry: None,
            app_declarations: Vec::new(),
            library_discovery: discover_raw(code, floor_pieces, floor_request),
            claimed_module_regions: Vec::new(),
            era_bridge: None,
            body_restoration: None,
            app_modules: Vec::new(),
        })
    };

    let grammar = options.module_wrappers;
    let Some(factory) = grammar.identify_factory_helper(code) else {
        return floor(code, tree);
    };
    let require_var = identify_bun_require(code);

    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, code);
    // The TS classifier runs on Babel's error-recovering parse and falls
    // back to the regex extractor when it throws. A syntax error here takes
    // the regex floor: on broken input the two parsers recover differently,
    // and the regex path is the one both sides define the same way.
    let mut classification = if ingest.errors.is_empty() {
        classify(code, &ingest, options.layout, grammar)
    } else {
        None
    };
    let mut name_counts = None;
    let mut llm_renamed = 0;
    let mut prior = options.prior.take().unwrap_or_default();
    let mut rekey = None;
    // Decided before anything is named: a factory that stays in the app is
    // not a vendor module at all.
    let mut helper_edits = Vec::new();
    let mut kept_in_app = 0;
    // Per RETAINED factory (extraction order): the manifest's capture
    // records for its body's app-scope reads (finding #60).
    let mut captures_by_module: Vec<Vec<ManifestCapture>> = Vec::new();
    // Every classified module, before the scope plan keeps any in the app:
    // library discovery treats each as one external unit (the lab's model).
    let classified_modules: Vec<oxc_span::Span> = classification
        .as_ref()
        .map(|c| c.factories.iter().map(|f| f.span).collect())
        .unwrap_or_default();
    // exp172: the app-module decision's reference graph and entry, read
    // on the whole classification before the scope plan's retain.
    let mut app_graph = AppGraph::default();
    if let Some(c) = classification.as_mut() {
        let plan = scope::plan_bundle_scope_refs(
            code,
            &ingest,
            &c.factories,
            &c.container,
            require_var.as_deref(),
            options.interop,
        );
        app_graph = AppGraph::read(&ingest, c, &plan, options.layout, require_var.as_deref());
        kept_in_app = plan.kept.len();
        helper_edits = plan.helper_edits;
        let mut index = 0;
        c.factories.retain(|_| {
            index += 1;
            !plan.kept.contains(&(index - 1))
        });
        captures_by_module = manifest_captures(c, &plan.kept, plan.bridges);
    }
    let planner = classification
        .as_ref()
        .map(|_| IdentifierPlanner::build(&ingest));
    let mut content_carry = None;
    let mut declared_carry = None;
    let mut app_declarations = Vec::new();
    let mut library_discovery = None;
    let mut claimed_module_regions = Vec::new();
    let mut app_modules: Vec<AppModuleRow> = Vec::new();
    // What the bundler kept about the whole bundle (P17), read once.
    let bundle_facts = options.module_identity.bundle_facts(code);
    if let (Some(c), Some(planner)) = (classification.as_mut(), planner.as_ref()) {
        // Decided before any name: an app text asset is never offered to
        // the declared-identity readers, the carry rules, nor the package
        // namer.
        mark_text_assets(c, &ingest, planner);
        // Every module's declared identity (finding #95), read on the RAW
        // bundle (the formatter drops the comments a bundler kept) before
        // any name is chosen.
        declare_identities(c, code, options.module_identity, &bundle_facts);
        app_declarations =
            crate::modules::identity::scan_app_declarations(code, &app_statements(c));
        library_discovery = discovery_report(code, &ingest, &options, grammar, &classified_modules);
        claimed_module_regions = place_names_modules(
            c,
            code,
            &ingest,
            &options,
            library_discovery.as_ref(),
            require_var.as_deref(),
        )?;
        // exp172: the app's own CommonJS modules stay in the app, decided
        // before any name is chosen.
        app_modules = keep_app_factories(
            c,
            &mut captures_by_module,
            &app_graph,
            &ingest,
            planner,
            library_discovery.as_ref().filter(|_| {
                options
                    .library_discovery
                    .is_some_and(|r| r.module_answers.is_some())
            }),
        );
        if let Some(entries) = &prior.stale_era {
            // A stale-era prior (an older hashVersion): re-key its
            // names and order by CONTENT onto this run's structural hashes
            // (modules::vendor_content).
            let declared = scope::statement_level_names(&ingest, &c.container);
            let keys = fresh_content_keys(
                code,
                &c.factories,
                require_var.as_deref(),
                &declared,
                &CARRY_CONTENT,
            );
            let fresh: Vec<(String, Option<String>)> = c
                .factories
                .iter()
                .map(|f| f.structural_hash.clone())
                .zip(keys)
                .collect();
            let rekeyed = rekey_prior_by_content(&fresh, entries);
            // The content carry compares hashes in THIS run's bytes.
            if rekeyed.factories.len() == prior.modules.len() {
                for (m, f) in prior.modules.iter_mut().zip(&rekeyed.factories) {
                    m.structural_hash = f.structural_hash.clone();
                }
            }
            prior.names = Some(rekeyed.names);
            prior.factories = Some(rekeyed.factories);
            rekey = Some(rekeyed.stats);
        }
        let mut counts = name_cjs_factories(c, prior.names.as_ref());
        // Finding #95: what the exact-hash carry missed, paired by an
        // equal, unique declared identity with what it left in the prior.
        let carries = prior.tree.as_ref().map(|_| {
            let leftovers = leftover_priors(&prior.modules, &c.factories);
            carry_by_declared_identity(&mut c.factories, &leftovers, VENDOR_DIR)
        });
        let taken: HashSet<&str> = carries
            .iter()
            .flatten()
            .map(|x| x.prior_file.as_str())
            .collect();
        let whole = carries
            .iter()
            .flatten()
            .filter(|x| x.carried == Carried::Identity)
            .count();
        counts.declared_pair = whole;
        counts.fallback -= whole;
        // Finding #90: what both missed, paired by content with what they
        // left in the prior — before the model is asked and before any
        // file name is chosen.
        let fresh_text =
            |f: &FactoryRecord| factory_text(code, f, &helper_edits, require_var.as_deref());
        content_carry = carry_by_content(&mut c.factories, &prior, &taken, fresh_text);
        if let Some(r) = &content_carry {
            let whole = r
                .carries
                .iter()
                .filter(|x| x.carried == Carried::Identity)
                .count();
            counts.content_pair = whole;
            counts.fallback -= whole;
        }
        declared_carry = carries;
        // A module nothing carried is named from what it declares before
        // the model is asked.
        let declared = name_from_declared_identity(&mut c.factories);
        counts.declared = declared;
        counts.fallback -= declared;
        name_counts = Some(counts);
        // Post-cascade LLM pass: only hash-named (fallback) factories are
        // re-named, so carried and declared names always win.
        if let Some(namer) = options.namer.as_deref_mut() {
            llm_renamed = name_fallback_factories_with_llm(&mut c.factories, code, namer);
        }
    }
    let helper_name = classification
        .as_ref()
        .map_or(factory.name.as_str(), |c| c.helper_var.as_str());

    // AST extraction is the source of truth; the regex floor only when the
    // classifier did not run.
    let modules = match &classification {
        Some(c) => extract_factory_bodies_from_ast(c, code, &ingest, grammar),
        None => extract_factory_bodies(code, helper_name),
    };
    if modules.is_empty() {
        return floor(code, tree);
    }

    let factories: &[FactoryRecord] = classification
        .as_ref()
        .map_or(&[], |c| c.factories.as_slice());
    let plan = plan_modules(&modules, factories, code, planner.as_ref(), &ingest);
    let by_factory_var = naming_lookup(factories);

    // Pass 2: each factory body with cross-factory references rewritten,
    // then the runtime the same way.
    let mut files = Vec::new();
    let mut entries = Vec::new();
    let mut bundle_order = Vec::new();
    // Vendored bodies also name the shim's runtime helpers; the runtime keeps
    // the bundle's own.
    let mut body_edits = plan.ref_edits.clone();
    body_edits.extend(helper_edits.iter().cloned());
    // Site B (exp160): the vendored bodies' names, applied on the BUNDLE
    // (the capture's own coordinates — the vendored text cannot join, its
    // free identifiers are rewritten) and carried into the sliced bodies
    // by the edit list. Empty unless a names-mode run captured answers,
    // so every other run is byte-inert here.
    let restoration = library_discovery
        .as_ref()
        .map(|r| {
            let spans: Vec<(usize, usize)> =
                modules.iter().map(|m| (m.body_start, m.body_end)).collect();
            crate::naming::restore::apply_body_restoration(
                ingest.semantic(),
                &r.restoration_applications,
                &spans,
            )
        })
        .unwrap_or_default();
    body_edits.extend(restoration.edits.iter().cloned());
    let body_restoration = (!restoration.outcome.applied.is_empty()).then_some(
        crate::naming::restore::BodyRestorationReport {
            files: restoration.files,
            totals: restoration.outcome,
        },
    );
    let mut file_of_record: HashMap<usize, String> = HashMap::new();
    let mut factory_files: Vec<((u32, u32), String)> = Vec::new();
    for (module_index, (module, module_plan)) in modules.iter().zip(&plan.plans).enumerate() {
        let body = vendored_body(
            code,
            &body_edits,
            (module.body_start, module.body_end),
            module.object_method,
            require_var.as_deref(),
        );
        let record_index = by_factory_var.get(module.name.as_str()).copied();
        let record = record_index.map(|i| &factories[i]);
        let rel_path = format!(
            "{}/{}.js",
            module_plan.naming.dir, module_plan.naming.file_name
        );
        if let Some(i) = record_index {
            file_of_record.insert(i, rel_path.clone());
        }
        factory_files.push((
            (module.decl_start as u32, module.decl_end as u32),
            rel_path.clone(),
        ));
        files.push(UnpackedFile {
            path: tree.put_rel(&rel_path, body),
            metadata: None,
        });
        bundle_order.push(BundleOrderRow {
            factory_var: module.name.clone(),
            file_name: rel_path.clone(),
            runtime_identifier: module_plan.identifier.clone(),
            index_path: record.and_then(|r| r.index_path.clone()),
            index_leave: record.and_then(|r| r.index_leave.map(str::to_string)),
            module_key: record.and_then(|r| r.module_key.clone()),
        });
        entries.push(ManifestEntry {
            file_name: rel_path,
            name: module_plan.naming.name.clone(),
            name_source: module_plan.naming.name_origin.as_str(),
            run_source: module_plan.naming.name_source,
            structural_hash: module_plan.naming.structural_hash.clone(),
            runtime_identifier: module_plan.identifier.clone(),
            // The module's original source path, when the bundler kept it
            // (esbuild's unminified form).
            source_path: record.and_then(|r| r.source_path.clone()),
            identity: record.and_then(|r| r.identity.clone()),
            hash_ordinal: None,
            captures: captures_by_module
                .get(module_index)
                .cloned()
                .unwrap_or_default(),
        });
    }

    let mut all_edits = plan.decl_edits.clone();
    all_edits.extend(plan.ref_edits.iter().cloned());
    // Site B (exp164) also owns the container statements: the restoration
    // edits ride this list too, where a body-range edit sits under the
    // declaration splice and is dropped by the slice's overlap rule — the
    // container's own edits (the unspliced wrappers' renames) apply.
    all_edits.extend(restoration.edits.iter().cloned());
    let runtime = slice_with_edits(code, &all_edits, 0, code.len());
    let origins = UnpackOrigins {
        runtime: EditMap::new(&all_edits),
        vendor: factory_files.clone(),
    };
    let era_bridge = classification
        .as_ref()
        .filter(|_| {
            options
                .library_discovery
                .is_some_and(|r| r.module_answers.is_some())
        })
        .map(|c| {
            let map = EditMap::new(&all_edits);
            crate::naming::module_names::EraBridge {
                container: c
                    .container
                    .iter()
                    .map(|span| {
                        let raw = (span.start, span.end);
                        (raw, map.map_span(raw))
                    })
                    .collect(),
                factories: factory_files,
                runtime_file: RUNTIME_FILE.to_string(),
                runs: library_discovery
                    .as_ref()
                    .map(|report| {
                        crate::naming::module_names::ClaimedRun::from_report(&report.placement_runs)
                    })
                    .unwrap_or_default(),
                restored: {
                    let mut restored: Vec<(u32, String)> = restoration
                        .edits
                        .iter()
                        .map(|e| (e.start as u32, e.replacement.clone()))
                        .collect();
                    restored.sort();
                    restored
                },
            }
        });
    let mut runtime_file = None;
    if !runtime.trim_matches(is_js_space).is_empty() {
        let path = tree.put_rel(RUNTIME_FILE, runtime);
        files.push(UnpackedFile {
            path,
            metadata: None,
        });
        runtime_file = Some(RUNTIME_FILE.to_string());
    }

    // Entries are in BUNDLE order here, the order the naming tie-break is
    // defined against — ordinals are stamped BEFORE the reorder.
    let manifest = BunModulesManifest {
        adapter: options
            .adapter
            .vendor_record_stamp()
            .ok_or(BunError::Refused("this adapter writes no vendor record"))?,
        hash_version: MATCH_KEY.version,
        runtime_file,
        legal_comments: {
            let mut paths: Vec<String> = Vec::new();
            for c in &bundle_facts.legal_comments {
                if !paths.contains(&c.path) {
                    paths.push(c.path.clone());
                }
            }
            paths
        },
        factories: if options.manifest_prior_order_disabled {
            entries
        } else {
            order_by_prior_manifest(annotate_hash_ordinals(entries), prior.factories.as_deref())
        },
    };
    tree.put(bun_manifest_path(tree.root()), manifest.to_written_json());

    Ok(BunUnpackOutcome {
        result: UnpackResult { files },
        origins: Some(origins),
        manifest: Some(manifest),
        name_counts,
        llm_renamed,
        rekey,
        bundle_order,
        kept_in_app,
        helper_refs: helper_edits.len(),
        content_carry: content_carry.map(|mut r| {
            for carry in &mut r.carries {
                carry.file_name = file_of_record
                    .get(&carry.record)
                    .cloned()
                    .unwrap_or_default();
            }
            r
        }),
        declared_carry: declared_carry.map(|mut carries| {
            for carry in &mut carries {
                carry.file_name = file_of_record
                    .get(&carry.record)
                    .cloned()
                    .unwrap_or_default();
            }
            carries
        }),
        app_declarations,
        library_discovery,
        claimed_module_regions,
        era_bridge,
        body_restoration,
        app_modules,
    })
}

/// What the app-module decision (exp172) reads from the whole
/// classification, before the scope plan's retain: the reference graph,
/// the factories the scope plan kept, and the entry factories when the
/// app text is only glue.
#[derive(Default)]
struct AppGraph {
    edges: Vec<HashSet<usize>>,
    kept: HashSet<usize>,
    entries: Option<Vec<usize>>,
}

impl AppGraph {
    fn read(
        ingest: &Ingest<'_>,
        c: &BunModuleClassification,
        plan: &scope::ScopePlan,
        layout: crate::toolchain::BundleLayout,
        require_var: Option<&str>,
    ) -> AppGraph {
        // A body reaching any app-scope binding means the app text holds
        // more than glue: no entry.
        let entries = (plan.kept.is_empty() && plan.bridges.is_empty())
            .then(|| entry_factories_of(ingest, c, layout, require_var))
            .flatten();
        AppGraph {
            edges: plan.edges.clone(),
            kept: plan.kept.clone(),
            entries,
        }
    }
}

/// The factories the app text runs (`modules::app_factories::entry_factories`),
/// classification indices.
fn entry_factories_of(
    ingest: &Ingest<'_>,
    c: &BunModuleClassification,
    layout: crate::toolchain::BundleLayout,
    require_var: Option<&str>,
) -> Option<Vec<usize>> {
    let semantic = ingest.semantic();
    let scoping = semantic.scoping();
    let nodes = semantic.nodes();
    let by_span: HashMap<(u32, u32), usize> = c
        .factories
        .iter()
        .enumerate()
        .map(|(i, f)| ((f.span.start, f.span.end), i))
        .collect();
    let wrapper = layout.find_wrapper(ingest.program, semantic);
    let statements = crate::cut::container_statements(
        ingest.program,
        semantic,
        wrapper.as_ref().map(|w| w.body_span),
    );
    crate::modules::app_factories::entry_factories(
        statements.iter(),
        |span| by_span.contains_key(&(span.start, span.end)),
        |id| {
            let symbol = scoping.get_reference(id.reference_id()).symbol_id()?;
            let AstKind::VariableDeclarator(d) = nodes.kind(scoping.symbol_declaration(symbol))
            else {
                return None;
            };
            by_span.get(&(d.span.start, d.span.end)).copied()
        },
        require_var,
    )
}

/// The app-module decision (exp172, `modules::app_factories`) over the
/// RETAINED factories: every accepted one is removed from the
/// classification (it stays in the app text, which the naming, the split
/// and the placement treat as app code) together with its capture
/// records. `claims`: the index's claim rows, names mode only.
fn keep_app_factories(
    c: &mut BunModuleClassification,
    captures_by_module: &mut Vec<Vec<ManifestCapture>>,
    graph: &AppGraph,
    ingest: &Ingest<'_>,
    planner: &IdentifierPlanner,
    claims: Option<&crate::libdetect::discovery::DiscoveryReport>,
) -> Vec<AppModuleRow> {
    use crate::modules::app_factories::decide;
    use crate::modules::own_package::ModuleEvidence;
    // Retained position ↔ classification index (the retain kept order).
    let pre_of_post: Vec<usize> = (0..c.factories.len() + graph.kept.len())
        .filter(|i| !graph.kept.contains(i))
        .collect();
    let mut post_of_pre: HashMap<usize, usize> = HashMap::new();
    for (post, &pre) in pre_of_post.iter().enumerate() {
        post_of_pre.insert(pre, post);
    }
    // The bundle's own package's rows too (exp183): set apart from the
    // claims, they are still the index's evidence of which modules are
    // the app's.
    let mut rows: Vec<&crate::libdetect::discovery::ClaimRow> = claims
        .map(|r| r.claims.iter().chain(&r.self_claims).collect())
        .unwrap_or_default();
    rows.sort_by_key(|row| row.start);
    let evidence: Vec<ModuleEvidence> = c
        .factories
        .iter()
        .enumerate()
        .map(|(post, f)| {
            let first = rows.partition_point(|row| row.start < f.span.start);
            let inside: Vec<&crate::libdetect::discovery::ClaimRow> = rows[first..]
                .iter()
                .take_while(|row| row.start < f.span.end)
                .filter(|row| row.end <= f.span.end)
                .copied()
                .collect();
            let mut packages: std::collections::BTreeSet<String> =
                inside.iter().map(|row| row.package.clone()).collect();
            let majority = crate::modules::own_package::majority(
                crate::modules::own_package::innermost_bytes(
                    inside
                        .iter()
                        .map(|row| (row.package.as_str(), row.start, row.end)),
                ),
                u64::from(f.span.end - f.span.start),
            );
            if let Some(p) = f
                .index_path
                .as_deref()
                .and_then(crate::modules::vendor_names::package_of_vendor_path)
            {
                packages.insert(p);
            }
            let declared = f.identity.as_ref().and_then(|d| d.package.clone());
            packages.extend(declared.clone());
            let manifest_of = f
                .identity
                .as_ref()
                .filter(|d| d.member.as_deref() == Some("package.json"))
                .and(declared);
            let requires = pre_of_post
                .get(post)
                .and_then(|&pre| graph.edges.get(pre))
                .map(|deps| {
                    let mut deps: Vec<usize> = deps
                        .iter()
                        .filter_map(|pre| post_of_pre.get(pre).copied())
                        .collect();
                    deps.sort_unstable();
                    deps
                })
                .unwrap_or_default();
            ModuleEvidence {
                packages,
                majority,
                manifest_of,
                source_path: f.source_path.clone(),
                excluded: f.name_source == Some(NameSource::Asset)
                    || planner.references(ingest, f).is_none(),
                requires,
            }
        })
        .collect();
    let entries: Option<Vec<usize>> = graph.entries.as_ref().map(|e| {
        e.iter()
            .filter_map(|pre| post_of_pre.get(pre).copied())
            .collect()
    });
    let decision = decide(&evidence, entries.as_deref());
    if decision.modules.is_empty() {
        return Vec::new();
    }
    let reasons: HashMap<usize, crate::modules::app_factories::AppReason> =
        decision.modules.iter().copied().collect();
    let rows: Vec<AppModuleRow> = decision
        .modules
        .iter()
        .map(|&(i, reason)| {
            let f = &c.factories[i];
            AppModuleRow {
                factory_var: f.factory_var.clone(),
                start: f.span.start,
                end: f.span.end,
                reason,
            }
        })
        .collect();
    let mut index = 0;
    c.factories.retain(|_| {
        index += 1;
        !reasons.contains_key(&(index - 1))
    });
    let mut index = 0;
    captures_by_module.retain(|_| {
        index += 1;
        !reasons.contains_key(&(index - 1))
    });
    rows
}

/// The names-mode block of [`unpack_bun`] (library-names plan step 4,
/// exp156): the placement planner decides which wholly claimed factories
/// MOVE to the index's `vendor/<package>/<file>`, before any name is
/// chosen, and the claimed LAZY regions are converted to the naming
/// era's ordinals for the naming stage's own layout. Loud when the
/// answers cannot be read — a silent fall-through would un-place every
/// module without a word.
fn place_names_modules(
    c: &mut BunModuleClassification,
    code: &str,
    ingest: &Ingest<'_>,
    options: &BunUnpackOptions<'_>,
    discovery: Option<&crate::libdetect::discovery::DiscoveryReport>,
    require_var: Option<&str>,
) -> Result<Vec<crate::naming::module_names::ClaimedRegion>, BunError> {
    let Some(source) = options.library_discovery.and_then(|r| r.module_answers) else {
        return Ok(Vec::new());
    };
    if !options.library_discovery.is_some_and(|r| r.list_units) {
        return Err(BunError::Refused(
            "library-matching names needs the discovery claim rows: list_units must be on",
        ));
    }
    let report = discovery.ok_or(BunError::Refused("library-matching names ran no discovery"))?;
    place_factories_from_index(c, code, ingest, report, source, require_var)?;
    Ok(claimed_regions(&c.container, &report.placement_groups))
}

/// The names-mode placement consumer (library-names plan step 4, exp156).
/// The report's claim rows fold — per retained factory, by span — into the
/// one claim the planner sees for the module; the planner decides move or
/// stay (conservatively: unclaimed, partial via the fold, contested, or
/// the index disagreeing all stay); and every MOVED factory records the
/// index's full vendor path on its record (`index_path`). Identifier
/// spellings are out of scope: the only readers are the naming ladder's
/// Index rung (the package name) and the file-name chooser (the path).
fn place_factories_from_index(
    c: &mut BunModuleClassification,
    code: &str,
    ingest: &Ingest<'_>,
    report: &crate::libdetect::discovery::DiscoveryReport,
    source: crate::libdetect::discovery::ModuleAnswersSource<'_>,
    require_var: Option<&str>,
) -> Result<(), BunError> {
    use crate::place::library_layout::{LayoutInput, RegionInput, plan};
    // One folded claim per factory: the claims inside its declarator, in
    // start order. A factory holds no other factory's statements, so one
    // cursor walks the whole sorted list.
    let mut claims: Vec<&crate::libdetect::discovery::ClaimRow> = report.claims.iter().collect();
    claims.sort_by_key(|claim| claim.start);
    let mut cursor = 0;
    let mut folded: Vec<Option<String>> = Vec::with_capacity(c.factories.len());
    for factory in &c.factories {
        while cursor < claims.len() && claims[cursor].end <= factory.span.start {
            cursor += 1;
        }
        let inside = claims[cursor..]
            .iter()
            .take_while(|claim| claim.start < factory.span.end)
            .filter(|claim| claim.end <= factory.span.end)
            .map(|claim| Some(claim.package.as_str()));
        folded.push(crate::place::library_layout::fold_claims(inside));
    }
    // The whole-module keys the index holds this run's factories by.
    let declared = scope::statement_level_names(ingest, &c.container);
    let keys = fresh_content_keys(code, &c.factories, require_var, &declared, &VENDOR_CONTENT);
    let wanted: std::collections::BTreeSet<String> = keys.iter().flatten().cloned().collect();
    let answers =
        crate::libindex::module_answers::read_module_answers(source.files, source.slice, &wanted)?;
    let regions: Vec<RegionInput> = c
        .factories
        .iter()
        .enumerate()
        .map(|(i, factory)| RegionInput {
            claims: vec![folded[i].clone()],
            module: keys[i].clone(),
            sort_key: keys[i]
                .clone()
                .unwrap_or_else(|| factory.structural_hash.clone()),
            // A factory's prior path is the manifest carry's (exp194), which
            // the naming ladder applies before the index's: nothing to pass.
            carried: None,
        })
        .collect();
    let families = crate::libindex::families::PackageFamilies::shipped();
    let layout = plan(&LayoutInput {
        regions,
        module_answers: &answers,
        families: &families,
    });
    for ((factory, placement), key) in c.factories.iter_mut().zip(&layout.regions).zip(keys.iter())
    {
        factory.module_key = key.clone();
        match placement {
            crate::place::library_layout::Placement::Move { path } => {
                factory.index_path = Some(path.clone());
            }
            crate::place::library_layout::Placement::Leave { reason } => {
                factory.index_leave = Some(reason);
            }
        }
    }
    Ok(())
}

/// The claimed placement groups for the naming era (library-names plan
/// step 4, exp156): each group's statements as RAW bundle spans with
/// their claims. The era maps them onto its own statements through the
/// exact raw-to-era bridge (exp166, [`crate::naming::module_names::EraBridge`]);
/// the ordinal arithmetic that used to run here (`i - removed_before`)
/// ignored the formatter's statement splits and joined claims to the
/// wrong modules. A group row the container does not hold exactly cannot
/// be joined on the naming side and is dropped whole.
fn claimed_regions(
    container: &[oxc_span::Span],
    groups: &[crate::libdetect::discovery::PlacementGroupRow],
) -> Vec<crate::naming::module_names::ClaimedRegion> {
    let held: std::collections::HashSet<(u32, u32)> =
        container.iter().map(|s| (s.start, s.end)).collect();
    groups
        .iter()
        .filter(|group| {
            group
                .statements
                .iter()
                .all(|row| held.contains(&(row.start, row.end)))
        })
        .map(|group| crate::naming::module_names::ClaimedRegion {
            statements: Vec::new(),
            claims: group
                .statements
                .iter()
                .map(|row| row.package.clone())
                .collect(),
            raw_spans: group
                .statements
                .iter()
                .map(|row| (row.start, row.end))
                .collect(),
        })
        .collect()
}

/// Library discovery over the app code (exp095), report-only, when the run
/// asked for it: every classified module (`classified`, before the scope
/// plan kept any in the app) is one external unit.
fn discovery_report(
    code: &str,
    ingest: &Ingest<'_>,
    options: &BunUnpackOptions<'_>,
    grammar: crate::toolchain::ModuleWrapperGrammar,
    classified: &[oxc_span::Span],
) -> Option<crate::libdetect::discovery::DiscoveryReport> {
    let pieces = crate::libdetect::discovery::BundlePieces {
        layout: options.layout,
        grammar,
        interop: options.interop,
    };
    discovery_over(code, ingest, pieces, classified, options.library_discovery?)
}

/// Library discovery over a bundle no module helper wraps (exp105): the
/// one-file floor of this adapter, the passthrough adapter, webcrack's
/// input — rollup's scope-hoisted output, webpack's module table and
/// entry scopes (cut by the run's grammar), a helper-less esbuild or Bun
/// build. The RAW bundle is parsed here; a text that does not parse runs
/// none (None), like the vendor flow's regex floor.
pub fn discover_raw(
    code: &str,
    pieces: crate::libdetect::discovery::BundlePieces,
    request: Option<crate::libdetect::discovery::DiscoveryRequest<'_>>,
) -> Option<crate::libdetect::discovery::DiscoveryReport> {
    let request = request?;
    let allocator = Allocator::default();
    let ingest = Ingest::parse_unambiguous(&allocator, code);
    if !ingest.errors.is_empty() {
        return None;
    }
    discovery_over(code, &ingest, pieces, &[], request)
}

/// The discovery report over a parsed bundle, `classified` its CommonJS
/// modules (external units).
fn discovery_over(
    code: &str,
    ingest: &Ingest<'_>,
    pieces: crate::libdetect::discovery::BundlePieces,
    classified: &[oxc_span::Span],
    request: crate::libdetect::discovery::DiscoveryRequest<'_>,
) -> Option<crate::libdetect::discovery::DiscoveryReport> {
    use crate::libdetect::discovery::{DiscoveryReport, discover_in_bundle};
    let (graph, found) = discover_in_bundle(
        code,
        ingest,
        pieces,
        classified,
        &[],
        request.lookup(),
        request.options,
    );
    let found = crate::libdetect::discovery::set_own_apart(found, request.own_packages);
    let mut report = DiscoveryReport::new(&graph, &found, request.list_units);
    report.index_id = request.index.map(|ix| ix.id.clone());
    report.index_slice = request.index.map(|ix| ix.slice.clone());
    report.index_slice_reason = request.index.map(|ix| ix.slice_reason());
    if request.unit_prints {
        report.unit_rows = crate::libdetect::discovery::unit_rows(
            code,
            ingest,
            pieces,
            classified,
            request.options.factory_bodies,
        );
    }
    if request.placement_groups {
        report.placement_groups = crate::libdetect::discovery::placement_groups(&graph, &found);
        report.placement_runs =
            crate::libdetect::runs::placement_runs(&graph, &found, request.input_origin);
    }
    Some(report)
}

/// The container statements no extracted module lives in: the app's own
/// top-level code (and any library code hoisted into it).
fn app_statements(c: &BunModuleClassification) -> Vec<oxc_span::Span> {
    let mut modules: Vec<(u32, u32)> = c
        .factories
        .iter()
        .map(|f| (f.span.start, f.span.end))
        .collect();
    modules.sort_unstable();
    c.container
        .iter()
        .filter(|s| {
            // The first module ending after the statement starts overlaps
            // it when it also starts before the statement ends.
            let i = modules.partition_point(|m| m.1 <= s.start);
            modules.get(i).is_none_or(|m| m.0 >= s.end)
        })
        .copied()
        .collect()
}

/// Every non-asset module's declared identity and hints (finding #95): the
/// run's bundler piece hands over what it kept about the module, the
/// package readers read it and the module's text.
fn declare_identities(
    c: &mut BunModuleClassification,
    code: &str,
    source: crate::toolchain::ModuleIdentitySource,
    bundle: &crate::modules::identity::BundleFacts,
) {
    let declared = crate::par::map_ordered(&c.factories, |f| {
        (f.name_source != Some(NameSource::Asset)).then(|| {
            let provenance = source.module_provenance(code, f, bundle);
            declare(
                &code[f.body_span.start as usize..f.body_span.end as usize],
                &provenance,
            )
        })
    });
    for (f, d) in c.factories.iter_mut().zip(declared) {
        if let Some(d) = d {
            f.identity = d.identity;
            f.hints = d.hints;
        }
    }
}

/// The text a module's file holds as the unpack writes it, `edits`
/// applied: an object-METHOD factory's span carries no `function` keyword,
/// so one is supplied (the relink stage re-parses every vendored body),
/// and the bundle's require variable becomes `require`.
fn vendored_body(
    code: &str,
    edits: &[TextEdit],
    (start, end): (usize, usize),
    object_method: bool,
    require_var: Option<&str>,
) -> String {
    let mut body = slice_with_edits(code, edits, start, end);
    if object_method {
        body = format!("function {body}");
    }
    match require_var {
        Some(req) => rewrite_require_calls(&body, req),
        None => body,
    }
}

/// One factory's text for the content carry: its body as the unpack
/// writes it, minus the cross-factory reference rewrite (not planned yet —
/// and a minified reference and a `lib_<hash8>` one both lex as the same
/// masked token).
fn factory_text(
    code: &str,
    f: &FactoryRecord,
    helper_edits: &[TextEdit],
    require_var: Option<&str>,
) -> String {
    vendored_body(
        code,
        helper_edits,
        (f.body_span.start as usize, f.body_span.end as usize),
        f.object_method,
        require_var,
    )
}

/// The app text assets (`modules::text_assets`): a factory whose whole body
/// exports a text, referenced at least once, and only from app code —
/// never from inside another extracted module. Named from its own text
/// (the hash fallback when the text names nothing).
fn mark_text_assets(
    c: &mut BunModuleClassification,
    ingest: &Ingest<'_>,
    planner: &IdentifierPlanner,
) {
    let mut bodies: Vec<(usize, usize)> = c
        .factories
        .iter()
        .map(|f| (f.body_span.start as usize, f.body_span.end as usize))
        .collect();
    bodies.sort_unstable();
    let inside_a_module = |at: usize| {
        let i = bodies.partition_point(|&(start, _)| start <= at);
        i > 0 && at < bodies[i - 1].1
    };
    for f in &mut c.factories {
        let Some(text) = &f.exported_text else {
            continue;
        };
        let app_only = planner.references(ingest, f).is_some_and(|(spans, _)| {
            !spans.is_empty() && spans.iter().all(|&(start, _)| !inside_a_module(start))
        });
        if !app_only {
            continue;
        }
        let name =
            text_assets::asset_stem(text).unwrap_or_else(|| hash_fallback_name(&f.structural_hash));
        f.name = Some(name);
        f.name_source = Some(NameSource::Asset);
        f.name_origin = Some(NameSource::Asset);
    }
}

/// The content carry (finding #90, `modules::vendor_pairing`): the
/// modules this run would otherwise ask the model about (and the app text
/// assets, for their identifier), paired with the prior modules nothing
/// carried into (`taken`: the prior files a declared pair already took).
/// None without a prior tree.
fn carry_by_content(
    factories: &mut [FactoryRecord],
    prior: &PriorVendor,
    taken: &HashSet<&str>,
    fresh_text: impl Fn(&FactoryRecord) -> String + Sync + Send,
) -> Option<ContentCarryReport> {
    let tree = prior.tree.as_ref()?;
    let candidates: Vec<usize> = (0..factories.len())
        .filter(|&i| is_content_candidate(&factories[i]) && factories[i].carried.is_none())
        .collect();
    let mut leftovers = leftover_priors(&prior.modules, factories);
    leftovers.retain(|m| !taken.contains(m.file_name.as_str()));
    let mut report = ContentCarryReport {
        candidates: candidates.len(),
        leftovers: leftovers.len(),
        carries: Vec::new(),
    };
    if candidates.is_empty() || leftovers.is_empty() {
        return Some(report);
    }
    // A prior whose vendored bodies the pipeline NAMED (names mode, exp169)
    // is read blind to binding spellings on BOTH sides (exp173): its own
    // names would otherwise hide a changed module's twin. Any other prior
    // is read as written, as before.
    let features: fn(&str) -> ModuleFeatures = if tree.bodies_named {
        blind_module_features
    } else {
        module_features
    };
    // Every prior module's features: the IDF is over the WHOLE prior tree.
    let prior_features: Vec<Option<ModuleFeatures>> = crate::par::map_ordered(&tree.texts, |t| {
        t.as_deref()
            .and_then(prior_factory_text)
            .map(|t| features(&t))
    });
    let idf = literal_idf(prior_features.iter().flatten());
    let by_file: HashMap<&str, usize> = prior
        .modules
        .iter()
        .enumerate()
        .map(|(i, m)| (m.file_name.as_str(), i))
        .collect();
    // A leftover whose file is unreadable cannot be paired.
    let readable: Vec<(&PriorModule, &ModuleFeatures)> = leftovers
        .into_iter()
        .filter_map(|m| {
            let i = *by_file.get(m.file_name.as_str())?;
            prior_features[i].as_ref().map(|f| (m, f))
        })
        .collect();
    let leftover_modules: Vec<&PriorModule> = readable.iter().map(|(m, _)| *m).collect();
    let leftover_features: Vec<ModuleFeatures> =
        readable.iter().map(|(_, f)| (*f).clone()).collect();
    let fresh_features: Vec<ModuleFeatures> = {
        let refs: Vec<&FactoryRecord> = candidates.iter().map(|&i| &factories[i]).collect();
        crate::par::map_ordered(&refs, |f| features(&fresh_text(f)))
    };
    let pairs = pair_by_content(&fresh_features, &leftover_features, &idf);
    report.carries = apply_content_pairs(
        factories,
        &candidates,
        &leftover_modules,
        &pairs,
        VENDOR_DIR,
    );
    Some(report)
}

/// The AST classification on the parsed input (`classifyWithAst` minus the
/// naming, which the caller sequences around the hook), inside the
/// container the run's bundle `layout` finds, under the run's module
/// wrapper `grammar`. Also the library index's module walk
/// (`modules::vendor_content::bundle_content_keys`).
pub(crate) fn classify(
    code: &str,
    ingest: &Ingest<'_>,
    layout: crate::toolchain::BundleLayout,
    grammar: crate::toolchain::ModuleWrapperGrammar,
) -> Option<BunModuleClassification> {
    let wrapper = layout.find_wrapper(ingest.program, ingest.semantic());
    let tables = SymbolTables::build(ingest.semantic());
    grammar.classify_factories(
        code,
        ingest.program,
        ingest.semantic(),
        wrapper.as_ref().map(|w| w.body_span),
        &tables,
    )
}

/// The manifest's capture records, per RETAINED factory (extraction order),
/// from the scope plan's bridge records (finding #60): just the RAW name of
/// each app-scope read. The pre-retain factory index becomes its retained
/// position; WHERE the binding lives is the split's question, answered
/// against the FRESH text (the beautified pre-rename runtime, whose
/// statement list aligns 1:1 with the shipped one) — byte-space ordinals
/// computed here would not survive the beautifier's multi-declarator split.
fn manifest_captures(
    c: &BunModuleClassification,
    kept: &HashSet<usize>,
    bridges: Vec<scope::BridgePlan>,
) -> Vec<Vec<ManifestCapture>> {
    // Pre-retain factory index → retained position (the retained list keeps
    // the pre-retain order).
    let pre_len = c.factories.len() + kept.len();
    let mut pre_to_post = vec![usize::MAX; pre_len];
    let mut post = 0usize;
    for (i, slot) in pre_to_post.iter_mut().enumerate() {
        if !kept.contains(&i) {
            *slot = post;
            post += 1;
        }
    }
    let mut out: Vec<Vec<ManifestCapture>> = vec![Vec::new(); c.factories.len()];
    for b in bridges {
        let Some(&target) = pre_to_post.get(b.factory).filter(|&&t| t != usize::MAX) else {
            continue; // a kept factory: the scope plan already withheld it
        };
        out[target].push(ManifestCapture { name: b.name });
    }
    out
}

/// factoryVar → record index; a duplicated var keeps the LAST record (the
/// TS `Map.set` in `buildNamingLookup`).
fn naming_lookup(factories: &[FactoryRecord]) -> HashMap<&str, usize> {
    let mut map = HashMap::new();
    for (i, f) in factories.iter().enumerate() {
        map.insert(f.factory_var.as_str(), i);
    }
    map
}

/// Pass 1 (`planModules`): the file name and the stable-identifier plan for
/// every module, in module order. The identifier is DECOUPLED from the
/// display path — derived from the module's stable structural stem, so a
/// package folder (a display change) never churns runtime.js references.
pub fn plan_modules(
    modules: &[ExtractedModule],
    factories: &[FactoryRecord],
    code: &str,
    planner: Option<&IdentifierPlanner>,
    ingest: &Ingest<'_>,
) -> UnpackPlan {
    let by_factory_var = naming_lookup(factories);
    let record_of =
        |m: &ExtractedModule| by_factory_var.get(m.name.as_str()).map(|&i| &factories[i]);
    let mut chooser = FileNameChooser::new(modules.iter().filter_map(record_of));
    let mut used_identifiers: HashSet<String> = HashSet::new();
    let mut plans = Vec::with_capacity(modules.len());
    let mut decl_edits = Vec::new();
    let mut ref_edits = Vec::new();
    for module in modules {
        decl_edits.push(TextEdit {
            start: module.decl_start,
            end: module.decl_end,
            replacement: String::new(),
        });
        let record = record_of(module);
        let naming = chooser.choose(
            &module.name,
            record,
            &code[module.body_start..module.body_end],
        );
        let mut identifier = None;
        if let (Some(record), Some(planner)) = (record, planner)
            && let Some((chosen, spans)) = planner.plan(ingest, record, &used_identifiers)
        {
            used_identifiers.insert(chosen.clone());
            ref_edits.extend(spans.into_iter().map(|(start, end)| TextEdit {
                start,
                end,
                replacement: chosen.clone(),
            }));
            identifier = Some(chosen);
        }
        plans.push(ModulePlan { naming, identifier });
    }
    UnpackPlan {
        plans,
        decl_edits,
        ref_edits,
    }
}

/// `sliceWithEdits`: `[slice_start, slice_end)` of `code` with every edit
/// inside the range applied; an edit inside an already-consumed range (a
/// reference inside a spliced-out declaration) is dropped.
pub fn slice_with_edits(
    code: &str,
    edits: &[TextEdit],
    slice_start: usize,
    slice_end: usize,
) -> String {
    let mut in_range: Vec<&TextEdit> = edits
        .iter()
        .filter(|e| e.start >= slice_start && e.end <= slice_end)
        .collect();
    // Stable, like Array.prototype.sort: start ascending, then end
    // DEscending.
    in_range.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut out = String::with_capacity(slice_end - slice_start);
    let mut cursor = slice_start;
    for edit in in_range {
        if edit.start < cursor {
            continue;
        }
        out.push_str(&code[cursor..edit.start]);
        out.push_str(&edit.replacement);
        cursor = edit.end;
    }
    out.push_str(&code[cursor..slice_end]);
    out
}

/// Where raw offsets land in a WHOLE-text [`slice_with_edits`] output
/// (exp166): the applied edits exactly as the slice consumes them (start
/// ascending, end descending, an edit inside a consumed range dropped),
/// with the byte delta each accumulates. A statement's raw span maps to
/// its span in the runtime text the naming stage formats.
pub struct EditMap {
    /// (start, end, replacement length) per applied edit, start order.
    applied: Vec<(usize, usize, usize)>,
    /// The output delta BEFORE edit k (output = raw + delta).
    delta: Vec<i64>,
}

impl EditMap {
    pub fn new(edits: &[TextEdit]) -> EditMap {
        let mut sorted: Vec<&TextEdit> = edits.iter().collect();
        sorted.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
        let mut applied = Vec::with_capacity(sorted.len());
        let mut delta = Vec::with_capacity(sorted.len() + 1);
        let mut cursor = 0;
        let mut d: i64 = 0;
        for edit in sorted {
            if edit.start < cursor {
                continue;
            }
            applied.push((edit.start, edit.end, edit.replacement.len()));
            delta.push(d);
            d += edit.replacement.len() as i64 - (edit.end - edit.start) as i64;
            cursor = edit.end;
        }
        delta.push(d);
        EditMap { applied, delta }
    }

    /// The output offset of raw offset `p`. An offset strictly inside a
    /// replaced range lands at the replacement's start (`end = false`) or
    /// its end (`end = true`).
    pub fn map(&self, p: usize, end: bool) -> usize {
        let k = self.applied.partition_point(|&(_, e, _)| e <= p);
        if let Some(&(start, _, len)) = self.applied.get(k)
            && start < p
        {
            let at = (start as i64 + self.delta[k]) as usize;
            return if end { at + len } else { at };
        }
        (p as i64 + self.delta[k]) as usize
    }

    /// The raw offset of output offset `out`; an offset inside a
    /// replacement reads as the start of the range it replaced.
    pub fn raw_of(&self, out: usize) -> usize {
        let starts_before = |k: usize| (self.applied[k].0 as i64 + self.delta[k]) as usize <= out;
        let (mut lo, mut hi) = (0, self.applied.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if starts_before(mid) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let Some(k) = lo.checked_sub(1) else {
            return out;
        };
        let (start, _, len) = self.applied[k];
        let out_start = (start as i64 + self.delta[k]) as usize;
        if out < out_start + len {
            start
        } else {
            (out as i64 - self.delta[k + 1]) as usize
        }
    }

    pub fn map_span(&self, span: (u32, u32)) -> (u32, u32) {
        (
            self.map(span.0 as usize, false) as u32,
            self.map(span.1 as usize, true) as u32,
        )
    }
}

/// `extractFactoryBodiesFromAst`: one module per classified factory whose
/// declarator is `HELPER(factory, …)` (`factoryToModule` — the call needs
/// at least one argument and the first must be a function, DIRECTLY (bun,
/// any minified build) or as esbuild's single-key object whose method IS
/// the factory — [`crate::modules::factory_arg_function`], the one
/// unwrapping owner; the callee is not re-checked). The body range is the
/// FUNCTION's span, either form. The removal range is
/// [`declarator_removal`]'s: the whole declaration when the factory is its
/// only declarator (every Bun bundle), else the declarator alone.
fn extract_factory_bodies_from_ast(
    classification: &BunModuleClassification,
    code: &str,
    ingest: &Ingest<'_>,
    grammar: crate::toolchain::ModuleWrapperGrammar,
) -> Vec<ExtractedModule> {
    let nodes = ingest.semantic().nodes();
    let extracted: HashSet<(u32, u32)> = classification
        .factories
        .iter()
        .map(|f| (f.span.start, f.span.end))
        .collect();
    // Declarator span → (body range, removal range, object-method form).
    let mut shapes: HashMap<(u32, u32), FactoryShape> = HashMap::new();
    for node in nodes.iter() {
        let AstKind::VariableDeclaration(declaration) = node.kind() else {
            continue;
        };
        for (i, decl) in declaration.declarations.iter().enumerate() {
            if !extracted.contains(&(decl.span.start, decl.span.end)) {
                continue;
            }
            let Some(oxc_ast::ast::Expression::CallExpression(call)) = decl.init.as_ref() else {
                continue;
            };
            let Some(arg0) = call.arguments.first().and_then(|a| a.as_expression()) else {
                continue;
            };
            let Some(factory_arg) = grammar.factory_function(arg0) else {
                continue;
            };
            let body = factory_arg.function.span();
            shapes.insert(
                (decl.span.start, decl.span.end),
                (
                    (body.start as usize, body.end as usize),
                    declarator_removal(code, declaration, i, &extracted),
                    factory_arg.object_method,
                ),
            );
        }
    }
    classification
        .factories
        .iter()
        .filter_map(|f| {
            let &((body_start, body_end), (decl_start, decl_end), object_method) =
                shapes.get(&(f.span.start, f.span.end))?;
            Some(ExtractedModule {
                name: f.factory_var.clone(),
                body_start,
                body_end,
                decl_start,
                decl_end,
                object_method,
            })
        })
        .collect()
}

/// One declarator's extraction shape: (body range, removal range,
/// object-method form).
type FactoryShape = ((usize, usize), (usize, usize), bool);

/// What extracting declarator `i` of `declaration` splices out of the
/// runtime. `extracted` holds every extracted factory's declarator span.
///
/// - Every declarator extracted (Bun's one factory per statement): the
///   whole declaration, past one trailing `;`.
/// - Otherwise only the declarator and ONE comma: the comma after it while
///   a kept declarator follows somewhere, else the comma before it. The
///   ranges of one declaration never overlap — those before the last kept
///   declarator end where the next declarator starts, those after it start
///   where the previous one ends — so every edit applies, and the kept
///   declarators keep their own text and edits (a minifier that joins the
///   whole bundle into one `var` — wrangler re-minified by esbuild — puts
///   helpers, app bindings and factories in one statement).
fn declarator_removal(
    code: &str,
    declaration: &oxc_ast::ast::VariableDeclaration<'_>,
    i: usize,
    extracted: &HashSet<(u32, u32)>,
) -> (usize, usize) {
    let decls = &declaration.declarations;
    let is_extracted =
        |d: &oxc_ast::ast::VariableDeclarator<'_>| extracted.contains(&(d.span.start, d.span.end));
    let Some(last_kept) = decls.iter().rposition(|d| !is_extracted(d)) else {
        let d = declaration.span();
        let mut end = d.end as usize;
        if code.as_bytes().get(end) == Some(&b';') {
            end += 1;
        }
        return (d.start as usize, end);
    };
    if i < last_kept {
        (
            decls[i].span.start as usize,
            decls[i + 1].span.start as usize,
        )
    } else {
        (decls[i - 1].span.end as usize, decls[i].span.end as usize)
    }
}

/// A non-unicode `[$\w]` byte.
fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

/// A non-unicode `\w` byte.
fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// `(?:var|let|const)\s+` at `at` → the offset after the whitespace run.
fn keyword_then_space(code: &str, at: usize) -> Option<usize> {
    let rest = &code[at..];
    let after = ["var", "let", "const"]
        .iter()
        .find(|kw| rest.starts_with(**kw))
        .map(|kw| at + kw.len())?;
    let end = skip_js_space(code, after);
    (end > after).then_some(end)
}

/// A greedy run of bytes satisfying `pred` from `at` → its end.
fn run_end(code: &str, at: usize, pred: fn(u8) -> bool) -> usize {
    let bytes = code.as_bytes();
    let mut j = at;
    while j < bytes.len() && pred(bytes[j]) {
        j += 1;
    }
    j
}

/// The regex floor (`extractFactoryBodies`), used only when the AST
/// classifier did not run: every
/// `/(?:var|let|const)\s+([$\w]+)\s*=\s*HELPER\s*\(/g` match, the body
/// being the text between the call's outermost parens (paren depth only —
/// it mishandles parens inside string/regex/template literals, the TS's
/// documented weakness).
pub fn extract_factory_bodies(code: &str, helper: &str) -> Vec<ExtractedModule> {
    let mut modules = Vec::new();
    let mut from = 0;
    while from < code.len() {
        let Some((start, paren)) = next_factory_decl(code, from, helper) else {
            break;
        };
        from = paren + 1; // the regex's lastIndex: just past the `(`
        let Some(paren_end) = find_matching_paren(code, paren) else {
            continue;
        };
        let mut decl_end = paren_end + 1;
        if code.as_bytes().get(decl_end) == Some(&b';') {
            decl_end += 1;
        }
        let name_start = keyword_then_space(code, start).expect("matched above");
        modules.push(ExtractedModule {
            name: code[name_start..run_end(code, name_start, is_ident_byte)].to_string(),
            body_start: paren + 1,
            body_end: paren_end,
            decl_start: start,
            decl_end,
            object_method: false,
        });
    }
    modules
}

/// The leftmost match of the declaration pattern at or after `from` →
/// (match start, offset of the `(`).
fn next_factory_decl(code: &str, from: usize, helper: &str) -> Option<(usize, usize)> {
    for (i, _) in code[from..].char_indices() {
        let at = from + i;
        let Some(name_start) = keyword_then_space(code, at) else {
            continue;
        };
        let name_end = run_end(code, name_start, is_ident_byte);
        if name_end == name_start {
            continue;
        }
        let mut p = skip_js_space(code, name_end);
        if code.as_bytes().get(p) != Some(&b'=') {
            continue;
        }
        p = skip_js_space(code, p + 1);
        if !code[p..].starts_with(helper) {
            continue;
        }
        p = skip_js_space(code, p + helper.len());
        if code.as_bytes().get(p) == Some(&b'(') {
            return Some((at, p));
        }
    }
    None
}

/// `findMatchingParen`: depth-counting scan from the `(` at `open`.
fn find_matching_paren(code: &str, open: usize) -> Option<usize> {
    let mut depth = 0i64;
    for (i, b) in code.as_bytes()[open..].iter().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

/// `rewriteRequireCalls`: `/\bREQ\(/g` → `require(`. `REQ` is a `\w+`
/// capture, so the boundary is the ASCII one before its first character.
pub fn rewrite_require_calls(body: &str, require_var: &str) -> String {
    let needle = format!("{require_var}(");
    let mut out = String::with_capacity(body.len());
    let mut cursor = 0;
    for (i, _) in body.match_indices(&needle) {
        if i < cursor || !is_word_boundary(body, i) {
            continue;
        }
        out.push_str(&body[cursor..i]);
        out.push_str("require(");
        cursor = i + needle.len();
    }
    out.push_str(&body[cursor..]);
    out
}

/// `identifyBunRequire` (`src/shared/bun-helpers.ts`): the require variable
/// traced through the createRequire import —
/// `import{createRequire as Glq}from"node:module";var m6=Glq(import.meta.url);`
/// → "m6". Two non-unicode regexes, first match each:
///
/// 1. `/import\s*\{[^}]*createRequire\s+as\s+(\w+)[^}]*\}\s*from\s*["']node:module["']/`
///    — the brace group is exactly the text up to the FIRST `}` (`[^}]`
///    cannot cross one), and the greedy `[^}]*` prefix makes the LAST
///    `createRequire as X` inside it the capture.
/// 2. `(?:var|let|const)\s+(\w+)\s*=\s*ALIAS\(import\.meta\.url\)`.
pub fn identify_bun_require(source: &str) -> Option<String> {
    let alias = create_require_alias(source)?;
    let call = format!("{alias}(import.meta.url)");
    for (at, _) in source.char_indices() {
        let Some(name_start) = keyword_then_space(source, at) else {
            continue;
        };
        let name_end = run_end(source, name_start, is_word_byte);
        if name_end == name_start {
            continue;
        }
        let mut p = skip_js_space(source, name_end);
        if source.as_bytes().get(p) != Some(&b'=') {
            continue;
        }
        p = skip_js_space(source, p + 1);
        if source[p..].starts_with(&call) {
            return Some(source[name_start..name_end].to_string());
        }
    }
    None
}

/// Regex 1 of `identifyBunRequire` → the createRequire alias.
fn create_require_alias(source: &str) -> Option<String> {
    for (at, _) in source.match_indices("import") {
        let brace = skip_js_space(source, at + "import".len());
        if source.as_bytes().get(brace) != Some(&b'{') {
            continue;
        }
        let Some(close) = source[brace + 1..].find('}').map(|i| brace + 1 + i) else {
            continue;
        };
        let group = &source[brace + 1..close];
        let tail = skip_js_space(source, close + 1);
        let Some(after_from) = source[tail..].starts_with("from").then_some(tail + 4) else {
            continue;
        };
        let quote = skip_js_space(source, after_from);
        let rest = &source[quote..];
        let quoted = [
            "\"node:module\"",
            "\"node:module'",
            "'node:module\"",
            "'node:module'",
        ]
        .iter()
        .any(|q| rest.starts_with(q));
        if !quoted {
            continue;
        }
        // The LAST `createRequire\s+as\s+(\w+)` in the group.
        let alias = group
            .match_indices("createRequire")
            .filter_map(|(i, _)| {
                let after = i + "createRequire".len();
                let as_at = skip_js_space(group, after);
                if as_at == after || !group[as_at..].starts_with("as") {
                    return None;
                }
                let name_at = skip_js_space(group, as_at + 2);
                if name_at == as_at + 2 {
                    return None;
                }
                let name_end = run_end(group, name_at, is_word_byte);
                (name_end > name_at).then(|| group[name_at..name_end].to_string())
            })
            .last();
        if alias.is_some() {
            return alias;
        }
    }
    None
}

// ---------------------------------------------------------------------------
// The stable-identifier plan (`planFactoryRename` +
// `chooseCaptureFreeIdentifier`)
// ---------------------------------------------------------------------------

/// Every read of a factory var: each site's byte span, and the nearest
/// enclosing scope of each site.
type FactoryReferences = (Vec<(usize, usize)>, Vec<oxc_semantic::ScopeId>);

/// The oxc-derived state the identifier plan needs, built once per input.
pub struct IdentifierPlanner {
    /// Symbol per (name, declarator span): the binding the TS resolves via
    /// `declPath.scope.getBinding(record.factoryVar)` + the
    /// `binding.path.node === declPath.node` identity check.
    bindings: HashMap<(String, u32, u32), oxc_semantic::SymbolId>,
    /// Every node that owns a scope → its scope id (for the reference-site
    /// `hasBinding` walk).
    scope_at_node: HashMap<(u32, u32), oxc_semantic::ScopeId>,
    /// `programScope.globals` — the unresolved (global) reference names.
    globals: HashSet<String>,
}

impl IdentifierPlanner {
    pub fn build(ingest: &Ingest<'_>) -> IdentifierPlanner {
        let scoping = ingest.semantic().scoping();
        let nodes = ingest.semantic().nodes();
        let mut bindings = HashMap::new();
        for symbol in scoping.symbol_ids() {
            let decl_node = scoping.symbol_declaration(symbol);
            if let AstKind::VariableDeclarator(decl) = nodes.get_node(decl_node).kind()
                && let oxc_ast::ast::BindingPattern::BindingIdentifier(id) = &decl.id
            {
                bindings.insert(
                    (id.name.to_string(), decl.span().start, decl.span().end),
                    symbol,
                );
            }
        }
        let mut scope_at_node = HashMap::new();
        for sid in 0..scoping.scopes_len() {
            let scope_id = oxc_semantic::ScopeId::new(sid);
            let node_id = scoping.get_node_id(scope_id);
            let span = nodes.get_node(node_id).span();
            scope_at_node.insert((span.start, span.end), scope_id);
        }
        let globals: HashSet<String> = scoping
            .root_unresolved_references()
            .keys()
            .map(|s| s.to_string())
            .collect();
        IdentifierPlanner {
            bindings,
            scope_at_node,
            globals,
        }
    }

    /// Plan one factory's rewrite (`planFactoryRename`): the chosen
    /// identifier and every reference's span, or None when the rewrite is
    /// unsafe — unresolvable/shadowed binding, a WRITE to the factory var
    /// (a partial rewrite would corrupt scope), or no capture-free
    /// identifier. The caller records the identifier as used.
    pub fn plan(
        &self,
        ingest: &Ingest<'_>,
        record: &FactoryRecord,
        used_identifiers: &HashSet<String>,
    ) -> Option<(String, Vec<(usize, usize)>)> {
        let scoping = ingest.semantic().scoping();
        let (spans, reference_scopes) = self.references(ingest, record)?;
        // A content pair keeps the prior's identifier (finding #90): the
        // app code's name for the module does not churn.
        let base = record
            .carried
            .as_ref()
            .and_then(|c| c.runtime_identifier.clone())
            .unwrap_or_else(|| stable_stem(record));
        let identifier = choose_capture_free_identifier(
            &sanitize_identifier(&base),
            &reference_scopes,
            &self.globals,
            scoping,
            used_identifiers,
        )?;
        Some((identifier, spans))
    }

    /// Every READ of the factory var — its span and the nearest enclosing
    /// scope of the site — or None when the binding cannot be rewritten
    /// safely: unresolvable or shadowed, redeclared, or written.
    pub fn references(
        &self,
        ingest: &Ingest<'_>,
        record: &FactoryRecord,
    ) -> Option<FactoryReferences> {
        let scoping = ingest.semantic().scoping();
        let nodes = ingest.semantic().nodes();
        let symbol = *self.bindings.get(&(
            record.factory_var.clone(),
            record.span.start,
            record.span.end,
        ))?;
        // Babel's `binding.constantViolations`: a write, or a redeclaration.
        if !scoping.symbol_redeclarations(symbol).is_empty() {
            return None;
        }
        let mut reference_scopes = Vec::new();
        let mut spans = Vec::new();
        for &reference_id in scoping.get_resolved_reference_ids(symbol) {
            let reference = scoping.get_reference(reference_id);
            if reference.flags().contains(ReferenceFlags::Write) {
                return None;
            }
            let node_id = reference.node_id();
            let span = nodes.get_node(node_id).span();
            spans.push((span.start as usize, span.end as usize));
            // The reference site's nearest enclosing scope — the
            // `ref.scope` of Babel's hasBinding test.
            let mut current = node_id;
            loop {
                let s = nodes.get_node(current).span();
                if let Some(&scope_id) = self.scope_at_node.get(&(s.start, s.end)) {
                    reference_scopes.push(scope_id);
                    break;
                }
                let parent = nodes.parent_id(current);
                if parent == current {
                    break;
                }
                current = parent;
            }
        }
        Some((spans, reference_scopes))
    }
}

/// File names allow `@ . -`; identifiers don't (`sanitizeIdentifier`).
fn sanitize_identifier(file_name: &str) -> String {
    let mut out: String = file_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '$' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

/// The candidate (or a `_2`, `_3`, … variant) no reference site can
/// capture (`chooseCaptureFreeIdentifier`): not already chosen for another
/// factory, not an existing free name in the bundle, and not bound in any
/// scope visible from a reference.
fn choose_capture_free_identifier(
    base: &str,
    reference_scopes: &[oxc_semantic::ScopeId],
    globals: &HashSet<String>,
    scoping: &oxc_semantic::Scoping,
    used_identifiers: &HashSet<String>,
) -> Option<String> {
    (1..=1000usize).find_map(|i| {
        let candidate = if i == 1 {
            base.to_string()
        } else {
            format!("{base}_{i}")
        };
        if used_identifiers.contains(&candidate) || globals.contains(&candidate) {
            return None;
        }
        let captured = reference_scopes.iter().any(|&scope| {
            let mut current = Some(scope);
            while let Some(s) = current {
                if scoping
                    .iter_bindings_in(s)
                    .any(|sym| scoping.symbol_name(sym) == candidate)
                {
                    return true;
                }
                current = scoping.scope_parent_id(s);
            }
            false
        });
        (!captured).then_some(candidate)
    })
}
