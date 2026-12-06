# exp277 — the core-crate duplicates that waited on the placement branch

STATUS: BUILT, GATED (`cargo dev check`, all 14 stages) and proven
byte-identical on one real hop with the stub model. Not merged. Branch
`exp277-core-dedup-leftovers`, cut from main at 319f34591.

exp274 gave duplicated helpers in `crates/humanify-ag-core` one owner each
but left the copies under `place/`, `unpack/` and `naming/module_names*`,
which another branch was editing. That branch is merged; this finishes the
list. Nothing here changes output.

## Totals

| | lines |
| --- | --- |
| removed / added, whole branch (code commit) | 391 / 302 (net -89) |
| code and comments, non-test | -159 |
| tests | +68 |
| `docs/responsibility.md` | 7 rows changed, 2 added |

The clone census went from 24 unreviewed groups to 23.

## Proof that nothing changed

Main's binary (319f34591) against this branch's (7b14d7ff5), stub model,
library index 4736dcfa, own packages set. Both ran Claude Code 2.1.286
with one 2.1.285 tree (made cold by main's binary) as the previous tree.

| check | result |
| --- | --- |
| `diff -rq` of the two output trees, `.humanify` included | 0 files differ, 3,810 files each |
| exit codes | 0 and 0 |
| `diag.json`, 9,213,418 values | 1 differs: the timestamp |
| `stats.json` | 29 lines differ: call timings, the stub's port, the config file's path and hash; every count is equal |

## What was done

| finding | result | non-test lines |
| --- | --- | --- |
| 12 what a statement declares | done: the module namer's evidence reads the fossil reader's `declared_idents`; the chunk linker uses oxc's symbol walk | -45 |
| 13 dispatch wrappers | done for three of four: one `PlainDispatcher` sends the vendor, split and tree-reviser calls | -4 |
| 17 ESTree JSON accessors | done: one span reader, one JSON paren strip, oxc's own paren strip on the typed side | -40 |
| 19 dead options | done: `NamingConfig::source_map` is gone | -12 |
| 24 word helpers and counters | done: one ordered-count `bump` for thirteen copies; one lower-upper splitter | -55 |
| 18 identifier checks (exp274 leftover) | done: the three loose (Unicode letter) copies call one function | -8 |
| 22 sha256 helpers (exp274 leftover) | done: the layout checksum and the module content key call the shared helper | -5 |

The per-finding lines are estimates from the per-file counts; several files
carry more than one finding.

## What was left, and why

- **Finding 13, the sweep.** `sweep_call` builds the prompts and writes a
  sweep row with its targets and anchor. It shares nothing with a plain
  call but the log, so it stays.
- **Finding 13, the failure counters.** Each namer still counts its own
  failed batches. They feed four separate fields of `providerErrors`, and
  the split namer counts a missing answer as a failure, so one shared
  counter could change a number.
- **Finding 13, the tree reviser's row.** It is still written by the split
  stage after the split, because the split namer holds the log while the
  reviser runs. The row order is as before.
- **Finding 12, the post-split reconcile's `top_level_names`.** It counts
  parameters, labels and for-in/of targets; a different question.
- **Finding 17, inline `start` reads.** The walks that read `start` from a
  field map while visiting a node were left; `libindex::units::span_of`
  answers 0 for a missing field and was left.
- **Finding 19.** `ReconcileOptions::apply` is read by the frozen reconcile
  cases ("dry"). `KPI_STATEMENT` still needs a decision (see exp274).
- **Finding 22.** The chunk linker keeps raw digest bytes and feeds its
  hasher piece by piece; the hex helper does not fit.
- **Finding 24.** `camel_words`, `lower_camel` and `to_camel_case` follow
  three different rules and were left.

## Notes

- The JSON paren strip in the placement cluster indexed the inner
  expression; the shared one stops at a paren node with none. A paren node
  always has one.
- The statement aligner's span read cut a position to 32 bits; the shared
  one answers "none" above 32 bits. No input is that large.
- Main moved after the branch point (a harness-only merge). The baseline
  binary is the branch point's.
