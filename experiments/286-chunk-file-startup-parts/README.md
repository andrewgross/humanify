# exp286 — new code goes beside its neighbours; startup parts measured, not built

STATUS: step 1 BUILT, GATED (`cargo dev check`, all 14 stages) and run on
four real Claude Code hops with the stub model, plus a second hop on its own
tree and a cold run. All twelve trees boot and answer a prompt. Step 2 (startup parts) was simulated on the walk's
real trees and is reported as a design with options; it was NOT built.
Branch `exp286-chunk-file-startup-parts`, cut from main at 21b7b1aef. A
real-model walk of eight hops (2.1.270 to 2.1.278) was then run on main
and on the branch: see "The real-model walk".

## Totals

Each hop was run with the stub model on the walk's real previous tree
(`/work/walk-2396c85be/up/trees/2.1.N`), once with main's binary and once
with this branch's. The chunk file is `src/traffic-mode-queue.js`, the file
of the main chunk.

### Step 1: where new code lands

"New statements" are the ones the branch's rule calls new (see "The rule").
Their lines are counted in the tree's layout record.

| hop | new statements | their lines | lines in the chunk file, main | lines in the chunk file, branch | kept out | chunk file: previous tree → main → branch (lines) |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| 2.1.251 → 2.1.252 | 44 | 239 | 245 | 27 | 89% | 31,533 → 31,888 → 31,666 |
| 2.1.260 → 2.1.261 | 527 | 8,128 | 3,795 | 359 | 91% | 45,747 → 50,246 → 46,759 |
| 2.1.268 → 2.1.269 | 1,261 | 21,693 | 9,954 | 1,396 | 86% | 62,397 → 71,300 → 62,749 |
| 2.1.276 → 2.1.277 | 1,221 | 14,181 | 5,235 | 1,338 | 74% | 77,219 → 82,966 → 79,028 |

What the rule did with the new statements of every chunk:

| hop | joined a neighbour's file | went to a new file of their run | new files | left in their module's file |
| --- | ---: | ---: | ---: | ---: |
| 2.1.251 → 2.1.252 | 6 | 13 | 2 | 25 |
| 2.1.260 → 2.1.261 | 221 | 160 | 11 | 146 |
| 2.1.268 → 2.1.269 | 299 | 451 | 47 | 511 |
| 2.1.276 → 2.1.277 | 236 | 430 | 26 | 555 |

"Left in their module's file" is mostly new code of small chunks, whose own
file is where its neighbours are. In the main chunk the lines that still
land in the chunk file are new statements between two statements of that
file.

### The labelled diff, main → branch

`cargo dev diff label <walk's previous tree> <stub tree> <previous input>
<input>`, lines outside `.humanify`. The stub names every new identifier
`<name>Renamed`, so the absolute numbers are far above a real run's.

| hop | all changed lines | noise | real | `input-reordered` | `moved-in-file` | `moved-file` | `renamed` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.251 → 2.1.252 | 14,349 → 14,371 | 7,332 → 7,332 | 2,569 → 2,586 | 4,300 → 4,300 | 26 → 26 | 5 → 5 | 792 → 792 |
| 2.1.260 → 2.1.261 | 44,002 → 43,321 | 8,370 → 7,855 | 27,718 → 27,572 | 5,564 → 5,564 | 19 → 19 | 65 → 68 | 1,503 → 1,116 |
| 2.1.268 → 2.1.269 | 146,909 → 147,843 | 16,288 → 16,293 | 113,753 → 114,593 | 82 → 59 | 7,323 → 7,326 | 179 → 197 | 1,596 → 1,564 |
| 2.1.276 → 2.1.277 | 56,610 → 56,998 | 11,329 → 11,349 | 40,312 → 40,574 | 149 → 149 | 2,050 → 2,052 | 227 → 235 | 1,559 → 1,583 |

Step 1 does not touch the lines that move when upstream changes the order
of startup statements (`input-reordered`, `moved-in-file`): those are step
2's. On its first hop it is about neutral in the diff: the new code is the
same lines in another file, and each new file adds its require and export
lines (counted as real). There are no bands for these labels, so the
differences of a few hundred lines prove nothing either way.

The few `moved-file` lines the branch adds (3, 18 and 8) are functions
that did not change inside a statement that is new: upstream wrapped
existing code in a new statement. The pipeline sees a new statement and
files it with its neighbours; main left it in the chunk file, where the
old code had been.

