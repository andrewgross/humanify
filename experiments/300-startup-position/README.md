# exp300 — a start-up statement stays where it stood: the split function, the moved run, the part name

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
commit). Measured with the stub model on the real previous trees of the
real-model walk of main's code (`/work/mini-286/m2`, d772542da): five
first hops and one second hop on each binary's own tree. Every tree the
branch's binary wrote passes the layout check and answers `--version`
and one prompt. A run with no previous tree is byte for byte main's. No
real-model run was made. Not merged. Branch `exp300-startup-position`,
cut from main at d772542da.

## Totals

Lines are lines outside `.humanify`. There are no bands for these
labels. Every before/after below is the same input, the same previous
tree and the same stub, so no model draw is in it.

Main's binary (`/work/build-bin/d772542da5dd/target/release/humanify-ag`)
→ the branch's (e8378c7c2,
`/work/build-bin/e8378c7c293f/target/release/humanify-ag`). Each run is
`cargo dev run stub <bin> <input> <out> <previous tree's humanified.js>
--library-index <the full index>`, labelled by `cargo dev diff label`.

| hop | all changed lines | real | kept | input-moved | noise | `moved-in-file` | `reshaped` | `linker-renamed` | parts |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.270 → 2.1.271 | 56,235 → 56,216 | 50,034 → 50,034 | 4,565 → 4,565 | 555 → 535 | 500 → 498 | 58 → 56 | 61 → 61 | 47 → 47 | 14 → 15 |
| 2.1.273 → 2.1.274 | 35,784 → 35,762 | 29,466 → 29,466 | 3,043 → 3,043 | 2,294 → 2,294 | 506 → 484 | 45 → 23 | 60 → 60 | 109 → 109 | 136 → 136 |
| 2.1.274 → 2.1.275 | 46,449 → 46,449 | 39,916 → 39,916 | 3,639 → 3,639 | 1,785 → 1,785 | 646 → 646 | 80 → 80 | 62 → 62 | 107 → 105 | 212 → 212 |
| 2.1.276 → 2.1.277 | 42,188 → 42,077 | 37,732 → 37,735 | 3,234 → 3,234 | 203 → 153 | 749 → 685 | 66 → 2 | 34 → 34 | 58 → 58 | 225 → 226 |
| 2.1.277 → 2.1.278 (calm) | 2,260 → 2,260 | 2,225 → 2,225 | 24 → 24 | 0 → 0 | 1 → 1 | 0 → 0 | 0 → 0 | 0 → 0 | 228 → 228 |
| second hop: 2.1.275 after each binary's own 2.1.274 tree | 46,396 → 46,396 | 39,784 → 39,784 | 3,709 → 3,709 | 1,785 → 1,785 | 660 → 660 | 76 → 76 | 62 → 62 | 107 → 105 | 212 → 212 |

- Over the five first hops the diff is 152 lines shorter (182,916 →
  182,764): noise 2,402 → 2,314, input-moved 4,837 → 4,767, real + 3,
  unknown + 3. `moved-in-file` reads 249 → 161; inside start-up
  functions it reads 193 → 105.
- 2.1.276 → 2.1.277 holds most of it. The split start-up function
  (A) stays at its previous place: `moved-in-file` 66 → 2. A run of
  four statements, 25 lines, that the input moved to another start-up
  function keeps its place as a piece of its own (B, rule 1): 50
  `input-reordered` lines leave the diff, and the piece's own three
  lines come in (real + 3, one part more).
- 2.1.273 → 2.1.274: a moved run of 11 lines keeps its place: 22
  `moved-in-file` lines leave the diff.
- 2.1.270 → 2.1.271: a moved run of 11 lines keeps its place: 20
  `input-reordered` and 2 `moved-in-file` lines leave, and the piece's
  three lines come in (unknown + 3, one part more).
- 2.1.274 → 2.1.275: the same number of lines. The one long moved run
  of this hop has no neighbour left and is not cut out. One part keeps
  its name (B, rule 2): two lines go from `linker-renamed` to
  `linker-moved`.
- On the calm hop the two binaries write the same tree (but for the
  new count in `.humanify/placement-stats.json`).
