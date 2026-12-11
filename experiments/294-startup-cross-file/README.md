# exp294 — a startup statement keeps its file when Bun moves it to a chunk whose startup function is in another file

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
commit). Measured with the stub model on the real previous trees of the
stored walk `/work/mini-286/order2` (2.1.270 to 2.1.278), four first
hops, one second hop on the branch's own tree, and a cold run. Every
tree the branch's binary wrote answers `--version` and one prompt. No
real-model run was made. Not merged. Branch `exp294-startup-cross-file`,
cut from main at dc1cddaf3.

## Totals

Lines are lines outside `.humanify`. There are no bands for these
labels. Every before/after below is the same input, the same previous
tree and the same stub, so no model draw is in it. The stub names every
new identifier `<name>Renamed` and every new module after four words, so
the absolute numbers are above a real run's.

### How much of the walk's diff this is

The stored real-model walk, its own label cards (card version 6). A line
labelled `input-regrouped` was looked up in its tree's layout record:
is it inside a startup function, which name does its statement set, and
where does the other tree have the one startup statement that sets that
name.

| hop | `input-regrouped` | startup statement, the other tree has it in another file, the declaration stayed (the target) | startup statement, its declaration moved too | other startup lines | declarations and functions | target statements (both sides) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 2.1.270 → 2.1.271 | 329 | 295 | 2 | 24 | 8 | 20 |
| 2.1.271 → 2.1.272 | 32 | 32 | 0 | 0 | 0 | 6 |
| 2.1.272 → 2.1.273 | 75 | 75 | 0 | 0 | 0 | 14 |
| 2.1.273 → 2.1.274 | 8,251 | 8,194 | 0 | 54 | 3 | 168 |
| 2.1.274 → 2.1.275 | 148 | 132 | 0 | 14 | 2 | 8 |
| 2.1.275 → 2.1.276 | 0 | | | | | |
| 2.1.276 → 2.1.277 | 372 | 264 | 104 | 0 | 4 | 34 |
| 2.1.277 → 2.1.278 | 0 | | | | | |
| all eight | 9,207 | 8,992 | 106 | 92 | 17 | 250 |

So 98% of `input-regrouped` is the target, and 91% of the target is one
hop. `input-reordered` (4,771 lines over the eight hops) is a statement
that changed order inside its own file's startup functions; it is not
this experiment's and it does not move.

The walk's whole `input-moved` group is 14,013 lines on these cards:
the two labels and 35 require lines that follow them.

### Before and after, stub runs on the walk's real previous trees

Main's binary (dc1cddaf3,
`/work/build-bin/dc1cddaf36b6/target/release/humanify-ag`) → the
branch's (1e28887ae,
`/work/build-bin/1e28887aed86/target/release/humanify-ag`). Each run is
`cargo dev run stub <bin> <input> <out> <previous tree's humanified.js>
--library-index <the full index>`, labelled by `cargo dev diff label`.

| hop | all changed lines | real | kept | input-moved | noise | wiring | unknown |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.273 → 2.1.274 | 48,818 → 39,028 | 31,487 → 30,887 | 3,393 → 3,357 | 10,488 → 2,289 | 2,976 → 2,025 | 213 → 207 | 261 → 263 |
| 2.1.274 → 2.1.275 | 50,734 → 50,685 | 41,470 → 41,489 | 4,064 → 4,072 | 2,289 → 2,244 | 2,399 → 2,367 | 188 → 189 | 324 → 324 |
| 2.1.272 → 2.1.273 | 26,099 → 25,993 | 21,853 → 21,851 | 1,540 → 1,546 | 1,895 → 1,831 | 477 → 432 | 142 → 141 | 192 → 192 |
| 2.1.277 → 2.1.278 (calm) | 2,290 → 2,290 | 2,213 → 2,213 | 24 → 24 | 0 → 0 | 43 → 43 | 8 → 8 | 2 → 2 |
| the four hops | 127,941 → 117,996 | 97,023 → 96,440 | 9,021 → 8,999 | 14,672 → 6,364 | 5,895 → 4,867 | 551 → 545 | 779 → 781 |

