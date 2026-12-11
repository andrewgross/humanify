//! The system diff and its hunk analysis — the normal diff, its parse
//! ([`parse_normal_diff`]), [`analyze_hunks`] and the skeleton-vote pool.
//!
//! The normal diff is the system `diff` (normal format, CRLF-normalized
//! temp files): the alignment IS GNU diff's. The shell runs it
//! (`humanify_ag_io::diff`) and core receives it as a [`Differ`].

use std::collections::{BTreeSet, HashMap};

use super::lexer::{PairDiff, compare_line_pair, line_skeleton, units};

/// One `diff` hunk (`DiffHunk`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffHunk {
    pub op: u8,
    /// 1-based first line in the prior text.
    pub prior_start: usize,
    /// 1-based first line in the new text.
    pub new_start: usize,
    pub prior_lines: Vec<String>,
    pub new_lines: Vec<String>,
}

/// How the reconcile gets a normal-format diff of two texts: GNU `diff`'s
/// alignment over CRLF-normalized copies. Core runs
/// no process; the shell hands in `humanify_ag_io::diff::compute_normal_diff`
/// (a test may hand in a failing one). Err on a real `diff` failure — each
/// caller reports it: the pre-split step as a WARNING, the post-split pass
/// as a counted, warned `diff_failed` (audit R3).
pub trait Differ: Sync {
    fn normal_diff(&self, prior_text: &str, new_text: &str) -> Result<String, DiffError>;
}

/// Why a [`Differ`] gave no diff: the shell's message, word for word (it
/// reaches the run's WARNING lines unchanged).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct DiffError(pub String);

impl<F, E> Differ for F
where
    F: Fn(&str, &str) -> Result<String, E> + Sync,
    E: std::fmt::Display,
{
    fn normal_diff(&self, prior_text: &str, new_text: &str) -> Result<String, DiffError> {
        self(prior_text, new_text).map_err(|e| DiffError(e.to_string()))
    }
}

/// A hunk header: `^(\d+)(?:,\d+)?([acd])(\d+)(?:,\d+)?$`.
// default: legacy, untriaged: a Result error becomes a value here
#[allow(clippy::disallowed_methods)]
fn parse_hunk_header(line: &str) -> Option<DiffHunk> {
    let b = line.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize| -> Option<usize> {
        let s = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        if *i == s {
            return None;
        }
        // JS Number() of a digit run: exact for line counts.
        line[s..*i].parse().ok()
    };
    let skip_range = |i: &mut usize| -> bool {
        if *i < b.len() && b[*i] == b',' {
            *i += 1;
            let s = *i;
            while *i < b.len() && b[*i].is_ascii_digit() {
                *i += 1;
            }
            return *i > s;
        }
        true
    };
    let prior_start = digits(&mut i)?;
    if !skip_range(&mut i) {
        return None;
    }
    let op = *b.get(i)?;
    if !matches!(op, b'a' | b'c' | b'd') {
        return None;
    }
    i += 1;
    let new_start = digits(&mut i)?;
    if !skip_range(&mut i) || i != b.len() {
        return None;
    }
    Some(DiffHunk {
        op,
        prior_start,
        new_start,
        prior_lines: Vec::new(),
        new_lines: Vec::new(),
    })
}

/// `hunkContent(line, marker)`.
fn hunk_content(line: &str, marker: char) -> Option<&str> {
    let mut chars = line.chars();
    if chars.next() != Some(marker) {
        return None;
    }
    let rest = chars.as_str();
    if rest.is_empty() {
        return Some("");
    }
    rest.strip_prefix(' ')
}

