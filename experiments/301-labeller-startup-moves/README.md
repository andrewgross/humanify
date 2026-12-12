# exp301 — two labeller corrections for start-up statements: a unit printed on another number of lines, and a statement that stood while input-moved code passed it

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
commit). Labeller only; no pipeline change, no model use. Measured by
labelling again the stored trees of four real-model walks (eight hops
each, 2.1.270 to 2.1.278) with main's labeller (ba61f564a) and with
this branch's (17e253ef4). Not merged. Branch `exp301-labeller-startup-moves`. The
card version is 8.

## Totals

Lines are lines outside `.humanify`. On every hop of every walk the
number of changed lines is the same before and after, and equal to the
diff's count. The only label that lost lines is `moved-in-file`; no
line went into noise, and no other label changed.

| walk (trees) | all changed lines | real | kept | input-moved | noise | of noise: `moved-in-file` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| main before experiment 300 (`/work/mini-286/m2`) | 210,964 | 187,319 | 12,476 → 12,480 | 6,701 → 6,739 | 2,318 → 2,276 | 287 → 245 |
| experiment 300 (`/work/mini-286/startpos`) | 211,144 | 187,565 | 12,566 → 12,570 | 6,645 → 6,681 | 2,207 → 2,167 | 207 → 167 |
| an older binary, first walk (`/work/mini-286/decl`) | 213,635 | 189,022 | 12,764 → 12,770 | 6,655 → 6,693 | 2,998 → 2,954 | 529 → 485 |
| the same binary, second walk (`/work/mini-286/decl2`) | 212,873 | 188,271 | 12,592 → 12,598 | 6,724 → 6,762 | 3,088 → 3,044 | 512 → 468 |

Wiring and unknown are the same before and after on every hop (839 and
1,311 on the first walk).

- 40 to 44 lines of a walk change label (42 on the first walk): 26 to
  28 become `input-reordered`, 10 become `input-passed` (a new label,
  group input-moved), 4 to 6 become `displaced` (group kept).
- Inside `.humanify` 56 to 59 lines of a walk go from `moved-in-file`
  to `input-reordered`: the same units in the bundle file.
- The two walks of one binary differ by as much after as before: noise
  by 90 lines (2,998 against 3,088, then 2,954 against 3,044),
  `moved-in-file` by 17, input-moved by 69, kept by 172.

## What experiment 300 reported, and what the trees say

Experiment 300 put each `moved-in-file` line of the first walk in a
class with a script of its own, and named two classes that are not the
pipeline's choice. Both were checked here on the whole population with
the labeller's own facts (the input byte of every line, the unit it
belongs to, every stretch it changed order with), not with that
script.

### Claim 1: 45 lines "the input reordered inside one start-up function"

| lines | what the trees say | now |
| ---: | --- | --- |
| 24 | confirmed. The two trees print the statement's unit on another number of lines, so no lines paired. With the lines paired, every stretch each of them changed order with is of its own input file and the input changed that order too | `input-reordered` |
| 16 | not confirmed (2.1.273 → 2.1.274, two stretches). Each changed order in the output with 34 and 55 stretches of its own input file that the diff keeps and that the input has in the SAME order with it in both versions. The output changed that order, the input did not | stays `moved-in-file` |
| 5 | not confirmed (2.1.276 → 2.1.277). These are statements of the split start-up function that experiment 300 fixed in the pipeline: they changed order with 49 stretches of their own input file that the input kept in order | stays `moved-in-file` |

The 21 lines that experiment 300 did not trace are the last two rows.
Its guess for them (code of another chunk between two pieces) is not
what holds them: it is code of their own chunk.

Why the 24 did not pair: a `var a = …, b = …;` statement is one unit.
The pipeline writes its declarations at the top of the file and its
first assignment inside the start-up function. When that assignment is
the function's last statement, the function's closing line (`});` or
`}`) comes from the same input byte and counts as a line of the unit.
In the other tree the statement is not the last one, so the unit has
one line less in the file (and one less in the bundle file).

### Claim 2: 54 lines "the input moved the statement to another start-up function, the pipeline kept its place, the code around it moved"

