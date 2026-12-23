//! Stage 2's input side: a Bun code-split layout, linked back
//! into the ONE program every later stage reads.
//!
//! From Claude Code 2.1.242 (Bun 1.4), a compiled app ships as code-split
//! ESM: the entry is a small loader and the code lives in sibling chunks
//! that import each other by absolute bunfs specifiers —
//! `import{a as b}from"/$bunfs/root/chunk-<hash>.js"`, side-effect
//! imports, `import("/$bunfs/root/…")` and (from 2.1.250)
//! `import.meta.require("/$bunfs/root/…")`. The pipeline takes one file,
//! so it read only the loader and refused the prior ("only 1908 of 91971
//! prior functions have a matching structural hash").
//!
//! This is the `bun-chunks` layout of the input-layout registry
//! (`unpack::input`, whose `read_input` is the one reader of a run's input
//! file), chosen when [`is_chunked_entry`] holds; any other file takes the
//! `single-file` fallback and is returned byte-for-byte (every bundle
//! before 2.1.242, every e2e fixture that is not code-split). This layout is linked into the
//! shape of the single-file Bun bundle that came before it, so detection,
//! the unpack adapter (bun) and everything after run unchanged:
//!
//! - the chunks reached from the entry (static imports, `import()`,
//!   `import.meta.require`, followed from the entry, never by listing the
//!   directory — chunk names are content hashes and the directory holds
//!   other files) are written into one `@bun-cjs` wrapper;
//! - every import of a chunk becomes a direct reference to the exporting
//!   chunk's binding (re-export chains followed); top-level names that
//!   would collide are renamed apart ([`names`]);
//! - module evaluation order is ESM's, exactly ([`graph::placement`]):
//!   the entry's static closure runs at the top level in ESM
//!   order; a chunk reached only lazily runs every statement in an init
//!   built with Bun's `__esm` shape, which runs once, first the inits of
//!   the lazy chunks it imports, then its external loads, then its body.
//!   Its top-level names are declared at the top level (`var x;`) and
//!   assigned in the init. A chunk is whole source modules in a row; when
//!   it holds more than one, each that runs code in the init gets its
//!   own init, written just after its own top-level code; each runs the
//!   one before it, the first runs the chunk's imports, and the last is
//!   the chunk's init ([`modules`]), so
//!   later stages see source modules, not chunks. Only what is order-free stays outside: function
//!   declarations, values and classes that run no code and read no
//!   binding (`inert`), Bun's thunk-factory helpers (`__commonJS`, `__esm`)
//!   and the factory calls that use them (so Bun's `__commonJS` modules
//!   stay where its single-file bundles have them and the bun adapter
//!   finds them);
//! - `import(chunk)` becomes `Promise.resolve().then(() => (init(), ns))`
//!   — exactly what Bun writes for an `import()` within one file — and
//!   `import.meta.require(chunk)` becomes `(init(), ns)`, where `ns` is
//!   the chunk's namespace object in Bun's form (`var ns={};__export(ns,
//!   {name:()=>binding})`); other `import.meta` properties become their
//!   CommonJS bindings, and imports of Node built-ins take Bun's CommonJS
//!   shape (`ns=require(m)` read as `ns.name`; a default import as
//!   `.default` of `__toESM(require(m))`) — the shapes the prior release
//!   was matched in;
//! - the chunks are written in one depth-first walk from the entry
//!   ([`graph::Order`]), which keeps the eager chunks' ESM order and puts
//!   a lazily loaded chunk beside the chunk that loads it.
//!
//! What it refuses (an error, never a silent partial read): a bunfs
//! import whose file is missing, top-level await, `export *`, a bare or
//! unknown `import.meta`, an import of a name the chunk does not export,
//! a lazily loaded chunk's top-level `var` declared in a nested block.

mod analyse;
mod embedded;
mod emit;
mod error;
mod graph;
mod modules;
mod names;

pub use embedded::{EMBEDDED_DIR, EmbeddedFile};
pub use error::{DecodeError, LinkError};
pub use names::declared_name;

use std::path::Path;

use analyse::{Chunk, Imported, Loader, Spec};

use crate::output_tree::FolderReader;

/// Bun's virtual filesystem root, as a compiled app's chunks name each
/// other.
const ROOT: &str = "/$bunfs/root/";

/// The file the decompiler writes beside the files it extracts, naming
/// the Bun build that compiled the app.
pub const BUILD_RECORD: &str = "bun-build.json";

