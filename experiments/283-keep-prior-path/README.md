# exp283 — code that did not change stays in the file it was in

STATUS: BUILT, GATED (`cargo dev check`, all 14 stages) and proven on four
real Claude Code hops with the stub model. Not merged. Branch
`exp283-keep-prior-path`, cut from main at 6d63922f3. No real-model run was
made.

The placement goal is that between two consecutive versions no statement
changes file unless upstream moved it. A full walk showed three ways
unchanged code changed file anyway, and each one drags every line that
uses the code with it (`x` becomes `alias.x`, require and export lines
change). This branch counts those moves inside the pipeline and adds one
rule that removes them.

## Totals

Four hops, each run with the stub model on the walk's real previous tree
(`/work/walk-2396c85be/up/trees/2.1.N`), once with main's placement and
once with this branch's.

| | main's placement | this branch |
| --- | --- | --- |
| statements with one prior statement that changed file, four hops | 444 | 0 |
| noise lines in the labelled diff, four hops | | -15073 |
| all changed lines in the labelled diff, four hops | | -16756 |
| trees that boot and answer a prompt | 4 of 4 | 4 of 4 |

### The counter

"Paired" is a statement with exactly one prior statement, as the pipeline
itself decides it (see "The rule"). "Moved" is a paired statement written
to another file than its prior statement was in. A is a move between two
files of one vendor package, B a move between `src/` and a package or
between two packages, C a move between two `src/` files. The independent
count is a script over the two trees' layout records
(`/work/exp283/count.py`: the statement hash, or hash plus names, stands
once in each tree); it does not read the pipeline's own pairing.

| hop | paired statements | moved, main | A | B | C | moved, branch | independent count, main | independent count, branch |
|---|---|---|---|---|---|---|---|---|
| 2.1.223 → 2.1.224 | 38376 | 133 | 60 | 66 | 7 | 0 | 117 | 3 |
| 2.1.226 → 2.1.227 | 37247 | 88 | 11 | 51 | 26 | 0 | 68 | 4 |
| 2.1.228 → 2.1.229 | 40484 | 93 | 11 | 70 | 12 | 0 | 85 | 4 |
| 2.1.259 → 2.1.260 | 57774 | 130 | 87 | 33 | 10 | 0 | 135 | 8 |

The pipeline's own count is zero on the branch partly by construction: it
counts with the same evidence the rule places by. The independent count is
the check. What it still finds (3 to 8 statements a hop) are statements
the pipeline's evidence does not pair: export registrations, which follow
their namespace object, and statements whose hash this bundle holds twice
and whose names give no single prior file.

### The labelled diff

`cargo dev diff label <walk's prior tree> <stub tree> <prior input> <input>`,
main's placement → this branch. The stub names every new identifier
`<name>Renamed`, so the absolute numbers are far above a real run's; only
the difference between the two columns means anything.

| hop | all changed lines | noise | of it `moved-file` | `renamed-by-change` | require/export lines that follow noise | wiring | real | kept |
|---|---|---|---|---|---|---|---|---|
| 2.1.223 → 2.1.224 | 121197 → 117229 | 18113 → 15137 | 2569 → 144 | 805 → 540 | 313 → 117 | 1756 → 1258 | 96208 → 95862 | 5102 → 4954 |
| 2.1.226 → 2.1.227 | 280583 → 279288 | 66791 → 65219 | 628 → 156 | 3304 → 2203 | 421 → 398 | 3031 → 3157 | 186102 → 186216 | 24641 → 24678 |
| 2.1.228 → 2.1.229 | 564923 → 559949 | 388550 → 384192 | 1359 → 80 | 2386 → 246 | 315 → 64 | 1071 → 1051 | 149093 → 148653 | 26191 → 26035 |
| 2.1.259 → 2.1.260 | 423506 → 416987 | 158433 → 152266 | 5623 → 1070 | 6109 → 5974 | 890 → 663 | 8647 → 8515 | 209530 → 209473 | 21411 → 21256 |

### What the stability preference holds back

When the library index newly recognises code that did not change, the code
stays where it was. These are the statements a hop would have moved under
`vendor/` (or to another package, or to another file of its package) and
did not.

| hop | newly claimed code kept in `src/` | kept in another package | kept in its prior vendor file |
|---|---|---|---|
| 2.1.223 → 2.1.224 | 63 | 0 | 67 |
| 2.1.226 → 2.1.227 | 16 | 5 | 22 |
| 2.1.228 → 2.1.229 | 69 | 0 | 31 |
| 2.1.259 → 2.1.260 | 27 | 6 | 391 |

## What was wrong

### C: the module went where the module matcher said, not where its own init was