/// `parseNormalDiff`.
pub fn parse_normal_diff(diff_text: &str) -> Vec<DiffHunk> {
    let mut hunks: Vec<DiffHunk> = Vec::new();
    for line in diff_text.split('\n') {
        if let Some(h) = parse_hunk_header(line) {
            hunks.push(h);
            continue;
        }
        let Some(current) = hunks.last_mut() else {
            continue;
        };
        if let Some(prior) = hunk_content(line, '<') {
            current.prior_lines.push(prior.to_string());
            continue;
        }
        if let Some(added) = hunk_content(line, '>') {
            current.new_lines.push(added.to_string());
        }
    }
    hunks
}

/// A rename proposal at a position of the new output (`PositionCandidate`).
#[derive(Clone, Debug)]
pub struct PositionCandidate {
    /// 1-based line (the diff's line numbering).
    pub line: usize,
    /// 0-based UTF-16 column.
    pub col: usize,
    pub from_name: String,
    pub to_name: String,
    pub hunk_index: usize,
    /// The witness key: the line's skeleton (None → `hunk:<index>`).
    pub skeleton: Option<Vec<u16>>,
}

/// A clean rename-noise line's pair info (`NoiseLineInfo`).
#[derive(Clone, Debug)]
pub struct NoiseLineInfo {
    pub hunk_index: usize,
    pub diffs: Vec<PairDiff>,
}

/// `HunkAnalysis`.
#[derive(Default, Debug)]
pub struct HunkAnalysis {
    pub candidates: Vec<PositionCandidate>,
    pub noise_lines: HashMap<usize, NoiseLineInfo>,
    pub changed_new_lines: BTreeSet<usize>,
    pub mixed_hunk_indexes: BTreeSet<usize>,
    pub changed: usize,
    pub genuine: usize,
    pub oversized: usize,
    pub noise_hunks: usize,
    pub mixed_hunks: usize,
}

enum Classified {
    Genuine,
    Oversized,
    Noise(Vec<Option<Vec<PairDiff>>>),
    Mixed(Vec<Option<Vec<PairDiff>>>),
}

fn index_by_skeleton(lines: &[Vec<u16>]) -> HashMap<Vec<u16>, Vec<usize>> {
    let mut by: HashMap<Vec<u16>, Vec<usize>> = HashMap::new();
    for (i, l) in lines.iter().enumerate() {
        if let Some(sk) = line_skeleton(l) {
            by.entry(sk).or_default().push(i);
        }
    }
    by
}

/// `skeletonPairs` (an UNBALANCED hunk paired by unique skeleton).
fn skeleton_pairs(prior: &[Vec<u16>], new: &[Vec<u16>]) -> Option<Vec<Option<Vec<PairDiff>>>> {
    let prior_by = index_by_skeleton(prior);
    let new_by = index_by_skeleton(new);
    let mut pairs = Vec::with_capacity(new.len());
    let mut paired = 0;
    for line in new {
        let matched = line_skeleton(line).and_then(|sk| {
            if new_by.get(&sk).map(Vec::len) != Some(1) {
                return None;
            }
            match prior_by.get(&sk) {
                Some(v) if v.len() == 1 => Some(v[0]),
                _ => None,
            }
        });
        let cmp = matched.and_then(|p| compare_line_pair(&prior[p], line));
        if cmp.is_some() {
            paired += 1;
        }
        pairs.push(cmp);
    }
    (paired > 0).then_some(pairs)
}

fn classify_change_hunk(
    prior: &[Vec<u16>],
    new: &[Vec<u16>],
    max_hunk_lines: usize,
    mixed_hunk_tier: bool,
) -> Classified {
    if prior.len() != new.len() {
        if !mixed_hunk_tier {
            return Classified::Genuine;
        }
        return match skeleton_pairs(prior, new) {
            None => Classified::Genuine,
            Some(pairs) => Classified::Mixed(pairs),
        };
    }
    if new.len() > max_hunk_lines {
        return Classified::Oversized;
    }
    let mut pairs = Vec::with_capacity(new.len());
    let mut dirty = 0;
    for (p, n) in prior.iter().zip(new) {
        match compare_line_pair(p, n) {
            None => {
                if !mixed_hunk_tier {
                    return Classified::Genuine;
                }
                dirty += 1;
                pairs.push(None);
            }
            Some(d) => pairs.push(Some(d)),
        }
    }
    if dirty == 0 {
        Classified::Noise(pairs)
    } else if dirty == pairs.len() {
        Classified::Genuine
    } else {
        Classified::Mixed(pairs)
    }
}

