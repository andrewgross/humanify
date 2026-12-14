# exp299 — a look-alike declaration is paired by where it stands, not by its order in the bundle

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
of the three code commits and before this write-up). Measured with the
stub model on the real previous trees of the stored real-model walk
`/work/mini-286/imports` (experiment 297's branch): five first hops and
one second hop on the branch's own tree. Every tree the branch's binary
wrote passes the layout check and answers `--version` and one prompt.
Two short real-model walks were made (below). Branch
`exp299-lookalike-pairing`, cut from main at d772542da.

## Totals

Lines are lines outside `.humanify`. There are no bands for these
labels. Every before/after below is the same input, the same previous
tree and the same stub, so no model draw is in it.

### What was still there

Counted on the stored real-model walk of experiment 297's branch, eight
hops, by a script over the labeller's lines: a changed line counts when
the name that differs is declared, on both sides, by a statement whose
shape the tree holds more than once.

| hop | `renamed`: took the name of another statement of its shape | `renamed`: a statement of a repeated shape, new name | `linker-renamed`: wrapper, namespace or export entry of a look-alike | `moved-in-file` | `moved-file` |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2.1.270 → 2.1.271 | 10 | 54 | 19 | 2 | 0 |
| 2.1.271 → 2.1.272 | 0 | 0 | 0 | 0 | 0 |
| 2.1.272 → 2.1.273 | 8 | 0 | 10 | 2 | 0 |
| 2.1.273 → 2.1.274 | 21 | 8 | 36 | 4 | 2 |
| 2.1.274 → 2.1.275 | 41 | 40 | 26 | 8 | 2 |
| 2.1.275 → 2.1.276 | 0 | 0 | 0 | 0 | 0 |
| 2.1.276 → 2.1.277 | 4 | 24 | 8 | 6 | 0 |
| 2.1.277 → 2.1.278 | 12 | 2 | 0 | 3 | 0 |
| eight hops | 96 | 128 | 99 | 25 | 4 |

352 lines, against the 240 firm lines claimed on the walk before
experiment 297. `renamed` here is `renamed` and `renamed-by-change`
together. The 252 `reshaped` lines of the walk are not in the count:
none was attributed. This was above the 100 lines set as the floor for
building.

### The stub hops

Main's binary (`/work/build-bin/d772542da5dd/target/release/humanify-ag`,
the code of d772542da) → the branch's (9a54db302,
`/work/build-bin/9a54db30272f/target/release/humanify-ag`). Each run is
`cargo dev run stub <bin> <input> <out> <previous tree's humanified.js>
--library-index <the full index>`, labelled by `cargo dev diff label`.

| hop | all changed lines | real | kept | input-moved | noise | `renamed` | `renamed-by-change` | `linker-renamed` | `moved-file` | `moved-in-file` | `reshaped` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.270 → 2.1.271 | 56,294 → 56,290 | 50,001 → 49,980 | 4,551 → 4,545 | 556 → 556 | 611 → 632 | 206 → 224 | 55 → 55 | 47 → 50 | 71 → 71 | 58 → 58 | 56 → 56 |
| 2.1.273 → 2.1.274 | 35,730 → 35,630 | 29,462 → 29,442 | 3,025 → 3,021 | 2,246 → 2,246 | 526 → 451 | 27 → 25 | 95 → 79 | 109 → 89 | 15 → 15 | 47 → 45 | 62 → 44 |
| 2.1.274 → 2.1.275 | 46,693 → 46,490 | 39,936 → 39,853 | 3,823 → 3,735 | 1,782 → 1,782 | 689 → 657 | 34 → 66 | 152 → 112 | 111 → 114 | 21 → 21 | 80 → 76 | 66 → 62 |
| 2.1.276 → 2.1.277 | 42,171 → 42,224 | 37,684 → 37,640 | 3,323 → 3,401 | 201 → 201 | 693 → 713 | 163 → 206 | 236 → 206 | 58 → 60 | 1 → 1 | 66 → 68 | 34 → 36 |
| 2.1.277 → 2.1.278 (calm) | 2,264 → 2,240 | 2,212 → 2,205 | 24 → 24 | 0 → 0 | 18 → 1 | 12 → 0 | 3 → 1 | 0 → 0 | 0 → 0 | 3 → 0 | 0 → 0 |
| the five hops | 183,152 → 182,874 | 159,295 → 159,120 | 14,746 → 14,726 | 4,785 → 4,785 | 2,537 → 2,454 | 442 → 521 | 541 → 453 | 325 → 313 | 108 → 108 | 254 → 247 | 218 → 198 |
| second hop: 2.1.275 after each binary's own 2.1.274 tree | 46,523 → 46,482 | 39,807 → 39,784 | 3,819 → 3,785 | 1,784 → 1,782 | 655 → 673 | 84 → 122 | 113 → 103 | 107 → 110 | 19 → 19 | 76 → 74 | 58 → 54 |

