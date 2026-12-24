//! A run entered after the naming: everything the split takes from the
//! stages before it, saved to one file by a full run
//! (`split.save_state`) and read back by a later one
//! (`split.from_state`), which then runs the split, the emit, the finish
//! and the tree write alone.
//!
//! It serves changes to placement, emission and the finish. The input and
//! the previous tree are read again; the state holds the rest. What it
//! skips it cannot test: [`NOT_COVERED`]. A state another input, previous
//! tree, setting or version of the skipped code wrote is refused
//! ([`Identity`]).

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use humanify_ag_core::layout_record::InputNames;
use humanify_ag_core::modules::vendor_names::BunModulesManifest;
use humanify_ag_core::output_tree::{OutputTree, TreeFile};
use humanify_ag_core::prior_tree::PriorTree;
use humanify_ag_core::rename::transfer::carry::PriorCarry;
use humanify_ag_core::unpack::bun::UnpackOrigins;

use crate::config::Config;
use crate::kill_switches::Switch;
use crate::layout_stage::FormatMarks;

include!("replayed_sources.rs");

/// What the state file looks like; another shape is refused.
const FORMAT: u32 = 1;

/// One hash of the source this binary runs before the split
/// (`build.rs`).
const SOURCES_BEFORE_SPLIT: &str = env!("HUMANIFY_SOURCES_BEFORE_SPLIT");

/// The line a replayed run prints.
pub const NOT_COVERED: &str = "Replay: the split, emit and finish of a saved run. NOT run, so not \
tested: the linker, the unpack and its vendor paths, library matching, function matching and naming";

/// What a state belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    format: u32,
    /// [`SOURCES_BEFORE_SPLIT`] of the binary that saved it.
    sources: String,
    /// The hash of the input as linked into one text.
    input: String,
    /// The hash of the previous tree; None without one.
    prior: Option<String>,
    /// The settings the skipped stages read.
    settings: Value,
}

fn hash_of<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    format!("{:x}", hash.finalize())
}

fn prior_hash(prior: &PriorTree) -> String {
    let texts = [&prior.code, prior.vendor_naming.as_deref().unwrap_or("")];
    let files = prior.files.iter();
    let files = files.flat_map(|(path, bytes)| [path.as_bytes(), bytes]);
    hash_of(texts.into_iter().map(str::as_bytes).chain(files))
}

/// The settings that reach the stages before the split: all but where files
/// are read and written, how the model is reached and what is reported.
fn settings(config: &Config) -> Value {
    let llm = &config.llm;
    let switches: Vec<&str> = config
        .switches
        .active()
        .iter()
        .filter(|s| !s.acts_after_naming())
        .map(Switch::name)
        .collect();
    json!({
        "library": config.library,
        "naming": config.naming,
        "unpack": config.unpack,
        "reconcilePriorDiff": config.matching.reconcile_prior_diff,
        "model": {
            "model": llm.model,
            "maxTokens": llm.max_tokens,
            "contextTokens": llm.context_tokens,
            "reasoningEffort": llm.reasoning_effort,
        },
        "switches": switches,
    })
}

impl Identity {
    /// This run's: `linked` is the input as one text.
    pub fn of(config: &Config, linked: &str, prior: Option<&PriorTree>) -> Identity {
        Identity {
            format: FORMAT,
            sources: SOURCES_BEFORE_SPLIT.to_string(),
            input: hash_of([linked.as_bytes()]),
            prior: prior.map(prior_hash),
            settings: settings(config),
        }
    }

    /// Why a state of `saved` is not this run's, one reason per line.
    fn differences(&self, saved: &Identity) -> Vec<String> {
        let mut out = Vec::new();
        let mut note = |differs: bool, why: &str| {
            if differs {
                out.push(why.to_string());
            }
        };
        note(
            self.sources != saved.sources,
            "it was saved by a binary whose code before the split is not this one's",
        );
        note(self.input != saved.input, "it was saved from another input");
        note(
            self.prior != saved.prior,
            "it was saved with another previous tree",
        );
        if let (Some(ours), Some(theirs)) = (self.settings.as_object(), saved.settings.as_object())
        {
            for (key, value) in ours {
                note(
                    theirs.get(key) != Some(value),
                    &format!("it was saved with other settings: {key}"),
                );
            }
        }
        out
    }
}

/// Why no state was saved or read.
#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    #[error("cannot write the state {}: {source}", .path.display())]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("cannot read the state {}: {source}", .path.display())]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{} is not a saved state this binary reads: {why}", .path.display())]
    NotAState { path: PathBuf, why: String },
    #[error("the state {} is not this run's — save it again:\n  {}", .path.display(), .why.join("\n  "))]
    Stale { path: PathBuf, why: Vec<String> },
    #[error("no state saved: {0}")]
    Unsavable(String),
}

