# exp308 — a sane file layout for a cold start

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each code
commit). Measured with cold real-model walks over 2.1.270 → 2.1.278 (eight
calm steps) and 2.1.247 → 2.1.250 (the step where Bun's output changes form).
Branch `exp308-cold-layout`, cut from main at bf5b43bdd.

## Totals

A cold start is a run with no previous tree. It used to write one file per
marked module, and Bun marks only some modules, so 90 files of 2.1.270 had
over 3,000 lines and held 36.5% of the app code. Now **7 files do, with
2.7%, and 67.6% of the app code stands in files of 300 to 1,000 lines
(19.5% before)**.

The price is in later releases, which keep the first tree's files. All
changed lines rise by **1.6% on the eight calm steps (205,685 → 208,959)** and
by **2.6% on the step of the form change (237,212 → 243,345)**. Noise is 2,115 → 2,472
and 14,373 → 14,499. Most of the rise is `require` and export lines: more
files have more lines that join them.

Lines are lines outside `.humanify` (`vendor/` included), labelled by
`cargo dev diff label`. Each number is one walk, and the spread between two
runs of one commit has not been measured. "main" is exp307's final walks.

## What changed

| commit | what it does |
| --- | --- |
| dca378e3e | cold start: a file over about 1,000 lines is cut into files of about 650, where the fewest references cross; an export table goes with the code it exports; an init that only starts one other module goes with that module; the bundler's helpers get a file of their own |
| c8a30592f | later releases: an init that upstream broke off another stays in the file that held most of the code it runs |
| 79477b8c1 | later releases: in a file whose statements were nearly all edited, each still keeps its place by its name |

**c8a30592f was found by the first calm walk.** An init is one statement and
can run a thousand lines. When upstream breaks one up, the new piece was
filed where the statements declared beside it stand. In a cut layout those
stand in other files, so unchanged code left its file: 12,094 lines on the
eight calm steps, 478 after the fix (main: 154).

**79477b8c1 was found by the second calm walk.** The order rule gave up when
fewer than two statements of a file still had their exact hash and name, and
only then looked at names alone. At 2.1.277 one file with four statements,
three of them edited, was written in the bundle's order: 613 lines of noise.
The rule is older than this branch; short files meet it more often.

## Gates

| gate | result |
| --- | --- |
| `cargo dev check` before each code commit and on the final tree (14 stages) | all passed (`census:clones` REVIEW, advisory) |
| walk exit codes, the 12 releases of the second walks | all 0 |
| boot, the same 12 releases | all ok |
| cold: model-cache writes | 0 on every release |
| `cargo dev layout check`, the same 12 trees | every rule holds |
| stub-model runs of 79477b8c1, all ten steps | exit 0, boot, every rule holds |

The second walks ran at c8a30592f. The order fix after them (79477b8c1) runs
after every question to the model, so it was measured with the stub model on
those walks' trees; it has no real-model walk of its own.

## Results

Real model, main → c8a30592f:

| step | all changed lines | noise | wiring |
| --- | --- | --- | --- |
| 2.1.270 → 2.1.271 | 55,218 → 55,749 | 546 → 401 | 207 → 244 |
| 2.1.271 → 2.1.272 | 5,628 → 5,696 | 19 → 37 | 65 → 74 |
| 2.1.272 → 2.1.273 | 23,692 → 23,912 | 177 → 208 | 214 → 246 |
| 2.1.273 → 2.1.274 | 31,991 → 32,763 | 410 → 424 | 276 → 301 |
| 2.1.274 → 2.1.275 | 44,021 → 44,733 | 630 → 524 | 272 → 285 |
| 2.1.275 → 2.1.276 | 1,604 → 1,589 | 16 → 0 | 2 → 2 |
| 2.1.276 → 2.1.277 | 41,208 → 42,204 | 278 → 874 | 162 → 174 |
| 2.1.277 → 2.1.278 | 2,323 → 2,313 | 39 → 4 | 13 → 13 |
| **eight calm steps** | **205,685 → 208,959** | **2,115 → 2,472** | **1,211 → 1,339** |
| 2.1.247 → 2.1.248 | 237,212 → 243,345 | 14,373 → 14,499 | 9,625 → 10,923 |
| 2.1.248 → 2.1.250 | 1,871 → 1,807 | 107 → 51 | 12 → 9 |

Stub model, before → after the order fix:

| step | all changed lines | noise |
| --- | --- | --- |
| 2.1.276 → 2.1.277 | 42,878 → 42,218 | 1,084 → 464 |
| the other seven calm steps | 170,883 → 170,869 | 2,024 → 2,018 |
| 2.1.247 → 2.1.248 | 245,899 → 245,797 | 14,515 → 14,513 |
| 2.1.248 → 2.1.250 | 1,799 → 1,799 | 39 → 39 |

File sizes of the cold tree, `src/` only, share of the code lines:

| lines in the file | 2.1.270 main | 2.1.270 now | 2.1.247 main | 2.1.247 now |
| --- | ---: | ---: | ---: | ---: |
| under 30 | 0.7% | 0.4% | 3.2% | 2.9% |
| 30 to 300 | 8.1% | 8.6% | 22.2% | 23.0% |
| 300 to 1,000 | 19.5% | **67.6%** | 29.4% | **55.5%** |
| 1,000 to 3,000 | 35.3% | 20.7% | 26.3% | 15.8% |
| over 3,000 | 36.5% | **2.7%** | 18.9% | **2.8%** |

## Refuted

- **A file of their own for the bundler's helpers does not shrink the circle
  of files that load each other.** The helpers keep their own file because
  it reads better, not for that.

## Open

- A cut file is named after the first thing it declares, which is often too
  narrow: 871 lines of plugin code are
  `create-async-generator-with-result.js`.
- One statement is never cut. All seven files of 2.1.270 still over 3,000
  lines are one statement each: four functions and three inits, the longest
  a function of 7,754 lines.
- `require` and export lines for real changes rose by 1,913 on the calm steps
  and by 3,228 at 2.1.248: the running cost of more files.