/// The Bun build that compiled the app, read from [`BUILD_RECORD`].
/// Recorded only; the linker reads the input's shape from the input: two
/// builds of one Bun version have emitted different shapes, and one build
/// has emitted two.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct BunBuild {
    pub version: String,
    pub revision: String,
}

#[derive(serde::Deserialize)]
struct BuildRecord {
    bun: Option<BunBuild>,
}

/// The build record beside the entry: `None` when there is none or it
/// names no build.
fn bun_build(dir: &Path, disk: &dyn FolderReader) -> Result<Option<BunBuild>, LinkError> {
    let path = dir.join(BUILD_RECORD);
    if !disk.has_file(&path) {
        return Ok(None);
    }
    let bytes = disk.read(&path).map_err(crate::error::FileError::at(
        crate::error::FileOp::CannotRead,
        &path,
    ))?;
    serde_json::from_slice::<BuildRecord>(&bytes)
        .map(|r| r.bun)
        .map_err(|e| LinkError::BuildRecord {
            path,
            why: e.to_string(),
        })
}

/// What the linker did — the stats file's `inputLink` block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkReport {
    /// Files linked (the entry included).
    pub chunks_linked: usize,
    /// `.js` files beside the entry that no import reaches (not linked).
    pub js_files_unreached: usize,
    /// Chunks in the entry's static closure (run at load).
    pub eager: usize,
    /// Chunks reached only through a lazy load.
    pub lazy: usize,
    /// Lazy chunks given an init.
    pub inits: usize,
    /// ES modules Bun wrapped in their own `__esm` init.
    pub bun_esm_wrappers: usize,
    /// CommonJS modules Bun wrapped with `__commonJS`.
    pub bun_cjs_wrappers: usize,
    /// Inits of the source modules of lazy chunks cut into several
    /// (`modules`).
    pub module_inits: usize,
    /// Module cuts made because the prior release kept two modules apart.
    pub carried_cuts: usize,
    /// `import(chunk)` sites.
    pub dynamic_imports: usize,
    /// `import.meta.require(chunk)` sites.
    pub sync_requires: usize,
    /// Top-level bindings renamed apart.
    pub renamed: usize,
    /// Reads of an embedded TEXT file, written as the text.
    pub embedded_text: usize,
    /// Path strings naming an embedded file, rewritten to the tree's copy.
    pub embedded_paths: usize,
    /// Path strings naming a Bun-built module nothing links (left as is).
    pub bun_module_paths: usize,
    /// The embedded files the linked program reads by path: the output
    /// tree must carry each under [`EMBEDDED_DIR`] (sorted, one each).
    pub embedded: Vec<EmbeddedFile>,
    /// The Bun build named beside the entry ([`BUILD_RECORD`]).
    pub bun_build: Option<BunBuild>,
}

impl LinkReport {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "layout": super::input::InputLayout::BunChunks.name(),
            "chunksLinked": self.chunks_linked,
            "jsFilesUnreached": self.js_files_unreached,
            "eager": self.eager,
            "lazy": self.lazy,
            "inits": self.inits,
            "moduleInits": self.module_inits,
            "carriedCuts": self.carried_cuts,
            "bunEsmWrappers": self.bun_esm_wrappers,
            "bunCjsWrappers": self.bun_cjs_wrappers,
            "dynamicImports": self.dynamic_imports,
            "syncRequires": self.sync_requires,
            "renamed": self.renamed,
            "embeddedText": self.embedded_text,
            "embeddedPaths": self.embedded_paths,
            "embeddedFiles": self.embedded.len(),
            "bunModulePaths": self.bun_module_paths,
            "bunBuild": self.bun_build,
        })
    }
}

/// A run of the linked text copied unedited from a chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkRun {
    pub out: u32,
    pub chunk: u32,
    pub src: u32,
    pub len: u32,
    /// The linker's text for the chunk bytes at `src`, not a copy.
    pub edited: bool,
}

/// The linked text written for one chunk, the linker's own text included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkSpan {
    pub out: u32,
    pub end: u32,
    pub chunk: u32,
}

