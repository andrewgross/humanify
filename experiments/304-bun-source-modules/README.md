# exp304 — code-split Bun input is cut back into its source modules

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
code commit and before this write-up). Measured with one cold
real-model walk, 2.1.270 → 2.1.278, against main's walk over the same
releases, on b591e8865. The last commit, 0867c17a4, changes only the
layout record (`.humanify/layout.json`), not the written files. Branch
`exp304-bun-source-modules`, cut from main at 6ec69b386.

## Totals

Over the eight hops, the branch writes **1,980 noise lines against
main's 2,185** (−205, −9%), and **206,318 changed lines in all against
210,882** (−4,564). Lines are lines outside `.humanify`, labelled by
`cargo dev diff label`. Each side is one cold walk; nobody has measured
how far two cold walks of one commit differ, so the noise gap is a
measurement, not a band.

## What changed

Claude Code is built with Bun's code splitting from 2.1.242 on. Bun
reshuffles which source module lands in which chunk on almost every
release, so a layout that follows chunks moves code that did not change.
The branch cuts each lazy chunk back into its source modules (one init
per module), carries the module boundaries from the previous release's
run, and writes each module's code just before its init.

The code commits, in order:

| commit | what it does |
| --- | --- |
| b26f431f2 | cut lazy chunks into source modules, one init each; record the Bun build |
| 281f2284b | a module that is its init alone is matched by its init's statements |
| e25dd893a | keep apart the modules the previous release's run kept apart |
| 3f0a01681 | write each module's own code just before its init |
| 9feacd1a7 | write a chunk of several modules per module whenever one runs code |
| e40b594fc | chain a split chunk's module inits; the last is the chunk's init |
| fcd27035c | a split or renamed module init keeps its place by the bindings it assigns |
| d2c102c4e | a later piece of a startup function belongs to its own function in a chunk of several |
| 4e70f2136 | an init keeps its prior name and file against stray votes and masked shapes |
| ae68779fe | new code where a prior statement vanished stays in that statement's file |
| f32cbb59f | an edited statement keeps its prior file when another file binds its name inside |
| b591e8865 | the bundle reconcile no longer runs the relaxed last-resort round |
| 0867c17a4 | module start lists and next-piece calls keep apart in the layout record |

The pipeline switches on the input's layout (Bun chunks or a single
file), never on the Bun or Claude Code version.

## Gates

| gate | result |
| --- | --- |
| `cargo dev check` on b591e8865 and on 0867c17a4 (14 stages) | all passed (`census:clones` REVIEW: two older pairs, none in this branch's files) |
| walk exit codes, 9 releases | all 0 |
| boot: `--version` and one prompt, 9 releases | all ok |
| cold: model-cache writes read back | 0 on every release (no cached answers) |
| `cargo dev layout check`, each walk tree against the one before | 2.1.270 holds; 2.1.271 to 2.1.278 failed (33 to 168 units with the identity of an earlier unit), fixed by 0867c17a4; a 2.1.277 → 2.1.278 hop by its binary holds every rule, noise 1 line as in the walk |

## Results

Each cell is main → branch.

| hop | all changed lines | real | kept | input-moved | noise | wiring | unknown |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.270 → 2.1.271 | 54,834 → 55,311 | 49,754 → 50,744 | 3,568 → 3,468 | 559 → 29 | 413 → 470 | 156 → 231 | 384 → 369 |
| 2.1.271 → 2.1.272 | 5,704 → 5,706 | 5,491 → 5,510 | 30 → 30 | 5 → 17 | 75 → 42 | 62 → 71 | 41 → 36 |
| 2.1.272 → 2.1.273 | 25,402 → 23,579 | 21,926 → 21,821 | 1,196 → 1,187 | 1,834 → 39 | 135 → 164 | 138 → 201 | 173 → 167 |
| 2.1.273 → 2.1.274 | 34,717 → 32,586 | 29,173 → 29,313 | 2,417 → 2,220 | 2,269 → 40 | 377 → 506 | 214 → 282 | 267 → 225 |
| 2.1.274 → 2.1.275 | 45,104 → 44,065 | 39,559 → 40,192 | 2,584 → 2,688 | 1,819 → 105 | 694 → 495 | 138 → 289 | 310 → 296 |
| 2.1.275 → 2.1.276 | 1,607 → 1,588 | 1,586 → 1,586 | 0 → 0 | 0 → 0 | 19 → 0 | 2 → 2 | 0 → 0 |
| 2.1.276 → 2.1.277 | 41,274 → 41,210 | 37,680 → 37,900 | 2,676 → 2,625 | 175 → 65 | 471 → 302 | 113 → 165 | 159 → 153 |
| 2.1.277 → 2.1.278 | 2,240 → 2,273 | 2,205 → 2,236 | 24 → 23 | 0 → 0 | 1 → 1 | 8 → 11 | 2 → 2 |
| **eight hops** | **210,882 → 206,318** | 187,374 → 189,302 | 12,495 → 12,241 | 6,661 → 295 | **2,185 → 1,980** | 831 → 1,252 | 1,336 → 1,248 |

Noise by label, eight hops:

| label | main | branch |
| --- | ---: | ---: |
| `renamed` | 417 | 205 |
| `linker-renamed` | 315 | 422 |
| `linker-moved` | 300 | 292 |
| `reshaped` | 268 | 371 |
| `renamed-by-change` | 206 | 123 |
| `imports-reordered` | 200 | 190 |
| `moved-file` | 184 | 148 |
| `moved-in-file` | 161 | 86 |
| `export-follows-noise` | 74 | 53 |
| `require-follows-noise` | 60 | 90 |

- **Code the input moved between chunks no longer moves in the output.**
  `input-moved` falls from 6,661 to 295 lines: a module stays in its
  file when Bun puts it in another chunk.
- **Names inside unchanged code hold better.** `renamed` halves
  (417 → 205). b591e8865 gave much of that on 2.1.270 → 2.1.271:
  the bundle-wide prior diff aligned a function with an identical copy
  in another file and overwrote the names it had carried from its own
  previous copy. On the same previous trees with the model's answers
  replayed, turning that round off in the bundle pass saved 126 lines
  over six hops; turning it off in the split-file pass too cost 173
  over three.
- **Module init lines cost more.** `linker-renamed` (+107) and
  `reshaped` (+103) are mostly module init headers. When upstream splits
  or merges modules, an init appears, vanishes or takes another name,
  and the repeated init calls inside it are spread over two inits.
  About 40% of module inits are empty (they only run the load-order
  hook), but they still start their dependencies, so they cannot be
  dropped.
- **Wiring rises from 831 to 1,252.** These are require, export and
  init-call lines that no changed line is known to need; the branch
  writes one init per module, so it has more of them.
- **The layout record gave two units one identity.** When two modules
  cut from one chunk share a file, their start-list lines (and the
  calls between pieces of a startup function) were written alike. Main
  does not cut chunks into modules, so its trees held.
  Fixed in 0867c17a4.
- The tree has more files: 2,436 `.js` files under `src/` at 2.1.278,
  against 1,765 on main.

## What did not work

- A rule letting an init yield its name to a larger share of votes: no
  effect, its premise was wrong.
- Scoring assignment by splitting each hop's tree in halves: the number
  moved opposite to the labeller's noise and was dropped.
