//! The folder rules, on graphs small enough to read.

use std::collections::BTreeSet;

use super::{FileLinks, FolderPlan, plan_folders};

/// `count` files that all refer to each other.
fn knot_links(from: usize, count: usize) -> Vec<(usize, usize)> {
    (0..count)
        .flat_map(|i| (0..count).map(move |j| (from + i, from + j)))
        .collect()
}

fn names(count: usize) -> Vec<String> {
    (0..count).map(|i| format!("file-{i}")).collect()
}

fn plan(count: usize, links: &[(usize, usize)], fixed: &[Option<&str>]) -> Vec<String> {
    let stems = names(count);
    plan_folders(&FolderPlan {
        links: &FileLinks::new(count, links),
        stems: &stems,
        fixed,
    })
}

#[test]
fn a_small_program_stays_in_one_folder() {
    let out = plan(20, &knot_links(0, 20), &[None; 20]);
    assert!(out.iter().all(|f| f == "src"), "{out:?}");
}

#[test]
fn files_that_refer_to_each_other_share_a_folder() {
    let mut links = knot_links(0, 20);
    links.extend(knot_links(20, 20));
    links.push((0, 20));
    let out = plan(40, &links, &[None; 40]);
    assert_ne!(out[1], out[21]);
    assert!(out[..20].iter().all(|f| *f == out[1]), "{out:?}");
    assert!(out[20..].iter().all(|f| *f == out[21]), "{out:?}");
    assert!(out[1].starts_with("src/file-"), "{}", out[1]);
}

/// `areas` groups of `knots` knots of ten files; the knots of an area are
/// tied to each other, the areas hardly.
fn areas(areas: usize, knots: usize) -> Vec<String> {
    let mut links = Vec::new();
    for area in 0..areas {
        let at = |knot: usize| (area * knots + knot % knots) * 10;
        for knot in 0..knots {
            links.extend(knot_links(at(knot), 10));
            for i in 0..10 {
                for j in 0..7 {
                    links.push((at(knot) + i, at(knot + 1) + (i + j) % 10));
                }
            }
        }
        links.push((0, at(0)));
    }
    plan(areas * knots * 10, &links, &vec![None; areas * knots * 10])
}

#[test]
fn a_large_program_gets_folders_inside_folders() {
    let out = areas(12, 5);
    let depth = |f: &String| f.matches('/').count();
    assert!(out.iter().any(|f| depth(f) == 2), "{out:?}");
    let folders: BTreeSet<&String> = out.iter().collect();
    assert!(folders.len() > 25, "{folders:?}");
    let parents: BTreeSet<&str> = (folders.iter())
        .filter(|f| depth(f) == 2)
        .filter_map(|f| f.rsplit_once('/').map(|(parent, _)| parent))
        .collect();
    let top = folders.iter().filter(|f| depth(f) == 1).count() + parents.len();
    assert!(top <= 25, "{top} folders in the code root");
}

#[test]
fn a_level_of_folders_only_is_left_out_where_the_folder_around_it_has_room() {
    let out = areas(2, 3);
    assert!(out.iter().all(|f| f.matches('/').count() == 1), "{out:?}");
    assert_eq!(out.iter().collect::<BTreeSet<_>>().len(), 6);
}

#[test]
fn a_new_file_goes_where_the_files_it_is_tied_to_are() {
    let fixed = [
        Some("src/net/http"),
        Some("src/net/http"),
        Some("src/ui"),
        None,
    ];
    let out = plan(4, &[(3, 0), (1, 3), (3, 2)], &fixed);
    assert_eq!(
        out,
        ["src/net/http", "src/net/http", "src/ui", "src/net/http"]
    );
}

#[test]
fn a_file_everything_refers_to_says_little_about_where_a_new_file_goes() {
    // File 0 is used by every file; file 1 only by the new one.
    let mut fixed = vec![Some("src/common"), Some("src/ui")];
    fixed.extend([Some("src/other"); 10]);
    fixed.push(None);
    let mut links: Vec<(usize, usize)> = (1..13).map(|i| (i, 0)).collect();
    links.push((12, 1));
    assert_eq!(plan(13, &links, &fixed)[12], "src/ui");
}

#[test]
fn a_new_file_tied_only_to_another_new_file_follows_it() {
    let fixed = [Some("src/net"), None, None, None];
    let out = plan(4, &[(1, 0), (2, 1)], &fixed);
    assert_eq!(out, ["src/net", "src/net", "src/net", "src"]);
}

#[test]
fn many_new_files_tied_to_each_other_get_a_folder_beside_what_they_serve() {
    let mut fixed = vec![Some("src/net"); 3];
    fixed.extend([None; 12]);
    let mut links = knot_links(3, 12);
    links.push((0, 3));
    let out = plan(15, &links, &fixed);
    assert!(out[3].starts_with("src/net/file-"), "{out:?}");
    assert!(out[3..].iter().all(|f| *f == out[3]), "{out:?}");
}

#[test]
fn sibling_folders_have_different_names() {
    let mut links = Vec::new();
    for r in 0..3 {
        links.extend(knot_links(r * 20, 20));
    }
    let stems = vec!["same".to_string(); 60];
    let out = plan_folders(&FolderPlan {
        links: &FileLinks::new(60, &links),
        stems: &stems,
        fixed: &[None; 60],
    });
    assert_ne!(out[1], out[21]);
    assert_ne!(out[21], out[41]);
}