/// A piece of text the linker writes for a chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LinkerText {
    /// The chunk's init: its opening and its close.
    Init,
    /// `var ns={};`
    Namespace,
    /// The call that fills the namespace object.
    Exports,
    /// The declaration of the chunk's external bindings.
    ExternalNames,
    /// The chunk's `nth` external load.
    Load { nth: u32 },
    /// The call of chunk `target`'s init.
    Call { target: u32 },
    /// The hoisted declaration of the statement at chunk byte `src`.
    Decl { src: u32 },
    /// The chunk's `nth` module init (`modules`): its opening and its
    /// close.
    ModuleInit { nth: u32 },
    /// The call of the chunk's `nth` module init, by the next one.
    ModuleCall { nth: u32 },
}

/// Linked text the linker wrote for a chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkMark {
    pub out: u32,
    pub len: u32,
    pub chunk: u32,
    pub text: LinkerText,
}

/// Which chunk bytes each part of the linked text came from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkMap {
    /// Chunk file names, entry first; `LinkRun::chunk` indexes this.
    pub files: Vec<String>,
    /// Sorted by `out`.
    pub runs: Vec<LinkRun>,
    /// Sorted by `out`.
    pub spans: Vec<ChunkSpan>,
    /// Sorted by `out`.
    pub marks: Vec<LinkMark>,
    /// The modules the chunks were cut into.
    pub modules: InputModules,
    /// Where each written module starts, sorted: every chunk, and every
    /// later module of a chunk that is written module by module.
    pub module_starts: Vec<u32>,
}

/// Where a run records the modules it cut its input into, for the next
/// release's run to read as its prior's.
pub const INPUT_MODULES_PATH: &str = ".humanify/input-modules.json";

/// The modules a run cut its input into: per module, the keys of its own
/// code (names, bunfs paths and comments masked), in order.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InputModules {
    pub modules: Vec<Vec<String>>,
}

impl LinkMap {
    /// The chunk and the piece of linker text a linked offset is in, and
    /// the offset within that piece.
    pub fn linker_text_at(&self, at: u32) -> Option<(u32, LinkerText, u32)> {
        let i = self.marks.partition_point(|m| m.out <= at);
        let m = self.marks[i.checked_sub(1)?];
        (at < m.out + m.len).then_some((m.chunk, m.text, at - m.out))
    }

    /// The chunk a linked offset belongs to, and its offset in that chunk
    /// when the byte was copied from it (`None`: the linker wrote it).
    pub fn source_of(&self, at: u32) -> Option<(u32, Option<u32>)> {
        let i = self.runs.partition_point(|r| r.out <= at);
        if let Some(r) = i.checked_sub(1).map(|i| self.runs[i])
            && at < r.out + r.len
        {
            let within = if r.edited { 0 } else { at - r.out };
            return Some((r.chunk, Some(r.src + within)));
        }
        let i = self.spans.partition_point(|s| s.out <= at);
        let span = self.spans[i.checked_sub(1)?];
        (at < span.end).then_some((span.chunk, None))
    }

    /// The chunk and chunk offset of the first byte in `start..end` that
    /// was copied from a chunk; `None` when the linker wrote every byte.
    pub fn first_source_in(&self, start: u32, end: u32) -> Option<(u32, u32)> {
        let first = self.runs.partition_point(|r| r.out + r.len <= start);
        let run = self.runs.get(first).filter(|r| r.out < end)?;
        let within = if run.edited {
            0
        } else {
            start.saturating_sub(run.out)
        };
        Some((run.chunk, run.src + within))
    }
}