- The second hop does not go back. The piece that rule 1 made on
  2.1.273 → 2.1.274 (`initRemoteFileAccessPart11`, two statements) is
  the same piece under the same name in the next tree, and none of its
  statements is in that hop's diff. The two binaries' second hops have
  the same number of lines.
- Part names: of the parts of each branch tree, matched to the previous
  tree's parts by the statements they hold, none has another number
  than the part it was, except two pairs of parts that became one piece
  on 2.1.274 → 2.1.275 (main's binary: the same two, and one more that
  rule 2 keeps).
- A run with no previous tree (2.1.277): the two binaries write the
  same tree, `.humanify` included (`diff -rq`: 0 files).
- Layout check (`cargo dev layout check <tree> <previous tree>`): every
  rule holds on all six branch trees. Boot (`cargo dev boot-gate`): OK
  on all six, first try.

The stub gives a binding with no previous binding a name of its own
making, so a start-up function the real model would name after its
content has another name here. Start-up statements are placed by their
text and by the name they set, and those come from the previous tree,
so the stub's numbers for this area are close to the real walk's
(`moved-in-file` on 2.1.276 → 2.1.277: 66 with the stub,
74 on the real walk of main). The real walk is still to be run.

### The real-model walk

Eight hops, 2.1.270 to 2.1.278, real model, each binary on its own
trees, lines outside `.humanify`.

| | main | this branch |
| --- | ---: | ---: |
| all changed lines | 210,964 | 211,144 |
| real | 187,319 | 187,565 |
| kept | 12,476 | 12,566 |
| input-moved | 6,701 | 6,645 |
| noise | 2,318 | 2,207 |
| unknown | 1,311 | 1,316 |
| of noise: `moved-in-file` | 287 | 207 |

`moved-in-file` reads 74 → 18 on 2.1.276 → 2.1.277 and 45 → 25 on
2.1.273 → 2.1.274. Two walks of one binary differed by 17 lines on
that label, by about 90 on noise and by about 760 on the total, so the
label's fall is measured and the totals are not. The two calm hops read
0 and 1 noise lines on both sides. All nine trees boot.

## What the changed lines inside start-up functions are

Counted on the real-model walk of main's code (`/work/mini-286/m2`,
eight hops, 2.1.270 to 2.1.278), before this branch. Each
`moved-in-file` line was put in one class by reading both trees' layout
records: which previous statement it is (by text, else by the name it
sets, as the pipeline decides it), which start-up function or part it
stood in, and whether the pipeline kept its place. The script works the
pipeline's rule out again from the two trees; the pipeline did not log
it.

The walk has 210,964 changed lines outside `.humanify`; 2,318 are noise,
287 of them `moved-in-file`. 224 of the 287 are inside start-up
functions:

| lines | what the statement is | whose doing | on this branch |
| ---: | --- | --- | --- |
| 64 | a statement of a start-up function the input split in two; the name went to one half, the text was written at the other half's place (58 on 2.1.276 → 2.1.277, 6 on 2.1.272 → 2.1.273) | the pipeline: two owners | fixed (A) |
| 44 | the input moved it to another start-up function, where it now runs in another order than its text stood among the statements moved with it | the pipeline chose the place | kept at its place when the run has five lines and a neighbour that stays (B, rule 1) |
| 54 | the input moved it to another start-up function and the pipeline kept its place; the lines around it moved (the input reordered them, or the new function's first lines stand there) and the line diff charges the one that stayed | the input | left |
| 45 | the input reordered it inside one start-up function, and it follows the input; 24 of them only because the two trees print the statement's unit on another number of lines, so the labeller pairs no lines | the input | left |
| 15 | a bare call that the function repeats (`(0, reactCore.initReactCore)();`): no copy can be told from another, so each follows the statement before it | nobody can tell | left |
| 2 | a closing line | a new cut | left |

The other 63 `moved-in-file` lines are top-level statements, not
start-up statements.

The brief for this experiment gave 165 + 48 lines from an earlier
attribution (main at 5c7bbdfe8, before experiment 298). The same
classes on main today are 162 (64 + 44 + 54) and 45. What the earlier
count did not separate is that 54 of the 162 are statements the
pipeline did NOT move.

Two more kinds of line the brief named:

- **`reshaped` closing lines, 52** (43 of a start-up function, 9 of a
  part; the brief said 93). A function that is cut ends in a part, which
  closes with `}` where the function closed with `});`. One line a side
  for each new cut. The other `reshaped` lines inside start-up
  functions (93) are statements whose own text changed shape, for
  example a name that is now read through another file
  (`targetSchema()` → `(0, fileSystemOps.targetSchema)()`); they are not
  about the place.
- **`linker-renamed` lines of parts, 41** (24 first lines, 17 calls;
  the brief said 48, "parts under another number"). No part was given
  another number for statements it kept. Each part of each tree was
  matched to the previous part that held most of its statements (1,113
  parts over seven hops): 854 have the same name; 222 are new parts
  from a new cut, where the piece that holds the part's first kept
  statement keeps the name and every other piece needs a new one; 19
  are the largest piece of such a cut (the name stayed on the first
  piece); 10 hold statements that another start-up function runs now,
  so they are parts of that function; 5 hold no previous statement; and
  3 lost a name. Of those 3, two are two previous parts that became one
  piece (one name must go), and one is a piece that a statement of the
  function itself now leads: the rule looked only at the first kept
  statement, found no part, and gave a new number. That one is fixed
  (B, rule 2). The 128 `linker-renamed` lines of start-up functions
  themselves (first line and start-list line) are functions under
  another name, which is the naming's doing, not the placing's.

The parts cost lines of their own. On the walk the first lines, calls
and closing lines of parts are 521 `linker-changed` lines (real), 119
`linker-moved` (noise) and 23 `linker-unpaired` (unknown) over eight
hops: about 3 lines for each new cut.

## A. Two owners said two things about a split start-up function

The chunk linker writes one start-up function per input chunk. Two
places decide where its text goes:

- `emit::align` orders a file's top-level statements. A start-up
  function is one statement there, and when its text changed it keeps
  its previous place through its name.
- `emit::startup_place` writes the statements inside start-up
  functions where the previous file has them. A statement that stood at
  the start of a previous function goes to the place of "the function
  that is it now". That was the function holding most of its statements.

When the input splits one start-up function in two, the two answers
differ. 2.1.276 → 2.1.277, `src/git-bash-config.js` on main's walk
(`src/shell-config.js` on the earlier walks; the file's name is the
model's): the previous `initGitBashConfig` had five statements. The
input now has two chunks, one with three of them and one with two. The
matcher gave the name `initGitBashConfig` to the function with two, and
the other one is a new function with a new name.

```
previous tree             main writes                    this branch writes
line 1141                 line 280                       line 1142
var initGitBashConfig     var <new function> {3}         var <new function> {3}
  {5 statements}          line 312                       line 1174
                          var initGitBashConfig {2}      var initGitBashConfig {2}
```

`emit::align` gave the function named `initGitBashConfig` the previous
place, line 1141, and the new function a new statement's place, line
280. `startup_place` said the previous function is the new one (three
of five statements) and wrote both functions at ITS place, so all five
statements moved 860 lines up: 32 lines a side in the diff. On the
branch the diff of that place is the two first lines of the function
under the new name, and three added lines where the second function
starts.

The rule now: the function that has the previous name is the previous
function, as `emit::align` says, and both halves are written at its
place. The count of statements decides only for a previous function
whose name no function of the file has (`Reading::same_function`; one
changed sort key). `docs/responsibility.md` names `emit::align` as the
owner of the place.

Not built: when NO function of the file has the previous name (the
model named both halves anew, or renamed an edited function),
`emit::align` has no previous place for any of them and the statements
go where the new statement goes. To fix that, `emit::align` would have
to be told which statement is the previous one before it orders the
file, and the text the start-up rule compares does not exist yet at
that point (it is written after the order is decided).

## B. Start-up statements at another place: the whole population

### What was built

1. **A long run the input moved to another start-up function keeps its
   place** (`Seen::keep_moved_runs`). Statements that the input moved to
   another start-up function already kept their text's place, but only
   the longest run of them that still ran in the order they stood in.
   One that now runs BEFORE the others, with its text after them, was
   written beside them. Such statements now keep their place too, as a
   piece of their own, under two conditions:

   - the run of them (statements that stood one after the other and
     still run one after the other) has five lines or more. A piece
     costs three lines of its own (its first line, its closing line and
     the call of it), so a shorter run costs more than it keeps. The
     number is `PART_MIN_LINES`, the same one that decides whether
     statements are kept in another file (it was `HOSTED_MIN_LINES`);
   - the statement that stood right before the run or right after it,
     in the function or part the run stood in, still stands where it
     stood. When the input moved both neighbours as well, the run has
     no place left to keep: the first build of this rule cut such a run
     out on 2.1.274 → 2.1.275 and the diff was 3 lines longer for it
     (the 9 lines stayed in the diff, and the piece added its own).

   Every function still runs its statements in the input's order: a
   piece is a function declaration, and the piece before it calls it.
   Only the place of the text changes. The check that was there holds
   it (`Plan::piece_numbers`: the pieces of a function hold each
   statement once, in order, each calling the next), and a file whose
   start-up functions would stand in an order the load does not allow
   is written as before. The run counts the statements it keeps this
   way (`.humanify/placement-stats.json`,
   `startupPlaces.statementsKeptOutOfOrder`).

   A statement that changed order inside its OWN function is not kept
   this way. That is the input's reorder, and the function is not cut
   for it.

2. **A part name left free goes to the piece that holds that part's
   statements** (`FilePlaces::name`, second pass). A piece keeps the
   name of the part its first kept statement stood in. When a statement
   of the function itself now leads a piece that holds a whole previous
   part, that rule found no part and gave a new number. The piece now
   takes the name of a part one of its later statements stood in, when
   no piece has that name.

### What was not built, and why

- **A statement that kept its place and is in the diff anyway.** The
  statements around it left (the input reordered them, or a new
  function's first lines stand there now), and the line diff charges
  the statement that stayed. Nothing in the placing can change that.
  Two shapes: (a) the first statement of a function goes to a new
  function, which is written right before the old one, so the line
  stands two lines higher (the old function's first line and its
  start-list line are now below it); (b) a run in the largest file
  (`src/core-io-helpers.js` on main's walk), where the input reorders
  most of one very large start-up function on every hop.
- **A statement the input reordered inside one function.** It follows
  the input. The labeller calls most such lines `input-reordered`; it
  calls them `moved-in-file` when the two trees print the statement's
  unit on another number of lines and it cannot pair the lines, and in
  some cases that were not traced (see the end).
- **Repeated bare calls** (`(0, reactCore.initReactCore)();`, the same
  text several times in one function). No copy can be told from
  another, so none claims a previous place and each follows the
  statement before it.
- **Closing lines** (`});` against `}`). When a function is cut, its
  last statements end in a part, which closes with `}` where the
  function closed with `});`. One line a side for each new cut.
- **Part numbers.** No part was given another number for the
  statements it kept (see the count above). A new number appears only
  with a new cut.

## C. How many parts a tree has

Measured, not changed. The real-model walk of main's code
(`/work/mini-286/m2`); 2.1.270 is the run with no previous tree, so it
has none.

| tree | start-up functions | of them written in pieces | parts | parts under five lines | of them one line | parts in another file than their function | most parts of one function |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 2.1.270 | 1,575 | 0 | 0 | 0 | 0 | 0 | 0 |
| 2.1.271 | 1,588 | 9 | 17 | 0 | 0 | 8 | 4 |
| 2.1.272 | 1,614 | 13 | 28 | 5 | 2 | 9 | 6 |
| 2.1.273 | 1,663 | 18 | 69 | 14 | 7 | 14 | 31 |
| 2.1.274 | 1,719 | 25 | 136 | 32 | 13 | 29 | 68 |
| 2.1.275 | 1,750 | 30 | 212 | 55 | 28 | 31 | 129 |
| 2.1.276 | 1,750 | 30 | 212 | 55 | 28 | 31 | 129 |
| 2.1.277 | 1,776 | 36 | 228 | 58 | 28 | 35 | 135 |
| 2.1.278 | 1,776 | 36 | 228 | 58 | 28 | 35 | 135 |

A part's lines are the lines of its statements, without its first line,
its closing line and the call of the next part.

- 228 parts after eight hops, in 36 of 1,776 start-up functions. 135 of
  them are parts of ONE function, the largest start-up function
  (`initCoreIoHelpers`, in `src/core-io-helpers.js`), and 22 of the
  next one (`initRemoteFileAccess`). No other function has more
  than 6.
- The count rises on every hop that moves code between chunks (+17,
  +11, +41, +67, +76, +16) and stays on the two calm hops. Over the
  walk 244 part names appear and 16 go away.
- 58 parts are under five lines and 28 are one line. The 58 hold 101
  lines between them (where each comes from was not traced; a short
  piece is what a cut leaves when the statements between two cuts are
  few, or a short statement the input moved alone). The other 170
  parts hold 39,665 lines: half of all parts have 18 lines or more, and
  60 have 100 or more.
- This branch adds a part only for a moved run of five lines or more
  (at most one a hop on the five hops measured, see the table at the
  top). It does not make short parts, and it does not take any away.

What would lower the count, not built: a rule that gives up a short
piece between two cuts (write its statements at the head of the next
piece of its function). That moves the short text once, and it has to
be decided against the previous tree, because "a part that stands is
not taken back" is what keeps a cut tree from changing on the next run.

## Tests

`emit/startup_place/startup_place_test.rs`, each seen to fail before its
change:

- a split function stays at the place of the half that kept the name;
  a function that kept its name is the previous function of that name;
- a long statement moved in another order keeps its place, and the run
  counts it; short statements moved together count as one run; a long
  moved statement with no neighbour left follows its function;
- a part name left free goes to the piece that holds its statements.

Held as they were (they pass before and after): a short moved statement
follows its function; a long statement that changed order in its own
function follows the input; a statement kept out of running order stays
on the next run; a part name stays with the piece its first kept
statement leads.

No e2e fixture shows the split function. The case needs the matcher to
give the previous name to the half with FEWER statements. On the small
Bun apps it gives it to the larger half: `bun-chunk-rechunk` (one of
four load-time statements leaves the chunk) and a scratch app made for
this (three of four leave) are written the same by both binaries. The
three chunk fixtures (`bun-chunk-parts`, `bun-chunk-rechunk`,
`bun-chunk-rehome`) differ between the two binaries only by the new
count in `placement-stats.json`.

## What is left in `moved-in-file` inside start-up functions

On the branch's stub trees (five hops): 105 lines.

- 54: the input moved the statement to another start-up function. 34
  kept their place and are in the diff because the lines around them
  moved. 18 are the one long run of 2.1.274 → 2.1.275 whose neighbours
  both left. 2 are a one-line statement that follows its function.
- 38: the input reordered the statement inside one start-up function
  (22 of them with no line pairing in the labeller).
- 13: repeated bare calls.

None of these is a place the pipeline chose against the previous tree.
For the labeller (reported, not changed):

- a statement the input reordered inside one start-up function is
  `moved-in-file` and not `input-reordered` on 45 lines of the real
  walk. On 24 of them the two trees print the statement's unit on
  another number of lines, so the labeller pairs no lines. The other 21
  were not traced line by line; by the labeller's rule they changed
  order with code of another chunk, which in a file with start-up
  functions in pieces is a piece of another function between two
  pieces of their own;
- a statement that changed chunk and that the pipeline wrote at its
  previous place is `moved-in-file` because it changed chunk and is in
  the diff (54 lines on the real walk). What moved is the code around
  it.

## Not verified, and outside the brief

- No real-model run. The eight-hop walk is still to be run on this
  branch; on main's walk the lines this branch can reach are 64 (the
  split function) and up to 44 (moved runs), of 210,964.
- The split-function rule was measured on 2.1.276 → 2.1.277 only. The
  second case on the walk (2.1.272 → 2.1.273, 6 lines) was not run.
- When no function of the file has the previous function's name, the
  text still goes where the new statement goes (see A). No
  `moved-in-file` line of the five hops is of that kind, and none of
  the real walk's.
- The part-name rule (B, rule 2) changes no count on the hops measured:
  on 2.1.274 → 2.1.275 the one part it reaches keeps its name, and its
  first line is still in the diff because a statement of the function
  now stands under it (2 lines go from `linker-renamed` to
  `linker-moved`).
- `startupPlaces` in `.humanify/placement-stats.json` has one more
  count, so that file differs from main's on every run with a previous
  tree.
- The 128 `linker-renamed` lines of start-up functions under another
  name (first line and start-list line, eight hops) are the largest
  group of changed wrapper lines. A start-up function's name comes from
  the matcher and the model, outside `emit/`.
