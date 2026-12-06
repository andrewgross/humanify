//! As-of version selection, from a RECORDED packument (no network):
//! `testdata/ms.packument.json` is `npm view ms time versions --json`, recorded
//! once.

use super::asof::{
    Packument, VersionPolicy, grace_cutoff, normalize_time, parse_as_of, select_versions,
};

fn ms() -> Packument {
    Packument::from_json(include_str!("../testdata/ms.packument.json")).expect("fixture")
}

fn picked(as_of: &str, pins: &[&str]) -> Vec<(String, String)> {
    let pins: Vec<String> = pins.iter().map(|s| (*s).to_string()).collect();
    select_versions(
        &ms(),
        &parse_as_of(as_of).expect("date"),
        &pins,
        VersionPolicy::AsOf,
    )
    .selected
    .into_iter()
    .map(|s| (s.role, s.version))
    .collect()
}

fn pair(role: &str, v: &str) -> (String, String) {
    (role.to_string(), v.to_string())
}

#[test]
fn a_date_means_the_end_of_that_utc_day() {
    assert_eq!(
        parse_as_of("2020-12-08").expect("date"),
        "2020-12-08T23:59:59.999Z"
    );
    assert_eq!(
        parse_as_of("2020-12-08T13:00:00Z").expect("time"),
        "2020-12-08T13:00:00.000Z"
    );
    assert!(parse_as_of("12/08/2020").is_err());
    assert_eq!(
        normalize_time("2017-03-19T21:43:15.128Z").as_deref(),
        Some("2017-03-19T21:43:15.128Z")
    );
}

#[test]
fn the_latest_today_is_the_highest_stable_version_with_its_neighbours() {
    assert_eq!(
        picked("2026-10-11", &[]),
        vec![
            pair("latest", "2.1.3"),
            pair("patch", "2.1.2"),
            pair("major-1", "1.0.0"),
            pair("major-2", "0.7.3"),
        ]
    );
}

#[test]
fn an_as_of_date_before_a_release_excludes_it() {
    // 2.1.3 was published 2020-12-08T13:54:35Z.
    let plan = select_versions(
        &ms(),
        &parse_as_of("2020-12-01").expect("date"),
        &[],
        VersionPolicy::AsOf,
    );
    let versions: Vec<&str> = plan.selected.iter().map(|s| s.version.as_str()).collect();
    assert_eq!(versions, ["2.1.2", "2.1.1", "1.0.0", "0.7.3"]);
    assert!(
        plan.refused
            .iter()
            .any(|r| r.version == "2.1.3" && r.reason == "published-after-as-of"),
        "{:?}",
        plan.refused
    );
    // The same day, an hour after it: admitted.
    assert_eq!(
        picked("2020-12-08T14:00:00Z", &[])[0],
        pair("latest", "2.1.3")
    );
}

#[test]
fn every_selected_version_was_published_on_or_before_the_date() {
    let as_of = parse_as_of("2017-06-01").expect("date");
    let plan = select_versions(&ms(), &as_of, &[], VersionPolicy::AsOf);
    assert_eq!(plan.selected[0].version, "2.0.0");
    assert!(plan.selected.iter().all(|s| s.published <= as_of));
}

#[test]
fn prereleases_are_never_chosen_by_the_policy() {
    // 3.0.0-canary.* and 4.0.0-nightly.* exist today; 2.1.3 stays latest.
    assert_eq!(picked("2026-10-11", &[])[0], pair("latest", "2.1.3"));
}

#[test]
fn a_pinned_version_is_indexed_only_if_it_existed_at_the_date() {
    let got = picked("2019-01-01", &["0.7.1"]);
    assert!(got.contains(&pair("pinned", "0.7.1")), "{got:?}");
    let plan = select_versions(
        &ms(),
        &parse_as_of("2019-01-01").expect("date"),
        &["2.1.3".to_string(), "9.9.9".to_string()],
        VersionPolicy::AsOf,
    );
    assert!(plan.selected.iter().all(|s| s.version != "2.1.3"));
    let reasons: Vec<(&str, &str)> = plan
        .refused
        .iter()
        .map(|r| (r.version.as_str(), r.reason.as_str()))
        .collect();
    assert!(
        reasons.contains(&("2.1.3", "published-after-as-of")),
        "{reasons:?}"
    );
    assert!(
        reasons.contains(&("9.9.9", "not-in-registry")),
        "{reasons:?}"
    );
}