| lines | what the trees say | now |
| ---: | --- | --- |
| 2 | confirmed (2.1.272 → 2.1.273): the first statement of a function went to a new function written right before the old one. It changed order with no stretch. Its unit is printed on another number of lines | `displaced` |
| 10 | confirmed (8 on 2.1.272 → 2.1.273, 2 on 2.1.273 → 2.1.274). The statement stands between the same two neighbours in both trees, as a piece of its own. All 37 stretches it changed order with (1 for the second statement) are code of the large chunk that the input reordered, and each had to pass it | `input-passed` |
| 32 | not confirmed (2.1.274 → 2.1.275, one run of 16 lines a side). The run stood between two statements that are still next to each other 450 lines higher, and is written in a new function after 46 stretches it stood before. The diff keeps those 46, they stayed in their chunk, and the input did not move them | stays `moved-in-file` |
| 8 | not confirmed (2.1.272 → 2.1.273, four statements). Of the 27 and 37 stretches each changed order with, all are moved by the input, but 14 and 9 did not have to pass it (7 of the 9 are stretches the diff keeps) | stays `moved-in-file` |
| 2 | not confirmed (2.1.272 → 2.1.273): the statement stood right before two statements the diff keeps and is now after them; the input did not move those two | stays `moved-in-file` |

So 12 of the 54 lines are the input's doing by a rule that is certain,
and 42 changed their place against code that kept its own. "Kept" in
experiment 300's script meant "in the longest run that kept its order
among the statements moved with it", which is not "at the place where
its text stood".

### Why `input-passed` is in group input-moved and not `displaced`

`displaced` is defined as a stretch that changed order with NO other
stretch, and it is in group kept because the lines the diff would
otherwise charge are lines of changed code. A passed statement did
change order with other stretches, and the lines the diff would
otherwise charge are the lines of the code the input reordered, which
are `input-reordered`. By the same reasoning that puts `displaced` in
group kept, these lines belong in group input-moved. They get a label
of their own because `input-reordered` says the line's own code changed
order in the input, which is not true of them.

## The rules

1. **Lines of a unit printed on another number of lines pair where the
   pairing is certain** (`label::links`, `same_lines`). Before, a unit
   paired its lines only when both trees print it on the same number of
   lines. Now, when they do not: every line of an output file that has
   the same number of the unit's lines on both sides, else the unit's
   first lines and its last lines in that file for as long as their
   text is the same. A line that pairs with none is judged as before
   (`moved-in-file` when the other tree has its text). The paired lines
   are then judged by the rules that were there: `displaced`,
   `input-reordered` or `moved-in-file`.

2. **A stretch that stood while code the input moved passed it is
   `input-passed`** (`order::stood_while_passed`). A stretch the output
   changed the order of stood where it was when EVERY stretch it
   changed order with
   - is of another input file,
   - is itself moved by the input by the rules that were there, and
   - had to pass it: that stretch changed order, in the output and in
     the input, with a stretch K of its own input file; this stretch
     stands between the two in the from tree; and this stretch is on
     the same side of K in both trees.

   The last condition makes the crossing a consequence of the input's
   swap: before, W < X < K; after, the input put W behind K and X is
   still before K, so X is before W whatever the pipeline did. One
   stretch that fails one condition keeps the line `moved-in-file`. The
   rule asks nothing about whether the code changed chunk.

A require or export line used only by an `input-passed` line is read
as one used by a `displaced` line: the user says nothing.

## Every hop

First walk (`/work/mini-286/m2`), lines outside `.humanify`. A cell
with one number is the same before and after.

