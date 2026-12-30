//! Which folder a file goes in.
//!
//! A build drops the sources' folders and keeps what refers to what, and
//! files of one folder refer to each other more than to the rest. A tree
//! without a previous one is divided by those references: files that hold
//! together share a folder, and a folder of more than [`FULL_FOLDER`] files
//! is divided again inside itself. A level that would hold nothing but folders
//! is left out where the folder around it has room. A later tree keeps every folder, and a
//! new file goes to the folder of the files it is tied to.
//!
//! No model chooses a place. A folder is called after the file most tied to
//! the others in it.

use std::collections::{BTreeMap, BTreeSet};

use crate::place::layout::CODE_DIR;

/// A folder with at most this many files is not divided, and one of folders
/// only is left out where the one around it then lists no more than this.
const FULL_FOLDER: usize = 25;

/// A group of fewer files stays in the folder around it.
pub(super) const SMALLEST_FOLDER: usize = 3;

/// This many new files that hold together get a folder of their own.
const NEW_FOLDER: usize = 8;

/// The deepest a folder is divided.
const DEEPEST: usize = 5;

/// How strongly files are tied, both ways, by file.
pub(super) struct FileLinks {
    ties: Vec<Vec<(usize, f64)>>,
}

impl FileLinks {
    /// From pairs of files of which the first refers to the second. A
    /// reference to a file that many refer to says less.
    pub(super) fn new(files: usize, references: &[(usize, usize)]) -> FileLinks {
        let pairs: BTreeSet<(usize, usize)> =
            references.iter().copied().filter(|(a, b)| a != b).collect();
        let mut users = vec![0u32; files];
        for &(_, to) in &pairs {
            users[to] += 1;
        }
        let mut ties: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); files];
        for &(from, to) in &pairs {
            let weight = 1.0 / f64::from(users[to]).sqrt();
            *ties[from].entry(to).or_default() += weight;
            *ties[to].entry(from).or_default() += weight;
        }
        FileLinks {
            ties: ties.into_iter().map(|t| t.into_iter().collect()).collect(),
        }
    }

    /// The ties among `members`, by position in it.
    fn among(&self, members: &[usize]) -> Vec<Vec<(usize, f64)>> {
        let at: BTreeMap<usize, usize> = members.iter().enumerate().map(|(k, &f)| (f, k)).collect();
        (members.iter())
            .map(|&f| {
                (self.ties[f].iter())
                    .filter_map(|(g, w)| Some((*at.get(g)?, *w)))
                    .collect()
            })
            .collect()
    }
}

/// What the folders are decided from, by file.
pub(super) struct FolderPlan<'a> {
    pub links: &'a FileLinks,
    /// The file names, without the extension.
    pub stems: &'a [String],
    /// The folder of a file that stays where it is.
    pub fixed: &'a [Option<&'a str>],
}

/// Each file's folder.
pub(super) fn plan_folders(plan: &FolderPlan) -> Vec<String> {
    let mut folders: Vec<Option<String>> =
        (plan.fixed.iter()).map(|f| f.map(str::to_string)).collect();
    let mut taken: BTreeSet<String> = folders.iter().flatten().cloned().collect();
    let fresh: Vec<usize> = (0..folders.len())
        .filter(|&f| folders[f].is_none())
        .collect();
    if fresh.len() == folders.len() {
        divide(plan.links, fresh, 0).name(plan, CODE_DIR, &mut taken, &mut folders);
    } else {
        for group in groups_of(&plan.links.among(&fresh)) {
            let members: Vec<usize> = group.iter().map(|&k| fresh[k]).collect();
            if members.len() >= NEW_FOLDER {
                let around = home_of(plan.links, &members, &folders);
                let parent = around.unwrap_or_else(|| CODE_DIR.to_string());
                let folder = folder_name(plan, &members, &parent, &mut taken);
                for f in members {
                    folders[f] = Some(folder.clone());
                }
            }
        }
        join_neighbours(plan.links, &fresh, &mut folders);
    }
    (folders.into_iter())
        .map(|f| f.unwrap_or_else(|| CODE_DIR.to_string()))
        .collect()
}

