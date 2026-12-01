# exp262 — callers pointed at another function are real change

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages). Only the diff
labeller changed. Measured by labelling the trees of the last real-LLM
walk of exp260 (2.1.285 -> 286 -> 287) before and after. Branch
`exp262-repointed`. Follows exp261 and corrects one of its findings.

## Totals

Changed lines outside `.humanify/`. Both rows of a hop label the same
two trees.

| hop | labeller | real | kept | noise | wiring | unknown |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 2.1.285 -> 286 | before | 36,048 | 3,416 | 547 | 76 | 153 |
| 2.1.285 -> 286 | after | 36,176 | 3,416 | 419 | 76 | 153 |
| 2.1.286 -> 287 | before | 42,406 | 2,291 | 571 | 135 | 313 |
| 2.1.286 -> 287 | after | 42,455 | 2,291 | 522 | 135 | 313 |

## What was built

A new label, `repointed` (real). A line of unchanged input where one
name differs is `repointed` when the older name is declared in both
trees and the newer name is declared only in the newer tree, in input
that changed. 120 and 44 lines take it; `renamed-by-change` falls from
157 to 37 and from 74 to 30, and 8 and 5 export and require lines
follow their users out of noise.

## Findings

- **exp261 read these lines wrong.** It said an edited function lost
  its name and its callers changed with it. The run log shows the model
  was given the function's previous code and name and kept the name.
  Upstream had added a wrapper that calls the function twice and
  pointed every caller at the wrapper. The largest case is 58 lines.
- **The labeller could not see it from the input.** It compares input
  with identifiers ignored. The old function's own code changed, so
  nothing tied the callers' old target to it.
- **The rule trusts the pipeline's names.** If the pipeline gave the
  old name to another function, a lost name would read as real here.
- **The repeated callback is a real miss, with a known cause.** One
  callback occurs 34 times in 2.1.286 and 37 times in 2.1.287. Every
  tier of the matcher that pairs identical functions needs equal
  counts on both sides, so 24 copies went to the model as new code.

## Open

- The repeated callback.
- What is left of `renamed-by-change` is mostly locals of edited
  functions.
