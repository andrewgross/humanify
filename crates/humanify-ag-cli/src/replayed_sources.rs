// The build script includes this file too, so it holds plain items only.

/// The code that runs only after the naming, by path under `crates/`: each
/// names `<path>.rs` and every file under `<path>/`. A change to any other
/// source file refuses a saved state (enforced: `replay::Identity`), and no
/// other source file may name one of these modules (enforced:
/// `replay_test`).
pub const REPLAYED: &[&str] = &[
    "humanify-ag-cli/src/layout_stage",
    "humanify-ag-cli/src/split_stage",
    "humanify-ag-core/src/emit/align",
    "humanify-ag-core/src/emit/cjs",
    "humanify-ag-core/src/emit/cycle_guard",
    "humanify-ag-core/src/emit/entry_order",
    "humanify-ag-core/src/emit/import_alias",
    "humanify-ag-core/src/emit/review",
    "humanify-ag-core/src/emit/stable_split",
    "humanify-ag-core/src/emit/startup_place",
    "humanify-ag-core/src/emit/substitutions",
    "humanify-ag-core/src/finish/alias_restore",
    "humanify-ag-core/src/finish/carry",
    "humanify-ag-core/src/finish/driver",
    "humanify-ag-core/src/finish/export_names",
    "humanify-ag-core/src/finish/library_names",
    "humanify-ag-core/src/finish/reconcile",
    "humanify-ag-core/src/finish/using",
    "humanify-ag-core/src/finish/vendor_inherit",
    "humanify-ag-core/src/layout_record/agree",
    "humanify-ag-core/src/layout_record/write",
    "humanify-ag-core/src/place/anchor",
    "humanify-ag-core/src/place/assign/bundler_helpers",
    "humanify-ag-core/src/place/assign/cluster",
    "humanify-ag-core/src/place/assign/cold_files",
    "humanify-ag-core/src/place/assign/folders",
    "humanify-ag-core/src/place/assign/fossil",
    "humanify-ag-core/src/place/assign/fossil_match",
    "humanify-ag-core/src/place/assign/tokens",
    "humanify-ag-core/src/place/declared",
    "humanify-ag-core/src/place/placement_dump",
    "humanify-ag-core/src/place/prior_moves",
    "humanify-ag-core/src/place/tiers",
    "humanify-ag-core/src/place/trail",
];

/// A file under a [`REPLAYED`] path that earlier code uses as well.
pub const NOT_REPLAYED: &[&str] = &["humanify-ag-core/src/emit/cjs/babel"];

fn under(path: &str, module: &str) -> bool {
    path.strip_prefix(module)
        .is_some_and(|rest| rest == ".rs" || rest.starts_with('/'))
}

/// Whether the source file at `path` (under `crates/`) runs only after the
/// naming.
pub fn is_replayed(path: &str) -> bool {
    let any = |modules: &[&str]| modules.iter().any(|m| under(path, m));
    any(REPLAYED) && !any(NOT_REPLAYED)
}
