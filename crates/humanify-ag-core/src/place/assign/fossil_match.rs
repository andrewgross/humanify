//! Match fossil modules across releases —
//! the OWNER of that question (docs/responsibility.md).
//!
//! Identity comes from WRITE-SET SHAPE (the segment's sorted rename-blind
//! hash multiset) and IMPORT-EDGE CONTEXT mapped through already-made
//! matches — not from position. Tiers, in order: unique
//! signature; edge-corroborated (iterated to fixpoint); stem-corroborated;
//! export set; export containment; graded content; graph position.
//! Before the first tier the caller's SEEDS are recorded as made matches
//! ([`INIT_PAIR_TIER`]): the modules whose own init statement pairs them
//! with a prior module. A seeded prior module is in no tier's pool, and
//! the edge tiers read the seeded pairs like any other match.
//!
//! ORDER is part of the output: the fossil assignment claims the inherited
//! paths in the order the matches were recorded (which fixes the `used`
//! set's order). [`FossilMatchResult::matches`] is therefore a `Vec` in
//! record order. Every map and set iterated here is iterated in its
//! insertion order, the float scores keep their operand order, and
//! `test/parity/wp51-fossil-match.json` holds the resulting matches.

use humanify_ag_model::ordered::bump;
use std::collections::{HashMap, HashSet};

use crate::similarity::{containment_from_counts, jaccard_from_counts};

/// `FossilSignature`: one module as the matcher sees it.
#[derive(Clone, Debug, Default)]
pub struct FossilSignature {
    /// Sorted rename-blind statement hashes of the segment.
    pub hashes: Vec<String>,
    /// Module indexes (same side) of import edges.
    pub imports: Vec<usize>,
    /// Empty when the module has none; every tier skips an empty one.
    pub stem: String,
    pub tokens: Vec<String>,
    pub declared: Vec<String>,
}

/// The tier of a seeded pair: the module's init statement is the prior
/// module's.
pub const INIT_PAIR_TIER: &str = "kept-by-init";

/// `FossilMatchResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FossilMatchResult {
    /// (fresh index, prior index) in record order.
    pub matches: Vec<(usize, usize)>,
    /// tier → pairs, in first-recorded order.
    pub tiers: Vec<(String, usize)>,
    /// fresh index → the tier that matched it.
    pub pair_tiers: HashMap<usize, &'static str>,
}

struct MatchState<'a> {
    prior: &'a [FossilSignature],
    fresh: &'a [FossilSignature],
    prior_to_fresh: HashMap<usize, usize>,
    fresh_to_prior: HashMap<usize, usize>,
    p_importers: Vec<Vec<usize>>,
    f_importers: Vec<Vec<usize>>,
    declared: SharedNames,
    out: FossilMatchResult,
}

/// A JS `new Set(list)`: first occurrences, in order.
fn js_set(list: &[String]) -> Vec<&str> {
    let mut seen: HashSet<&str> = HashSet::new();
    list.iter()
        .map(String::as_str)
        .filter(|s| seen.insert(s))
        .collect()
}

const EXPORT_SET_FLOOR: f64 = 0.6;
const CONTAINMENT_FLOOR: f64 = 0.75;
const CONTAINMENT_JACCARD_FLOOR: f64 = 0.4;
const STEM_OVERLAP_FLOOR: f64 = 0.7;
const GRADED_FLOOR: f64 = 0.5;
const GRADED_MARGIN: f64 = 1.5;