| hop | `input-regrouped` | `input-reordered` | `moved-in-file` | `moved-file` | `reshaped` | `linker-moved` | `linker-changed` (real) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.273 → 2.1.274 | 8,239 → 58 | 2,228 → 2,231 | 1,155 → 1,175 | 13 → 13 | 836 → 88 | 266 → 269 | 197 → 249 |
| 2.1.274 → 2.1.275 | 146 → 101 | 2,143 → 2,143 | 1,203 → 1,203 | 19 → 19 | 150 → 122 | 414 → 416 | 329 → 343 |
| 2.1.272 → 2.1.273 | 75 → 0 | 1,820 → 1,831 | 22 → 34 | 14 → 14 | 78 → 42 | 198 → 198 | 144 → 174 |
| 2.1.277 → 2.1.278 | 0 → 0 | 0 → 0 | 0 → 0 | 0 → 0 | 0 → 0 | 0 → 0 | 7 → 7 |

| hop | paired statements / moved to another file, both | pieces of startup functions, main → branch | statements kept in another file / the parts that hold them / startup functions with a part elsewhere | held by the load order | layout check, both |
| --- | --- | --- | --- | --- | --- |
| 2.1.273 → 2.1.274 | 66,487 / 0 | 111 → 134 | 124 / 15 / 3 | 0 statements, 0 files | every rule holds |
| 2.1.274 → 2.1.275 | 67,349 / 0 | 178 → 186 | 15 / 2 / 2 | 0 statements, 0 files | every rule holds |
| 2.1.272 → 2.1.273 | 65,878 / 0 | 56 → 66 | 19 / 6 / 1 | 0 statements, 0 files | every rule holds |
| 2.1.277 → 2.1.278 | 70,192 / 0 | 187 → 187 | 0 / 0 / 0 | 0 statements, 0 files | every rule holds |

- The diff of the hop with the move is a fifth shorter (9,790 lines).
  8,181 of that is `input-regrouped`, 748 is `reshaped` (the names of the
  old file that were written through a require), 199 is export lines
  that follow noise (the setters), and 600 is real: a statement that
  upstream edited AND Bun moved was in main's diff whole, on both sides.
  `feedbackToolDefinition = …` (205 lines, 3 of them changed) is 205
  lines a side on main's tree and 3 a side on the branch's.
- Noise falls on every hop with a move, by 1,028 lines in all. Two
  labels in it rise: `moved-in-file` by 20 and 12 lines (see "Known
  failure cases": a statement the input reordered while it moved it; the
  same lines were `input-regrouped` before).
- `linker-changed` rises by 52, 14 and 30 lines: the lines of the parts.
  The trees hold 23, 8 and 10 more pieces.
- On the calm hop the two trees are the same, byte for byte, but for the
  four new counters (all 0) in `.humanify/placement-stats.json`.
- Run time is the same (7m27 → 7m17 on 2.1.273 → 2.1.274).

### The second hop, each binary on its own 2.1.274 tree

2.1.275 after the 2.1.274 tree the same binary wrote from the real
2.1.273 tree.

| | main | branch |
| --- | ---: | ---: |
| all changed lines | 48,321 | 48,628 |
| real | 40,324 | 40,489 |
| kept | 3,835 | 3,855 |
| input-moved | 2,289 | 2,114 |
| noise | 1,364 | 1,662 |
| `input-regrouped` | 146 | 15 |
| `moved-file` | 19 | 305 |
| `reshaped` | 150 | 124 |
| `linker-changed` | 329 | 351 |
| pieces | 178 | 212 |
| statements kept in another file / parts / functions | | 124 / 17 / 5 |
| paired statements / moved to another file | 67,358 / 0 | 67,358 / 0 |
| layout check | every rule holds | every rule holds |

The parts of the first hop are still there under their names, and the
statements Bun moved back into the main chunk on this hop are no longer
in the diff (`input-regrouped` 146 → 15). But the hop is 307 lines longer
than main's, and 286 of them are noise (`moved-file`). The cause is one
declaration. Upstream changed `var emptySchemaFactory,
notificationsSchemaFactory, queuedNotificationsTool;` (its third name is
another one), so the statement is new to both runs, and both place it in
`src/remote-file-access.js`. Its startup statements follow the
declaration: the rule keeps a statement only in the file that declares
its name. On main's tree they were in that file already; on the
branch's they had stayed in `src/file-system-exit-github.js` and move
now, 143 lines a side. Over the two hops the branch's diff is 9,483
lines shorter.

### The real-model walk

Eight hops, 2.1.270 to 2.1.278, real model, each binary on its own
trees, lines outside `.humanify`:

| | main | this branch |
| --- | ---: | ---: |
| all changed lines | 226,533 | 216,003 |
| real | 189,505 | 188,797 |
| kept | 12,559 | 12,612 |
| input-moved | 16,039 | 6,689 |
| noise | 6,181 | 5,695 |
| unknown | 1,338 | 1,332 |
| of noise: `reshaped` | 1,580 | 576 |
| of noise: `moved-file` | 175 | 1,027 |

Almost all of the gain is on 2.1.273 → 2.1.274 (45,678 → 35,990). The two
calm hops read 1,604 and 1,604, 2,266 and 2,268. All nine trees boot on
both sides, with the same five names left under the minifier's spelling
(two frozen by `eval`, three unbound). The last tree has 223 startup
parts against 163.

The cost is `moved-file`: 665 lines on 2.1.276 → 2.1.277 and 243 on
2.1.274 → 2.1.275 are kept statements that follow a declaration placed
again in another file. That is the case the second stub hop showed.

### A cold run

2.1.274 with no previous tree, stub model, both binaries (38 minutes
each): the two trees are the same, byte for byte, `.humanify` included
(`diff -rq`: 0 files). 1,745 files and 1,339,746 lines under `src/`. The
layout check holds. Nothing is kept or cut without a previous tree.

### Boot

`cargo dev boot-gate <tree> <version>` (`--version` and one prompt) is OK
on every tree the branch's binary wrote: the four first hops, the second
hop and the cold tree. (The first tries of some ran into the account's
session limit or a shell without `bun` on its path; each was run again.)

### The minimum size

The first build (227749cf3) kept every statement the rule found. On
2.1.274 → 2.1.275 that made the diff longer:

| hop | all changed lines: main → no minimum → five lines | pieces | statements kept / parts | `linker-changed` |
| --- | --- | --- | --- | --- |
| 2.1.273 → 2.1.274 | 48,818 → 39,047 → 39,028 | 111 → 148 → 134 | 131 / 21 → 124 / 15 | 197 → 261 → 249 |
| 2.1.274 → 2.1.275 | 50,734 → 50,748 → 50,685 | 178 → 207 → 186 | 29 / 12 → 15 / 2 | 329 → 401 → 343 |

8 of the 12 parts of the second row held one one-line statement. A part
costs about ten lines: the function around it and the call of the next
piece, its export line, the call of it, and the cut of the function it
stands in and of the function it belongs to. A kept line is saved twice
(once in each file), so a run under five lines costs more than it saves.

## What was wrong

From 2.1.248 Bun writes each chunk as plain module code, and the chunk
linker gathers every load-time statement of a chunk in one startup
function, which is one statement and stands in one output file. A paired
declaration stays in its previous file. So when Bun moves a module to
another chunk, its `var` and function declarations stay where they are,
and its load-time statements run in the other chunk's startup function.
When that function is in another output file, the statements were
written there, and each name of the old file in them was written through
that file's require.

Stored walk, 2.1.273 → 2.1.274. Bun moved the multiple-choice question
tool's module out of the main chunk (input file 167, byte 4,175,415)
into a chunk of its own (input file 566, byte 6,330):

```
2.1.273  src/file-system-exit-github.js:274966    optionLabelSchema = (0, lazySchema.createLazyValue)(() => (0, zodSchema.buildObjectSchema)({
2.1.273  src/file-system-exit-github.js:274971    extendedOptionSchema = (0, lazySchema.createLazyValue)(() => optionLabelSchema().extend({

2.1.274  src/marketplace-plugin-parser.js:135     fileSystemExitGithub.optionLabelSchema = (0, lazySchema.createLazyValue)(() => (0, zodSchema.buildObjectSchema)({
2.1.274  src/marketplace-plugin-parser.js:140     fileSystemExitGithub.extendedOptionSchema = (0, lazySchema.createLazyValue)(() => (0, fileSystemExitGithub.optionLabelSchema)().extend({
```

The statements did not change. `var optionLabelSchema` is still declared
in `src/file-system-exit-github.js`, which now also exports a setter for
it. 168 statements on that hop are this (84 a side), 8,194 lines.

## The rule

One owner decides which file a startup statement is written in:
`emit::cjs::startup`, `Plan::host_startup_statements`. It runs before any
reference is rewritten.