| hop | all changed lines | real | kept | input-moved | noise | `moved-in-file` | `input-reordered` | `input-passed` | `displaced` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 2.1.270 → 2.1.271 | 54,990 | 49,897 | 3,551 | 546 → 570 | 453 → 429 | 52 → 28 | 494 → 518 | 0 | 64 |
| 2.1.271 → 2.1.272 | 5,715 | 5,505 | 30 | 5 | 67 | 0 | 2 | 0 | 2 |
| 2.1.272 → 2.1.273 | 25,613 | 21,960 | 1,316 → 1,319 | 1,863 → 1,873 | 161 → 148 | 34 → 21 | 1,831 → 1,833 | 0 → 8 | 42 → 45 |
| 2.1.273 → 2.1.274 | 34,506 | 29,037 | 2,271 → 2,272 | 2,294 → 2,296 | 440 → 437 | 45 → 42 | 2,230 | 0 → 2 | 24 → 25 |
| 2.1.274 → 2.1.275 | 45,113 | 39,537 | 2,643 | 1,792 | 700 | 82 | 1,741 | 0 | 72 |
| 2.1.275 → 2.1.276 | 1,588 | 1,586 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| 2.1.276 → 2.1.277 | 41,199 | 37,592 | 2,641 | 201 → 203 | 496 → 494 | 74 → 72 | 187 → 189 | 0 | 34 |
| 2.1.277 → 2.1.278 | 2,240 | 2,205 | 24 | 0 | 1 | 0 | 0 | 0 | 4 |
| total | 210,964 | 187,319 | 12,476 → 12,480 | 6,701 → 6,739 | 2,318 → 2,276 | 287 → 245 | 6,485 → 6,513 | 0 → 10 | 242 → 246 |

Experiment 300's walk (`/work/mini-286/startpos`):

| hop | all changed lines | real | kept | input-moved | noise | `moved-in-file` | `input-reordered` | `input-passed` | `displaced` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 2.1.270 → 2.1.271 | 55,032 | 49,959 | 3,571 | 539 → 561 | 411 → 389 | 50 → 28 | 474 → 496 | 0 | 63 |
| 2.1.271 → 2.1.272 | 5,703 | 5,492 | 29 | 7 | 71 | 0 | 2 | 0 | 2 |
| 2.1.272 → 2.1.273 | 25,527 | 21,950 | 1,283 → 1,286 | 1,833 → 1,841 | 149 → 138 | 32 → 21 | 1,811 | 0 → 8 | 10 → 13 |
| 2.1.273 → 2.1.274 | 34,780 | 29,224 | 2,330 → 2,331 | 2,320 → 2,324 | 442 → 437 | 25 → 20 | 2,250 → 2,252 | 0 → 2 | 24 → 25 |
| 2.1.274 → 2.1.275 | 45,092 | 39,554 | 2,666 | 1,791 | 627 | 82 | 1,741 | 0 | 60 |
| 2.1.275 → 2.1.276 | 1,588 | 1,586 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| 2.1.276 → 2.1.277 | 41,182 | 37,595 | 2,663 | 155 → 157 | 506 → 504 | 18 → 16 | 141 → 143 | 0 | 37 |
| 2.1.277 → 2.1.278 | 2,240 | 2,205 | 24 | 0 | 1 | 0 | 0 | 0 | 4 |
| total | 211,144 | 187,565 | 12,566 → 12,570 | 6,645 → 6,681 | 2,207 → 2,167 | 207 → 167 | 6,419 → 6,445 | 0 → 10 | 200 → 204 |

The two walks of the older binary change by the same kinds of line on
the same hops (44 lines each; totals in the first table).

## The lines that changed label

First walk, 42 lines outside `.humanify`. File names are the model's
and differ between walks; the units are the same.

| lines | hop | file | from `moved-in-file` to | cause |
| ---: | --- | --- | --- | --- |
| 18 | 2.1.270 → 2.1.271 | `src/sse-client.js` | `input-reordered` | rule 1: a nine-line assignment that was the function's last statement; changed order with 22 stretches of its input file, the input with each |
| 4 | 2.1.270 → 2.1.271 | `src/bedrock-client.js` | `input-reordered` | rule 1: two one-line statements, each the last of its function on one side; 412 and 339 stretches of the own file, the input with each |
| 2 | 2.1.270 → 2.1.271 | `src/artifact-run-engine.js` | `input-reordered` | rule 1: one line; 34 stretches that moved to the new chunk with it, the input with each |
| 2 | 2.1.272 → 2.1.273 | `src/artifact-run-engine.js` | `input-reordered` | rule 1: the same statement one hop later; 32 stretches of the own file |
| 2 | 2.1.276 → 2.1.277 | `src/error-async-hooks.js` | `input-reordered` | rule 1: one line; 6 stretches of the own file |
| 2 | 2.1.272 → 2.1.273 | `src/bridge-api.js` | `displaced` | rule 1: changed order with no stretch |
| 1 | 2.1.272 → 2.1.273 | `src/core-io-helpers.js` | `displaced` | rule 1: the closing line of a function printed one level less deep; changed order with no stretch |
| 1 | 2.1.273 → 2.1.274 | `src/wizard-context.js` | `displaced` | rule 1: a bare call that was the function's last statement; changed order with no stretch |
| 8 | 2.1.272 → 2.1.273 | `src/core-io-helpers.js` | `input-passed` | rule 2: a four-line statement between the same two neighbours in both trees; 37 stretches passed it |
| 2 | 2.1.273 → 2.1.274 | `src/core-io-helpers.js` | `input-passed` | rules 1 and 2: a one-line statement; one stretch passed it |