- **Four of the five hops are shorter and one, 2.1.276 → 2.1.277, is 53
  lines longer.** The
  whole diff falls by 278 lines over the five, noise by
  83.
- **The names the binding cascade moved between two `null` declarations
  are gone.** With main's binary the tier `binding-cascade` writes a
  name another declaration of the same shape had on 10 changed lines of
  2.1.273 → 2.1.274 and 18 of 2.1.274 → 2.1.275 (the `PLUGIN_B` run
  below, there and back); with the branch's on 0 and 1. The one left is
  two string constants that exchange their names (`preambleText`,
  `codebaseInstructions`); its rung was not traced.
- **`renamed` rises, and the rise is names the stub makes.** A binding
  the cascade no longer pairs is asked of the model, and the stub
  answers every ask with a new name (`xRenamed`, or the fallback rule's
  `value_63ac`). `renamed` lines that hold such a name: 39 → 57, 11 → 5,
  17 → 42 and 26 → 61 on the four busy hops. `renamed` lines that hold
  only other names: 167 → 167, 16 → 20, 17 → 24 and 137 → 145. Of the
  names that differ between the two binaries on those lines, one is the
  fallback rule's `arg1` (on two hops) and the others are the two
  crossed functions under "What got worse"; four lines of
  2.1.276 → 2.1.277 were not read.
  `renamed-by-change` falls on three hops (95 → 79, 152 → 112,
  236 → 206).
- `repointed` (a real label: an unchanged line whose name now refers to
  other code) reads 134 → 54 on 2.1.276 → 2.1.277.
- The calm hop: noise 18 → 1, `renamed` 12 → 0. The branch pairs 27
  functions and parameters there that main left to the model, each a
  function of a repeated shape that stands where it stood.
- The second hop does not go back: 41 lines shorter on the branch's own
  tree. `renamed` is 38 lines higher there: 30 hold a stub-made name and
  8 are the two crossed functions under "What got worse".
- What the cascade does, main → branch, on the four busy hops: module
  bindings paired by place 1,703 → 1,423, 1,658 → 1,442, 1,677 → 1,516,
  1,793 → 1,521; module bindings left ambiguous 309 → 558, 503 → 716,
  324 → 481, 286 → 546; functions left ambiguous 994 → 882, 968 → 961,
  975 → 824, 908 → 769. `minifiedLeftovers.total` is the same in every
  pair (4, 3, 5, 5, 5).
- Run time, main's binary → the branch's, seconds a hop: 463 → 454,
  452 → 439, 494 → 480, 469 → 482, 352 → 354. The machine ran other
  jobs beside some of them.
- Layout check: every rule holds on all six branch trees. Boot
  (`cargo dev boot-gate`): OK on all six.

The stub overstates what the rule costs and cannot show what it gains
from the model: see "What got worse".

## What was wrong