/// `overlap`: multiset Jaccard over the hash lists.
fn overlap(a: &FossilSignature, b: &FossilSignature) -> f64 {
    let mut cb: HashMap<&str, usize> = HashMap::new();
    for h in &b.hashes {
        *cb.entry(h.as_str()).or_default() += 1;
    }
    let mut ca: HashMap<&str, usize> = HashMap::new();
    for h in &a.hashes {
        *ca.entry(h.as_str()).or_default() += 1;
    }
    // Sum of per-hash minima: order-free, so iterating the hash map is not a
    // decision input — walk `a`'s distinct hashes in list order anyway.
    let mut inter = 0usize;
    let mut done: HashSet<&str> = HashSet::new();
    for h in &a.hashes {
        if done.insert(h.as_str()) {
            inter += ca[h.as_str()].min(cb.get(h.as_str()).copied().unwrap_or(0));
        }
    }
    jaccard_from_counts(inter, a.hashes.len(), b.hashes.len())
}

/// The module pairs whose declared names overlap, with how much: every
/// other pair scores 0.
struct SharedNames {
    /// Distinct declared names per module.
    p_count: Vec<usize>,
    f_count: Vec<usize>,
    /// Per prior module, `(fresh module, names in both)`, by fresh module.
    of_prior: Vec<Vec<(usize, usize)>>,
    /// Per fresh module, `(prior module, names in both)`, by prior module.
    of_fresh: Vec<Vec<(usize, usize)>>,
}

impl SharedNames {
    fn of(prior: &[FossilSignature], fresh: &[FossilSignature]) -> SharedNames {
        let mut declaring: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut f_count = Vec::with_capacity(fresh.len());
        for (fi, m) in fresh.iter().enumerate() {
            let names = js_set(&m.declared);
            f_count.push(names.len());
            for name in names {
                declaring.entry(name).or_default().push(fi);
            }
        }
        let mut p_count = Vec::with_capacity(prior.len());
        let mut of_prior = Vec::with_capacity(prior.len());
        let mut of_fresh = vec![Vec::new(); fresh.len()];
        for (pi, m) in prior.iter().enumerate() {
            let names = js_set(&m.declared);
            p_count.push(names.len());
            let mut shared: std::collections::BTreeMap<usize, usize> = Default::default();
            for fi in names.iter().filter_map(|n| declaring.get(n)).flatten() {
                *shared.entry(*fi).or_default() += 1;
            }
            for (&fi, &n) in &shared {
                of_fresh[fi].push((pi, n));
            }
            of_prior.push(shared.into_iter().collect());
        }
        SharedNames {
            p_count,
            f_count,
            of_prior,
            of_fresh,
        }
    }

    /// `declaredOverlap`: Jaccard over declared-name sets.
    fn jaccard(&self, pi: usize, fi: usize, shared: usize) -> f64 {
        jaccard_from_counts(shared, self.p_count[pi], self.f_count[fi])
    }

    /// `declaredContainment`: |both| / |smaller set|, 0 when either side
    /// declares fewer than two names.
    fn contained(&self, pi: usize, fi: usize, shared: usize) -> bool {
        let (p, f) = (self.p_count[pi], self.f_count[fi]);
        p >= 2
            && f >= 2
            && containment_from_counts(shared, p, f) >= CONTAINMENT_FLOOR
            && self.jaccard(pi, fi, shared) >= CONTAINMENT_JACCARD_FLOOR
    }
}

/// `importersOf`: module → the modules importing it (duplicates kept, in
/// module order — one push per import edge).
fn importers_of(mods: &[FossilSignature]) -> Vec<Vec<usize>> {
    let mut rev = vec![Vec::new(); mods.len()];
    for (i, m) in mods.iter().enumerate() {
        for &imp in &m.imports {
            if let Some(list) = rev.get_mut(imp) {
                list.push(i);
            }
        }
    }
    rev
}