/// Is this file a Bun code-split entry: an ESM file under Bun's pragma
/// (`// @bun`, not the CommonJS `@bun-cjs`) that imports at least one
/// `/$bunfs/root/` sibling present beside it? The pragma and specifier
/// checks are text scans, so a single-file bundle is never parsed here.
pub fn is_chunked_entry(path: &Path, text: &str, disk: &dyn FolderReader) -> bool {
    let first = text.lines().next().unwrap_or("");
    if !first.starts_with("// @bun") || first.contains("@bun-cjs") || !text.contains(ROOT) {
        return false;
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    sibling_specifiers(text)
        .iter()
        .any(|rest| rest.ends_with(".js") && disk.has_file(&dir.join(rest)))
}

/// Every `"/$bunfs/root/<rest>"` string in the text, as `<rest>`.
fn sibling_specifiers(text: &str) -> Vec<&str> {
    let needle = format!("\"{ROOT}");
    text.match_indices(&needle)
        .filter_map(|(i, _)| {
            let rest = &text[i + needle.len()..];
            rest.find('"').map(|end| &rest[..end])
        })
        .collect()
}

/// Link the layout whose entry is `entry` (see the module doc), its
/// files read through `disk`.
pub fn link(
    entry: &Path,
    disk: &dyn FolderReader,
    prior: Option<&InputModules>,
) -> Result<(String, LinkReport, LinkMap), LinkError> {
    let mut loader = Loader::new(entry, disk);
    let bun_build = bun_build(&loader.dir, disk)?;
    let mut chunks: Vec<Chunk> = Vec::new();
    while let Some(path) = loader.queue.get(chunks.len()).cloned() {
        chunks.push(analyse::analyse(&path, &mut loader)?);
    }
    let order = graph::order(&chunks);
    let placement = graph::placement(&chunks, &order)?;
    let needs_init = graph::needs_init(&chunks, &order, &placement.moved);
    let init_calls = graph::init_calls(&chunks, &order, &needs_init);
    let needs_ns = namespaces_needed(&chunks);
    let cuts = modules::cut_all(&chunks, &modules::Carry::new(&chunks, prior));
    let carried_cuts = cuts.iter().map(|m| m.carried).sum();
    let input_modules = modules::record(&chunks, &cuts);
    let split = modules::splits(cuts, &needs_init, &placement.moved);
    let names = names::assign(&chunks, &order, &needs_init, &needs_ns, &split)?;
    let embedded = embedded::resolve(&chunks, &loader.dir, disk)?;
    let emit::Linked {
        text,
        runs,
        spans,
        marks,
        module_starts,
    } = emit::program(&emit::Plan {
        chunks: &chunks,
        order: &order,
        placement: &placement,
        names: &names,
        init_calls: &init_calls,
        split: &split,
        embedded: &embedded.edits,
    })?;
    let report = LinkReport {
        chunks_linked: chunks.len(),
        js_files_unreached: unreached_js(&loader),
        eager: order.eager.iter().filter(|e| **e).count(),
        lazy: order.eager.iter().filter(|e| !**e).count(),
        inits: names.init.len(),
        module_inits: names.module_init.len(),
        carried_cuts,
        bun_esm_wrappers: modules::wrapper_count(&chunks, analyse::ModuleHelper::Esm),
        bun_cjs_wrappers: modules::wrapper_count(&chunks, analyse::ModuleHelper::CommonJs),
        dynamic_imports: chunks
            .iter()
            .flat_map(|c| &c.lazy)
            .filter(|e| !e.sync)
            .count(),
        sync_requires: chunks
            .iter()
            .flat_map(|c| &c.lazy)
            .filter(|e| e.sync)
            .count(),
        renamed: names.renamed,
        embedded_text: embedded.text,
        embedded_paths: embedded.paths,
        bun_module_paths: embedded.bun_module_paths,
        embedded: embedded.files,
        bun_build,
    };
    let files = chunks
        .iter()
        .map(|c| match c.path.strip_prefix(&loader.dir) {
            Ok(rel) => Ok(rel.to_string_lossy().into_owned()),
            Err(_) => Err(LinkError::Refused {
                path: c.path.clone(),
                what: "a linked file outside the input folder",
            }),
        })
        .collect::<Result<_, _>>()?;
    Ok((
        text,
        report,
        LinkMap {
            files,
            runs,
            spans,
            marks,
            modules: input_modules,
            module_starts,
        },
    ))
}

/// Chunks something loads lazily or imports as a namespace.
fn namespaces_needed(chunks: &[Chunk]) -> Vec<bool> {
    let mut out = vec![false; chunks.len()];
    for c in chunks {
        c.lazy.iter().for_each(|e| out[e.target] = true);
        for d in &c.imports {
            if let Spec::Chunk(t) = d.spec
                && d.specifiers
                    .iter()
                    .any(|(imp, _)| matches!(imp, Imported::Namespace))
            {
                out[t] = true;
            }
        }
    }
    out
}

// default: legacy, untriaged: a Result error becomes a value here
#[allow(clippy::disallowed_methods)]
fn unreached_js(loader: &Loader) -> usize {
    loader
        .disk
        .list(&loader.dir)
        .map(|entries| {
            entries
                .iter()
                .map(|e| loader.dir.join(&e.name))
                .filter(|p| p.extension().is_some_and(|x| x == "js") && loader.disk.has_file(p))
                .filter(|p| !loader.index.contains_key(p))
                .count()
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod chunk_link_test;
#[cfg(test)]
mod embedded_test;
