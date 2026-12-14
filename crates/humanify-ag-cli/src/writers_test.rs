//! The run-artifact writers' red tests (the byte-gated formats live in
//! vectors_test.rs).

fn placement_tiers_by_count() -> Vec<(String, u64)> {
    humanify_ag_core::place::tiers::PLACEMENT_TIERS
        .iter()
        .enumerate()
        .map(|(i, t)| (t.name().to_string(), (i as u64) * 7))
        .collect()
}

/// The two in-tree records keep their bytes: `.humanify/stage-hashes.json`
/// (indent 2, trailing newline) and `.humanify/placement-stats.json`
/// (indent 2, no trailing newline, `byTier` in the placement registry's
/// order). A changed byte here changes every written tree.
#[test]
fn the_in_tree_records_keep_their_bytes() {
    assert_eq!(
        crate::writers::STAGE_HASHES_PATH,
        ".humanify/stage-hashes.json"
    );
    assert_eq!(
        crate::writers::PLACEMENT_STATS_PATH,
        ".humanify/placement-stats.json"
    );
    assert_eq!(
        crate::writers::stage_hashes_text(&crate::writers::StageHashes {
            after_naming: "e45d254255d266fa".into(),
            after_placement: "253ca5dceb1d0254".into(),
        }),
        "{\n  \"afterNaming\": \"e45d254255d266fa\",\n  \"afterPlacement\": \"253ca5dceb1d0254\"\n}\n"
    );
    let placement = crate::writers::placement_stats_text(&crate::writers::PlacementStats {
        statements: 22425,
        files: 3567,
        folders: 533,
        inherited: 0,
        residue_locality: 12,
        by_tier: placement_tiers_by_count().into(),
        prior_placement: None,
        startup_places: None,
    });
    let by_tier: String = placement_tiers_by_count()
        .iter()
        .map(|(t, n)| format!("    \"{t}\": {n}"))
        .collect::<Vec<_>>()
        .join(",\n");
    assert_eq!(
        placement,
        format!(
            "{{\n  \"statements\": 22425,\n  \"files\": 3567,\n  \"folders\": 533,\n  \
\"inherited\": 0,\n  \"residueLocality\": 12,\n  \"byTier\": {{\n{by_tier}\n  }}\n}}"
        )
    );
}