impl MatchState<'_> {
    fn record(&mut self, pi: usize, fi: usize, tier: &'static str) {
        self.prior_to_fresh.insert(pi, fi);
        self.fresh_to_prior.insert(fi, pi);
        self.out.matches.push((fi, pi));
        bump(&mut self.out.tiers, tier);
        self.out.pair_tiers.insert(fi, tier);
    }

    /// `edgeAgreement`: imports and importers that map onto each other
    /// through already-made matches.
    fn edge_agreement(&self, pi: usize, fi: usize) -> usize {
        let fresh_imports: HashSet<usize> = self.fresh[fi].imports.iter().copied().collect();
        let mut agree = self.prior[pi]
            .imports
            .iter()
            .filter(|imp| {
                self.prior_to_fresh
                    .get(imp)
                    .is_some_and(|m| fresh_imports.contains(m))
            })
            .count();
        let fresh_importers: HashSet<usize> = self.f_importers[fi].iter().copied().collect();
        agree += self.p_importers[pi]
            .iter()
            .filter(|imp| {
                self.prior_to_fresh
                    .get(imp)
                    .is_some_and(|m| fresh_importers.contains(m))
            })
            .count();
        agree
    }

    /// `bestPriorByExports`.
    fn best_prior_by_exports(&self, fi: usize) -> (isize, f64) {
        let mut best = (-1isize, 0.0f64);
        for &(pi, shared) in &self.declared.of_fresh[fi] {
            if self.prior_to_fresh.contains_key(&pi) {
                continue;
            }
            let score = self.declared.jaccard(pi, fi, shared);
            if score > best.1 {
                best = (pi as isize, score);
            }
        }
        best
    }

    /// `bestFreshByExports`.
    fn best_fresh_by_exports(&self, pi: usize) -> (isize, f64) {
        let mut best = (-1isize, 0.0f64);
        for &(fi, shared) in &self.declared.of_prior[pi] {
            if self.fresh_to_prior.contains_key(&fi) {
                continue;
            }
            let score = self.declared.jaccard(pi, fi, shared);
            if score > best.1 {
                best = (fi as isize, score);
            }
        }
        best
    }

    /// `bestContainedPrior`.
    fn best_contained_prior(&self, fi: usize) -> (isize, f64) {
        let mut best = (-1isize, 0.0f64);
        for &(pi, shared) in &self.declared.of_fresh[fi] {
            if self.prior_to_fresh.contains_key(&pi) || !self.declared.contained(pi, fi, shared) {
                continue;
            }
            let score = self.declared.jaccard(pi, fi, shared);
            if score > best.1 {
                best = (pi as isize, score);
            }
        }
        best
    }

    /// `bestContainedFresh`.
    fn best_contained_fresh(&self, pi: usize) -> (isize, f64) {
        let mut best = (-1isize, 0.0f64);
        for &(fi, shared) in &self.declared.of_prior[pi] {
            if self.fresh_to_prior.contains_key(&fi) || !self.declared.contained(pi, fi, shared) {
                continue;
            }
            let score = self.declared.jaccard(pi, fi, shared);
            if score > best.1 {
                best = (fi as isize, score);
            }
        }
        best
    }

    /// `exportHeirVeto`: a pair whose declared names are disjoint is
    /// refused when either side has a clear heir by names elsewhere —
    /// the prior module's best fresh one, or the fresh module's
    /// best prior one. A fresh module that is a prior module's code and
    /// names is never handed to a different prior module of similar shape.
    fn export_heir_veto(&self, pi: usize, fi: usize) -> bool {
        let pd = &self.prior[pi].declared;
        let fd = &self.fresh[fi].declared;
        if pd.is_empty() || fd.is_empty() {
            return false;
        }
        let near = &self.declared.of_prior[pi];
        if near.binary_search_by_key(&fi, |(f, _)| *f).is_ok() {
            return false;
        }
        let (best_fi, score) = self.best_fresh_by_exports(pi);
        if best_fi != fi as isize && score >= EXPORT_SET_FLOOR {
            return true;
        }
        let (best_pi, score) = self.best_prior_by_exports(fi);
        best_pi != pi as isize && score >= EXPORT_SET_FLOOR
    }
}

