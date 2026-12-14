//! `humanify-ag discover` — library discovery
//! (docs/design/library-discovery.md) run on its own, as the instrument of
//! the library-matching score:
//! detect → resolve the toolchain → the selected unpack adapter (no vendor
//! namer, no prior: the run's own extraction, into a scratch dir) with
//! discovery on → the `libraryDiscovery` report, every claimed, vetoed and
//! queued unit listed.
//!
//! The SAME code path a pipeline run with `--diagnostics --library-index`
//! takes (the adapter calls discovery on the RAW bundle before any name is
//! chosen), stopped before naming: NO LLM path executes, and the verb never
//! constructs a provider. Two things only the verb can ask for:
//!
//! - the lookup's and discovery's tunables from a `--config` file's
//!   `[library]` keys (the structural rule is `[library.lookup] agreement
//!   = false`) — the
//!   lab's knobs, read by the same owner as the pipeline's;
//! - `--unit-prints`: every unit with the fingerprints the lookup read
//!   (`unitRows`), so a scorer can say WHY a library unit was missed
//!   without re-implementing the unit model;
//! - `--call-context`: the call-context census (`callContext`):
//!   per unit the index holds, how its own callees sit in what the index
//!   records for each family holding it. An instrument; decides nothing.
//!
//! An index that cannot be read FAILS the verb (the pipeline, report-only,
//! carries on without it): a score taken without its index would read as a
//! real zero.

use std::path::Path;

use humanify_ag_core::libindex::lookup::LibraryIndex;
use serde_json::{Value, json};

use crate::config::{ConfigFile, Library, library_from_file};

use crate::pipeline_config::enum_name;

/// The output's schema; bump on a breaking shape change.
pub const DISCOVER_SCHEMA: &str = "humanify-discover/1";