Each lazy module is one file, and the file is the one its init wrapper
(`var initX = __esm(() => { … })`) is written to. Until now the file was
chosen by matching whole modules across the two versions, and the init
itself was left out of the rule that keeps a statement in its prior file.
The module matcher pairs small modules by weak signals (import edges, graph
position, graded content). When it paired a module with the wrong prior
module, or when the right prior module had already been given to another
module, the init went to another file although the init statement itself
was unchanged, same hash and same name.

From the placement trail of 2.1.226 → 2.1.227 (stub run, main's
placement), 17 of the 20 moved app statements were inits:

```
initDeferredToolsCache   src/feature-tool-registry/deferred-tools-cache.js -> src/skill-config-cache.js      placed by fossil:graph-position
initSkillConfigCache     src/skill-config-cache.js                         -> src/skill-config-cache-2.js    placed by fossil-fresh
initCollectionCollector  src/artifact-comment-utils-shared/collection-collector.js -> src/terminal-hooks/terminal-event-processor/post-exit-hooks.js   placed by fossil:graph-position
initPostExitHooks        src/terminal-hooks/terminal-event-processor/post-exit-hooks.js -> src/upstream-proxy-api/post-exit-hooks.js   placed by fossil-fresh
```

The first module took the second one's file, so the second was named
again and got a `-2`. From 2.1.248 on, Bun writes one startup wrapper per
chunk, so the init is hundreds of lines; that is why most of the moved
lines in the code-split versions are "statements of a chunk's startup
body". On 2.1.259 → 2.1.260 the same thing: `initOauthManager`,
`initToolStatusRenderer`, `initHintManagement` and `initEnvLoader` each
moved with a hash-identical init, placed by `fossil:edge-corroborated`.
In the real walk that hop reads

```
2.1.259  src/skill-tool-executor/tool-renderer.js:  var initToolStatusRenderer = (0, moduleInterop.__esm)(() => {
2.1.260  src/core-prompt-constants.js:13:           var initToolStatusRenderer = (0, moduleInterop.__esm)(() => {
```

and every file that starts that module changed its require line.

### A: a vendor file named by the hash of its statements

A library region the index recognises but cannot name is written to
`vendor/<package>/module-<hash8>.js`, the hash of all its statements. The
prior file's name was kept only when more than half of the region came
from it (a neighbour run) or when the module matcher paired the module.
A region that grew past that, or that merged two prior files, was renamed,
and the alias is built from the file name. Real walk, 2.1.226 → 2.1.227:

```
2.1.226  src/object-schema-builder.js:8:   const moduleCfee662c = require("../vendor/zod/module-cfee662c.js");
2.1.226  src/object-schema-builder.js:32:  schema.parse = (args, parseOptionsConfig) => (0, moduleCfee662c.parseArguments)(schema, …
2.1.227  src/object-schema-builder.js:7:   const module843b7886 = require("../vendor/zod/module-843b7886.js");
2.1.227  src/object-schema-builder.js:31:  schema.parse = (args, parseOptionsConfig) => (0, module843b7886.parseArguments)(schema, …
```

`parseArguments` did not change. The run that held it grew from 7 to 41
claimed statements and was filed in the other prior zod file.

### B: the index's claim outranked where the code was

A statement the index claims went to the claim's file even when it had not
changed and had been in `src/` (or in another package's folder) before.
Claims on zod, lodash and the AWS SDK arrive a few statements a hop. Real
walk, 2.1.226 → 2.1.227:

```
2.1.226  src/type-definitions.js:265:        function createArraySchema(schema, arrayParams) {
2.1.227  vendor/zod/module-c99263e9.js:14:   function createArraySchema(schema, arrayParams) {
2.1.226  …  results: (0, typeDefinitions.createArraySchema)((0, pluginSkillSearch.pluginSearchResultSchema)())
2.1.227  …  args: (0, moduleC99263e9.createArraySchema)((0, typeDefinitions.defineStringType)()).default([]),
```

The other way round too: a module the prior had under `vendor/zod/` and
that this release's claims missed (the zod locale modules) was named as a
new app file.

## The rule

One rule, one owner (`place::assign::fossil::prior_home`):

**A statement with exactly one prior statement is written to that
statement's file.**

A statement has one prior statement when its hash stands once in this
bundle and the prior held it in one file, or, when the hash says nothing,
when its declared names do: each declared once here and by one prior
statement, all in one prior file, and not when that prior statement's hash
is still in this bundle under another name. So an edited function that
kept its name is paired too. This pairing is not new; it is the evidence
that already kept an unchanged statement in its app file. What is new is
that nothing outranks it any more:

1. **A module goes where its own init was**, before the module matcher is
   asked. A matcher pair is dropped when every init the prior file held
   already lives on in another module.
2. **A library claim moves no paired statement.** Code the index newly
   claims stays in its `src/` file; code whose claim is gone stays under
   `vendor/`; code claimed for another package (`lodash` for `lodash-es`)
   stays in its package. Precision over recall: the table above counts
   what is held back.
3. **A library region takes its predecessor's path.** The region's own
   content name is used only when none of its statements lived in a
   content-named file of the same package. Otherwise the region's new
   statements join the prior file most of its statements lived in (one
   region per prior file), so the file and the alias other files use for it
   stay.

A statement with no prior statement (new code, or code both renamed and
edited) goes where its module or its library region goes, as before. A
module whose init has no prior statement is matched and named as before.
The entry file is nobody's prior place, and an export registration follows
its namespace object.

The neighbour-run rule's own carry-forward (more than half of a run from
one prior file) and the matched library module's (`carried_content_name`)
are gone: both asked "does this code keep its prior place" with their own
thresholds. `libdetect::runs` still decides a run's extent and
`place::library_layout` still names a region with no predecessor.