fn record_hunk_pairs(
    analysis: &mut HunkAnalysis,
    hunk: &DiffHunk,
    new: &[Vec<u16>],
    hunk_index: usize,
    pairs: Vec<Option<Vec<PairDiff>>>,
) {
    for (k, pair) in pairs.into_iter().enumerate() {
        let Some(diffs) = pair else { continue };
        let line = hunk.new_start + k;
        let skeleton = line_skeleton(&new[k]);
        for d in &diffs {
            analysis.candidates.push(PositionCandidate {
                line,
                col: d.col,
                from_name: d.from_name.clone(),
                to_name: d.to_name.clone(),
                hunk_index,
                skeleton: skeleton.clone(),
            });
        }
        analysis
            .noise_lines
            .insert(line, NoiseLineInfo { hunk_index, diffs });
    }
}

/// `analyzeHunks`.
pub fn analyze_hunks(
    hunks: &[DiffHunk],
    max_hunk_lines: usize,
    mixed_hunk_tier: bool,
    skeleton_vote_tier: bool,
) -> HunkAnalysis {
    let mut analysis = HunkAnalysis::default();
    for (hunk_index, hunk) in hunks.iter().enumerate() {
        for k in 0..hunk.new_lines.len() {
            analysis.changed_new_lines.insert(hunk.new_start + k);
        }
        if hunk.op != b'c' {
            continue;
        }
        analysis.changed += 1;
        let prior: Vec<Vec<u16>> = hunk.prior_lines.iter().map(|l| units(l)).collect();
        let new: Vec<Vec<u16>> = hunk.new_lines.iter().map(|l| units(l)).collect();
        let pairs = match classify_change_hunk(&prior, &new, max_hunk_lines, mixed_hunk_tier) {
            Classified::Genuine => {
                analysis.genuine += 1;
                continue;
            }
            Classified::Oversized => {
                analysis.oversized += 1;
                continue;
            }
            Classified::Mixed(pairs) => {
                analysis.mixed_hunks += 1;
                analysis.mixed_hunk_indexes.insert(hunk_index);
                pairs
            }
            Classified::Noise(pairs) => {
                analysis.noise_hunks += 1;
                pairs
            }
        };
        record_hunk_pairs(&mut analysis, hunk, &new, hunk_index, pairs);
    }
    if skeleton_vote_tier {
        add_skeleton_vote_candidates(&mut analysis, hunks);
    }
    analysis
}

/// One new-side changed line of the skeleton pool.
struct PoolLine {
    text: Vec<u16>,
    hunk_index: usize,
    line: usize,
}

/// Pair residual changed lines by unique skeleton across the whole
/// diff, in order of each skeleton's first occurrence.
fn add_skeleton_vote_candidates(analysis: &mut HunkAnalysis, hunks: &[DiffHunk]) {
    let mut prior_at: HashMap<Vec<u16>, Vec<Vec<u16>>> = HashMap::new();
    let mut new_order: Vec<Vec<u16>> = Vec::new();
    let mut new_at: HashMap<Vec<u16>, Vec<PoolLine>> = HashMap::new();
    for (hunk_index, hunk) in hunks.iter().enumerate() {
        for text in &hunk.prior_lines {
            let u = units(text);
            if let Some(sk) = line_skeleton(&u) {
                prior_at.entry(sk).or_default().push(u);
            }
        }
        for (k, text) in hunk.new_lines.iter().enumerate() {
            let u = units(text);
            let Some(sk) = line_skeleton(&u) else {
                continue;
            };
            let entry = new_at.entry(sk.clone()).or_insert_with(|| {
                new_order.push(sk);
                Vec::new()
            });
            entry.push(PoolLine {
                text: u,
                hunk_index,
                line: hunk.new_start + k,
            });
        }
    }
    for sk in new_order {
        let infos = &new_at[&sk];
        let Some(priors) = prior_at.get(&sk) else {
            continue;
        };
        if priors.len() != infos.len() {
            continue;
        }
        if !unanimous_mapping(priors, infos) {
            continue;
        }
        emit_shape_votes(analysis, &sk, priors, infos);
    }
}

