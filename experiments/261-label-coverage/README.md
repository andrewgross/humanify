# exp261 — a cause for the wiring and unknown lines, and noise split by cause

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages). Only the diff
labeller changed; no pipeline output changed. Measured by labelling the
trees of the last real-LLM walk of exp260 (2.1.285 -> 286 -> 287) with
the labeller before and after. Branch `exp261-work`. Follows exp260.

## Totals

Changed lines outside `.humanify/`. Both rows of a hop label the same
two trees.

| hop | labeller | all lines | real | kept | noise | wiring | unknown |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 2.1.285 -> 286 | before | 40,240 | 34,817 | 3,385 | 445 | 550 | 1,043 |
| 2.1.285 -> 286 | after | 40,240 | 36,048 | 3,416 | 547 | 76 | 153 |
| 2.1.286 -> 287 | before | 45,716 | 40,711 | 2,264 | 473 | 1,149 | 1,119 |
| 2.1.286 -> 287 | after | 45,716 | 42,406 | 2,291 | 571 | 135 | 313 |

- Wiring and unknown together fell from 1,593 to 229 and from 2,268 to
  448 lines. Most of them are real: an export or a require that changed
  code uses, or text of an input file that is new.
- Noise rose by about 100 lines per hop because lines that were unknown
  now have a cause, and some causes are noise.

## What was built

1. **A require or export line takes its cause from the lines that use
   it.** After every line has a label, each added or removed require
   line is looked up against the changed lines of its file that use the
   module, and each export line against the changed lines of other
   files that read it. A user labelled real makes it
   `require-for-change` or `export-for-change` (real); only kept users,
   `-for-kept`; only noise users, `-follows-noise` (noise). With no
   changed user, or a user of unknown cause, the line stays wiring.
2. **Repeated input text is paired by its neighbours.** A text that
   occurs more than once had no pair. Copies that stand between the
   same unchanged neighbours in both versions, as many in one as in the
   other, are now paired in order, and the name check that guards every
   pair guards these too. When every copy of one version is paired, the
   copies left over in the other are new or gone. A copy inside a
   changed function reads as that function.
3. **Linker text of an unpaired input file is real when none of its
   code is paired** (`linker-new-file`). `linker-unpaired` keeps the
   files that share code with the other version.
4. **Lines the layout record does not cover have labels**: the
   load-order file (`load-order`), the entry file's requires
   (`entry-moved`, `entry-new-file`), the vendor module record
   (`module-record`).
5. **Three corrections found by reading noise hunks.** An export line
   the file has on both sides is `export-moved`. An export table's
   entries are paired by key; they were paired by shape, so an added
   entry read as a renamed one. The closing line of an unchanged
   callback inside changed code, printed differently, is `shared-line`
   (real): the rest of the line belongs to the changed code.
6. **`renamed` is split by cause.** `renamed-by-change`: a name that
   differs is declared in changed input, or is a local of the changed
   code the line is inside.

## Noise, wiring and unknown left, by label

| group | label | 285 -> 286 | 286 -> 287 |
| --- | --- | ---: | ---: |
| noise | moved-in-file | 179 | 196 |
| noise | renamed-by-change | 157 | 74 |
| noise | renamed | 20 | 105 |
| noise | reshaped | 52 | 31 |
| noise | moved-file | 41 | 30 |
| noise | linker-renamed | 38 | 70 |
| noise | export-follows-noise | 35 | 24 |
| noise | require-follows-noise | 15 | 12 |
| noise | export-moved | 6 | 24 |
| unknown | input-duplicate | 138 | 260 |
| unknown | linker-unpaired | 13 | 53 |
| wiring | export-line | 31 | 56 |
| wiring | module-record | 33 | 30 |
| wiring | require-edge | 6 | 26 |
| wiring | pipeline-written | 6 | 23 |

## Findings

- **CORRECTED by exp262: the largest noise label was mostly real
  change.** This read "the largest cause of noise is a name that does
  not survive an edit". The run log shows the edited function kept its
  name. Upstream added a wrapper and pointed the callers at it, so 120
  of the 157 and 44 of the 74 `renamed-by-change` lines are real.
- **One repeated callback accounts for about 40 lines of plain
  `renamed`.** A one-line callback that occurs dozens of times took
  another parameter name in every copy on the second hop.
- **`moved-in-file` is statements inside startup functions**, which
  keep Bun's order by an earlier decision.
- **About four in five export and require lines exist for changed
  code.**

## Open

- `input-duplicate` left: new top-level statements that read like
  existing ones, next to edits.
- (Withdrawn by exp262: an edited function already keeps its name.)
- A file's blank line after its header in a new file is still
  `pipeline-written`.