/// Why the verb failed: the core stage's own error, or the verb's file and
/// argument checks.
#[derive(Debug, thiserror::Error)]
pub enum VerbError {
    #[error("{0}")]
    Input(humanify_ag_core::unpack::input::InputError),
    #[error("unknown {what} \"{name}\" (valid: {valid})")]
    Override {
        what: String,
        name: String,
        valid: String,
    },
    #[error("mkdir {0}: {1}")]
    Mkdir(String, std::io::Error),
    #[error("write {0}: {1}")]
    Write(String, std::io::Error),
    #[error(transparent)]
    Unpack(#[from] humanify_ag_core::unpack::UnpackError),
    #[error(transparent)]
    Tree(#[from] crate::output_tree::WriteError),
    #[error("library index {dir}: {why}")]
    Index {
        dir: String,
        why: Box<humanify_ag_core::libindex::lookup::LoadError>,
    },
    #[error(transparent)]
    Scratch(#[from] humanify_ag_io::scratch::ScratchError),
    /// Every refused `[library]` key of the `--config` file, one a line.
    #[error("{}", .0.join("\n"))]
    Settings(Vec<String>),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
}

/// A `--bundler` override: the enum's serialized name, with the valid set
/// listed on a bad name (the verb fails louder than the pipeline, which
/// silently drops an unknown override).
fn parse_override<T>(value: Option<&str>, valid: &[T], what: &str) -> Result<Option<T>, VerbError>
where
    T: serde::de::DeserializeOwned + serde::Serialize + Copy,
{
    let Some(name) = value else {
        return Ok(None);
    };
    if !valid.iter().any(|v| enum_name(*v) == name) {
        let names: Vec<String> = valid.iter().map(|v| enum_name(*v)).collect();
        return Err(VerbError::Override {
            what: what.to_string(),
            name: name.to_string(),
            valid: names.join(", "),
        });
    }
    Ok(serde_json::from_value(json!(name)).ok())
}

/// The verb's inputs.
pub struct DiscoverArgs<'a> {
    pub input: &'a str,
    /// The index directory (None: discovery's own evidence seeds only).
    pub library_index: Option<&'a str>,
    /// The `[library]` settings (the lookup rules, discovery's tunables).
    pub library: &'a Library,
    /// `--bundler`: the pipeline's override (the detector's verdict is
    /// recorded either way, under `detected`).
    pub bundler: Option<&'a str>,
    pub unit_prints: bool,
    /// `--call-context`: the call-context census (`callContext`).
    pub call_context: bool,
    /// `--bundle-order`: every extracted module in bundle order with the
    /// names-mode placement answer (`indexPath`) or the leave reason
    /// (`indexLeave`) — the placement instrument. The verb runs the
    /// adapter either way; this only says whether the rows reach the doc.
    pub bundle_order: bool,
    /// Where the adapter unpacks (default: a scratch dir, removed after).
    pub work_dir: Option<&'a str>,
}

/// The verb's `[library]` settings: the `--config` file's, else the
/// compiled-in defaults. Any refused key fails the verb.
pub fn library_settings(config: Option<&str>) -> Result<Library, VerbError> {
    let file = config
        .map(ConfigFile::read)
        .transpose()
        .map_err(VerbError::Settings)?;
    library_from_file(file.as_ref()).map_err(VerbError::Settings)
}

/// The rule's name in the output (`agreement` | `structural`).
fn rule_name(library: &Library) -> &'static str {
    if library.lookup.agreement {
        "agreement"
    } else {
        "structural"
    }
}

/// Run the verb on `code`; the output document (`libraryDiscovery` null and
/// `noDiscovery` saying why when the adapter ran none).
pub fn discover(
    code: &str,
    link: Option<&humanify_ag_core::unpack::chunk_link::LinkMap>,
    args: &DiscoverArgs<'_>,
) -> Result<Value, VerbError> {
    use humanify_ag_model::detection::{BundlerType, SELECTABLE_BUNDLERS};
    let detection = humanify_ag_core::detect::detect_bundle(code);
    let toolchain = humanify_ag_core::toolchain::resolve_toolchain(
        &detection,
        parse_override::<BundlerType>(args.bundler, &SELECTABLE_BUNDLERS, "bundler")?,
        None,
    );
    let recipe = humanify_ag_core::libindex::recipe::detect_recipe(
        code,
        toolchain.bundler,
        toolchain.minifier,
    );
    // An instrument fails on a missing slice too: a score taken without
    // its index would read as a real zero.
    let index = match args.library_index {
        Some(dir) => Some(
            LibraryIndex::load(
                crate::index_files::IndexDir::boxed(Path::new(dir)),
                &recipe,
                humanify_ag_core::libindex::recipe::TerserSlices::Off,
            )
            .map_err(|why| VerbError::Index {
                dir: dir.to_string(),
                why: Box::new(why),
            })?,
        ),
        None => None,
    };
    let (work_dir, owned) = match args.work_dir {
        Some(dir) => (dir.to_string(), false),
        None => (
            humanify_ag_io::scratch::temp_dir("humanify-discover")?
                .display()
                .to_string(),
            true,
        ),
    };
    std::fs::create_dir_all(&work_dir).map_err(|e| VerbError::Mkdir(work_dir.clone(), e))?;
    let adapter = toolchain.unpack.piece;
    let origin = link.map(|map| move |start: u32, end: u32| map.first_source_in(start, end));
    let run = humanify_ag_core::unpack::AdapterRun {
        library_discovery: Some(humanify_ag_core::libdetect::discovery::DiscoveryRequest {
            list_units: true,
            unit_prints: args.unit_prints,
            call_context: args.call_context,
            input_origin: origin
                .as_ref()
                .map(|f| f as humanify_ag_core::libdetect::runs::InputOrigin<'_>),
            ..args.library.discovery_request(index.as_ref())
        }),
        ..humanify_ag_core::unpack::AdapterRun::new(
            toolchain.interop.piece,
            toolchain.module_wrappers.piece,
            toolchain.module_identity.piece,
        )
    };
    // A vendor-record adapter runs discovery inside its flow; the others
    // (webcrack for webpack, passthrough for rollup or an unknown bundler)
    // run it on the raw bundle before they unpack — the same call, made
    // here without unpacking (the verb needs no file of theirs, and
    // webcrack's subprocess has nothing to add to discovery).
    let mut bundle_order: Vec<humanify_ag_core::unpack::bun::BundleOrderRow> = Vec::new();
    let report = if adapter.vendor_record_stamp().is_some() {
        let mut tree = crate::output_tree::tree_for(Path::new(&work_dir));
        let outcome = humanify_ag_core::unpack::run_adapter(
            adapter,
            toolchain.layout.piece,
            code,
            &mut tree,
            run,
        );
        // The work folder holds the unpacked tree, as the verb always left it.
        crate::output_tree::write_tree(&tree)?;
        outcome.map(|o| {
            bundle_order = match &o {
                humanify_ag_core::unpack::AdapterOutcome::VendorRecord(vendor) => {
                    vendor.bundle_order.clone()
                }
                humanify_ag_core::unpack::AdapterOutcome::Files { .. } => Vec::new(),
            };
            o.library_discovery().cloned()
        })
    } else {
        Ok(humanify_ag_core::unpack::discover_without_vendor_record(
            code,
            toolchain.layout.piece,
            &run,
        ))
    };
    if owned {
        let _ = std::fs::remove_dir_all(&work_dir);
    }
    // A bundle that does not parse runs no discovery — nor does the
    // pipeline on it: said, not failed, so a score can count it as
    // "discovery never ran".
    let report = report?;
    let no_discovery = report.is_none().then(|| {
        format!(
            "the {} adapter ran no library discovery (the input does not parse)",
            adapter.name()
        )
    });
    Ok(json!({
        "schema": DISCOVER_SCHEMA,
        "detected": {
            "bundler": enum_name(detection.bundler.kind),
            "minifier": enum_name(detection.minifier.kind),
        },
        "bundlerOverride": args.bundler,
        "toolchain": {
            "bundler": enum_name(toolchain.bundler),
            "minifier": enum_name(toolchain.minifier),
            "adapter": adapter.name(),
            "slice": index.as_ref().map(|ix| ix.slice.as_str()),
        },
        "recipe": {
            "detected": recipe.describe(),
            "targetReason": recipe.target_reason,
            "slice": index.as_ref().map(|ix| ix.slice.as_str()),
            "sliceReason": index.as_ref().map(|ix| ix.slice_reason()),
        },
        "noDiscovery": no_discovery,
        "rule": rule_name(args.library),
        "libraryDiscovery": report,
        "bundleOrder": if args.bundle_order {
            bundle_order.clone()
        } else {
            Vec::new()
        },
    }))
}

/// The verb: read the input, run, write `out` (or stdout).
pub fn run_discover(args: &DiscoverArgs<'_>, out: Option<&str>) -> Result<(), VerbError> {
    let bundle = humanify_ag_core::unpack::input::read_input(
        std::path::Path::new(args.input),
        &crate::output_tree::Disk,
    )
    .map_err(VerbError::Input)?;
    let doc = discover(&bundle.text, bundle.link_map.as_ref(), args)?;
    let text = serde_json::to_string(&doc)? + "\n";
    match out {
        Some(path) => std::fs::write(path, text).map_err(|e| VerbError::Write(path.into(), e)),
        None => {
            print!("{text}");
            Ok(())
        }
    }
}