Of the 102 `moved-in-file` lines of the walk whose unit is printed on
another number of lines, 34 changed label and 68 did not: 56 are the
split start-up function of 2.1.276 → 2.1.277 (the pipeline moved it 860
lines; with its lines paired it changed order with 50 stretches the
diff keeps), 8 are other statements that changed order with a stretch
the input did not move or that did not have to pass them, and 4 are
closing lines of a unit printed one level deeper or less on one side,
which pair with no line.

Examined by hand: all 42 lines above (each unit's lines in both trees,
and the stretches each changed order with); the lines of the other
walks that the first walk does not have (2 `displaced` lines of
2.1.276 → 2.1.277 on the older binary, read on its first walk: the
first statement of a function that went to a new function written
right before it); and of
the lines that stay `moved-in-file`, the 21 + 42 of the two claims
(every stretch by its list of crossings; the text of both trees for
the 32 lines of 2.1.274 → 2.1.275, for one of the two stretches of
2.1.273 → 2.1.274 and for the four statements of 2.1.272 → 2.1.273).

## Tests

Each new test was seen to fail before its change, except the ones
marked as held.

`difflabel/label_test.rs`:

- a unit the input reordered, printed on one line more in the to tree,
  is `input-reordered` on the lines both trees have, and its new line
  is `reshaped`;
- the same unit when the input kept its order and the output moved it
  stays `moved-in-file` (held), and the unit it changed order with is
  now `moved-in-file` too (it read as `displaced` while the first unit
  had no paired line);
- a line between two lines that differ pairs with no line and stays
  `moved-in-file`;
- the closing line of a unit printed on one line more, which changed
  order with nothing, is `displaced` (it was `moved-in-file`).

`difflabel/order_test.rs`:

- a stretch of another chunk that an input-moved stretch had to pass
  stood where it was, whether it stayed in its chunk or left it;
- a stretch that left its chunk and that the output put on the other
  side of both swapped stretches is the pipeline's doing (held): this
  is the planted case where the pipeline chose another position;
- a stretch that changed sides of the stretch it stood before is the
  pipeline's doing (held);
- a stretch that also changed order with one stretch the input did not
  move is the pipeline's doing (held);
- a stretch that changed order with code of its own input file is not
  passed (held).

`difflabel/users_test.rs`: a require used only by an `input-passed`
line keeps its own label.

## Not verified, and outside the brief

- No pipeline run and no model run. Nothing here changes what the
  pipeline writes.
- The lines of the other three walks were checked by count and by file
  against the first walk, not read one by one, except the lines the
  first walk does not have.
- The rule that pairs a unit's lines when both trees print it on the
  same number of lines pairs by position and does not compare text.
  Rule 1 uses the same pairing for a file that has the same number of
  the unit's lines on both sides. Neither was checked against a unit
  whose lines changed places inside it.
- `input-reordered` is given to code that left its chunk when every
  stretch it changed order with moved to the new chunk with it and the
  input changed each order (2 lines of the first walk, through rule
  1). CLAUDE.md says of `input-reordered` that "its code stayed in its
  chunk"; the code has allowed this case since before this branch. Not
  changed.
- The 16 + 5 + 42 lines that stay `moved-in-file` are places the
  pipeline chose against code that kept its own place. The 32 lines of
  2.1.274 → 2.1.275 are the run that experiment 300 names as "the one
  long moved run whose neighbours both left".
- There are still no bands for these labels.