**When the prior place is impossible.** A tree that loads comes first. If
the runnable emit declines on a load-time cycle, the cycle guard may now
also release a statement that was held against its library claim to the
claimed file (`emit::cycle_guard::app_or_claimed`). None of the four hops
needed it, with either binary.

## Before and after, same hop

2.1.226 → 2.1.227, stub runs on the walk's 2.1.226 tree:

```
main's placement   src/settings-schema.js:23:  platforms: (0, moduleC99263e9.createArraySchema)((0, typeDefinitions.defineStringType)()) …
this branch        src/settings-schema.js:23:  platforms: (0, typeDefinitions.createArraySchema)((0, typeDefinitions.defineStringType)()) …
walk's 2.1.226     (0, typeDefinitions.createArraySchema)(…)
```

```
main's placement   src/object-schema-builder.js   requires vendor/zod/module-843b7886.js only; module-cfee662c.js is gone
this branch        src/object-schema-builder.js   requires both, as 2.1.226 did; module-cfee662c.js keeps its 7 statements
```

## Cold output

2.1.227 with no previous tree, stub model, main's placement against this
branch: the two trees are byte-identical, `.humanify/layout.json` and
`.humanify/humanified.js` included (`diff -rq`). One diagnostics file
differs, `.humanify/stage-hashes.json` (`afterPlacement`): six export
registrations whose namespace object sits in a neighbour run are now
assigned to the run's file at placement time. The emit already wrote each
registration beside its namespace object, so no written byte moved.

## Tests

- Unit, at the owner (`place/assign/fossil/fossil_test.rs`): a module goes
  where its init was whatever the matcher pairs it with; two modules of
  one prior file both stay; newly claimed unchanged code stays in its app
  file (module and run); a lost claim leaves code under `vendor/`; a claim
  for another package leaves code in its package; a run that grows from 3
  to 7 statements keeps its file; two runs from one prior file do not both
  take its name; new code goes where the claim says. The tests that held
  the old order ("a run wins over a statement's prior app file", "a
  statement never returns to a vendor file") are turned round.
- `emit/cycle_guard`: a statement held against its claim is released to
  the claimed file when that breaks a load-time cycle, and not otherwise.
- e2e: a new fixture pair, `bun-lazy-library` (the `library` app of
  `test/e2e/fixtures/bun-apps`): two lazy modules that copy three functions
  of ms@2.1.3. One is library code under `vendor/ms/` and gains a statement
  in v1.1.0; the other is app code in v1.0.0 and is claimed whole in
  v1.1.0 though none of its remaining code changed. The `stays`
  expectation now also reads `src/` and the name other files require the
  file under. With main's placement the fixture fails:
  `"DURATION-REGION-MARK" moved from vendor/ms/module-b49d857b.js to
  vendor/ms/module-5b4983cf.js`, and the second module moved to `vendor/`.
  `dev/eval/goldens/e2e.golden.txt` gained the fixture's four launches and
  its detect line; no existing line changed.

## What this does not show

- No real-model run. Placement and matching are decided before any model
  answer, so the moves are the same, but the stub names every new
  identifier `<name>Renamed`: the labelled diff's absolute numbers, and
  the names of newly named files, are not a real run's.
- One hop at a time, each on the walk's real previous tree. A walk made by
  this binary keeps what it held: code held in `src/` stays there on every
  later hop, and code kept under `vendor/` without a claim stays too. How
  that adds up over a hundred hops was not measured.
- A module whose init changed and whose matcher partner's file is full is
  named as a new file even when another prior file would fit. On
  2.1.226 → 2.1.227 this is why the load-order file changed by 210 lines
  more than with main's placement while everything else fell.
- The cycle guard's release was tested on its own, not met on a real hop.
- `eraRestoration.movedFiles` in the diagnostics still lists what the
  planner wanted to move, not what the split kept in place; the
  vendor-precision check reads it on cold runs, where the two are equal.
