//! The pipeline's selection records — the selection itself is
//! `humanify_ag_core::toolchain`.

/// The stats file's `selection` block.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSelectionRecord {
    pub bundler: String,
    pub bundler_tier: String,
    pub minifier: String,
    pub unpack_adapter: String,
}

/// One row of the run's TOOLCHAIN (`humanify_ag_core::toolchain`): which
/// plugin piece the run used, what was chosen, and why ("flag",
/// "detected", "fallback", "only-implementation"). The stats file's
/// `toolchain` block is the list of them, in pipeline order.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolchainPieceRecord {
    pub piece: String,
    pub choice: String,
    pub reason: String,
}