1. **Which statement stays in another file.** A statement `name = …` of a
   startup function, where another file than the function's declares
   `name`, is written in that file when the previous tree's file sets
   `name`, under the name alone, in exactly one startup statement. The
   previous tree says so itself: the layout record lists each file's
   startup statements, and the file's text has them
   (`emit::startup_place::read_prior_startup`, `PriorFile::sets`).
2. **A statement beside it that sets no name** (a loop, a call) goes with
   it when that file's previous text holds the statement as the bundle
   has it, once. That is the case when every name in it is the file's
   own. A statement that reads a name of another file had another text
   there, and stays with its function.
3. **A short run goes with its function.** A run of consecutive
   statements kept in one other file that has fewer than five lines
   (`HOSTED_MIN_LINES`, in `docs/tuning-values.md`) is written with its
   startup function after all, unless the previous tree already has one
   of them in that file as a part of this function. A part costs about
   ten lines of its own; see "The minimum size".
4. **Nothing else moves.** A statement of a function that is never cut
   (see exp289: it reads `this` or `arguments`, returns, awaits, yields
   or declares in its body) stays. A cold run has no previous tree and
   keeps every statement in its function's file.

The statements a file holds for another file's startup function are
written as parts of that function, by the rule of exp289
(`emit::startup_place`): each where the previous file had it, the file's
own startup functions cut around them.

```
previous tree                         this tree: `second` now runs in initN, which n.js holds

a.js                                  a.js
var first, second, third;             var first, second, third;
var initA = once(() => {              var initA = once(() => {
  first = [                             first = [
    "one"                                 "one"
  ];                                    ];
  second = `two`;                       initAPart2();
  third = second + "three";           });
});                                   function initNPart2() {
                                        second = `two`;
                                        (0, n.initNPart3)();
                                      }
                                      function initAPart2() {
                                        third = second + "three";
                                      }

n.js                                  n.js
var initN = once(() => {              var initN = once(() => {
  other = "n";                          other = "n";
});                                     (0, a.initNPart2)();
                                      });
                                      function initNPart3() {
                                        other = other + a.second;
                                      }
```

The three statement lines of `a.js` are the lines they were. `a.js`
exports `initNPart2` and `n.js` exports `initNPart3`, each a plain
getter like any exported function.

**Names.** A part's name stands for one piece in the whole tree
(`PartNames`): a part keeps the name of the previous part its first kept
statement stood in, when that part was a part of the same startup
function; a new part takes the first number that no part of the previous
tree has, no file gave in this run, the program does not use and no
require alias is.

**The record.** The layout record lists a part in the file that holds
it, as a unit of kind `initPart` whose `of` is the position of the
startup function's statement in the named text and whose `nth` is its
place among the function's pieces over all files. The call of the next
piece is a `nextPart` line, whichever file the next piece is in.

## Why the load is the input's

- **Each startup function runs its own statements in the input's order.**
  Its pieces, over all files, each hold a run of consecutive statements,
  and each piece's last statement is the call of the piece that holds the
  next statement. Before it writes anything the emit holds this for every
  function in pieces (`Plan::piece_numbers`): the pieces start at
  statement 0 with the startup function itself, each starts where the one
  before ended, each calls the one after it by its name, and the last
  ends at the last statement. A tree where that fails is not written
  this way.
- **A part is a function declaration.** It is hoisted, and a file's
  export lines stand above its requires, so a part can be called through
  the file's exports as soon as the file has started to load. A part does
  nothing when its file loads.
- **A statement in a part reads names as its file does.** Which file a
  position is written in is one question with one owner
  (`Plan::file_at`), asked by everything that rewrites a reference,
  chooses a require alias, exports a name or counts what a file reads. So
  a name of the part's own file is written bare, and a name of another
  file goes through that file's require, in the part as in any other code
  of the file.
- **Require cycles.** A part adds no read at load: every statement in it
  and every call of a part is inside a function. So the check for a cycle
  of load-time reads (`assert_load_time_acyclic`, which
  `emit::cycle_guard` repairs by moving statements) sees the same edges
  with or without parts. What a part can change is which file must be
  past its require lines when a startup function is called while the tree
  loads: a part that reads another file needs its own file's requires
  bound. The load simulation (`Plan::load_order_hazard`) counts that: a
  use inside a startup function belongs to the file its text is in, and a
  call of a part in another file is a read of that file
  (`call_needs`). When the simulation finds a file read before it ran, it
  first loads lazily used files on first use, as it always did; when that
  is not enough, or the tree is declined for any other reason, the tree
  is written again with every startup statement in its function's file
  (`emit_runnable_cjs`), and the statements that would have stayed are
  counted (`startupPlaces.statementsHeldByLoadOrder`). A tree with parts
  in other files is never the reason a run has no runnable tree.
