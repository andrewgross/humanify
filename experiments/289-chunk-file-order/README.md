# exp289 — a startup statement keeps its place when Bun moves it to another chunk

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
commit). Two changes. The pipeline writes a startup function in pieces,
so that a statement the input moved to another chunk keeps its place in
the output file. The diff labeller no longer blames a stretch for
crossing one the diff kept no line of, and knows a crossing that follows
from a swap the input made (label cards are `scorerVersion` 6). Measured
with the stub model on the real previous trees of the stored walk
(`/work/mini-286/init3`, 2.1.270 to 2.1.278). No real-model run was made.
One rule was built on a guess and taken back (see "A rule that was taken
back"). Branch `exp289-chunk-file-order`, cut from main at 6960d464a; main
(exp290) was merged in at 62daa45a5. A real-model walk of 23cc72470 was
then run by the coordinator; its result and what was changed after it are
in the next section, which is newer than everything below it.

## The first real-model walk, and what it changed

`/work/mini-286/order` (23cc72470, 2.1.270 to 2.1.278, 9 of 9 trees boot)
against `/work/mini-286/init3` (main 6960d464a), both labelled with the
branch tip's labeller. Lines outside `.humanify`, eight hops:

| | main's walk | the branch's walk |
| --- | ---: | ---: |
| all changed lines | 246,803 | 240,840 |
| real | 191,197 | 190,945 |
| kept | 13,047 | 13,096 |
| input-moved | 25,853 | 26,668 |
| noise | 14,421 | 7,862 |
| `moved-in-file` | 6,829 | 547 |
| wiring / unknown | 915 / 1,370 | 907 / 1,362 |

Two walks are two model draws and there are no bands, so differences of
a few hundred lines prove nothing. The fall of `moved-in-file` is in the
files and of the size the stub runs showed.

**Noise as first labelled ROSE, to 19,214 (`moved-in-file` 11,899).**
Those cards were made with a harness built before the labeller's second
rule (d2a5ed569, "a crossing that follows from a swap the input made").
Without that rule every statement Bun reorders inside a chunk whose
startup function is in pieces reads as moved by the pipeline, because it
passes the other chunks' text that stands in the cuts. The test that
fails is the old `moved_with_chunk_leavers`: one crossing with a kept
stretch of another chunk that stayed in its chunk.

| hop | `moved-in-file`, first labels | with the tip's labeller | what is left |
| --- | ---: | ---: | --- |
| 2.1.272 → 2.1.273 | 2,571 | 20 | 13 a new chunk's statements taken from two places, 4 reordered by the input, 3 not classified |
| 2.1.273 → 2.1.274 | 6,493 | 144 | 8 changed chunk, 4 small top-level look-alikes, 2 reordered, 130 not classified |
| 2.1.274 → 2.1.275 | 2,571 | 123 | 50 a new chunk's statements taken from two places, 5 look-alikes, 68 not classified |
| 2.1.275 → 2.1.276 | 48 | 48 | 46 a part put back in running order (below), 2 a look-alike |

So 2,551, 6,349 and 2,448 lines were the labeller's limit (class i of the
coordinator's question), none was a diff displacement the script could
show (class ii), and the real pipeline moves (class iii) were the 13 and
50 lines above, the 46 lines of the calm hop, and the lines the next
paragraph is about.

**Two real pipeline moves the walk showed.**

- *A part was put back in running order one hop late.* At 2.1.275 a small
  chunk was merged back into the main chunk. Its six statements kept
  their text's place, as a part of the main chunk's startup function that
  stands out of running order. At 2.1.276, a hop with almost no upstream
  change, the rule read them as statements of the main chunk that were
  out of order and moved them 363 lines to where they run
  (`saveSkillHelp = …` and five more, `Part9` → `Part7`, 24 lines on each
  side).
- *A statement moved past a cut.* On 2.1.274 → 2.1.275 the branch's walk
  has 872 more lines than main's. The statement followed under "The
  second hop" below is in the real trees too: `fetchUrlTool = …`, 568
  lines, in `initFileSystemOpsPart4` at 2.1.274 and in `Part3` at
  2.1.275, with 1,490 lines of other chunks' startup text between the
  two parts.

Both have one cause: the rule kept one rising run of statements per
previous startup FUNCTION, so a part's statements were held to the
function's running order. It now keeps one rising run per previous
function or PART (`startup_place`, `Seen::anchors`). A part that stands
out of running order stays where it is, a new chunk's statements taken
from two parts keep both places, and a statement the input moves past a
cut keeps its place and becomes a part of its own.

Stub runs on the branch walk's own real trees, the merged binary
(62daa45a5) → this rule:

| hop | all changed lines | real | input-moved | noise | `moved-in-file` | pieces in the tree | boot, layout check |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.273 → 2.1.274 | 54,937 → 50,557 | 31,868 → 31,974 | 15,995 → 11,529 | 3,098 → 3,099 | 1,266 → 1,281 | 47 → 89 | OK |
| 2.1.274 → 2.1.275 | 56,939 → 53,462 | 43,041 → 41,771 | 6,651 → 4,689 | 2,343 → 2,339 | 1,211 → 1,207 | 60 → 115 | OK |
| 2.1.275 → 2.1.276 (calm) | 1,904 → 1,852 | 1,607 → 1,602 | 0 → 0 | 289 → 242 | 48 → 2 | 60 → 62 | OK |

(About 1,100 of the `moved-in-file` lines of the first two hops are the
stub-only block described under "Totals".) The price is pieces: a hop on
which Bun reorders a chunk about doubles them, at about three lines a
cut (`linker-changed` 103 → 224 and 206 → 362). Whether a file with 115
small parts reads worse than a diff that is 6% longer is a judgement the
numbers do not make. A real-model walk with this rule was not run.

A tree with pieces written before the merge commit has no `of` on its
later pieces and fails the layout check's one-name-per-binding rule; the
runs above read such trees as previous trees without trouble.

## Totals

Lines are lines outside `.humanify`. There are no bands for these labels;
every comparison below is the same input, the same previous tree and the
same stub or the same trees, so no model draw is in it.

### The pipeline, with the stub, on the real previous trees

Main's binary (6960d464a) → the branch's, both labelled by the branch's
labeller. The branch's binary was built at 0f569e0ab
(`cargo dev build-bin`); the pipeline's code at the tip is the same
(`git diff 0f569e0ab HEAD -- crates/humanify-ag-core crates/humanify-ag-cli`
is empty). Each run is `cargo dev run stub <bin> <input> <out> <previous
tree's humanified.js> --library-index <the full index>`. The stub names
every new identifier `<name>Renamed`, so the absolute numbers are far
above a real run's.

| hop | all changed lines | real | kept | input-moved | noise | wiring | unknown |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.272 → 2.1.273 | 28,427 → 26,666 | 21,707 → 21,736 | 1,457 → 1,456 | 2,661 → 2,661 | 2,262 → 473 | 144 → 144 | 196 → 196 |
| 2.1.273 → 2.1.274 | 57,333 → 54,715 | 32,196 → 31,854 | 3,381 → 3,339 | 15,675 → 15,889 | 5,599 → 3,154 | 222 → 222 | 260 → 257 |
| 2.1.274 → 2.1.275 | 56,119 → 55,669 | 42,532 → 42,369 | 4,350 → 4,314 | 6,212 → 6,213 | 2,534 → 2,283 | 153 → 153 | 338 → 337 |
| 2.1.277 → 2.1.278 (calm) | 2,328 → 2,328 | 2,225 → 2,225 | 24 → 24 | 0 → 0 | 69 → 69 | 8 → 8 | 2 → 2 |
| the three hops with a move | 141,879 → 137,050 | 96,435 → 95,959 | 9,188 → 9,109 | 24,548 → 24,763 | 10,395 → 5,910 | 519 → 519 | 794 → 790 |

| hop | `moved-in-file` | `moved-file` | `linker-moved` | `reshaped` | `linker-changed` (real) | `input-reordered` | `input-regrouped` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.272 → 2.1.273 | 1,838 → 28 | 10 → 10 | 187 → 193 | 65 → 74 | 55 → 82 | 2,585 → 2,585 | 76 → 76 |
| 2.1.273 → 2.1.274 | 3,736 → 1,264 | 13 → 13 | 230 → 236 | 838 → 840 | 90 → 107 | 7,661 → 7,692 | 7,994 → 8,177 |
| 2.1.274 → 2.1.275 | 1,464 → 1,201 | 19 → 19 | 356 → 354 | 153 → 169 | 181 → 220 | 6,039 → 6,040 | 173 → 173 |
| 2.1.277 → 2.1.278 | 0 → 0 | 0 → 0 | 0 → 0 | 0 → 0 | 7 → 7 | 0 → 0 | 0 → 0 |

- `moved-in-file` falls from 7,038 to 2,493 on the three hops. 2,212 of
  what is left, on both sides, is one block of `src/executor-tool.js`
  that only a stub run on a real tree moves (1,122 and 1,090 lines on two
  hops; the stored real-model walk moves 2 lines there, and the second
  stub hop none). Without that block: 4,826 → 281.
- `linker-moved` and `reshaped` do not fall. They are not fallout of the
  moved startup statements.
- `linker-changed` rises by 27, 17 and 39 lines: the lines a cut adds
  (the call of the next piece, a closing line, the next piece's first
  line). The labeller counts them as real: the chunk's linker text
  changed because the input moved code out of it.
- On the calm hop the two trees are the same, byte for byte, `.humanify`
  included (`diff -rq`: 0 files).

| hop | paired statements / moved to another file, both | startup functions in pieces / pieces / files, branch | files held for the load order | `--version` and one prompt, both | layout check, branch | run time, main → branch |
| --- | --- | --- | ---: | --- | --- | --- |
| 2.1.272 → 2.1.273 | 65,849 / 0 | 7 / 18 / 11 | 0 | OK | every rule holds | 6m09 → 6m01 |
| 2.1.273 → 2.1.274 | 66,447 / 0 | 5 / 15 / 6 | 0 | OK | every rule holds | 7m22 → 6m36 |
| 2.1.274 → 2.1.275 | 67,299 / 0 | 9 / 23 / 9 | 0 | OK | every rule holds | 7m04 → 7m05 |
| 2.1.277 → 2.1.278 | 70,086 / 0 | none | 0 | OK | every rule holds | 5m46 → 5m53 |

### The second hop, each binary on its own 2.1.274 tree

2.1.275 after the 2.1.274 tree the same binary wrote from the real
2.1.273 tree.

| | main | branch |
| --- | ---: | ---: |
| all changed lines | 54,195 | 54,823 |
| real | 41,430 | 41,809 |
| kept | 4,148 | 4,188 |
| input-moved | 6,202 | 6,640 |
| noise | 1,921 | 1,695 |
| `moved-in-file` | 386 | 127 |
| `input-reordered` | 6,029 | 6,465 |
| `linker-changed` | 181 | 213 |
| startup functions in pieces / pieces | | 12 / 34 |
| paired statements / moved to another file | 67,286 / 0 | 67,286 / 0 |
| boots and answers a prompt | yes | yes |

The pieces of the first hop are still there under their names
(`initFileSystemExitUtilsPart2` to `Part5`, two more after them), and the
first hop's saving is not paid back: no startup statement goes back to
where main prints it. But the second hop is not free. Its diff is 628
lines longer than main's (1.2%): 379 real, 438 input-moved, 40 kept, and
229 fewer of noise and unknown. The cause was found on one statement, and
it is the price of the layout:

```
branch 2.1.274   272943  function initFileSystemExitUtilsPart4() {
branch 2.1.274   275200    fetchUrlTool = (0, clientContext.createToolDefinition)({     statement 171 of 178, 568 lines
branch 2.1.274   275799  function initFjordQuartzJuniperBirchPart2() {                  other chunks' startup text,
                         …                                                              1,400 lines
branch 2.1.274   277234  function initFileSystemExitUtilsPart5() {

branch 2.1.275   277831  function initFileSystemExitUtilsPart5() {
branch 2.1.275   278127    fetchUrlTool = (0, clientContext.createToolDefinition)({     statement 62 of 580
```

Upstream edited that statement and Bun moved it 22 statements down in
the main chunk (statement 699 of 1,220 → 721 of 1,239 in main's trees).
In main's tree it passes 22 short statements, and the diff holds those.
In the branch's tree the cut between `Part4` and `Part5` lies on its way,
with 1,400 lines of other chunks' startup text in it, so the diff holds
the 568-line statement on both sides instead, as changed code. A
statement that Bun moves inside its chunk across a cut passes the text
that stands in the cut.

### A cold run

2.1.274 with no previous tree, stub model, both binaries (38 minutes
each): the two trees are the same, byte for byte, `.humanify` included
(`diff -rq`: 0 files). Both boot and answer a prompt, and the layout
check holds. Nothing is cut without a previous tree.

| | main | branch |
| --- | ---: | ---: |
| files under `src/` | 1,695 | 1,695 |
| lines under `src/` | 1,339,746 | 1,339,746 |
| largest file (`src/summit-meadow-willow-juniper.js`) | 245,839 | 245,839 |
| second (`src/summit-nectar-birch-meadow.js`) | 112,837 | 112,837 |
| third, fourth, fifth | 36,933 / 36,040 / 22,770 | 36,933 / 36,040 / 22,770 |

With a previous tree the largest file grows by the lines the cuts add:
`src/file-system-exit-utils.js` has 283,969 → 283,975 lines at 2.1.273,
282,483 → 282,510 at 2.1.274, 284,690 → 284,699 at 2.1.275 and
284,688 → 284,718 on the second hop (main → branch).

### The labeller alone, on the stored real-model walk

The trees are the stored walk of main (2.1.270 to 2.1.278); nothing was
run again but the labeller. Card version 5 → 6.

| hop | input-moved | noise | `moved-in-file` | `input-reordered` | all changed lines |
| --- | --- | --- | --- | --- | ---: |
| 2.1.274 → 2.1.275 | 3,127 → 6,202 | 4,491 → 1,416 | 3,443 → 368 | 2,952 → 6,027 | 52,135 |
| the other seven | same | same | same | same | 194,668 |
| all eight | 22,778 → 25,853 | 17,496 → 14,421 | 9,904 → 6,829 | 13,821 → 16,896 | 246,803 |

Real, kept, wiring and unknown are the same on every hop, and every
card's labels add up to the diff's count. Main's five stub trees get the
same card from the second labeller rule as from the first alone.

### What a real-model walk should show (not run)

A script that applies the pipeline's rule to the stored trees' files
(`/work/exp289/scripts/sim.py`, not in the repo; it places the pieces as
the rule does and does not check the load order) and counts the lines
`diff --minimal` holds per file, over the files with five or more
`moved-in-file` lines:

| hop | lines the diff holds in those files, stored → with the rule | saved |
| --- | --- | ---: |
| 2.1.270 → 2.1.271 | 10,890 → 9,598 | 1,292 |
| 2.1.271 → 2.1.272 | 593 → 512 | 81 |
| 2.1.272 → 2.1.273 | 11,831 → 10,065 | 1,766 |
| 2.1.273 → 2.1.274 | 23,301 → 20,669 | 2,632 |
| 2.1.274 → 2.1.275 | 23,524 → 23,118 | 406 |
| 2.1.275 → 2.1.276 | 168 → 168 | 0 |
| 2.1.276 → 2.1.277 | 11,262 → 10,744 | 518 |
| all | | 6,695 |

Each hop is taken from the stored previous tree, so this is seven first
hops. It does not hold the cost the second stub hop shows. With the
labeller's 3,075 lines, about 350 of the 9,904 `moved-in-file` lines
would be left.

## What was wrong

From 2.1.248 Bun writes each chunk as plain module code, and the chunk
linker (`unpack::chunk_link`) gathers every statement of a chunk that runs
at load in one startup function, `var initName = __esm(() => { … })`. A
statement that is paired with a previous statement stays in that
statement's file, so a file that held one chunk in the cold tree holds, a
few versions later, the code of many chunks and each chunk's startup
function.

### Code that changed chunk (the pipeline's part)

When Bun moves a source module to another chunk, its declarations stay in
their file. Its load-time statements run in the other chunk's startup
function, and the emit wrote that function whole wherever its statement
stood in the file. A new chunk's function is a new statement, and the
aligner put it at the head of the file.

Stored walk, `src/file-system-exit-utils.js` (282,428 lines at 2.1.274).
At 2.1.274 Bun moved about 500 KB out of the main chunk into new chunks,
and the file went from 5 startup functions to 31:

```
2.1.273  267124  var initFileSystemExitUtils = (0, globalContext.__esm)(() => {
2.1.273  269334    tagRegex = new RegExp(`<(?=/?(?:${allowedTagNames.join("|")})(?:[>\\s/]|$))`, "gi");

2.1.274    5088  var initObserverFanout = (0, globalContext.__esm)(() => {
2.1.274    5089    (0, loadOrder.beforeObserverFanout)();
2.1.274    5090    tagRegex = new RegExp(`<(?=/?(?:${allowedTagNames.join("|")})(?:[>\\s/]|$))`, "gi");
2.1.274    5091  });
2.1.274  271218  var initFileSystemExitUtils = (0, globalContext.__esm)(() => {
```

The statement did not change. It went 264,000 lines up because its chunk
is new. 2,495 lines of that hop are this, and 6,478 of the 9,904
`moved-in-file` lines of the eight hops.

### One moved stretch blamed for thousands (the labeller's part)

The labeller calls a stretch of unchanged code `input-reordered` when
every stretch it changed order with is of its own input file and the
input swapped them too. On 2.1.274 → 2.1.275 Bun reordered the modules
of the main chunk, and the output followed. But upstream had also turned

```
clearCollectionStore = (0, caCertificates.clearCollection)(createValueStore(), entry => {
  entry.get()?.();
  entry.set(undefined);
});
```

a startup statement, into a function that returns the same call:

```
var initializeClearStore = () => (0, caCertificates.clearCollection)(createValueStore(), entry => {
  entry.get()?.();
  entry.set(undefined);
});
```

The inner arrow function is unchanged input, so its three lines are a
stretch of their own. They went from line 278,780 (inside the startup
function) to line 66,169 (a top-level statement), while the input kept
the arrow after everything it had been after. Every reordered startup
statement before it had now "changed order with a stretch the input kept
in order", and 3,073 lines that the input had reordered were labelled
`moved-in-file`. The diff itself holds all three lines of that stretch on
the 2.1.275 side: no order with it was kept, so it cannot be the reason
any other line is in the diff.

## The diagnosis, hop by hop

`moved-in-file` lines outside `.humanify` on the stored walk's cards
(card version 5), read with a script that takes each line's statement
from the two layout records, pairs statements by their text, and compares
input chunk, input byte and output line
(`/work/exp289/scripts/diagnose.py`, not in the repo).

| hop | `moved-in-file` | (a) changed chunk, we chose the new place | (b) input kept the order, the output did not | (c) input reordered, the labeller did not see it | (d) not classified |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2.1.270 → 2.1.271 | 1,142 | 1,090 | 2 | 22 | 28 |
| 2.1.271 → 2.1.272 | 118 | 118 | 0 | 0 | 0 |
| 2.1.272 → 2.1.273 | 1,838 | 1,823 | 0 | 4 | 11 |
| 2.1.273 → 2.1.274 | 2,632 | 2,499 | 2 | 2 | 129 |
| 2.1.274 → 2.1.275 | 3,443 | 322 | 15 | 3,073 | 33 |
| 2.1.275 → 2.1.276 | 6 | 0 | 6 | 0 | 0 |
| 2.1.276 → 2.1.277 | 725 | 626 | 8 | 2 | 89 |
| 2.1.277 → 2.1.278 | 0 | 0 | 0 | 0 | 0 |
| all eight | 9,904 | 6,478 | 33 | 3,103 | 290 |

- (a) is a startup statement whose input chunk is not the partner of the
  chunk it was in. 12 of the 6,478 lines stayed in their chunk and only
  changed order with such statements.
- (b) is top-level statements such as `var HEARTBEAT_TIMEOUT_MS = 5000;`
  and `function shouldProcess(…) { return false; }`: small look-alikes
  that the emit's aligner (`emit::align`) placed elsewhere. 33 lines in
  eight hops; nothing was built for it. That the aligner is the step is
  inferred from it being the only step that orders a file's top-level
  statements; the single cases were not traced.
- (c) is a statement that stayed in its chunk and whose every crossing
  with a statement of its own chunk the input swapped too. The test that
  failed is `difflabel::order::moved_by_input`: it returns "not the
  input's" on the first stretch of the same input file whose order the
  input kept, whatever that stretch is. On 2.1.274 → 2.1.275 it was the
  arrow function above for 3,064 of that file's runs.
- (d) is statements the script could not pair by text (a renamed
  identifier inside them) or with no crossing it could find.

## The rule

### The pipeline: `emit::startup_place`

A startup statement is written where the previous tree's file has it.

1. **Which statement is which.** A statement of a startup function is
   the previous tree's statement with the same text (compared without
   indentation), when that text stands once on each side in the file.
   A statement left over is the one previous statement left over that
   sets the same name (`x = …`, `file.x = …`).
2. **What keeps its place.** Per previous startup function the statements
   came from, a longest run of them in rising previous order keeps its
   place. Since the real-model walk the run is per previous function or
   part: a statement that changed order inside the part it stood in
   follows the kept statement of that part before it, and one the input
   moved past a cut keeps its place. A new statement follows the
   statement before it.
3. **Pieces.** The file's startup statements are then in one order.
   Every run of statements of one function that also run one after the
   other is a piece. The first piece is the startup function itself, cut
   after its last statement there; every later piece is a function
   declaration, `function initNamePart2() { … }`, that the piece before
   it calls as its last statement.
4. **Where a piece stands.** A piece whose first kept statement stood at
   the start of a previous startup function takes the place of the
   function that is it now (the two hold more of each other's statements
   than any other; on a tie the one of the same name). Any other piece
   follows the piece before it.
5. **Names.** A later piece keeps the name of the previous part its first
   kept statement stood in; a new one takes the first number no part of
   the file has and no name of the program uses.

```
before                               after: `second` runs in initN, which initA starts first

var initA = __esm(() => {            var initA = __esm(() => {
  first = …;                           (0, loadOrder.beforeA)();
  second = …;                          first = …;
  third = …;                           initAPart2();
});                                  });
                                     var initN = __esm(() => {
                                       second = …;
                                     });
                                     function initAPart2() {
                                       third = …;
                                     }
```

The three statement lines stand in the order they stood in. The diff
holds the lines the cut and the new function added, not the statements.

**Why the load is the input's.** Each startup function runs its own
statements in the input's order: a piece holds consecutive statements and
ends by calling the next. A later piece is a function declaration, which
is hoisted, so it may stand anywhere. The startup functions themselves
are `var` statements; the order they would stand in is checked with the
load-order rule the aligner already uses (`emit::load_order`), and a file
it does not allow is written as without the rule
(`startupPlaces.filesHeldByLoadOrder`).

**What is never cut.** A startup function that reads `this`, `arguments`,
`super` or `new.target` (through inner arrow functions too), returns,
awaits or yields in its own body, declares a variable, function or class
in its body, takes a parameter, or is not an arrow function. Its
statements are printed as before.

**Where the previous places come from.** The layout record lists a later
piece as a unit of kind `initPart` and the call of the next piece as
`nextPart`. The next run reads each file's startup statements from the
record's lines and the file's text (`read_prior_startup`). Without a
previous tree nothing is cut.

**The post-split reconcile.** It located a rename by counting the file's
last statements, which a file with pieces has more of. It now reads which
statement each written entry is a piece of (`FileLines::pieces`).

### The labeller: `difflabel::order`

**A stretch the diff keeps no line of** is in no order the diff kept, so
it is not why another stretch is in the diff. When a stretch changed
order with at least one stretch the diff keeps a line of, only those
stretches are asked; when it changed order with none, the rule is the old
one. A line is kept when neither side's diff holds it and it is the same
number among the kept lines of its file on both sides (the lines a diff
keeps pair up in order). The second half matters: the closing line of the
arrow function above is not in the diff on the 2.1.274 side, because the
diff paired it with another closing line.

**A crossing that follows from a swap the input made.** Once a startup
function is in pieces, other chunks' startup text stands between its
pieces. When Bun then moves a statement past a statement of its own
chunk, it also passes whatever stands between the two. A crossing with a
stretch of another chunk that stayed in its chunk is the input's doing
when that stretch stands between the stretch and a stretch of its own
file it changed order with (in the from tree) and is on the same side of
that own stretch in both trees: having passed the own stretch, as the
input did, it had to pass the other. A stretch of another chunk beyond
the swapped one, or one that changed sides of it, still makes the line
`moved-in-file`, and code that itself changed chunk gets nothing from
this. Without it the second stub hop read 2,331 lines the input had
reordered as `moved-in-file` (2,458 → 127 with it). On main's trees it
changes nothing: main never prints one chunk's startup text inside
another's.

## A rule that was taken back

The second stub hop's diff held about 350 more lines of changed startup
code on each side than main's. The first reading was that statements the
previous tree does not have were written beside a statement that had
come from another startup function, away from their own function's text.
A rule was built for it (08d63848a: such a statement follows the last
statement before it that stood in its own function's previous text) and
the hop was run again: 54,829 lines against 54,823, and two more pieces.
The guess was wrong. The cause is the one shown under "The second hop"
(a statement moved inside its chunk across a cut), found by following one
statement through both pairs of trees. The rule was taken out again
(8a4df8ac4); the pipeline's code at the tip is that of 0f569e0ab.

## Tests

Each was written first and seen to fail, except the tests of what is
never cut and of the load-order hold: those guards were in the first
build of the emit, and their tests passed when written.

- `emit/startup_place/startup_place_test.rs` (the rule): the same
  functions are left alone; a reorder inside one function follows the
  input; statements that went to a new function keep their place and cut
  the old one; a new function made from two places is cut too; a cut tree
  is written the same again; a part keeps its name when another cut comes
  before it and a new part takes a free number; a function that took
  statements from another, or took another in whole, keeps both places;
  a new statement stays with the one before it; an edited statement is
  known by the name it sets; a repeated statement claims no place; a
  renamed function keeps its place; the record of a tree is read back.
- `emit/cjs/cjs_test.rs` (the emit, with Node): the cut file's text, the
  statement lines in the same order as before, the same output as the
  uncut tree when run; the same file on the next run; the lines each
  piece holds; a function a plain function would change (`this`,
  `arguments`, `return`, a declaration) is written whole; a file whose
  load needs another order is written as it is.
- `layout_record/layout_record_test.rs`: a startup function in pieces
  lists each piece with the lines the file has them at.
- `finish/reconcile/reconcile_test.rs`: a rename inside a later piece is
  carried to its statement of the bundle, its name counted over the
  pieces in the order they run.
- `difflabel/order_test.rs`, `label_test.rs`: a crossing with a stretch
  the diff charges whole is not why a stretch is charged; one the diff
  keeps still counts; a stretch that only crossed charged stretches is
  judged by them; a charged stretch does not excuse code that left its
  chunk; a line the diff paired with another line keeps no order of its
  unit; a crossing with another chunk that follows from a swap the input
  made is the input's doing, in both directions; one beyond the swap, or
  with a stretch that changed sides of the swapped one, is not; code that
  left its chunk gets nothing from it.
- e2e: the new fixture `bun-chunk-rechunk` (the `rechunk` app of
  `test/e2e/fixtures/bun-apps`, Bun 1.3.14). Panel's chunk holds gauge,
  dial and knob; every module builds a `<TAG>-LOAD` label while it loads.
  In v1.1.0 desk imports dial too and Bun moves dial into a new chunk.
  The new expectation `sameOrder` holds the four labels of the file in
  one order in both trees. Main's binary prints `DIAL-LOAD` at line 22
  and `GAUGE-LOAD` at line 1,015; the branch keeps gauge, dial, knob,
  panel, with panel's startup function in two pieces. Both trees print
  what the input prints. `dev/eval/goldens/e2e.golden.txt` gained the
  fixture's four launches and its detect line.

## Known failure cases

- **Another file.** Only startup functions of one output file trade
  places. When the chunk a statement went to has its startup function in
  another file, the text moves to that file as before. The labeller calls
  those lines `input-regrouped` (input-moved, not noise): 8,000 lines on
  the stored 2.1.273 → 2.1.274, of which 3,904 removed and 4,093 added
  lines are startup statements. A piece that lives in another file would
  need an export, a require and the load-order check across files; it
  was not built.
- **A reorder inside one chunk** is printed in the input's order as
  before (`input-reordered`, input-moved: 16,896 lines over the eight
  hops with the new labeller). The same pieces could hold the previous
  order there too, at about three wrapper lines a cut; exp284 counted 192
  to 456 statements out of order a hop. Not built: the file would gain
  hundreds of small functions a hop.
- **A move inside the chunk across a cut** cost 628 lines on the second
  stub hop and 872 on the real walk's 2.1.274 → 2.1.275. The rule added
  after the walk keeps such a statement in place and pays in pieces
  instead (see the top section).
- **A statement edited and renamed at once** is a new statement and
  follows the statement before it.
- **A chunk that is gone.** Statements of a previous startup function
  that no function of this run is (its chunk was merged into another)
  follow the piece before them in the file, not the place of the function
  that is gone. Where top-level statements stood between the two, the
  text moves past them.
- **A startup function that is never cut** (see the rule) still moves
  its statements with the chunk.
- **Pieces stay.** Two pieces join again only when nothing stands
  between them any more. A file gains about three lines a cut and keeps
  them.
- **The labeller's rule is about the diff, not the input.** A stretch
  that the pipeline moved and that the diff happens to keep a line of
  still makes every stretch it crossed `moved-in-file`. A stretch with no
  kept line that crossed a stretch only through lines the layout record
  does not pair (a line of changed code that reads the same) was never
  seen and still is not.

## What this does not show

- No real-model run. Every tree here was named by the stub, which names
  a new identifier `<name>Renamed` and a new module after four words.
  What a real walk should gain is a simulation over the stored trees'
  files, seven first hops; it holds neither the cost of later hops nor
  anything the model's names do.
- There are no bands for these labels: nobody has measured how far they
  move between two runs of one commit. The comparisons above are the same
  input, the same previous tree and the same stub, so no model draw is in
  them.
- A part is named after its startup function. When the model renames that
  function on a later hop, its parts take new names (two lines each).
  That did not happen with the stub and was not measured.
- The post-split reconcile and the carry were tested on a made-up file
  with pieces, not on a real hop: the stub makes no rename for them to
  carry.
- `cargo dev eval neutrality` was not run. On the one calm hop that was
  run (2.1.277 → 2.1.278) and on the cold run the branch's tree is main's,
  byte for byte.
- One second hop was run, on the hop with the most reordering inside the
  main chunk. A walk of several hops on the branch's own trees was not:
  how the pieces and the cost of moves across cuts add up is not known.
- Why main's and the branch's stub trees both move a block of about
  1,100 lines inside `src/executor-tool.js` on 2.1.273 → 2.1.274 and on
  2.1.274 → 2.1.275, where the real-model walk moves 2 lines, was not
  examined. It is the same in both, it is top-level code and no startup
  statement, and the second stub hop does not have it.
- Class (b) of the diagnosis (33 lines) and the 290 lines the script did
  not classify were not followed up.
