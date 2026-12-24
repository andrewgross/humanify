//! `replay save | run | prove`: the short loop for a change to placement,
//! emission or the finish. `save` runs the whole pipeline once against the
//! stub and keeps the state after the naming; `run` starts a (rebuilt)
//! binary at the split from it, checks the layout and labels the diff;
//! `prove` holds such a replay to the same binary's full run, byte for
//! byte.
//!
//! The binary refuses a state its own code before the split did not write
//! (`humanify_ag_cli::replay`), so a stale state is never a silent wrong
//! answer. A change to the linker, vendor paths, matching or naming needs
//! `run stub`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::leg::LabelBin;
use super::stub::{Settings, State};
use super::tree_diff::{differing_files, differing_sidecars};
use super::{Ctx, now_iso, write};
use crate::difflabel::{Scope, run_scope};

const STATE: &str = "state.json";
const RECORD: &str = "record.json";

/// The previous release a saved run was made with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Previous {
    /// Its named text (`<tree>/.humanify/humanified.js`).
    pub named: PathBuf,
    /// Its input bundle.
    pub bundle: PathBuf,
}

impl Previous {
    /// The tree the named text stands in.
    fn tree(&self) -> Result<&Path, String> {
        let tree = self.named.parent().and_then(Path::parent);
        tree.filter(|t| t.join(".humanify/layout.json").is_file())
            .ok_or_else(|| {
                format!(
                    "{} stands in no tree with a layout record",
                    self.named.display()
                )
            })
    }
}

/// What `save` ran, so that every replay runs the same.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub bundle: PathBuf,
    pub previous: Option<Previous>,
    pub names_index: Option<String>,
    pub own_packages: Vec<String>,
    pub binary_sha256: String,
    /// Empty when the binary stands in no checkout's `target/`.
    pub binary_commit: String,
    pub binary_dirty: bool,
    pub saved_at: String,
}

impl Saved {
    pub fn of(
        (bundle, previous): (PathBuf, Option<Previous>),
        naming: &super::score::Naming,
        bin: &LabelBin,
    ) -> Saved {
        Saved {
            bundle,
            previous,
            names_index: naming.index.clone(),
            own_packages: naming.own_packages.clone(),
            binary_sha256: bin.sha256.clone(),
            binary_commit: bin.commit.clone(),
            binary_dirty: bin.dirty,
            saved_at: now_iso(),
        }
    }

    fn read(dir: &Path) -> Result<Saved, String> {
        let at = dir.join(RECORD);
        let bytes = std::fs::read(&at).map_err(|e| {
            format!(
                "{}: {e} — `replay save` writes it once its run has ended well",
                at.display()
            )
        })?;
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", at.display()))
    }

    fn whose(&self) -> String {
        let short = |s: &str| s.chars().take(12).collect::<String>();
        let commit = match self.binary_commit.as_str() {
            "" => "of an unknown commit".to_string(),
            commit => format!("built at {}", short(commit)),
        };
        let dirty = if self.binary_dirty {
            " with uncommitted changes"
        } else {
            ""
        };
        format!(
            "state saved {} by binary {} {commit}{dirty}",
            self.saved_at,
            short(&self.binary_sha256)
        )
    }
}

/// One run of `bin` on the saved run's bundle into `out`; an exit code
/// other than 0 is an error.
fn launch(
    ctx: &Ctx,
    bin: &Path,
    out: &Path,
    saved: &Saved,
    state: Option<State<'_>>,
    disable: &[String],
) -> Result<(), String> {
    let settings = Settings {
        names_index: saved.names_index.as_deref(),
        own_packages: &saved.own_packages,
        state,
        disable,
    };
    let prior = saved.previous.as_ref().map(|p| p.named.as_path());
    let started = Instant::now();
    let code = super::stub::run(ctx, bin, &saved.bundle, out, prior, &settings)?;
    let what = match state {
        Some(State::From(_)) => "replay",
        _ => "full run",
    };
    ctx.say(format!("{what}: {:.1}s", started.elapsed().as_secs_f64()));
    if code == 0 {
        Ok(())
    } else {
        Err(format!("the {what} ended with exit code {code}"))
    }
}