### Counters and boot

| hop | `priorPlacement.paired` | `moved`, main | `moved`, branch | files, main → branch | setter exports in `src/`, main → branch | `node run.cjs --version`, both | boot gate, both |
| --- | ---: | ---: | ---: | --- | --- | --- | --- |
| 2.1.251 → 2.1.252 | 59,619 | 1 | 1 | 5,792 → 5,794 | 1,455 → 1,458 | 2.1.252 | OK |
| 2.1.260 → 2.1.261 | 59,318 | 0 | 0 | 5,445 → 5,456 | 1,850 → 1,911 | 2.1.261 | OK |
| 2.1.268 → 2.1.269 | 62,267 | 0 | 0 | 5,414 → 5,461 | 1,886 → 1,993 | 2.1.269 | OK |
| 2.1.276 → 2.1.277 | 68,269 | 0 | 0 | 5,508 → 5,534 | 1,978 → 2,055 | 2.1.277 | OK |

The one moved statement on 2.1.251 → 2.1.252 is main's too: a statement
that went from `src/model-command-handler.js` to the entry file. The rule
moves no paired statement.

Setter exports rise by 3 to 107: a new variable that now lives beside its
neighbours is still set by the chunk's startup function, which is in the
chunk file, so its file exports a setter. Step 2 would remove these.

### A second hop on the branch's own tree

2.1.257 on each binary's own stub tree of 2.1.252. This is the hop after
the one from a tree main wrote.