#[test]
fn an_unpublished_version_cannot_be_indexed() {
    let p = Packument::from_json(
        r#"{"name":"x","time":{"created":"2020-01-01T00:00:00.000Z","1.0.0":"2020-01-01T00:00:00.000Z","1.1.0":"2020-02-01T00:00:00.000Z"},"versions":["1.0.0"]}"#,
    )
    .expect("json");
    let plan = select_versions(
        &p,
        &parse_as_of("2021-01-01").expect("date"),
        &[],
        VersionPolicy::AsOf,
    );
    let versions: Vec<&str> = plan.selected.iter().map(|s| s.version.as_str()).collect();
    assert_eq!(versions, ["1.0.0"]);
    assert!(
        plan.refused
            .iter()
            .any(|r| r.version == "1.1.0" && r.reason == "unpublished")
    );
}

#[test]
fn for_zero_x_the_minor_plays_the_major() {
    let p = Packument::from_json(
        r#"{"name":"z","time":{"0.1.0":"2020-01-01T00:00:00.000Z","0.1.1":"2020-01-02T00:00:00.000Z","0.2.0":"2020-02-01T00:00:00.000Z","0.3.0":"2020-03-01T00:00:00.000Z","0.3.1":"2020-03-02T00:00:00.000Z"},"versions":["0.1.0","0.1.1","0.2.0","0.3.0","0.3.1"]}"#,
    )
    .expect("json");
    let plan = select_versions(
        &p,
        &parse_as_of("2021-01-01").expect("date"),
        &[],
        VersionPolicy::AsOf,
    );
    let got: Vec<(&str, &str)> = plan
        .selected
        .iter()
        .map(|s| (s.role.as_str(), s.version.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("latest", "0.3.1"),
            ("patch", "0.3.0"),
            ("major-1", "0.2.0"),
            ("major-2", "0.1.1")
        ]
    );
}

#[test]
fn year_all_plus_minor_is_every_recent_release_and_each_older_minors_latest_patch() {
    let plan = select_versions(
        &ms(),
        &parse_as_of("2017-12-31").expect("date"),
        &[],
        VersionPolicy::YearAllMinor,
    );
    let got: Vec<(String, String)> = plan
        .selected
        .into_iter()
        .map(|s| (s.role, s.version))
        .collect();
    assert_eq!(
        got,
        vec![
            // published during 2017
            pair("recent", "2.1.1"),
            pair("recent", "2.1.0"),
            pair("recent", "2.0.0"),
            pair("recent", "1.0.0"),
            pair("recent", "0.7.3"),
            // older minors: their latest patch
            pair("minor", "0.6.2"),
            pair("minor", "0.5.1"),
            pair("minor", "0.4.0"),
            pair("minor", "0.3.0"),
            pair("minor", "0.2.0"),
            pair("minor", "0.1.0"),
        ]
    );
}

#[test]
fn the_policies_are_named_in_the_spec() {
    let named = |s: &str| VersionPolicy::from_name(s);
    assert_eq!(named("as-of"), Some(VersionPolicy::AsOf));
    assert_eq!(named("year-all+minor"), Some(VersionPolicy::YearAllMinor));
    assert_eq!(named("year-all+major"), Some(VersionPolicy::YearAllMajor));
    assert_eq!(
        named("year-last12+major4"),
        Some(VersionPolicy::YearLast {
            recent: 12,
            lines: 4
        })
    );
    // the line cap defaults to 4 (tail_pins')
    assert_eq!(
        named("year-last12+major"),
        Some(VersionPolicy::YearLast {
            recent: 12,
            lines: 4
        })
    );
    assert_eq!(named("latest-200"), Some(VersionPolicy::Latest(200)));
    assert_eq!(named("latest"), Some(VersionPolicy::Latest(1)));
    assert_eq!(named("year-last"), None);
    assert_eq!(named("year-last12"), None);
    assert_eq!(named("year-last12+majorx"), None);
    assert_eq!(named("latest-x"), None);
}

#[test]
fn year_all_plus_major_takes_every_release_of_the_year_and_every_older_line_top() {
    let plan = select_versions(
        &ms(),
        &parse_as_of("2017-12-31").expect("date"),
        &[],
        VersionPolicy::YearAllMajor,
    );
    let got: Vec<(String, String)> = plan
        .selected
        .into_iter()
        .map(|s| (s.role, s.version))
        .collect();
    assert_eq!(
        got,
        vec![
            // every release of the last year
            pair("recent", "2.1.1"),
            pair("recent", "2.1.0"),
            pair("recent", "2.0.0"),
            pair("recent", "1.0.0"),
            pair("recent", "0.7.3"),
            // the newest of every older line — majors, 0.x minors
            pair("major", "0.6.2"),
            pair("major", "0.5.1"),
            pair("major", "0.4.0"),
            pair("major", "0.3.0"),
            pair("major", "0.2.0"),
            pair("major", "0.1.0"),
        ]
    );
}