/// `replay save`: the full run in `<dir>/full`, its state and its record
/// beside it. The record comes last: without it there is no saved run.
pub fn save(ctx: &Ctx, bin: &Path, dir: &Path, saved: &Saved) -> Result<(), String> {
    let _claim = super::claim::claim_folder(dir, "replay save")?;
    if let Some(previous) = &saved.previous {
        previous.tree()?;
    }
    super::remove(&dir.join(RECORD));
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let state = dir.join(STATE);
    let save = Some(State::Save(&state));
    launch(ctx, bin, &dir.join("full"), saved, save, &[])?;
    let record = serde_json::to_string_pretty(saved).expect("a record serializes");
    write(&dir.join(RECORD), &format!("{record}\n"))?;
    ctx.say(format!("saved in {}", dir.display()));
    Ok(())
}

/// The checks of a tree against its previous one, side by side: the layout
/// check's report, and the label report whose card goes to `card`.
fn check(tree: &Path, saved: &Saved, card: &Path, scope: Scope) -> Result<String, String> {
    let folder = |p: &Path| p.parent().map(Path::to_path_buf).unwrap_or_default();
    let previous = saved.previous.as_ref();
    let previous_tree = previous.map(Previous::tree).transpose()?;
    let label = || {
        let Some((previous, from)) = previous.zip(previous_tree) else {
            return Ok("no previous tree, so no diff to label\n".to_string());
        };
        let inputs = (folder(&previous.bundle), folder(&saved.bundle));
        run_scope((from, tree), (&inputs.0, &inputs.1), Some(card), scope)
    };
    let (layout, labels) =
        humanify_ag_core::par::join(|| crate::layoutcheck::run(tree, previous_tree), label);
    let (layout, holds) = layout?;
    let labels = labels?;
    if !holds {
        return Err(format!("the layout check failed\n{layout}"));
    }
    Ok(format!("{layout}\n{labels}"))
}

/// `replay run`: the split, emit and finish of the state in `dir` into
/// `<out>/tree`, then the layout check and the labels
/// (`<out>/labels.json`).
pub fn run(
    ctx: &Ctx,
    (bin, dir, out): (&Path, &Path, &Path),
    disable: &[String],
    scope: Scope,
) -> Result<(), String> {
    let _claim = super::claim::claim_folder(out, "replay run")?;
    let saved = Saved::read(dir)?;
    ctx.say(saved.whose());
    ctx.say(humanify_ag_cli::replay::NOT_COVERED);
    let state = dir.join(STATE);
    launch(ctx, bin, out, &saved, Some(State::From(&state)), disable)?;
    let started = Instant::now();
    let report = check(&out.join("tree"), &saved, &out.join("labels.json"), scope)?;
    ctx.say(report);
    ctx.say(format!(
        "layout check and labels: {:.1}s",
        started.elapsed().as_secs_f64()
    ));
    Ok(())
}

/// `replay prove`: `bin`'s replay (`<out>/replay`) and its full run
/// (`<out>/full`) write the same files, byte for byte.
pub fn prove(
    ctx: &Ctx,
    (bin, dir, out): (&Path, &Path, &Path),
    disable: &[String],
) -> Result<(), String> {
    let _claim = super::claim::claim_folder(out, "replay prove")?;
    let saved = Saved::read(dir)?;
    ctx.say(saved.whose());
    let (replay, full) = (out.join("replay"), out.join("full"));
    let state = dir.join(STATE);
    launch(
        ctx,
        bin,
        &replay,
        &saved,
        Some(State::From(&state)),
        disable,
    )?;
    launch(ctx, bin, &full, &saved, None, disable)?;
    let trees = (replay.join("tree"), full.join("tree"));
    let mut differing = differing_files(&trees.0, &trees.1)?;
    differing.extend(differing_sidecars(&trees.0, &trees.1)?);
    let count = super::count_files(&trees.1);
    if count == 0 {
        return Err(format!("{} holds no file", trees.1.display()));
    }
    if differing.is_empty() {
        ctx.say(format!(
            "PROVEN: the replay's {count} files are the full run's, byte for byte"
        ));
        return Ok(());
    }
    let shown: Vec<&str> = differing.iter().take(20).map(String::as_str).collect();
    Err(format!(
        "NOT the full run's tree: {} file(s) differ\n{}",
        differing.len(),
        shown.join("\n")
    ))
}

/// The switches a `--pipeline-set switches.disable=a,b` turns off.
pub fn switches_off(sets: &[String]) -> Result<Vec<String>, String> {
    let mut off = Vec::new();
    for set in sets {
        let Some(names) = set.strip_prefix("switches.disable=") else {
            return Err(format!(
                "--pipeline-set {set}: a replay's settings are the saved run's; only \
                 switches.disable is taken"
            ));
        };
        off.extend(names.split(',').map(|n| n.trim().to_string()));
    }
    Ok(off)
}