/// A folder of a tree laid out from nothing, before it has a name.
struct Folder {
    /// Every file in it, those of its subfolders included.
    all: Vec<usize>,
    /// The files that are in no subfolder.
    own: Vec<usize>,
    inside: Vec<Folder>,
}

/// Divide `all` into subfolders, and those again.
fn divide(links: &FileLinks, all: Vec<usize>, depth: usize) -> Folder {
    let groups = if all.len() <= FULL_FOLDER || depth == DEEPEST {
        Vec::new()
    } else {
        groups_of(&links.among(&all))
    };
    if groups.len() < 2 {
        let own = all.clone();
        return Folder {
            all,
            own,
            inside: Vec::new(),
        };
    }
    let (large, small): (Vec<_>, Vec<_>) =
        (groups.into_iter()).partition(|g| g.len() >= SMALLEST_FOLDER);
    let files = |group: Vec<usize>| group.into_iter().map(|k| all[k]);
    let inside = (large.into_iter())
        .map(|g| divide(links, files(g).collect(), depth + 1))
        .collect();
    let own = small.into_iter().flat_map(files).collect();
    let mut folder = Folder { all, own, inside };
    folder.leave_out_levels();
    folder
}

impl Folder {
    /// Put the subfolders of a folder without files of its own in its
    /// place, the one with the fewest first, while there is room.
    fn leave_out_levels(&mut self) {
        loop {
            let level = (self.inside.iter().enumerate())
                .filter(|(_, f)| f.own.is_empty())
                .min_by_key(|(_, f)| f.inside.len());
            let Some((at, level)) = level else { return };
            let listed = self.own.len() + self.inside.len() - 1 + level.inside.len();
            if listed > FULL_FOLDER {
                return;
            }
            let level = self.inside.remove(at);
            self.inside.extend(level.inside);
        }
    }

    /// Name what is inside, `path` being this folder's own path.
    fn name(
        &self,
        plan: &FolderPlan,
        path: &str,
        taken: &mut BTreeSet<String>,
        folders: &mut [Option<String>],
    ) {
        for &f in &self.own {
            folders[f] = Some(path.to_string());
        }
        for folder in &self.inside {
            let inside = folder_name(plan, &folder.all, path, taken);
            folder.name(plan, &inside, taken, folders);
        }
    }
}

/// File the new files one tie at a time, the most strongly tied first.
fn join_neighbours(links: &FileLinks, fresh: &[usize], folders: &mut [Option<String>]) {
    let mut left: Vec<usize> = (fresh.iter().copied())
        .filter(|&f| folders[f].is_none())
        .collect();
    while !left.is_empty() {
        let found: Vec<(usize, String)> = (left.iter())
            .filter_map(|&f| Some((f, home_of(links, &[f], folders)?)))
            .collect();
        if found.is_empty() {
            return;
        }
        for (f, folder) in found {
            folders[f] = Some(folder);
        }
        left.retain(|&f| folders[f].is_none());
    }
}

/// The folder `members` are most tied to, themselves left out.
fn home_of(links: &FileLinks, members: &[usize], folders: &[Option<String>]) -> Option<String> {
    let mut ties: BTreeMap<&str, f64> = BTreeMap::new();
    for &f in members {
        for &(g, weight) in &links.ties[f] {
            if let Some(folder) = folders[g].as_deref() {
                *ties.entry(folder).or_default() += weight;
            }
        }
    }
    strongest(ties.into_iter()).map(str::to_string)
}

/// The first of the entries with the greatest weight.
fn strongest<T>(entries: impl Iterator<Item = (T, f64)>) -> Option<T> {
    let first_greatest = |best: (T, f64), next: (T, f64)| if next.1 > best.1 { next } else { best };
    entries.reduce(first_greatest).map(|(key, _)| key)
}

