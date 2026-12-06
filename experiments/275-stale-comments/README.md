# exp275 — out-of-date comments cleaned, and three comment rules made pass/fail

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
commit). Comments and docs only, plus the gate's own code; no pipeline
behaviour changed and no golden moved. Not merged. Branch
`exp275-stale-comments`, cut from main at 48b338ba7.

This carries out a review of stale comments in `crates/` and the kept docs.
The review counted comment lines that cite files, names, plans or labels
that are no longer in the tree, and comments that contradict the code next
to them.

## Totals

Counted by the review's own scripts, on main before and on this branch
after:

| Category | Lines before | Lines after | What is left |
| --- | ---: | ---: | --- |
| 1 Path not in the tree | 714 | 1 | `crates/humanify-cli`, which the harness names on purpose to build old checkouts |
| 2 Named item that no longer exists | 463 | 18 | Babel's own API names (`getFunctionParent`, `referencePaths`, …) |
| 3 Experiment, plan, finding or date label | 2,278 | 14 | 10 lines of `--help` text, 3 schema stamps, 1 reference into a doc that exists |
| 4a "As the TS does", history only | 951 | 21 | TypeScript as an input language, and the webcrack shim's `.ts` path |
| 4b in a module held to a recorded spec | 1,195 | 315 | lines that name Babel behaviour the code copies |
| 4c Babel behaviour the code copies (kept) | 274 | 318 | kept by design |
| 5 Comment contradicts the code | 13 | 0 | |
| 6 Kept docs | 140 | 8 | all 8 are in `CLAUDE.md`, which this branch does not edit |
| **Any category, comment lines in `crates/`** | **4,907** | **690** | |
| **Without the Babel lines that are kept** | **3,799** | **67** | |

A line can fall in several categories, so the rows add up to more than the
totals.

Comment lines in `crates/` went from 38,682 to 37,789: 893 fewer. Across 514
Rust files, 6,315 comment lines were removed or replaced and 5,366 written.
The docs changed in 13 files (176 lines out, 199 in).

A script checked every changed Rust file: with comments taken out and white
space collapsed, the code is the same as before, except in the five harness
files that hold the new gate rules.

## What was done

1. **Labels.** Experiment ids, dates, finding numbers, work-package labels,
   lane labels, plan steps, section references into deleted plans and line
   numbers into deleted TypeScript files were removed. The sentence around
   each was kept and reworded to say what the code does.
2. **Dead paths and names.** References to the deleted TypeScript program,
   its harness scripts and its probes were removed. A comment that cited a
   deleted probe as the source of a spec now cites the `.json` spec in
   `test/parity/`, which is still in the tree. The webcrack shim's path is
   `tools/webcrack-shim.ts` everywhere.
3. **"As the TS does".** History-only lines were deleted or reworded to
   state the rule. In modules held to a recorded spec the comment now names
   the spec file. Lines about Babel behaviour the code copies were kept.
4. **Contradictions.** All 13 the review found are fixed. The same check was
   then run over the header of every non-test file over 300 lines that the
   review had not read (121 files): 25 more contradictions fixed. The agents
   that cleaned the comments found and fixed about 60 more in passing. The
   list is in the branch's final report.
5. **Docs.** `docs/responsibility.md` named deleted TypeScript files as the
   current owner of 21 questions; each row now names the Rust owner, checked
   by search. Dead paths in the other docs are either corrected to the
   current file or written as `git show <rev>:<path>` where the doc records
   history on purpose.
6. **Broken doc links.** 24 intra-doc links that rustdoc could not resolve
   are fixed.

## The gate

`cargo dev census comments` has six rules now. Three are pass/fail over the
whole tree, because the tree is clean for them:

| Rule | What it finds | Mode |
| --- | --- | --- |
| C1 | experiment id, finding number, date, work-package label, lane label, section sign with no doc named, source line number | new lines, advisory |
| C2 | a path that is not in the tree and that history once tracked | whole tree, pass/fail |
| C3 | never / must / do not with no `(enforced: <check>)` tag | new lines, advisory |
| C4 | a Markdown link or `docs/…md` reference that resolves to nothing | whole tree, pass/fail |
| C5 | a Markdown file outside the allowlist | new lines, advisory |
| C6 | `cargo dev <verb>` naming a verb that is not in the verb table | whole tree, pass/fail |

- C2 used to flag any name that is not in the tree. It now also asks git
  whether the path was ever tracked, which removes the false positives on
  upstream file names, output-tree paths and patterns. It reads a path
  wrapped across two comment lines as one path. A shallow clone is refused,
  because it has no history to ask.
- C1 stays advisory for one reason: 10 lines of `--help` text in
  `humanify-ag-cli/src/main.rs` and `humanify-ag-index/src/cli.rs` still
  carry labels. They are program output, and a golden holds one of them, so
  changing them is a behaviour change this branch did not make. Without
  those 10 lines the tree is clean for C1.
- The stage `census:comments` now fails the gate when a whole-tree rule has
  a finding (exit 2). A new finding of an advisory rule still prints REVIEW
  (exit 1). The gate reads the exit code to tell them apart; before, an
  advisory stage that could not read the tree also printed REVIEW.
- A new stage, `rust:doc`, runs `cargo doc` over the workspace with broken
  intra-doc links denied (a workspace lint). It takes about 8 seconds after
  clippy has run.

The gate has 14 stages.

## What was not verified

- The clean-up was done by agents working from the review's work list, one
  group of files each. A sample of their rewrites was read; not every line.
- The header check covered module headers of non-test files over 300 lines.
  Item docs (`///`) and smaller files were not checked for contradictions.
- `rust:doc` was timed with a warm build directory only.
- The `$comment` fields of the files under `dev/census/` and the comments in
  `Cargo.toml` still cite deleted files and plan sections. They are outside
  what the census reads.
- Test function names and assertion messages that still say "ts" or carry a
  label are code and were left.
