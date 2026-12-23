use super::{FILE_BYTES, LongFile};

/// `groups` runs of `each` statements of `size` bytes; every statement of
/// a run refers to every other one of it.
fn groups(groups: usize, each: usize, size: u32) -> LongFile {
    let mut references = Vec::new();
    for g in 0..groups {
        for a in 0..each {
            references.extend((0..a).map(|b| (g * each + a, g * each + b)));
        }
    }
    LongFile {
        sizes: vec![size; groups * each],
        references,
        joined: Vec::new(),
    }
}

#[test]
fn a_long_file_is_cut_between_the_groups_that_refer_to_each_other() {
    // Groups of 24,000 bytes: near the size a cut aims at, not on it.
    assert_eq!(groups(4, 6, 4_000).cuts(), [6, 12, 18]);
}

#[test]
fn a_file_of_a_reasonable_size_stays_whole() {
    assert!(groups(2, 5, 4_000).cuts().is_empty());
}

#[test]
fn code_without_any_reference_is_cut_by_size() {
    let file = LongFile {
        sizes: vec![1_000; 84],
        references: Vec::new(),
        joined: Vec::new(),
    };
    assert_eq!(file.cuts(), [28, 56]);
}

#[test]
fn one_huge_statement_is_a_file_of_its_own() {
    let mut file = groups(1, 3, FILE_BYTES);
    file.references.clear();
    file.sizes[1] = 10 * FILE_BYTES;
    assert_eq!(file.cuts(), [1, 2]);
}

#[test]
fn joined_statements_are_never_parted() {
    let mut file = groups(4, 6, 4_000);
    file.joined.push((5, 6));
    let cuts = file.cuts();
    assert!(!cuts.contains(&6), "{cuts:?}");
    assert!(!cuts.is_empty());
}

#[test]
fn statements_that_cannot_be_parted_stay_together_whatever_their_size() {
    let mut file = groups(1, 4, FILE_BYTES);
    file.joined.push((0, 3));
    assert!(file.cuts().is_empty());
}

#[test]
fn a_run_does_not_grow_to_twice_the_size_to_save_a_few_references() {
    // Two halves of the size a cut aims at, ten references between them.
    let sizes = vec![FILE_BYTES / 4; 8];
    let references = (0..10).map(|k| (k % 4, 4 + k % 4)).collect();
    let file = LongFile {
        sizes,
        references,
        joined: Vec::new(),
    };
    assert_eq!(file.cuts().len(), 1);
}
