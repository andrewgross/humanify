//! Where a span of the source stands in the text its edits render to.

use oxc_span::Span;

use super::{GeneratedPositions, Replacement};

fn edit(start: u32, end: u32, text: &str) -> Replacement {
    Replacement {
        span: Span::new(start, end),
        text: text.to_string(),
    }
}

/// The rule read edit by edit: one that ends before the span moves both
/// ends, one inside it moves its end.
fn edit_by_edit(edits: &[Replacement], start: u32, end: u32) -> (u32, u32) {
    let (mut s, mut e) = (i64::from(start), i64::from(end));
    for r in edits {
        let delta = r.text.len() as i64 - i64::from(r.span.end - r.span.start);
        if r.span.end <= start {
            s += delta;
            e += delta;
        } else if r.span.end <= end {
            e += delta;
        }
    }
    (s.max(0) as u32, e.max(0) as u32)
}

/// Growing, shrinking and equal edits, out of order, touching a span's
/// ends, two that end at one place, and none.
#[test]
fn a_span_moves_as_it_does_edit_by_edit() {
    let lists = [
        Vec::new(),
        vec![edit(4, 6, "longer")],
        vec![
            edit(10, 14, "x"),
            edit(0, 2, "abc"),
            edit(14, 14, "inserted"),
            edit(5, 6, "same!"),
            edit(18, 20, "ab"),
        ],
    ];
    for edits in &lists {
        let positions = GeneratedPositions::of(edits);
        for start in 0..24 {
            for end in start..24 {
                let expected = edit_by_edit(edits, start, end);
                assert_eq!(positions.span(start, end), expected, "{start}..{end}");
            }
        }
    }
}