/// A path in `parent` for a folder of `members`, called after the one most
/// tied to the others whose name no folder on the path or beside it has.
fn folder_name(
    plan: &FolderPlan,
    members: &[usize],
    parent: &str,
    taken: &mut BTreeSet<String>,
) -> String {
    let inside = plan.links.among(members);
    let mut ranked: Vec<(usize, f64)> = (members.iter().zip(&inside))
        .map(|(&f, ties)| (f, ties.iter().map(|(_, w)| w).sum()))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let free = |stem: &str| {
        !parent.split('/').any(|part| part == stem) && !taken.contains(&format!("{parent}/{stem}"))
    };
    let stems = ranked.iter().map(|&(f, _)| plan.stems[f].as_str());
    let name = (stems.clone().find(|s| free(s)).map(str::to_string)).unwrap_or_else(|| {
        let first = stems.clone().next().unwrap_or("group");
        (2..)
            .map(|n| format!("{first}-{n}"))
            .find(|s| free(s))
            .unwrap_or_default()
    });
    let path = format!("{parent}/{name}");
    taken.insert(path.clone());
    path
}

/// Divide the nodes into groups that are tied inside more than their ties
/// would be by chance (Louvain's method: move single nodes while that
/// gains, then treat each group as one node and repeat). Nodes are visited
/// in order, so equal input gives equal groups. The largest group is first.
fn groups_of(ties: &[Vec<(usize, f64)>]) -> Vec<Vec<usize>> {
    let mut graph: Vec<Vec<(usize, f64)>> = ties.to_vec();
    let mut groups: Vec<Vec<usize>> = (0..ties.len()).map(|n| vec![n]).collect();
    loop {
        let group_of = move_nodes(&graph);
        let mut number = BTreeMap::new();
        for &g in &group_of {
            let next = number.len();
            number.entry(g).or_insert(next);
        }
        if number.len() == graph.len() {
            break;
        }
        let mut merged: Vec<Vec<usize>> = vec![Vec::new(); number.len()];
        let mut between: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); number.len()];
        for (node, own) in group_of.iter().enumerate() {
            let own = number[own];
            merged[own].append(&mut groups[node]);
            for &(other, weight) in &graph[node] {
                *between[own].entry(number[&group_of[other]]).or_default() += weight;
            }
        }
        groups = merged;
        graph = between
            .into_iter()
            .map(|t| t.into_iter().collect())
            .collect();
    }
    for group in &mut groups {
        group.sort_unstable();
    }
    groups.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    groups
}

/// The least a move has to gain, so that rounding cannot move a node.
const LEAST_GAIN: f64 = 1e-9;

/// One round over single nodes: each node's group, by a member's number.
fn move_nodes(graph: &[Vec<(usize, f64)>]) -> Vec<usize> {
    let weight_of: Vec<f64> = (graph.iter())
        .map(|ties| ties.iter().map(|(_, w)| w).sum())
        .collect();
    let all: f64 = weight_of.iter().sum();
    let mut group_of: Vec<usize> = (0..graph.len()).collect();
    if all == 0.0 {
        return group_of;
    }
    let mut group_weight = weight_of.clone();
    let mut moved = true;
    while moved {
        moved = false;
        for (node, ties) in graph.iter().enumerate() {
            let own = group_of[node];
            group_weight[own] -= weight_of[node];
            let mut tied: BTreeMap<usize, f64> = BTreeMap::from([(own, 0.0)]);
            for &(other, weight) in ties.iter().filter(|(other, _)| *other != node) {
                *tied.entry(group_of[other]).or_default() += weight;
            }
            let gain = |g: usize, w: f64| w - group_weight[g] * weight_of[node] / all;
            let stay = gain(own, tied[&own]);
            let gains = tied.iter().map(|(&g, &w)| (g, gain(g, w)));
            let best = strongest(gains.filter(|(_, v)| *v > stay + LEAST_GAIN));
            let next = best.unwrap_or(own);
            group_weight[next] += weight_of[node];
            moved |= next != own;
            group_of[node] = next;
        }
    }
    group_of
}

#[cfg(test)]
mod folders_test;