/// `unanimousMapping`: every cross pairing clean with the SAME rename set.
fn unanimous_mapping(priors: &[Vec<u16>], infos: &[PoolLine]) -> bool {
    let mut canonical: Option<Vec<String>> = None;
    for p in priors {
        for info in infos {
            let Some(diffs) = compare_line_pair(p, &info.text) else {
                return false;
            };
            let mut key: Vec<String> = diffs
                .iter()
                .map(|d| format!("{}>{}", d.from_name, d.to_name))
                .collect();
            // JS `.sort()` on ASCII identifier strings: a byte sort.
            key.sort();
            match &canonical {
                None => canonical = Some(key),
                Some(c) if *c != key => return false,
                Some(_) => {}
            }
        }
    }
    true
}

fn emit_shape_votes(
    analysis: &mut HunkAnalysis,
    sk: &[u16],
    priors: &[Vec<u16>],
    infos: &[PoolLine],
) {
    for (k, info) in infos.iter().enumerate() {
        if analysis.noise_lines.contains_key(&info.line) {
            continue;
        }
        let Some(diffs) = compare_line_pair(&priors[k], &info.text) else {
            continue;
        };
        if diffs.is_empty() {
            continue;
        }
        for d in &diffs {
            analysis.candidates.push(PositionCandidate {
                line: info.line,
                col: d.col,
                from_name: d.from_name.clone(),
                to_name: d.to_name.clone(),
                hunk_index: info.hunk_index,
                skeleton: Some(sk.to_vec()),
            });
        }
        analysis.noise_lines.insert(
            info.line,
            NoiseLineInfo {
                hunk_index: info.hunk_index,
                diffs,
            },
        );
    }
}

/// The prior lines of `hunks` that the new text does not have in
/// another hunk's place: a line the diff charges on both sides with the
/// same text moved, it did not change. Each new line takes one prior
/// line.
fn changed_prior_lines(hunks: &[DiffHunk]) -> usize {
    let mut added: HashMap<&str, usize> = HashMap::new();
    for line in hunks.iter().flat_map(|h| &h.new_lines) {
        *added.entry(line.as_str()).or_default() += 1;
    }
    let removed = hunks.iter().flat_map(|h| &h.prior_lines);
    let changed = removed.filter(|line| match added.get_mut(line.as_str()) {
        Some(left) if *left > 0 => {
            *left -= 1;
            false
        }
        _ => true,
    });
    changed.count()
}

/// `priorTooDissimilar` (the corpus gate): fewer than half the prior's
/// lines are in the new text. Text that stands at another place is the
/// same text: the bundler reorders whole chunks between releases, and
/// the line diff of two such texts charges every moved line.
pub fn prior_too_dissimilar(hunks: &[DiffHunk], prior_line_count: Option<usize>) -> bool {
    const MIN_CORPUS_LINES: usize = 8;
    const MIN_CORPUS_SIMILARITY: f64 = 0.5;
    let Some(count) = prior_line_count.filter(|&c| c >= MIN_CORPUS_LINES) else {
        return false;
    };
    let changed = changed_prior_lines(hunks);
    // JS number arithmetic: `unchanged` may go negative.
    let unchanged = count as f64 - changed as f64;
    unchanged / (count as f64) < MIN_CORPUS_SIMILARITY
}