Claimed: statements, bindings or modules of one shape are paired with
the wrong previous one. Confirmed for module bindings, and the owner
was traced (A). For top-level functions the tier that pairs by order is
shown by test, and the one real chain that was read is not shown to
come from it (B). Not confirmed for module wrappers (see "What is
left"). A third cause was found on the way (C).

### A. A module binding was paired by its order in the bundle

All `var x = null;` declarations have one fingerprint. The binding
cascade tells them apart first by who reads them (experiment 297's
rule), and a declaration that only a module-level statement reads has no
reader that says anything. The next rung, the place rung
(`enclosingStatement`), read the hashes of the two statements beside the
declaration. Inside a run of `var x = null;` both neighbours are
`var x = null;`, so every inner declaration of every such run in the
bundle had one and the same place. The rung then paired the bindings of
one place by their order in the bundle when the two versions held
equally many of them.

On 2.1.273 → 2.1.274 a chunk gained `null` declarations, the bundle
still held as many of that place as before, and the declarations
between moved along. The stored real-model trees:

```
2.1.273  SUGGESTIONS = [...(PLUGIN_A ? [PLUGIN_A] : []), ...(PLUGIN_B ? [PLUGIN_B] : []), ...(PLUGIN_C ? [PLUGIN_C] : []), …
2.1.274  SUGGESTIONS = [...(PLUGIN_A ? [PLUGIN_A] : []), ...(pluginBInstance ? [pluginBInstance] : []), ...(slackConnectDialogConfigs ? [slackConnectDialogConfigs] : []), …
2.1.275  SUGGESTIONS = [...(PLUGIN_A ? [PLUGIN_A] : []), ...(PLUGIN_B ? [PLUGIN_B] : []), ...(PLUGIN_C ? [PLUGIN_C] : []), …
```

The input of both versions has the four declarations in one statement,
in one order (`var Lqt=null,Bqt=null,Uqt=null,Hqt=null,…` and
`var iVt=null,sVt=null,aVt=null,lVt=null,…`). The third one took the
name `slackConnectDialogConfigs` from a declaration of another run, the
names `PLUGIN_B` and `PLUGIN_C` went to two new declarations of another
chunk, and the model was asked about the second with the hint
`Prior version name: PLUGIN_B`, was refused that name because it was
taken, and answered `pluginBInstance`. The next hop paired them back.
Traced with main's binary and the stub on both hops: every one of these
names is applied by the tier `binding-cascade` (10 changed lines on
2.1.273 → 2.1.274, 17 on 2.1.274 → 2.1.275), and with the branch's
binary none is.

The rung's own comment said that pairing statements that only hash the
same by source position is "bundle-scale positional assignment", and it
kept a rule against it: a group counts as local only when all its
members sit in one statement. A binding has no statement of that kind,
so every group of bindings counted as local.

A neighbour longer than 50 lines had no hash and read like no neighbour
at all, so a declaration after a long function had the place of a
declaration at the start of the list.

### B. A top-level function nothing tells apart was paired by its order in the bundle

`function f() {}`, `function f() { return null; }` and the like have one
fingerprint each, no callee, and often no matched caller. The function
cascade's place rung does not read a function that is its own statement.
The last tier (`resolve_ambiguous_by_ordinal`) then paired a whole
fingerprint bucket by its order in the bundle when both versions held
equally many and none of them was matched, and left the bucket to the
model when the counts differed.

One chain was read against the input, on the stored real-model walk,
2.1.276 → 2.1.277. The input has two `return null` functions side by
side in both versions (27 bytes apart). Before, the first was
`returnNullPlaceholderValue` and the second `returnNullValue`. After,
the first is `returnNullValue`, the second was asked about and became
`noopCommand`, and `returnNullPlaceholderValue` is on a function of
another chunk; the tree holds 42 functions of that shape. So the names
did move along among look-alikes. **Which tier moved them was not
found, and it is not shown to be this one**: with the stub, main's
binary and the branch's both leave the two functions their names on
that hop. What the order tier does to a bucket that lost one function
and gained another is shown by the unit test only.

The other half is larger: a bucket whose counts differ was not paired
at all. On the calm hop 2.1.277 → 2.1.278 the branch pairs 27 more
functions and parameters than main (`processEventAction`,
`initializeConversation`, `markAsStaged`, …), each a function of a
repeated shape that stands where it stood.

### C. Two bindings voted for one name and the weaker one took it

Found on the way, on 2.1.270 → 2.1.271, with the first version of the
rule. A module's import block gained a second `require("fs/promises")`
and a second `require("path")`, each read by two functions that used to
read the old imports. The readers no longer agree, so the readers' rule
(experiment 297) says nothing; the block changed, so the old imports
have no place. Both the old and the new import then vote for the old
name, the old one with 22 and 28 exact votes, the new one with 2. The
vote tier gave the rows their names in row order, the new imports stood
first, and the old ones were numbered anew
(`fsPromisesModule456 → fsPromisesModule474`,
`pathModule768 → pathModule790`): 168 `renamed` lines. Main did not
show it because its place rung paired the old imports by their order
among the bundle's like imports before the votes were read.

## The rule

One rule of place, read at two places, and one rule of order for the
votes. No threshold.

**A statement that no other statement of its side looks like is a
landmark. A statement between two landmarks has a place: the two
landmarks, every statement between them in order, and its position
among them.** (`matching::statement_context::place_keys`; the hash is
the match key's, the one the rung already used, now taken of every
statement of the list whatever its length. An end of the statement list
stands for a missing landmark.)

Two versions hold the same place only when the whole stretch between
the two landmarks is the same in both, and one statement of a version
at most has a given place. So a piece is paired one to one or not at
all, and its order among the bundle's like pieces decides nothing.

1. **A module binding's context is the place of its declaration**, and
   which of the statement's bindings it is
   (`BindingStmtContext::hash`). The binding cascade's place rung reads
   it as before; it now finds one holder a side or none.
2. **A function that is its own statement has the place of that
   statement** (`FnStmtContext::place`), in the program's statement
   list and in every list that holds a module binding. It is read in
   the last position tier, after every rung and pass that reads
   evidence (`matching::cascade::resolve_ambiguous_by_ordinal`,
   `pair_by_place`): a still-ambiguous function takes the candidate of
   its pool that stands in its place. The tier's own rule then does the
   rest: **a bucket with a matched member is not paired by its order in
   the bundle**, so a bucket with a run that stands unchanged is left
   alone, and a bucket no place speaks for is paired by order as
   before.
3. **A prior name that several module bindings vote for goes first to
   the one with the most votes for it**
   (`rename::votes::module_vote_order`). The rows take their top vote
   in two groups: every row no other row out-votes for its name, then
   the rest, each in row order. The rename refuses the later one as it
   did. Rows with equally many votes keep their order.

What has no place: a stretch that grew or shrank, and a stretch beside a
landmark that was edited. Where in a run of like statements the change
landed cannot be read from the statements, so none of the run is paired
by place. Readers, votes and the model decide those, and a piece none
of them speaks for is asked about as new.

The rule is the one the diff labeller reads ("repeated input text is
paired when its copies stand between the same unchanged neighbours in
both versions"), written again in the pipeline: the pipeline does not
read the harness crate. It is stricter than the labeller's: the whole
stretch has to agree, not only the nearest neighbours.

## Tests

Written first and seen to fail.

- `matching/alternation/alternation_test.rs`: three runs of
  `var x = null;` between functions of their own shape. (1) The first
  run loses a declaration and the second gains one: no declaration of
  either run is paired, the third run pairs in place. Before, the
  failure read `oneA → Some("a1")`, and by order the first run's third
  declaration was the second run's first inner one. (2) The second run
  is gone, so the counts differ: the first run pairs in place (before:
  `None`). (3) The function between two runs is edited: neither run has
  a place, the third does.
- `matching/cascade/cascade_test.rs`: three runs of `function f() {}`.
  One removed from the first and one added to the second: the changed
  runs pair nothing after the last tiers (before: `oneA → a1` and the
  rest shifted by order), the third run pairs in place. With the second
  run gone the first pairs in place (before: nothing). Two functions of
  one shape beside an edited function are still paired by order.
- `rename/votes/votes_test.rs`: of two rows that vote for one name the
  one with more votes takes its turn first (before: row order); rows
  with equally many keep their order.
- `matching/statement_context/statement_context_test.rs`: a place is
  the same under other names; every declaration of a run has its own;
  a run that grew or stands beside an edited statement shares no place
  with the run it was; a change beyond the two landmarks leaves the
  place; a statement of 80 lines is a landmark; two bindings of one
  statement have places apart.
- e2e fixture `bun-lookalike` (new, generated by
  `test/e2e/fixtures/bun-apps`): three modules that each declare a run
  of `null` slots and fill each on a line that names it; the next
  release takes a slot from one module and gives one to another, so
  both hold ten. `sameLines` holds the nine lines of the slots both
  releases have to the same text. With main's binary and the stub
  three of them differ (`TRAY-THREE#`, `RACK-TWO#`, `RACK-THREE#`: the
  slots after the lost one wear the names of the slots before them);
  with the branch's all nine hold.

Changed expectations, each a decision the rule changes on purpose:

- The frozen cascade spec `test/parity/wp21-cascade-synthetic.json`,
  case H: two look-alike wrappers become three. The first used to keep
  its pair by its left neighbour; the run grew, so now neither is
  paired. Both are left ambiguous, as the second already was.
- `twins/gates/gates_test.rs`
  (`a_corroborated_close_matchs_var_pair_keys_the_bucket_tier`): two
  handlers stand after two edited functions. The cascade no longer
  claims the second by its place; the statement twins' bucket tier
  bridges it by the function it registers, to the same name.
- `matching/cascade/cascade_test.rs`, the pool certification fixture:
  two new functions stand among the wrappers, so that their place still
  pairs none of them and the pool is still what is tested.

## What got worse

**Fewer bindings are paired before the model is asked.** A declaration
in a stretch that grew, shrank or stands beside an edited landmark has
no place, where main gave it one from its two neighbours. On
2.1.273 → 2.1.274 the binding cascade's place rung pairs 1,442 bindings
where main's paired 1,658, and 716 are left ambiguous where main left
503. Of the bindings main's cascade named and the branch's does not,
about 160 still end with the same name through another tier (the
statement twins 78, the module votes 49, the module identity 18, the
import numbering 15); about 40 are asked of the model, half of them
with the previous name as a hint and half with nothing. Main's pairs
for these were not all right (the shifted runs are among them), and
which of the rest were right was not checked. The stub answers every
ask with a new name, so on a stub hop each of them reads as a rename; a
real model is given the previous name where a vote carries one.

**A piece the cascade leaves unpaired is open to the tiers after it.**
Two cases were seen. The imports of "What was wrong", C, cost 168 lines
on one hop until the vote tier was changed. And on 2.1.274 → 2.1.275 a
new function stands before four small functions (`decrementValue(value)`,
`decrementByOne(num)`, `addOne(num)`, `addOneToNumberVal(value)`), so
they have no place; main matched them, the branch does not, their names
come back by their callers' votes, and two of them exchange their
parameter names (6 `renamed` lines; the tier that crossed them was not
traced). The second commit's message names this case as its reason and
does not fix it: that commit keeps the order tier for a bucket no place
speaks for, which is main's behaviour, and these four are in buckets
with a member that is paired by place elsewhere. Other cases of this
kind were not looked for beyond the lines listed here.

## What is left

- **A new look-alike can still take a departed one's name.** In the new
  fixture the slot that `racks` gains is named by the stub
  (`rackFourRenamed`) and then renamed `trayFourRenamed`, the name of
  the slot `trays` lost, by the bundle-wide reconcile (tier
  `reconcile-descriptive`): its skeleton tier pairs a removed line and
  an added line of one shape anywhere in the diff when the diff holds
  one of each, and `var x = null;` is such a shape. The fixture does
  not hold that line (it is new in the release). Found, not fixed: the
  owner is `naming::reconcile::hunks`, and a rule there (a removed and
  an added line pair by shape only when no unchanged line has that
  shape) needs its own measurement.
- **The statement alignment of a close-matched function pairs by order
  too.** `matching::statement_align` pairs the statements of one shape
  inside an edited function by their order when both versions hold
  equally many. A bundle too small for the wrapper rule (under 50
  module bindings) has its whole top level aligned this way, and the
  first, smaller draft of the fixture showed the same shift there. Not
  changed.
- **Module wrappers and namespace objects.** The count above has 99
  `linker-renamed` lines on wrappers, namespaces and export entries of
  look-alike modules. A wrapper's name is held by the module identity
  rules (`naming::module_names::init_identity`), which already pair a
  run of look-alike modules by place when the run has the same length
  (`by_place`). This change pairs the wrapper BINDING by place; the
  init name hold still decides whether the name may be carried.
  `linker-renamed` reads 325 → 313 over the five stub hops: 20 lower on
  2.1.273 → 2.1.274 and 2 or 3 higher on three others. The wrapper
  class was not traced.
- **`reshaped`.** Not attributed, as before. It falls on the hops where
  the shifted names fall, and a line that reads a shifted binding
  through another file's alias is such a line, but no line was traced.
- **Functions that are not their own statement, and nested functions.**
  The place rung of the function cascade still pairs functions whose
  enclosing statements hash the same by their order when both versions
  hold equally many (7,119 on 2.1.273 → 2.1.274, of which the rung's
  own counter says 335 disagree with their parent's match), and the
  propagation still pairs same-shaped siblings under a matched parent
  by order. Neither was looked at.
- **Places are read at the top level only**: the program's statement
  list and every list that holds a module binding.
- **A run that changed has no place at all.** When one landmark was
  edited and the stretch itself is the same, the other landmark and the
  stretch could still say where each statement stands. That reading is
  wrong when a like statement was added to the run in the same release
  that added a new landmark inside it, and was left out for that reason.

## The real-model walk

Two real-model walks of the branch over 2.1.270..2.1.278 (eight hops),
against one walk of main before the branch, all labelled with one
labeller. Every tree of both walks boots. Lines outside `.humanify`.

| | main | branch, walk 1 | branch, walk 2 |
| --- | ---: | ---: | ---: |
| all changed | 210,964 | 211,440 | 211,201 |
| real | 187,319 | 187,756 | 187,475 |
| noise | 2,318 | 2,232 | 2,355 |
| `renamed` | 451 | 413 | 471 |
| `renamed-by-change` | 211 | 153 | 193 |
| `moved-in-file` | 287 | 268 | 307 |
| `reshaped` | 251 | 292 | 281 |
| unknown | 1,311 | 1,314 | 1,331 |

The two walks of the branch are on both sides of main: noise moves by
less than the about 100 lines two runs of one commit differ by. The
walk does not resolve the change; it shows that nothing went back by
more than that spread. It was merged because the pairing it replaces
was wrong, not for a measured cut.

## What this does not show

- The stub answers every ask with a new name, so it overstates the
  cost of every pairing the cascade no longer makes, and the real-model
  walks are too short to resolve the effect.
- The count of what is still there is a script's, not a reading: a
  line counts when the name that differs is declared by a statement of
  a repeated shape on both sides. A local named like a top-level
  binding is counted with it. The one function chain that was read
  against the input (`returnNullValue`, 2.1.276 → 2.1.277) is a true
  shift.
- The baseline is experiment 297's branch walk, not a walk of current
  main: main's walk had three trees when this was measured. Experiment
  298 moves placement, not names.
- There are no bands for these labels, so a difference of a few lines
  on a hop proves no more than that nothing went back.
- One second hop.
- No `cargo dev eval neutrality`: the change is meant to alter output.