/// `bySignature`: signature → module indexes, keys in first-seen order.
fn by_signature(mods: &[FossilSignature]) -> Vec<(String, Vec<usize>)> {
    let mut index: Vec<(String, Vec<usize>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for (i, m) in mods.iter().enumerate() {
        let k = m.hashes.join("|");
        match at.get(&k) {
            Some(&slot) => index[slot].1.push(i),
            None => {
                at.insert(k.clone(), index.len());
                index.push((k, vec![i]));
            }
        }
    }
    index
}

fn tier_unique_signature(state: &mut MatchState) {
    let by_sig_p = by_signature(state.prior);
    let by_sig_f: HashMap<String, Vec<usize>> = by_signature(state.fresh).into_iter().collect();
    for (k, ps) in &by_sig_p {
        if let Some(fs) = by_sig_f.get(k)
            && ps.len() == 1
            && fs.len() == 1
            && !state.prior_to_fresh.contains_key(&ps[0])
            && !state.fresh_to_prior.contains_key(&fs[0])
        {
            state.record(ps[0], fs[0], "unique-signature");
        }
    }
}

struct Cand {
    fi: usize,
    ov: f64,
    agree: usize,
}

/// `tryEdgeMatch`.
fn try_edge_match(state: &mut MatchState, pi: usize, unmatched_f: &[usize]) -> bool {
    let mut cands: Vec<Cand> = Vec::new();
    for &fi in unmatched_f {
        if state.fresh_to_prior.contains_key(&fi) {
            continue;
        }
        let ov = overlap(&state.prior[pi], &state.fresh[fi]);
        if ov < 0.5 || state.export_heir_veto(pi, fi) {
            continue;
        }
        cands.push(Cand {
            fi,
            ov,
            agree: state.edge_agreement(pi, fi),
        });
    }
    if cands.is_empty() {
        return false;
    }
    // `b.agree - a.agree || b.ov - a.ov` — a stable sort, like V8's.
    cands.sort_by(|a, b| {
        b.agree
            .cmp(&a.agree)
            .then(b.ov.partial_cmp(&a.ov).unwrap_or(std::cmp::Ordering::Equal))
    });
    let best = &cands[0];
    let unique_best = match cands.get(1) {
        None => true,
        Some(second) => best.agree > second.agree || best.ov > second.ov + 1e-9,
    };
    let licensed = (best.agree >= 1 && unique_best) || (cands.len() == 1 && best.ov >= 0.8);
    if !licensed {
        return false;
    }
    let tier = if best.agree >= 1 {
        "edge-corroborated"
    } else {
        "high-overlap-unique"
    };
    let fi = best.fi;
    state.record(pi, fi, tier);
    true
}

/// `uniqueStems`: stem → the single unmatched module holding it, in the
/// stems' first-seen order.
fn unique_stems(
    mods: &[FossilSignature],
    is_matched: impl Fn(usize) -> bool,
) -> Vec<(String, usize)> {
    let mut counts: Vec<(String, Vec<usize>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for (i, m) in mods.iter().enumerate() {
        let stem = &m.stem;
        if stem.is_empty() {
            continue;
        }
        if is_matched(i) {
            continue;
        }
        match at.get(stem) {
            Some(&slot) => counts[slot].1.push(i),
            None => {
                at.insert(stem.clone(), counts.len());
                counts.push((stem.clone(), vec![i]));
            }
        }
    }
    counts
        .into_iter()
        .filter(|(_, idx)| idx.len() == 1)
        .map(|(stem, idx)| (stem, idx[0]))
        .collect()
}

fn tier_stem_corroborated(state: &mut MatchState) {
    let prior_stems = unique_stems(state.prior, |i| state.prior_to_fresh.contains_key(&i));
    let fresh_stems: HashMap<String, usize> =
        unique_stems(state.fresh, |i| state.fresh_to_prior.contains_key(&i))
            .into_iter()
            .collect();
    for (stem, pi) in prior_stems {
        let Some(&fi) = fresh_stems.get(&stem) else {
            continue;
        };
        if overlap(&state.prior[pi], &state.fresh[fi]) < STEM_OVERLAP_FLOOR {
            continue;
        }
        state.record(pi, fi, "stem-corroborated");
    }
}

fn tier_export_set(state: &mut MatchState) {
    let mut best_for_fresh: Vec<(usize, usize, f64)> = Vec::new();
    for fi in 0..state.fresh.len() {
        if state.fresh_to_prior.contains_key(&fi) {
            continue;
        }
        let (pi, score) = state.best_prior_by_exports(fi);
        if score >= EXPORT_SET_FLOOR {
            best_for_fresh.push((fi, pi as usize, score));
        }
    }
    for (fi, pi, score) in best_for_fresh {
        if state.fresh_to_prior.contains_key(&fi) || state.prior_to_fresh.contains_key(&pi) {
            continue;
        }
        let (back_fi, back_score) = state.best_fresh_by_exports(pi);
        if back_fi == fi as isize && back_score == score {
            state.record(pi, fi, "export-set");
        }
    }
}

fn tier_export_containment(state: &mut MatchState) {
    let mut best_for_fresh: Vec<(usize, usize, f64)> = Vec::new();
    for fi in 0..state.fresh.len() {
        if state.fresh_to_prior.contains_key(&fi) {
            continue;
        }
        let (pi, score) = state.best_contained_prior(fi);
        if pi >= 0 {
            best_for_fresh.push((fi, pi as usize, score));
        }
    }
    for (fi, pi, score) in best_for_fresh {
        if state.fresh_to_prior.contains_key(&fi) || state.prior_to_fresh.contains_key(&pi) {
            continue;
        }
        let (back_fi, back_score) = state.best_contained_fresh(pi);
        if back_fi == fi as isize && back_score == score {
            state.record(pi, fi, "export-containment");
        }
    }
}

/// `jaccard` over two token SETS.
fn jaccard(a: &HashSet<&str>, b: &HashSet<&str>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (small, big) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let inter = small.iter().filter(|x| big.contains(*x)).count();
    jaccard_from_counts(inter, a.len(), b.len())
}

/// `bestGradedCandidate`.
fn best_graded_candidate(
    state: &MatchState,
    ft: &HashSet<&str>,
    unmatched_p: &[usize],
    prior_tokens: &HashMap<usize, HashSet<&str>>,
) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    let mut second_score = 0.0f64;
    for &pi in unmatched_p {
        if state.prior_to_fresh.contains_key(&pi) {
            continue;
        }
        let s = jaccard(ft, &prior_tokens[&pi]);
        match best {
            Some((_, bs)) if s <= bs => {
                if s > second_score {
                    second_score = s;
                }
            }
            _ => {
                second_score = best.map_or(second_score, |(_, bs)| bs);
                best = Some((pi, s));
            }
        }
    }
    let (pi, s) = best?;
    if s < GRADED_FLOOR || (second_score > 0.0 && s < second_score * GRADED_MARGIN) {
        return None;
    }
    Some(pi)
}

fn tier_graded_content(state: &mut MatchState) {
    let unmatched_p: Vec<usize> = (0..state.prior.len())
        .filter(|pi| !state.prior_to_fresh.contains_key(pi) && !state.prior[*pi].tokens.is_empty())
        .collect();
    if unmatched_p.is_empty() {
        return;
    }
    let prior = state.prior;
    let prior_tokens: HashMap<usize, HashSet<&str>> = unmatched_p
        .iter()
        .map(|&pi| {
            let set = prior[pi].tokens.iter().map(String::as_str).collect();
            (pi, set)
        })
        .collect();
    let fresh = state.fresh;
    for (fi, fresh_sig) in fresh.iter().enumerate() {
        if state.fresh_to_prior.contains_key(&fi) {
            continue;
        }
        let tok = &fresh_sig.tokens;
        if tok.is_empty() {
            continue;
        }
        let ft: HashSet<&str> = tok.iter().map(String::as_str).collect();
        if let Some(pick) = best_graded_candidate(state, &ft, &unmatched_p, &prior_tokens)
            && !state.export_heir_veto(pick, fi)
        {
            state.record(pick, fi, "graded-content");
        }
    }
}

/// `bestOf`: the uniquely-best counterpart by agreement, or `None` when
/// the best is tied or has no positive evidence.
fn best_of(others: &[usize], agree: impl Fn(usize) -> usize) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_score = 0usize;
    let mut tied = false;
    for &other in others {
        let score = agree(other);
        if score == 0 {
            continue;
        }
        if best.is_none() || score > best_score {
            best = Some(other);
            best_score = score;
            tied = false;
        } else if score == best_score {
            tied = true;
        }
    }
    if tied { None } else { best }
}