- **The file order.** The startup functions themselves (`var init = …`)
  keep an order the load allows (`emit::load_order`), as in exp289; a
  file where they would not is written with each function's statements at
  the function's own place (`startupPlaces.filesHeldByLoadOrder`). A
  statement it holds for another file's function stays in the file.

On the four hops measured: 0 statements held, 0 files held, the same
three files with a require that loads on first use in both binaries'
trees, and `index.js` and `.humanify/load-order.js` equal byte for byte
on 2.1.273 → 2.1.274.

## Names in the file and in the bundle

`cargo dev layout check` holds a tree's split files, its named text and
its record to one name per binding. A startup function in pieces is one
statement of the named text; its names are the names of its pieces in the
order they run. The check now reads the pieces of a statement from every
file (`layout_record::agree`, `later_pieces`). Every tree of this
experiment passes it.

The post-split reconcile and the import-alias pass carry a rename from a
split file into the named text by counting where the name stands in its
statement (`finish::reconcile::Written::place`). For a function with
pieces in more than one file, one file does not hold the pieces that run
before it, so it cannot count. A rename inside such a piece has no place
(`WrittenStatement::APART`), the bundle refuses it, and the driver
reconciles the file again without it: the name stays as the run named
it, in the file and in the bundle alike. On 2.1.273 → 2.1.274 that is 4
names of 641 (`no-locator` 1 → 5 in the run's report). A binding in any
other statement of such a file is located as before, so the alias pass
of exp292 still restores an alias there.

The leftover count of exp291 reads the named text, which the parts are
not in: 3 on both binaries on 2.1.273 → 2.1.274.

## Tests

Written first and seen to fail, except where said.

- `emit/startup_place/startup_place_test.rs` (the placing and the
  names): a statement of a function another file starts keeps its place
  and is a part between the cut pieces of the file's own function; the
  parts keep their names on the next run; a function whose first
  statement is elsewhere starts with the call; a part that follows
  nothing in the file is written last; no name stands for two pieces;
  a part of a function another file starts is read from the record with
  that function's name. (These failed to compile against main's
  module, which has no way to say that a file holds some of a function's
  statements.)
- `emit/cjs/cjs_test.rs` (the emit, with Node; each seen to fail with
  the rule switched off): the moved statement stays in its file as an
  exported part and the tree prints what the plain tree prints; a part
  calls the part that follows it in the other file; the next run writes
  the same two files; a statement that comes back to its file stays in
  place and the part goes; the files record each piece and say which
  entries have no place for a rename; a statement that sets no name goes
  with the one beside it, and one that reads another file does not; a
  run under five lines goes with its function, and a short part the
  previous tree has stays (seen to fail with the exemption switched
  off). Three tests of what the rule leaves alone passed when written: a
  function that is not cut, a statement the previous file does not hold
  exactly once, and a tree whose load does not allow the part (it is
  written without and the statement counted; the refusal was seen to be
  the load-order hazard).
- `layout_record/agree/agree_test.rs`: a piece in another file is part
  of its statement, and a name that differs there is found.
- `layout_record/layout_record_test.rs`: a piece in another file is
  listed in the file that holds it, with `of`, its statement and the call
  of the next piece (passed when written: the writer needed no change).
- `finish/reconcile/reconcile_test.rs`,
  `finish/alias_restore/alias_restore_test.rs`: a rename inside a piece
  of a function with pieces elsewhere names no place; a binding in
  another statement of that file is located.
- e2e: the new fixture `bun-chunk-rehome` (the `rehome` app of
  `test/e2e/fixtures/bun-apps`, Bun 1.3.14). Panel's chunk holds gauge,
  dial and knob; desk's holds lamp. In v1.1.0 desk imports dial and panel
  no longer does, so Bun moves dial into desk's chunk, whose startup
  function is in the other output file. `sameOrder` holds the four
  `<TAG>-LOAD` labels of panel's file in one file and one order in both
  trees. Main's binary writes `DIAL-LOAD` to desk's file
  (`lagoonWillowQuartzEmber.wnRenamed = ["DIAL-LOAD", …]`); the branch
  keeps dial's loop and its two assignments between gauge's and knob's,
  as `initBasinWillowCedarOrchidPart2`. Both trees print what the input
  prints. `dev/eval/goldens/e2e.golden.txt` gained the fixture's four
  launches and its detect line.

