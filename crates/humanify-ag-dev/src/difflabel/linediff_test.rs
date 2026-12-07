use super::{changed_at_most, flags};
use crate::runners::tree_diff::LINE_DIFF_FLAGS;

fn text(lines: &[&str]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

#[test]
fn equal_texts_change_nothing() {
    let a = text(&["one", "two", "}", "three", "}"]);
    assert_eq!(changed_at_most(&a, &a), 0);
}

#[test]
fn an_edit_between_kept_lines_is_bounded_by_its_own_lines() {
    let a = text(&["one", "}", "two", "old", "}", "three", "}"]);
    let b = text(&["one", "}", "two", "new", "newer", "}", "three", "}"]);
    assert_eq!(changed_at_most(&a, &b), 3);
}

#[test]
fn a_block_that_changed_places_is_counted_on_both_sides() {
    let a = text(&["a1", "a2", "a3", "b1", "b2"]);
    let b = text(&["b1", "b2", "a1", "a2", "a3"]);
    assert_eq!(changed_at_most(&a, &b), 4);
}

#[test]
fn texts_with_no_line_in_common_change_every_line() {
    assert_eq!(changed_at_most(&text(&["a", "b"]), &text(&["c"])), 3);
}

#[test]
fn the_minimal_diff_is_used_up_to_the_limit_and_the_plain_one_above() {
    let a = text(&["one", "two", "three"]);
    let b = text(&["one", "2", "three"]);
    assert_eq!(flags(&a, &b, 2), Some(LINE_DIFF_FLAGS));
    assert_eq!(flags(&a, &b, 1), None);
}
