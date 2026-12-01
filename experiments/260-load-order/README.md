# exp260 — start lists written to one load-order file

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages), measured on
one real-LLM walk of two hops (2.1.285 -> 286 -> 287) against the last
walk of exp259, and on a stub run of both pipelines over the same
versions. Branch `exp260-work`. Follows exp259.

## Totals

Changed lines outside `.humanify/`, real-LLM walk, cold first version.
"Before" is walk 16 (the end of exp259), "after" is walk 18.

| hop | walk | all lines | real | kept | noise | wiring | unknown |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 2.1.285 -> 286 | before | 42,099 | 34,743 | 3,511 | 664 | 1,964 | 1,217 |
| 2.1.285 -> 286 | after | 40,240 | 34,817 | 3,385 | 445 | 550 | 1,043 |
| 2.1.286 -> 287 | before | 46,921 | 40,708 | 2,230 | 706 | 1,925 | 1,352 |
| 2.1.286 -> 287 | after | 45,716 | 40,711 | 2,264 | 473 | 1,149 | 1,119 |

- Every version of both walks boots, the prompt check included, every
  run exits 0, and every tree passes `cargo dev layout check`.
- The lines did not disappear. The load-order file is under
  `.humanify/`, which these totals leave out, and it changes by 1,564
  and 1,229 lines on the two hops. It is a generated record of the
  bundler's load order, and its changes are not counted as noise.
- Two walks of one pipeline differ by up to about 500 noise lines
  (exp257). The fall in wiring is larger than that, is in the labels
  the change was built for, and the stub run shows the same fall
  (wiring 2,550 -> 1,214 and 2,493 -> 1,708).

## What was built

1. **A module's start list is written to `.humanify/load-order.js`.**
   A lazily loaded Bun chunk becomes one startup function that first
   calls the startup function of each chunk it imports. Bun regroups
   chunks from build to build, so these calls, and the require lines
   needed only for them, changed in hundreds of files per hop. When the
   files are written, the leading run of such calls leaves each startup
   function and becomes one list in the load-order file. The function
   keeps one line, `(0, loadOrder.beforeCronDelete)();`. A file no
   longer requires a module it needed only for a start call.
2. **The layout record knows the list was one line.** The lines after
   the list still map to their input bytes, for startup functions the
   linker wrote and for those the input already had.
3. **The load-order file follows a renamed startup function.** With a
   previous tree, a late step gives a top-level binding its previous
   name. The calls in the load-order file take the name too, and so
   does the list's own name when the renamed function's file calls it.

The move happens at the last step, so matching, naming and the split
see the same calls as before.

## Noise and wiring left, by label (walk 16 -> walk 18)

| group | label | 285 -> 286 | 286 -> 287 |
| --- | --- | ---: | ---: |
| noise | imports-reordered | 281 -> 0 | 265 -> 0 |
| noise | moved-in-file | 141 -> 149 | 181 -> 182 |
| noise | renamed | 116 -> 158 | 104 -> 106 |
| noise | reshaped | 60 -> 58 | 53 -> 57 |
| noise | linker-renamed | 29 -> 46 | 75 -> 94 |
| noise | moved-file | 34 -> 32 | 23 -> 29 |
| wiring | init-call-changed | 739 -> 0 | 554 -> 0 |
| wiring | require-edge | 866 -> 189 | 741 -> 505 |
| wiring | export-line | 351 -> 355 | 607 -> 621 |
| unknown | input-duplicate | 762 -> 720 | 849 -> 859 |
| unknown | linker-unpaired | 410 -> 280 | 452 -> 209 |

## Findings

- **Two bugs reached a run before a test.** The first stub run and
  the first real-LLM walk each failed the boot check on the versions
  built on a previous tree. In the stub run the late renaming step did
  not know the load-order file. In the walk it renamed one list of
  1,954 because of a rename in another file. Both have tests now. The
  stub model does not produce the second case.
- **The layout check caught a third.** For 64 startup functions that
  come from the input, the record still counted the lines that had
  moved out.

## Open

- The load-order file has no entry in the layout record, so its lines
  are labelled `no-origin`.
- Nothing but the boot check holds a file's list name to the
  load-order file.
- `require-edge` on the second hop (505) and `export-line` follow new
  code for the most part; neither has been split into real and not.
- The rest of exp259's open list stands.
