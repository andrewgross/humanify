# exp273 — test and harness cleanup

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages, after every
batch of commits). Branch `exp273-test-harness-cleanup`, not merged.
Pipeline output is unchanged: the e2e golden and the format golden hold
without an edit. Nothing here was run on a real-LLM eval; nothing here
changes what the pipeline writes.

The work carries out the test and harness findings of the code review
of main at 5751932e8, re-checked against main at 4a7fd0be0.

## Totals

Against main (`git diff --shortstat main`, before this README): 71 files
changed, 710 lines added, 8,408 removed. Of the removed lines, 3,422 are
one JSON fixture and 4,948 are under `crates/`.

Rust lines per crate, production and test (test: `*_test.rs`, `tests/`):

| crate | production before | after | change | test before | after | change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| humanify-ag-core | 109,408 | 109,375 | -33 | 60,794 | 58,463 | -2,331 |
| humanify-ag-cli | 11,769 | 11,766 | -3 | 9,060 | 8,162 | -898 |
| humanify-ag-index | 10,301 | 10,299 | -2 | 7,715 | 6,955 | -760 |
| humanify-ag-dev | 37,758 | 37,603 | -155 | 10,186 | 10,090 | -96 |
| humanify-ag-io | 442 | 458 | +16 | 271 | 238 | -33 |
| humanify-ag-testkit | 593 | 621 | +28 | 371 | 371 | 0 |
| humanify-ag-llm, humanify-ag-model | 5,035 | 5,035 | 0 | 2,984 | 2,984 | 0 |
| **all** | **175,306** | **175,157** | **-149** | **91,381** | **87,263** | **-4,118** |

Test functions: 2,857 before, 2,794 after.

The review estimated 12,000 to 14,000 removable lines. About 7,000 of
those sit behind the four decisions listed under "Needs the owner's
yes", and about 2,500 more in rewrites this branch did not attempt
("Not done").

## What was deleted

- **Error-text pin tests** (2,124 lines, four files). Each compared a
  typed error's printed text with a hand copy of its own format string.
- **Digest pin tests of the finished matching refactor** (1,205 lines,
  three files). Each hashed a long dump of internal views into one
  24-hex constant; a failure could not say what moved, and the constants
  had been re-recorded ten times.
- **The launch capture of the deleted argument parser** (704 test lines
  and a 3,422-line fixture). It compared today's launches with settings
  captured from the old parser, through a list of translations.
- **Tests that guard nothing** (about 240 lines): a hand-run index
  anchor and two tests of its usage line; two tests that a deleted flag
  and a deleted lock stay deleted; three harness tests that re-ran the
  concurrency and effects gate stages over the working tree; a hand-kept
  copy of the verb list; asserts that a constant equals its own literal.
- **The harness's own diff wrapper** (90 lines). It was the pipeline's
  wrapper plus one flag.
- **Four hand-written folder walkers** in the harness, two in CLI tests
  and one in the configuration guard test.
- **Ten private scratch-directory helpers** in CLI and index tests.
- **Nineteen rows of `docs/responsibility.md`** that named harness
  modules which no longer exist.

## What was kept, and why

- **The stored hash forms are still held.** `persisted_forms_test` (new,
  76 lines) lists five readable snippets with their match key, statement
  hash and vendor content key. These three keys are written to disk (the
  vendor manifest, the split ledger, the library index), so a changed
  key must come with a new form version. A failure now shows the snippet
  and the key that moved. The library unit prints keep their own rows in
  `libindex/units_test.rs`, and the version stamps theirs in
  `hash/forms_test.rs`.
- **Every harness launch is still checked against today's flags.**
  `launch_goldens_test` (new, 170 lines) reads the launch goldens live
  and requires each launch to be accepted and to configure a run. What a
  flag resolves to stays covered by `config_test`, `config_file_test`
  and `surface_test`.
- **Error texts that reach a recorded output** stay covered where they
  are produced: the declined runnable emit's reason by `emit/cjs`'s
  frozen cases and by `unified_test` / `report_test`.
- **The planted-fixture census tests** stay; only the three that ran the
  census over the live repository went. The gate stages do that.
- **The CLI's frozen output vectors** (`test/parity/wpb4-vectors.json`,
  `vectors_test.rs`) stay, against the review's advice. They are the
  only tests of the progress renderer's bytes, the error blocks and the
  code frames, which are what a user sees. Their names no longer point
  at the deleted TypeScript.

## What was unified

- **One wrapper around `diff` for two texts.**
  `humanify_ag_io::diff::normal_diff` takes the algorithm flags. The
  diff labeller passes `--minimal` and the texts it already holds.
  Checked on a real pair (2.1.260 -> 2.1.261, 281,103 changed lines):
  the label card and the per-line label file are byte-identical to the
  previous harness binary's, in the same time.
- **One file lister.** `humanify_ag_io::tree::list_files` gives the
  paths `read_tree` would read. The e2e stage, the walk report and both
  source censuses use it, and the two censuses now share one rule for
  which file is test code.
- **Each harness verb carries its runner.** The verb table and the
  dispatch `match` were two lists joined by an `unreachable!()`. A verb
  without a runner no longer compiles.
- **Tests share the testkit's scratch directory**, which is unique per
  thread and removed when dropped. The index tests' helpers used to
  leave their folders in the temp dir after every run.

## Needs the owner's yes (not done)

| finding | what it removes | size |
| --- | --- | --- |
| B1 | the library truth-layer rebuild code in the harness (`library layers`, the acorn tokenizer port, the layer builders) | about 5,000 lines and 25 KB of tables |
| B9 | the `humanify-ag match` verb | about 1,390 lines |
| B9 | `--perf-simulate-llm-latency` | about 320 lines |
| B9 | the `humanify-ag unpack` and `format` verbs (one test launches `unpack`) | small |
| B10 | baselines from before the binary's rename in `eval neutrality` | about 80 lines and its launch goldens |

## Not done

- **B3, typed harness records.** 536 uses of the untyped JSON value in
  26 files, and the run configs inside the launch goldens are spelled by
  it. It cannot be finished without real `eval score`, `eval walk` and
  `eval neutrality` runs to prove the runners still work. A sound first
  step that changes no written byte: define the label card as one serde
  struct, have the diff labeller build it and the summary and the walk
  report read it, and delete their dotted-path readers. That removes the
  silent "-" a renamed card field prints today.
- **B5, the hand-written source scanner.** The two censuses now share
  the file lister and the test-file rule. Moving their matching onto the
  syn scan would re-key both allowlists and still needs a
  comment-and-string blanker, so the saving is smaller than estimated.
- **B4, the configuration guard test.** Folding it into the effects
  census needs a new kind of rule there (a construct with owner files,
  over the harness crate too). Only its private walker was removed.
- **B11, B12** (two source-map decoders, npm driving in two crates).
  Both must be proved with `library determinism`, which needs corpus
  data and a heavy run.
- **B8, B15** (host paths as constants, comments citing deleted
  scripts). Most of both sits in the code B1 would delete.
- **Core test files.** The shared parse-and-rename test helper (A3b),
  the test renames in core (A5), the frozen split-calls replay (A4) and
  the `KPI_STATEMENT` form (B2) are in files two other branches are
  editing.
- **A9, A10, A13, A15, A16** (wall-clock asserts, tests that need
  `node`, missing scorer tests, the leaderboard golden, the profile span
  names). None of them removes code.

## Gaps noticed

- `runners/tree_diff.rs` excludes the diagnostics-only files by base
  name, so a file called `library-report.json` anywhere in a tree drops
  out of a byte-identity verdict. No test covers it and it is not fixed
  here.