#[test]
fn year_all_plus_major_unbounded_covers_ancient_lines_and_caps_at_nothing() {
    // the same package a year with no releases: every line's top, however old
    let plan = select_versions(
        &ms(),
        &parse_as_of("2026-10-11").expect("date"),
        &[],
        VersionPolicy::YearAllMajor,
    );
    let got: Vec<(String, String)> = plan
        .selected
        .into_iter()
        .map(|s| (s.role, s.version))
        .collect();
    assert_eq!(
        got,
        vec![
            pair("major", "2.1.3"),
            pair("major", "1.0.0"),
            pair("major", "0.7.3"),
            pair("major", "0.6.2"),
            pair("major", "0.5.1"),
            pair("major", "0.4.0"),
            pair("major", "0.3.0"),
            pair("major", "0.2.0"),
            pair("major", "0.1.0"),
        ]
    );
}

#[test]
fn year_last_caps_the_recent_releases_and_the_line_tops() {
    let got = |recent: usize, lines: usize| {
        select_versions(
            &ms(),
            &parse_as_of("2017-12-31").expect("date"),
            &[],
            VersionPolicy::YearLast { recent, lines },
        )
        .selected
        .into_iter()
        .map(|s| (s.role, s.version))
        .collect::<Vec<_>>()
    };
    // twelve in the year (there are five), four lines
    assert_eq!(
        got(12, 4),
        vec![
            pair("recent", "2.1.1"),
            pair("recent", "2.1.0"),
            pair("recent", "2.0.0"),
            pair("recent", "1.0.0"),
            pair("recent", "0.7.3"),
            pair("major", "0.6.2"),
        ]
    );
    // two in the year, four lines
    assert_eq!(
        got(2, 4),
        vec![
            pair("recent", "2.1.1"),
            pair("recent", "2.1.0"),
            pair("major", "1.0.0"),
            pair("major", "0.7.3"),
            pair("major", "0.6.2"),
        ]
    );
    // two in the year, one line
    assert_eq!(
        got(2, 1),
        vec![pair("recent", "2.1.1"), pair("recent", "2.1.0"),]
    );
}

#[test]
fn latest_n_takes_the_newest_n_stable_versions() {
    let got = |n: usize| {
        select_versions(
            &ms(),
            &parse_as_of("2017-12-31").expect("date"),
            &[],
            VersionPolicy::Latest(n),
        )
        .selected
        .into_iter()
        .map(|s| (s.role, s.version))
        .collect::<Vec<_>>()
    };
    assert_eq!(
        got(2),
        vec![pair("latest", "2.1.1"), pair("latest", "2.1.0")]
    );
    assert_eq!(got(1), vec![pair("latest", "2.1.1")]);
    // a package with fewer versions than n: all of them
    assert_eq!(got(50).len(), 17);
}

#[test]
fn recent_months_takes_every_release_of_the_window_and_always_the_newest() {
    let got = |as_of: &str, months: u32| {
        select_versions(
            &ms(),
            &parse_as_of(as_of).expect("date"),
            &[],
            VersionPolicy::Recent { months },
        )
        .selected
        .into_iter()
        .map(|s| (s.role, s.version))
        .collect::<Vec<_>>()
    };
    // six months before the end of 2017: the two November releases
    assert_eq!(
        got("2017-12-31", 6),
        vec![pair("recent", "2.1.1"), pair("recent", "2.1.0")]
    );
    // nine months reaches May's 2.0.0, not March's 1.0.0
    assert_eq!(
        got("2017-12-31", 9),
        vec![
            pair("recent", "2.1.1"),
            pair("recent", "2.1.0"),
            pair("recent", "2.0.0")
        ]
    );
    // the window crosses a year boundary: mid-September 2017 to mid-March 2018
    assert_eq!(
        got("2018-03-15", 6),
        vec![pair("recent", "2.1.1"), pair("recent", "2.1.0")]
    );
    // nothing released in the window: the package keeps its newest
    // version, so a quiet package never drops out of the index
    assert_eq!(got("2019-12-31", 6), vec![pair("latest", "2.1.2")]);
}