/// What the split takes from the stages before it, less what a replayed
/// run reads again (the input, the previous tree, the toolchain).
#[derive(Clone, Serialize, Deserialize)]
pub struct NamedRun<'a> {
    /// The named text.
    pub code: Cow<'a, str>,
    pub carry: Option<Cow<'a, PriorCarry>>,
    /// The formatted text the naming ran on.
    pub fresh: Cow<'a, str>,
    /// The file the naming ran on.
    pub source: Cow<'a, Path>,
    pub marks: Cow<'a, FormatMarks>,
    pub origins: Option<Cow<'a, UnpackOrigins>>,
    pub input_names: Option<Cow<'a, InputNames>>,
    pub vendor_record: Option<Cow<'a, BunModulesManifest>>,
    pub library: Cow<'a, [(usize, String)]>,
    pub library_statements: Cow<'a, [(usize, String)]>,
    pub module_of: Cow<'a, [usize]>,
    pub app_modules: Cow<'a, [String]>,
    pub prompt_window: usize,
}

/// The state file.
#[derive(Serialize, Deserialize)]
struct State<'a> {
    identity: Cow<'a, Identity>,
    run: NamedRun<'a>,
    /// The tree before the split, by path from its root: its files, and
    /// the paths the run removed.
    files: Vec<(String, Cow<'a, str>)>,
    removed: Vec<String>,
}

/// Save `run` and the tree as the split is about to find them.
pub fn save(
    path: &Path,
    identity: &Identity,
    run: NamedRun<'_>,
    tree: &OutputTree,
) -> Result<(), ReplayError> {
    let unsavable = |p: &Path, why| ReplayError::Unsavable(format!("{} {why}", p.display()));
    let name = |p: &Path| -> Result<String, ReplayError> {
        let rel = p.strip_prefix(tree.root()).ok().and_then(Path::to_str);
        rel.map(str::to_string)
            .ok_or_else(|| unsavable(p, "is not a path in the tree"))
    };
    let mut files = Vec::new();
    for (at, file) in tree.files() {
        let text = match file {
            TreeFile::Bytes(bytes) => std::str::from_utf8(bytes).ok(),
            TreeFile::CopyOf(_) => None,
        };
        let text = text.ok_or_else(|| unsavable(at, "is not text"))?;
        files.push((name(at)?, Cow::Borrowed(text)));
    }
    let state = State {
        identity: Cow::Borrowed(identity),
        files,
        removed: tree.removed().map(name).collect::<Result<_, _>>()?,
        run: NamedRun {
            source: PathBuf::from(name(&run.source)?).into(),
            ..run
        },
    };
    let write = |source| ReplayError::Write {
        path: path.to_path_buf(),
        source,
    };
    let bytes = serde_json::to_vec(&state).map_err(|e| write(e.into()))?;
    std::fs::write(path, bytes).map_err(write)
}

/// Read the state at `path` into `tree`, which is empty; refused unless
/// it is this run's.
pub fn load(
    path: &Path,
    identity: &Identity,
    tree: &mut OutputTree,
) -> Result<NamedRun<'static>, ReplayError> {
    let bytes = std::fs::read(path).map_err(|source| ReplayError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let not_a_state = |why: String| ReplayError::NotAState {
        path: path.to_path_buf(),
        why,
    };
    // Whose it is comes first: another version's state may not read as this
    // one's.
    #[derive(Deserialize)]
    struct Whose {
        identity: Identity,
    }
    let whose: Whose = serde_json::from_slice(&bytes).map_err(|e| not_a_state(e.to_string()))?;
    if whose.identity.format != FORMAT {
        let format = whose.identity.format;
        return Err(not_a_state(format!("format {format}, not {FORMAT}")));
    }
    let why = identity.differences(&whose.identity);
    if !why.is_empty() {
        let path = path.to_path_buf();
        return Err(ReplayError::Stale { path, why });
    }
    let state: State<'static> =
        serde_json::from_slice(&bytes).map_err(|e| not_a_state(e.to_string()))?;
    for rel in &state.removed {
        let at = tree.root().join(rel);
        tree.remove(&at);
    }
    for (rel, text) in state.files {
        tree.put_rel(&rel, text.into_owned());
    }
    let source = tree.root().join(&state.run.source);
    Ok(NamedRun {
        source: source.into(),
        ..state.run
    })
}

#[cfg(test)]
mod replay_test;