| | main | branch |
| --- | ---: | ---: |
| new statements / their lines (the branch's reading) | | 2,124 / 32,412 |
| of them in the chunk file, lines | 7,520 | 751 |
| chunk file, 2.1.252 → 2.1.257 (lines) | 31,888 → 41,187 | 31,666 → 33,997 |
| joined a neighbour's file / in a new file of their run / new files | | 723 / 589 / 58 |
| `priorPlacement.paired` / `moved` | 58,038 / 0 | 58,038 / 0 |
| all changed lines outside `.humanify` | 211,382 | 215,588 |
| noise | 18,724 | 20,957 |
| `moved-file` | 4,672 | 6,704 |
| `input-reordered` / `moved-in-file` | 776 / 502 | 769 / 495 |
| boots and answers a prompt | yes | yes |

The two files 2.1.252 made from runs (`src/nun-1.js`, `src/ftt-1.js`) are
still there in 2.1.257 and took what was added inside them.

The branch has 2,032 more `moved-file` lines here. About 1,020 added lines
of them are inner lines of statements the rule placed: a statement that
was edited AND lost its name has a new shape and a new name, so the rule
reads it as new and files it with its neighbours, while the functions
inside it that did not change are, to the labeller, unchanged code in
another file. Main left such a statement in the chunk file, where it had
been. On the four first hops this cost 3 to 18 lines; on this hop the
previous tree is a stub tree, whose names carry far less (main's own
`moved-file` is 4,672 here against 5 to 227 on the first hops), so far
more edited statements lose their name. How often a real model's names
are lost on an edited statement decides what this costs, and that was not
measured. It is the open risk of step 1.

### Cold output

2.1.252 with no previous tree, stub model, both binaries: the two trees
are byte-identical, `.humanify` included (`diff -rq`, 0 files differ).
Both boot and answer a prompt. A cold tree has one file per chunk; its
largest file is 208,670 lines. Step 1 changes nothing there, and neither
would step 2 if only startup functions with more than one run were cut.

## What was wrong

From 2.1.248 Bun writes each chunk as plain module code and the linker
(`unpack::chunk_link`) writes one startup function per chunk. The split's
module markers then see one module per chunk. A statement with one previous
statement stays in that statement's file (`prior_home`); every other
statement took its module's file, and for the main chunk that is one file.

Real walk, 2.1.252. Upstream added four functions between two functions of
`src/memory-file-processor.js`:

```
src/memory-file-processor.js:1056   function processMemoryFiles(injectionState, fileItems) {
src/traffic-mode-queue.js:13117     function filterEnabledContentByType(items, typeFilter) {
src/traffic-mode-queue.js:13120     function formatUserInstructions(memoryFiles) {
src/traffic-mode-queue.js:13130     function isContentEnabled(item) {
src/traffic-mode-queue.js:13136     function processMemoryFilesToInstructions(memoryFiles) {
src/memory-file-processor.js:1064   function sanitizeAttribute(rawAttributeValue) {
```

and the file they belong to reads them through the chunk file:

```
src/memory-file-processor.js:1185   var filterMemoryFilesByType = (items, typeFilter) => (0, trafficModeQueue.formatUserInstructions)((0, trafficModeQueue.filterEnabledContentByType)(items, typeFilter));
```

The same hop with the stub (the stub leaves these names as the input's):

```
main     src/traffic-mode-queue.js:13119      function qge$1(eRenamed, tRenamed) {
main     src/traffic-mode-queue.js:13122      function Cj$1(eRenamed) {
branch   src/memory-file-processor.js:1057    function processMemoryFiles(injectionState, fileItems) {
branch   src/memory-file-processor.js:1066    function qge$1(eRenamed, tRenamed) {
branch   src/memory-file-processor.js:1069    function Cj$1(eRenamed) {
branch   src/memory-file-processor.js:1109    function sanitizeAttribute(rawAttributeValue) {
```

A run that becomes a file, same hop. In the walk
`isPromptSnapshotAttachment` … `handlePromptSnapshot` (seven statements, 62
lines) stand in the chunk file between a function of
`src/conversation-stream/message-sequence-generator.js` and one of
`src/session-config.js`. The branch writes them to a file of their own. In
the stub tree it is `src/nun-1.js`, after the stub's name for the first
function; with a model's names it would be
`src/is-prompt-snapshot-attachment.js`.

## The rule

One owner, the one that already answers "which file does this statement go
to": `place::assign::fossil`, beside `prior_home`
(`place_new_statements`).

**Which statements are new.** A statement is new when the previous tree
cannot have held it: none of the names it declares is the name of a
previous statement that is gone from this bundle or is this statement, and
the previous tree holds no statement of its shape (its hash). A bare
`var x;` has every other one's shape, so its names alone decide.

This is narrower than "has no pair". The first build of the rule moved
every statement with no pair, and on 2.1.251 → 2.1.252 it filed 154
statements differently from main, of which 130 were known to the previous
tree: their name stood in two of its files, or their shape was there under
another name. `moved-file` rose from 5 to 613 lines and noise from 7,332
to 9,843. A statement with no pair that the previous tree may have held is
now left where it was put before.

**Where a new statement goes.** The rule reads the module's own order,
which is the bundler's: a source file's statements stand together. For
each run of new statements it takes the nearest paired statement before
and after it in the module (the module's startup function counts as a
paired statement of the module's file).

1. Both in one file: the run joins that file.
2. In two files, and the run is 2,000 bytes or more (about fifty lines):
   most likely a new source file. The run becomes a file of its own,
   `src/<stem>.js`, the stem from its first function or class, else from
   its first declared name. A name the minifier made names no file; a run
   with no other name falls under 3.
3. In two files, and the run is shorter: it joins the one of the two files
   whose declared names its statements mention more often, the file before
   it on a tie.

A run is filed whole. A paired statement under `vendor/` is no evidence:
only the library index puts code there, so a run between two library files
stays in its module's file, and a run between a library file and an app
file reads the app file alone. A statement a library region holds, an
export registration and every paired statement are left as they were.

**Why these choices for two files.** exp284 listed three options. A new
file for a long run (its option 2) needs a name, and the module step names
a module through its startup function, which a run does not have. The
first function's name is a name the model chose, so the file name is
derived from it and no second way to ask the model was built. Import edges
(its option 3) are read in the cheapest form, the names the run mentions;
which other statements read the run was not looked at. The size is one
tuned number (`NEW_FILE_MIN_BYTES`, in `docs/tuning-values.md`): on the
four hops the runs of fifty lines or more hold 58% to 81% of the new
lines.

**What stays as it was.** Nothing that has a previous statement changes
file, so the chunk file keeps what it holds. A cold run pairs nothing, so
the rule does nothing there.

`.humanify/placement-stats.json` counts it in `priorPlacement.newCode`,
and the placement trail has the tiers `fossil:beside-neighbours` and
`fossil:new-run-file`.

## Step 2: startup parts, measured and not built

The idea: each run of consecutive startup statements whose variables live
in one file becomes a function in that file, and the chunk's startup
function becomes the list of calls, in the input's order. When upstream
moves a module, a call line moves and the text stays.

### What a simulation over the walk's trees says

A script built both layouts from each tree's named text and its layout
record (`/work/exp286/scripts/parts_sim.py`): the startup bodies as they
are, and the same statements cut into parts by the file of the variable
each assigns (a statement that assigns none stays with the one before it).
A part is paired with the previous tree's part of the same file that
shares most of its statements; a paired part keeps its name and its place
in the file. Lines that differ between the two versions, `diff` over the
startup code only, leading init calls left out (they are in the load-order
file today):

| hop | as today | parts: startup functions (call lists) | parts: part functions | parts, total | of the part lines, in the chunk file |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2.1.251 → 2.1.252 | 4,823 | 191 | 1,542 | 1,733 | 1,069 |
| 2.1.260 → 2.1.261 | 10,783 | 980 | 3,960 | 4,940 | 2,813 |
| 2.1.268 → 2.1.269 | 24,585 | 6,399 | 12,802 | 19,201 | 8,431 |
| 2.1.276 → 2.1.277 | 6,943 | 919 | 3,421 | 4,340 | 973 |

These counts include the lines that really changed, which no layout
removes; they were not separated.

So the estimate of 120 to 330 call-list lines for the main chunk holds
(159 lines differ in its list on 2.1.251 → 2.1.252), but "instead of
thousands of code lines" does not. Parts would remove 64%, 54%, 22% and
37% of the startup lines that differ, and most of what is left is in the
chunk file. The reason is the one exp284 named as the catch: about 60% of
the main chunk's startup statements set a variable that lives in the chunk
file, in 100 to 170 separate runs. Those runs are not source files, they
are whatever stands between two runs of other files. When upstream moves a
module, two of them merge or one splits, and their text moves from one
part to another.

The shape of the parts, walk's 2.1.252 (2.1.277 in brackets):

| | |
| --- | ---: |
| startup functions with a statement | 835 (879) |
| of them, every statement's variable in the function's own file | 623 (613) |
| of them, with a run in another file | 212 (266) |
| startup statements | 9,736 (10,162) |
| setting a variable that lives in another file (a setter export today) | 2,093 (2,533) |
| runs in startup functions with more than one run | 1,322 (1,525) |
| of them one statement long | 610 (718) |
| of them under 5 lines | 639 (779) |
| runs in the main chunk's startup function | 344 (343) |

### The design, as far as it can be settled

- **Where.** In the runnable emit (`emit::cjs`), when the startup
  statement is written: the named text and the next run's prior stay one
  startup function per chunk, so matching and naming see no parts.
- **What may be a part.** A run of statements that use no `this`, `await`,
  `yield`, `arguments` or `return` outside a nested function and declare
  nothing. Anything else stays in the startup function, in its place.
- **Execution order.** The calls stand in the input's order and a part
  keeps its statements' order, so the order is the input's by
  construction. Nothing has to be proven.
- **Names.** A part is paired with the previous tree's part by its
  statements (mutual best, as the module step pairs startup functions) and
  keeps that name whatever was inserted before or inside it. A part with
  no predecessor is named from the first variable it sets
  (`setUpWordDiff`), which is a model's name. The simulation paired all
  but 7 to 70 of 1,300 to 1,500 parts a hop.
- **Load order.** A part is a function declaration and does nothing at
  load. The file of the startup function already requires the files whose
  variables it sets. The leading init calls stay in
  `.humanify/load-order.js` as they are.
- **Setter exports.** A part sets variables of its own file, so the 2,093
  statements that write through a setter today would stop needing one.
- **Layout record.** A part is a unit with a body, like a startup function
  today, and a call line is linker text. The record's format, `cargo dev
  layout check` and the labeller would each need the new kind.
- **Cold output.** A cold tree has one file per chunk, so every startup
  function is one run. If only startup functions with more than one run
  are cut, a cold tree does not change at all, and neither does the eval's
  scratch-base pair. If every startup function is cut, every one of the
  1,664 changes.

### What cannot be settled from the stated preferences

1. **The chunk file.** Without regrouping what `src/traffic-mode-queue.js`
   already holds, parts leave 970 to 8,400 moved lines a hop in that file
   and add 100 to 170 functions to it whose edges are accidents. Grouping
   that file once by source module would fix both and costs one hop in
   which its 26,000 to 80,000 lines change file. Stability first says no;
   the gain of step 2 depends on it.
2. **Small parts.** 46% of the runs are one statement. With a floor (a
   run under 5 lines stays in the startup function) the simulation has
   638, 648, 679 and 692 parts instead of 1,322 to 1,525, and 1,687,
   4,896, 19,257 and 4,385 lines differ instead of 1,733, 4,940, 19,201
   and 4,340. So a floor of 5 lines costs nothing measurable. Whether 5
   is the right size for a reader was not asked.
3. **Whether to build it at all.** `input-reordered` is labelled as the
   input's own move, not as noise. Parts would turn 22% to 64% of it into
   call-list lines at the price of 1,300 or more new functions, a new kind
   in the layout record and the labeller, and a first hop on which every
   cut startup function changes.

Options: (a) build parts for startup functions with more than one run,
with a floor, and accept the chunk file's share; (b) regroup the chunk
file once, then build parts; (c) leave the order as the input has it.

## Tests

- Unit, at the owner (`place/assign/fossil/fossil_test.rs`): a new
  statement between two statements of one file joins it; between two of
  the chunk's file it stays; a short run joins the file it reads, the file
  before it on a tie; a long run becomes a file named by its first
  function, takes no path in use, keeps its file on the next hop and takes
  what is added inside it; a run that declares only minified names is no
  file; library code beside a new statement is no evidence; a statement
  the previous tree names in two files, or whose shape it holds, is not
  new; a bare declaration is new by its name; a previous name whose
  statement lives on elsewhere hides no new code; the trail's tiers.
- e2e: the new fixture `bun-chunk-parts` (the `parts` app of
  `test/e2e/fixtures/bun-apps`, Bun 1.3.14, `--compile --splitting
  --format esm --minify`): two lazy chunks, each several source modules as
  plain module code, split by the module markers. v1.1.0 moves the module
  `gauge` from one chunk to the other, adds a constant and a function in
  its middle, adds a module `meter` between `gauge` and `lamp`, and swaps
  two imports so that load-time statements change order. Two new
  expectations read the second tree: `togetherAfter` (the new function is
  in the file of gauge's code) and `apartAfter` (meter is in neither
  neighbour's file). With main's binary the new function and meter both
  land in the other chunk's file.
  `dev/eval/goldens/e2e.golden.txt` gained the fixture's four launches and
  its detect line; no existing line changed.

The fixture does not hold step 2: nothing asserts that unchanged startup
lines keep their place, because nothing keeps them there.

## The real-model walk

Two walks over 2.1.270 to 2.1.278 with the real model, one with main's
binary and one with the branch's. Each is one run from its own cold tree,
so file names differ between the two and small differences prove nothing.
Lines outside `.humanify`, summed over the eight hops:

| | main | branch |
| --- | --- | --- |
| trees that boot and answer a prompt | 9 of 9 | 9 of 9 |
| real | 191,679 | 192,802 |
| kept | 13,768 | 13,314 |
| input-moved | 6,442 | 6,424 |
| noise | 24,545 | 24,678 |
| of which moved to another file | 2,819 | 2,828 |
| of which renamed | 2,627 | 2,882 |
| wiring | 1,098 | 1,165 |
| unknown | 11,705 | 11,714 |
| paired statements that changed file (the run's own counter) | 0 | 0 |

The rise in moved lines that the second stub hop showed does not appear
with a real model: 2,819 against 2,828.

Where the branch put the 5,320 new statements of the eight hops:

| | statements |
| --- | --- |
| joined the file of the paired statements around them | 218 |
| written to 77 new files | 1,311 |
| stayed in the chunk file | 3,791 |

So about 29% of new statements left the chunk file. The largest file at
2.1.278 is 289,948 lines against 291,101 on main: the rule stops some
growth, it does not shrink what a cold run already put there.

## What this does not show

- The real-model walk is one run per side with no band, over eight hops.
- A name the model failed on can still name a file when it does not look
  like a minifier's token (`FTt$1` does not).
- A statement that was edited and whose name was not carried is read as
  new and may change file. The second stub hop shows the effect at its
  worst; the real-model walk does not show it.
- The size from which a run is a file is one number, chosen from four
  hops of one app.
- A short run's file is chosen by the names it mentions, not by who reads
  it. How often that picks the wrong one of the two files was not
  measured.
- New code between two statements of the chunk file still lands there:
  27, 359, 1,396 and 1,338 lines on the four hops.
- The step 2 numbers are a simulation: statements are paired by their
  exact text, the file of a statement is read from the first name it
  assigns, and real changes are not separated from moved lines. No emit
  exists.
- `cargo dev eval neutrality` was not run; step 1 changes output on every
  hop with new code.
