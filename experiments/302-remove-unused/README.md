# exp302 — remove code nothing runs

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
commit). Deletions only; the product writes the same bytes. Not merged.
Branch `exp302-remove-unused`.

## Totals

About 13,000 lines removed (13,052 deleted, 383 added), in six commits.

| item | what went | lines (+ / -) |
| --- | --- | ---: |
| 1 | the truth-layer builders and `cargo dev library layers` | +117 / -6,249 |
| 2 | `humanify-ag match`, `unpack`, `format`, `--perf-simulate-llm-latency` | +70 / -3,552 |
| 3 | old-baseline support in `cargo dev eval neutrality` | +84 / -351 |
| 4 | the library lookup and discovery config keys (all but `agreement`) | +59 / -1,510 |
| 5 | the `--rename-ledger` diagnostic | +44 / -1,341 |
| 6 | the `KPI_STATEMENT` hash form | +9 / -49 |

Proof that output did not change: every gate run passed `e2e`, which
runs the release binary on the 27 committed fixture pairs, twice, and
holds all 108 launches equal to `dev/eval/goldens/e2e.golden.txt`. No
e2e golden changed in any commit. The help goldens and
`humanify.example.toml` changed only by the removed flags and keys.

## What each item removed

1. The library truth layers are frozen files the scorer reads. The code
   that rebuilt them (the acorn tokenizer port, `tokens14`, `mapdefect14`,
   `misattr13`, `copies2`, `chained`, `origins`, the `layers` driver, and
   the `--layers` and `--units` harness keys) had no other caller. The
   layers can no longer be rebuilt from scratch. `library npm` keeps the
   two marker-region helpers it used; `library corpus freeze` now checks
   the manifest only, not a re-built origin layer. The dev crate no
   longer depends on `oxc_regular_expression`.
2. The three product verbs and the latency simulator had no caller. The
   formatter (used by the pipeline and `format-check`) and the unpack
   adapters (used by the pipeline and `discover`) stay. `discover` now
   owns its error type. The unpack verb's recording namer and the vendor
   entry's run-only name source went with the verb that read them.
3. `eval neutrality` no longer launches a baseline binary that takes no
   `--config` file, and `build-bin` no longer builds the older
   `humanify-cli` crate: a ref without `crates/humanify-ag-cli` is
   refused. The `--help` probe that told the two apart is gone, so the
   neutrality launch goldens lost their `--help` lines; three goldens of
   the removed cases were deleted.
4. Every run used the shipped library settings. The 27 `[library.discovery]`
   keys, the two `[library.lookup.targeted]` keys and every
   `[library.lookup]` key except `agreement` are gone, with their copies
   in the CLI config. `agreement` stays: `cargo dev library score --rule
   agreement|structural` sets it.
5. The rename ledger, its writer, `apply.mjs` and the per-pass plumbing.
   Turning it on had switched the family permute off, so it never
   described a normal run.
6. `KPI_STATEMENT` belonged to the retired statement-hash scorer. No
   stored hash or version used it. `NamingConfig::source_map` and the
   `_session_id` parameter were already gone before this branch; only
   stale comments about `sourceMap` remained, and those were removed with
   item 5.

## What was left, and why

- Item 4 is partial. The core still has `DiscoveryOptions` (27 fields),
  `LookupRules`, the call-context rules and the terser-slice modes, with
  their never-on branches. The discovery and lookup unit tests (about 40
  of them) are written against the all-off engine and switch one guard on
  at a time. With every guard always on, most of them need new fixtures:
  the shipped thresholds are larger than the fixtures (for example,
  context presence only applies to a module group of about 5 KB or more
  under the shipped slack). That rewrite is its own piece of work.
- `rename::validated::ledger` had one other user, the fallback name's
  shape hash, which only needed `sha256_hex`; it now reads that from
  `humanify_ag_model::hash_keys` directly.

## Gate

Every commit: shims, no-private-addresses, rust:fmt, rust:clippy,
census:concurrency, census:effects, census:comments, rust:unit, rust:doc,
rust:build, format-golden and e2e PASS; census:clones REVIEW (advisory,
the same groups as on main).