## Known failure cases

- **A statement the input reorders while it moves it.** The statements
  kept in a file follow exp289's rule there: per previous function or
  part, the longest run in the previous order keeps its place, and a
  statement outside that run follows the input. On 2.1.273 → 2.1.274 that
  is one statement, `StopTaskError = class …` (10 lines; 12 lines of
  another on 2.1.272 → 2.1.273): Bun moved its
  module to another chunk and wrote it after the statements it used to
  stand before. It stays in `src/file-system-exit-github.js`, 2,000 lines
  further down. The labeller called its 20 lines `input-regrouped` on
  main's tree (another file) and calls them `moved-in-file` on the
  branch's (the same file, another place, and its chunk changed), so the
  noise group gains 20 lines that were in the diff before under another
  label.
- **A short run goes with its function** (`HOSTED_MIN_LINES`, 5 lines):
  7 of 131 statements on 2.1.273 → 2.1.274 and 14 of 29 on 2.1.274 →
  2.1.275 move with their function, as on main. The rule counts the run
  before it is placed; where the previous tree had the run's statements
  in two places it is written as two parts, and one of them can be
  shorter (3 of the 6 parts of 2.1.272 → 2.1.273 are under five lines).
- **A statement that sets no name and reads another file** (its previous
  text there had a require alias in it), a statement that sets a
  property or destructures, and a statement of a startup function that
  is never cut are written with their function, as before.
- **A statement whose declaration moved too.** When the declaration is
  not paired and lands in another file, the previous tree's file of that
  name does not set it, and nothing is kept. 104 lines of the stored
  walk's 2.1.276 → 2.1.277 are that.
- **A declaration that is placed again later takes its statements with
  it.** The rule keeps a statement in the file that declares its name.
  When upstream changes the declaration statement on a later hop, it is
  a new statement and may land in another file, and the kept statements
  follow it: 286 lines of `moved-file` on the second hop, which main
  does not have because it moved them a hop earlier. Keeping the text
  where it stood and writing the name through a require was not built.
- **Text that main's layout already moved.** A tree written before this
  rule holds such statements in the startup function's file, written
  through a require alias. When Bun later moves the module back, the
  statement goes back to the file that declares its name. On the stored
  2.1.274 → 2.1.275 that is 132 lines; the branch's own trees do not have
  this (see the second hop).
- **A rename inside a function with pieces in more than one file is
  refused** (see "Names in the file and in the bundle"): 4 names of 641
  on the largest hop with the stub.
- **All or nothing when the load does not allow it.** If the tree cannot
  be written with parts in other files, every such statement goes back
  to its function's file, not only the ones in the files the load order
  named. It did not happen on a real hop; a unit test holds the
  fallback.
- **The file that keeps the text does not shrink.** Upstream moved 84
  statements out of the main chunk on 2.1.273 → 2.1.274 and their 4,800
  lines stay in `src/file-system-exit-github.js` (282,700 lines on main,
  287,270 on the branch).
- **Reading order.** A reader who follows a startup function now follows
  calls into other files. The order is in the record (`nth`), not on the
  page.
- **Parts stay.** As in exp289, two parts join again only when nothing
  stands between them.

## What this does not show

- No real-model run. Every tree here was named by the stub. With a real
  model a startup function may take a new name on a later hop, and its
  parts then take new names: two lines a part in its file, one export
  line and one call line. That was not measured.
- There are no bands for these labels. The comparisons are the same
  input, the same previous tree and the same stub.
- One second hop was run. How parts in other files add up over a longer
  walk is not known.
- The fallback for a tree whose load does not allow the parts is held by
  a unit test only; no real hop needed it.
- `cargo dev eval neutrality` was not run. On the cold run the branch's
  tree is main's, byte for byte, and on the calm hop but for four zero
  counters.
- The rule reads names: a statement is kept on the word of the previous
  tree's file that it sets the same name once. A statement upstream
  rewrote entirely under the same name is kept too; that is the file the
  name is declared in, so nothing wrong follows, but it was not counted
  how often it happens.
- The minimum of five lines comes from two hops of one app.