fn tier_graph_position(state: &mut MatchState) {
    let unmatched_p: Vec<usize> = (0..state.prior.len())
        .filter(|pi| !state.prior_to_fresh.contains_key(pi))
        .collect();
    let unmatched_f: Vec<usize> = (0..state.fresh.len())
        .filter(|fi| !state.fresh_to_prior.contains_key(fi))
        .collect();
    if unmatched_p.is_empty() || unmatched_f.is_empty() {
        return;
    }
    for &fi in &unmatched_f {
        if state.fresh_to_prior.contains_key(&fi) {
            continue;
        }
        let best_p = best_of(&unmatched_p, |pi| {
            if state.prior_to_fresh.contains_key(&pi) {
                0
            } else {
                state.edge_agreement(pi, fi)
            }
        });
        let Some(best_p) = best_p else { continue };
        let best_f = best_of(&unmatched_f, |other| {
            if state.fresh_to_prior.contains_key(&other) {
                0
            } else {
                state.edge_agreement(best_p, other)
            }
        });
        if best_f != Some(fi) || state.export_heir_veto(best_p, fi) {
            continue;
        }
        state.record(best_p, fi, "graph-position");
    }
}

/// `matchFossilModules`. `seeds` are `(fresh index, prior index)` pairs
/// the caller already knows, recorded first and in the order given; a seed
/// naming a module outside either side, or one already paired, is skipped.
/// With no seeds the result is the tiers' alone.
pub fn match_fossil_modules(
    prior: &[FossilSignature],
    fresh: &[FossilSignature],
    seeds: &[(usize, usize)],
) -> FossilMatchResult {
    let mut state = MatchState {
        prior,
        fresh,
        prior_to_fresh: HashMap::new(),
        fresh_to_prior: HashMap::new(),
        p_importers: importers_of(prior),
        f_importers: importers_of(fresh),
        declared: SharedNames::of(prior, fresh),
        out: FossilMatchResult::default(),
    };
    for &(fi, pi) in seeds {
        let free = fi < fresh.len()
            && pi < prior.len()
            && !state.fresh_to_prior.contains_key(&fi)
            && !state.prior_to_fresh.contains_key(&pi);
        if free {
            state.record(pi, fi, INIT_PAIR_TIER);
        }
    }
    tier_unique_signature(&mut state);
    loop {
        let unmatched_f: Vec<usize> = (0..fresh.len())
            .filter(|i| !state.fresh_to_prior.contains_key(i))
            .collect();
        let mut made = 0;
        for pi in 0..prior.len() {
            if state.prior_to_fresh.contains_key(&pi) {
                continue;
            }
            if try_edge_match(&mut state, pi, &unmatched_f) {
                made += 1;
            }
        }
        if made == 0 {
            break;
        }
    }
    tier_stem_corroborated(&mut state);
    tier_export_set(&mut state);
    tier_export_containment(&mut state);
    tier_graded_content(&mut state);
    tier_graph_position(&mut state);
    state.out
}

#[cfg(test)]
mod fossil_match_test;