#[test]
fn recent_months_is_named_in_the_spec() {
    let named = |s: &str| VersionPolicy::from_name(s);
    assert_eq!(
        named("recent-6mo"),
        Some(VersionPolicy::Recent { months: 6 })
    );
    assert_eq!(
        VersionPolicy::Recent { months: 6 }.name(),
        "recent-6mo".to_string()
    );
    assert_eq!(named("recent-0mo"), None);
    assert_eq!(named("recent-6"), None);
    assert_eq!(named("recent-xmo"), None);
}

#[test]
fn the_grace_cutoff_is_one_hour_later_and_carries_across_days_months_and_years() {
    // a monorepo release publishes its packages seconds apart, so a
    // package's exact pin on a sibling can be LATER than its own publish
    // time (s3-presigned-post 3.1038.0 at 20:10:59.707, client-s3
    // 3.1038.0 at 20:11:00.632)
    assert_eq!(
        grace_cutoff("2026-04-27T20:10:59.707Z").as_deref(),
        Some("2026-04-27T21:10:59.707Z")
    );
    assert_eq!(
        grace_cutoff("2024-02-28T23:30:00.000Z").as_deref(),
        Some("2024-02-29T00:30:00.000Z")
    );
    assert_eq!(
        grace_cutoff("2023-02-28T23:30:00.000Z").as_deref(),
        Some("2023-03-01T00:30:00.000Z")
    );
    assert_eq!(
        grace_cutoff("2025-12-31T23:59:59.999Z").as_deref(),
        Some("2026-01-01T00:59:59.999Z")
    );
    assert_eq!(grace_cutoff("yesterday"), None);
}

#[test]
fn every_k_takes_every_kth_release_back_from_the_newest() {
    let got = |k: usize| {
        select_versions(
            &ms(),
            &parse_as_of("2019-12-31").expect("date"),
            &[],
            VersionPolicy::Every(k),
        )
        .selected
        .into_iter()
        .map(|s| (s.role, s.version))
        .collect::<Vec<_>>()
    };
    // 18 releases admitted (2.1.2 … 0.1.0): positions 0, 5, 10, 15
    assert_eq!(
        got(5),
        vec![
            pair("every", "2.1.2"),
            pair("every", "0.7.3"),
            pair("every", "0.6.1"),
            pair("every", "0.3.0")
        ]
    );
    assert_eq!(got(1).len(), 18);
}

#[test]
fn every_k_is_named_in_the_spec() {
    assert_eq!(
        VersionPolicy::from_name("every-5"),
        Some(VersionPolicy::Every(5))
    );
    assert_eq!(VersionPolicy::Every(5).name(), "every-5");
    assert_eq!(VersionPolicy::from_name("every-0"), None);
    assert_eq!(VersionPolicy::from_name("every-x"), None);
}

#[test]
fn min_dwell_skips_releases_a_higher_one_of_their_major_replaced_quickly() {
    let got = |days: u32| {
        select_versions(
            &ms(),
            &parse_as_of("2019-12-31").expect("date"),
            &[],
            VersionPolicy::MinDwell { days },
        )
        .selected
        .into_iter()
        .map(|s| s.version)
        .collect::<Vec<_>>()
    };
    // 2.1.0 was replaced by 2.1.1 the same afternoon; 0.2.0 by 0.3.0 four
    // days later. Each major's newest (2.1.2, 1.0.0, 0.7.3) always stays.
    assert_eq!(
        got(7),
        [
            "2.1.2", "2.1.1", "2.0.0", "1.0.0", "0.7.3", "0.7.2", "0.7.1", "0.7.0", "0.6.2",
            "0.6.1", "0.6.0", "0.5.1", "0.5.0", "0.4.0", "0.3.0", "0.1.0"
        ]
    );
    // a month: 0.5.1 (19 days) and 0.4.0 (19 days) go too
    assert_eq!(
        got(30),
        [
            "2.1.2", "2.1.1", "2.0.0", "1.0.0", "0.7.3", "0.7.2", "0.7.1", "0.7.0", "0.6.2",
            "0.6.1", "0.6.0", "0.5.0", "0.3.0", "0.1.0"
        ]
    );
}

#[test]
fn min_dwell_is_named_in_the_spec() {
    assert_eq!(
        VersionPolicy::from_name("min-dwell-7d"),
        Some(VersionPolicy::MinDwell { days: 7 })
    );
    assert_eq!(VersionPolicy::MinDwell { days: 7 }.name(), "min-dwell-7d");
    assert_eq!(VersionPolicy::from_name("min-dwell-0d"), None);
    assert_eq!(VersionPolicy::from_name("min-dwell-7"), None);
}
