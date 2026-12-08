# exp287 — an init wrapper carries a prior init name only when its module is that prior module

STATUS: BUILT, GATED (`cargo dev check`, all 14 stages, on the tree of the
code commit) and run on real Claude Code hops with the stub model. Not
merged. Branch `exp287-init-names`, cut from main at 21b7b1aef, two code commits. No
real-model run was made.

A lazy module's init wrapper (`var initX = __esm(() => { … })`) was given
the init name of a prior module that had nothing to do with it. This
branch counts those names inside the pipeline, finds the three passes that
hand them out, and refuses them at one gate.

## Totals

Stub runs on the walk's real previous trees
(`/work/walk-2396c85be/up/trees/2.1.N`). "main" is main's code plus the
counter and nothing else.

| | main | branch |
| --- | --- | --- |
| **2.1.226 → 2.1.227** (5,230 modules) | | |
| inits wearing a prior init name on the name alone, after the transfer (pipeline counter) | 97 | 0 |
| the same, in the bundle text the naming stage ships (pipeline counter) | not counted | 13 (barrels the barrel rule named as before) |
| inits whose name is another prior module's and that sit in another file than that module's (independent count, final file text) | 44 | 9 |
| of them in a file new to the tree | 21 | 0 |
| modules alone in a prior module's file that wear its init name / another name | 4,801 / 49 | 4,792 / 53 |
| modules the module step asks the model about | 289 + 9 barrels | 181 + 46 barrels |
| changed lines outside `.humanify`, labelled diff | 108,121 | 108,231 |
| of them noise | 2,710 | 2,804 |
| **2.1.259 → 2.1.260** (1,596 modules) | | |
| name alone, after the transfer | 83 | 0 |
| name alone, shipped bundle text | not counted | 2 |
| in another file than that prior module's | 13 | 6 |
| modules alone in a prior module's file: its init name / another | 1,347 / 25 | 1,330 / 42 |
| modules asked | 75 + 5 barrels | 60 + 31 barrels |
| changed lines outside `.humanify` | 137,472 | 137,497 |
| of them noise | 14,126 | 14,216 |
| **both hops** | | |
| paired statements written to another file (`priorPlacement.moved`) | 0 | 0 |
| trees that boot and answer a prompt | not tried | 3 of 3 (2.1.227, 2.1.260, and 2.1.228 on the branch's own tree) |

There are no bands for the labels: nobody has measured how far they move
between two runs of one commit. The stub names every asked identifier
`<name>Renamed` and every asked module with four random words, so the
labelled totals mean only "about the same"; the counts of inits are exact.

## Where the wrong name came from

Three passes hand a prior init name to a wrapper, and each reads something
that look-alike modules share. Main, 2.1.226 → 2.1.227, the 146 inits of
the final tree that wear a prior init name with no statement evidence, by
the pass that applied the name (the run's own rename trail):

| pass | what it reads | inits | in the prior file of that name | in another file |
| --- | --- | --- | --- | --- |
| the transfer: `module-vote` 48, `module-pin` 25, `binding-cascade` 16 | which wrapper the matched callers call | 89 | 86 | 3 |
| the prior-diff reconcile of the bundle, `reconcile-descriptive` | a `var initA = __esm(() => {` line of this text set against a `var initB = __esm(() => {` line of the prior text | 28 | 27 | 1 |
| the family permute (it writes no trail) | top-level statements of one hash, told apart by their use lines with the name masked | 28 | 4 | 24 |
| the per-file reconcile of the split | the same line diff, one file at a time | 1 | 0 | 1 |

The family permute is the main source. Every empty setup body is one
statement hash (`var X = __esm(() => {})`), so all of them are one bucket,
and every call of an init is the same line once its name is masked
(`\0();`). A freshly named init with no counterpart in the prior then takes
whichever freed prior name of the bucket comes first. That is how the
departed zod locales' names spread over app modules. The real walk has it
too, 2.1.226 → 2.1.227:

```
2.1.226  src/focus-manager/focus-manager.js:260:  var initFocusManager = (0, moduleInterop.__esm)(() => {
2.1.227  src/focus-manager/focus-manager.js:259:  var initLocaleErrorFrench = (0, moduleInterop.__esm)(() => {
2.1.226  .humanify/load-order.js:7799:   require("../src/focus-manager/focus-manager.js").initFocusManager();
```

and the name is still there in 2.1.228.

The transfer's part is different. Its tiers name a wrapper from the callers
that still call it, and 86 of its 89 name-only inits sat in the right file.
The statement-twin and exact-match tiers, which read the masked setup body,
gave one of the 97 (`initAutoModeGate`, to a new plugin-state module).

The pipeline's counter, same hop, main: after the transfer 1,936 inits wear
a prior init name by the init's unique hash, 2,821 by their module's
statements and 97 on the name alone. 2.1.259 → 2.1.260: 305 / 1,006 / 83.

## The rule

One answer to "is this init the init of that prior module", in
`twins::init_pair::init_evidence`, asked by the split (as before, with the
same results) and now by the naming stage:

1. the init's hash stands once in this bundle and the prior module's file
   held it once;
2. the module and the prior module share at least half their statement
   hashes;
3. another statement of the module is, by its own hash, a statement of the
   prior module's file.

Before the transfer runs, the naming stage lists for every recorded module
the prior init names its statements vouch for
(`naming::module_names::init_identity::init_name_hold`).

The split asks the rule about one prior module, the one whose init name
the wrapper already wears. The naming stage has no name yet, so it reads
point 2 more narrowly, and `docs/responsibility.md` says so: half the
statements count only between two modules that are each other's strictly
best match. Without that, point 2 is the look-alike problem itself. On
2.1.259 → 2.1.260 a typical module is three statements, two of them
shapes that 298 and 1,060 statements share: 260 modules of the new bundle
share half their statements with the prior module of
`initStartupProfiling`. Point 3 stands only when no module claims the name
by point 1 or 2.

The validated rename is the one gate. For every tier that applies a prior
name it refuses a wrapper any prior init name that is not on the wrapper's
list (reason `prior-init-name`). The transfer's state finds the wrappers by
where the text declares them; the prior-diff reconcile and the sweep parse
the generated text and find them by the names the pass before left. The
family permute reads the same list when it plans a bucket.

Not refused: the model's own answers, and the per-file reconcile of the
split, which restores the init name of the prior file the split placed the
module in. There the evidence is the module match's.

### What a refused init is named

Nothing names it, so it is still unasked when the module step plans, and
the module step asks the model what the module is for, 8 modules a call,
with the same retry ladder and the same deterministic fallback
(`init<FirstDeclared>`) as for a new module. The file of a module with no
prior place is named after that answer.

Two carries run first, because refusing 97 names of which 86 were right
would rename a module's init every time upstream edits a small module:

- an unnamed init that is the prior's statement by point 1 takes that
  statement's name (and the content pairing no longer renames such an init
  to the name of the module its other statements came from: the split
  files it where the init was);
- an unnamed init whose module's other statements belonged to one prior
  module **by the names they kept** takes that module's init name. A
  module of one function and an empty setup body shares no statement hash
  with its prior self once the function is edited, but the function kept
  its name. A name counts as the split counts one: carried by the
  transfer, declared once here and by one prior statement, that statement
  not still in this bundle as another statement. A prior module lends its
  init name only to the module with most statements from it, only for two
  such statements or half the module's declaring statements, and not when
  another module claims the name by point 1 or 2. The floor is there
  because one carried name can itself be a look-alike: on
  2.1.226 → 2.1.227 a new 22-statement module had one function the
  function matcher named `enqueueEvent`, and without the floor its init
  became `initScrollEventQueue`. The prior MODULE is read, not the prior
  file: from 2.1.242 on the split writes a module's namespace object to
  another file than its init (`var axiosClientInfo = {}` is in
  `src/anthropic-http-client/anthropic-http-client.js`, its init in
  `src/axios-client-info.js`).

This second carry is point 3 read after the transfer, and it is wider
than the split's reading of point 3 (hashes only, by file). The difference is
declared in `docs/responsibility.md`. The split's seed is unchanged, so
the file of such a module is decided by the module match, as on main.

A third carry names a module that declares nothing (a barrel): it is one
statement of a shape every such module has, so it takes the init name of
the one prior module that declared nothing and started modules of exactly
the same init names.

On 2.1.226 → 2.1.227 the gate refused 768 names. 2 unnamed inits were
then named by their unique hash, 647 by their statements' names and 134 by
the modules they start. The module step asked about 181 modules and 46
barrels (main: 289 and 9).

## Before and after

2.1.226 → 2.1.227, stub runs on the walk's 2.1.226 tree.

```
main    src/focus-manager/focus-manager.js:259:  var initLocaleErrorFr = (0, moduleInterop.__esm)(() => {
main    .humanify/load-order.js:7886:   require("../src/focus-manager/focus-manager.js").initLocaleErrorFr();
branch  src/focus-manager/focus-manager.js:259:  var initFocusManager = (0, moduleInterop.__esm)(() => {
branch  .humanify/load-order.js:7902:   require("../src/focus-manager/focus-manager.js").initFocusManager();
```

A module with no prior self. Main named the file after a Hungarian locale:

```
main    src/locale-error-hu.js:61:  function RfeRenamed() {
main    src/locale-error-hu.js:69:  var initLocaleErrorHu = (0, moduleInterop.__esm)(() => {
main    src/mcp-client-core/discovery-cache-config.js:39:  const localeErrorHu = require("../locale-error-hu.js");
branch  the module is asked about and its file is named after the answer (a stub name of four random words)
branch  no file new to the tree is named after a locale
```

The keychain lock module wore `initZodSchemaBuilderIndex` on main
(`src/message-rendering/keychain-lock.js`); on the branch no init of the
tree wears that name.

## The next hop

A refused init is named once. On the next hop its module is, by its
statement hashes, the prior module of that name. 2.1.228 run on each
binary's own 2.1.227 tree:

| inits the 2.1.227 run named fresh | main | branch |
| --- | --- | --- |
| all | 205 | 218 |
| still wear that name in 2.1.228, same file | 164 | 155 |
| the module is still there (shares half its statements) under another init name | 28 | 22 |
| no module of 2.1.228 shares half its statements with it | 12 | 41 |

Branch, 2.1.228: 0 inits wear a prior init name on the name alone after
the transfer (main 62), 10 in the shipped text (barrels named by rule),
`priorPlacement.moved` 0, and the tree boots.

The last row is a cost of the branch that is not solved. A module that is
only shapes many modules share, declares no name the transfer carries and
starts no module has no evidence on any hop, so it is asked about again on
every hop. About 30 modules a hop here. The stub answers with new random
words each time; what a model does was not measured.

## Labelled diff, lines outside `.humanify`

`cargo dev diff label <walk's prior tree> <stub tree> <prior input> <input>`.

| hop | all | noise | kept | real | wiring |
| --- | --- | --- | --- | --- | --- |
| 2.1.226 → 2.1.227 | 108,121 → 108,231 | 2,710 → 2,804 | 10,596 → 10,557 | 94,069 → 94,088 | 396 → 434 |
| 2.1.259 → 2.1.260 | 137,472 → 137,497 | 14,126 → 14,216 | 10,036 → 9,997 | 109,082 → 109,027 | 1,069 → 1,102 |

About the same, in stub spelling: a refused init that is asked about gets
four random words, and each line that uses it changes.

`priorPlacement`: paired 37,106 → 37,123 and 57,797 → 57,816, moved 0 on every run of both binaries.

## Other identifiers: does an unchanged statement lose its name the same way?

Diagnosis only; nothing was built.

### What the label is

On three hops of the walk, the `+` lines labelled `renamed` or
`renamed-by-change` (exp280's listings, joined with each tree's layout
record) are 1,852 lines. 64% are BODY lines of statements whose hash
stands once on both sides, and 21% are lines of statements the labeller
paired by input text though their hash is new. Declaration lines are 2%.
So the label counts mostly the lines that USE a renamed name; the renamed
bindings themselves are few.

### The bindings, over the whole walk

Over 189 hops there are 5,598,943 statement pairs whose hash stands once
on both sides. 1,093 of them (0.02%) have, in the final file text, a
changed name that the statement declares: 3,271 renamed bindings.

| kind of statement | renamed bindings | share |
| --- | --- | --- |
| a bare declaration list (`var a, b, c;`) | 1,911 | 58% |
| a function or class | 988 | 30% |
| a lazy-init wrapper | 231 | 7% |
| a variable with a value | 141 | 4% |

**Bare declaration lists are not unchanged.** The statement hash ignores
names, and a `var a, b, c;` has nothing else: its hash is the number of
names. When upstream drops one variable of a list and adds another, the
hash is the same and every name after the change pairs with its
neighbour. `src/job-utils.js`, 2.1.202 → 2.1.203: `reactHooks7 → url`,
`url → inkReactModule`, 26 names of one list. The same holds for an export
table (`bindProperties(ns, { KEY: () => x, … })`: 234 entries, one hash).
This is the labeller's and the matcher's blind spot, not a naming rule.
Owner: `hash::statement_hash` cannot see it by design; the labeller's
"input unchanged" proof for a statement that is only names would have to
read the statements that assign those names.

**Functions, classes and variables (1,129 bindings over 137 hops).** Each
renamed binding is one of four cases, read from the two trees' file text
and bundle text (the walk kept no rename trail, so the tier is not known):

| case | bindings | share | hops |
| --- | --- | --- | --- |
| A: the prior bundle already said the new name; only the prior split file said the old one | 305 | 27% | 83 |
| B: only this hop's split file says the new name; this hop's bundle does not | 78 | 7% | 25 |
| C1: this hop's naming gave another name the prior tree held | 286 | 25% | 83 |
| C2: this hop's naming gave a name the prior tree did not hold | 460 | 41% | 109 |

A and B are one cause, seen on two hops: **the split file and the bundle of
one tree hold two names for one binding.** The per-file reconcile
(`finish::reconcile`) renames a binding in the split file to the prior
FILE's name. A top-level rename is not written back into
`.humanify/humanified.js` (`finish::carry`: an export key is a string).
The next run's transfer reads the bundle, carries the bundle's name, and
the per-file reconcile has to undo it again, every hop. The hop on which
it does not (the hunk around it changed), the file flips to the bundle's
name. Real walk:

```
2.1.266 – 2.1.268  .humanify/humanified.js:  function extractFirstMatchAfterTo(inputText) {
2.1.266 – 2.1.268  src/git-command-parser.js:  function extractArrowReturn(inputCode) {
2.1.269            src/git-command-parser.js:271:  function extractFirstMatchAfterTo(inputText) {
```

and `src/doctor-component/pid-lock.js` holds `writeJsonToFile(targetFilePath, dataObject)`
in every tree from 2.1.223 to 2.1.229 while each of those bundles says
`writeLockInfoToFile(lockFileLocation, lockInfo)`.

Proposed fix, not built (it is neither small nor the init rule): one name
per binding per tree. Either the carry writes every per-file rename back
into the bundle and renames the export key with it, or the next run reads
a statement's prior names from the prior FILE through the layout record
instead of from the bundle. Owner: `finish::carry` with `finish::reconcile`,
or the prior loader (`prior_tree`).

C1 and C2 are the naming stage's own: a binding of an unchanged statement
got another statement's prior name, or was asked about again. Over all
1,033 such bindings of the walk (declaration lists included):

| what happened | bindings | share |
| --- | --- | --- |
| it took the name of another statement that is still in the tree, and its own old name is on another statement too (two statements traded) | 329 | 32% |
| it got a new name and its old name is gone from the tree | 308 | 30% |
| it got a new name and its old name is now on another statement | 204 | 20% |
| it took the name of another statement that is still in the tree; its old name is gone | 136 | 13% |
| it took the name of a statement that is gone or changed | 56 | 5% |

So the init case, "a departed look-alike's name", is 5% here. The larger
part is two statements that are both still there and trade names, or a
name that moves to another statement while this one is asked again. The
function matcher's exact tier keys a function by its structure, which
look-alike functions share, and settles a tie by callers and position.
The statement-twin tier would pair such a statement by its unique hash;
which of its gates keeps it from these statements was not traced, because
the walk kept no rename trail and the two stub hops that have one hold
too few cases (42 and 39 bindings, most of them names the prior file and
the prior bundle disagreed on, or prior names that were minified
leftovers). Proposed owner: `twins::gates` — a binding declared
by a statement whose hash stands once on both sides takes the name at the
same place in the prior statement before the function matcher's tie-break
runs. Needs a hop with a trail first.

**Lazy-init wrappers (231 bindings)** are this branch's subject. 32 of
the 88 that could be joined to a bundle carried another prior init name
(`initSystemPrompts → initReplBridgeInit`, in another file), 43 a new one.

### A record that is out of date

`.humanify/layout.json` lists each statement's declared names as they
were before the per-file reconcile. 2.1.227,
`src/file-system-helpers/file-system-helpers.js:425`: the record says
`resolvePathWithinContext, secondPart`, the file says
`async function resolvePathWithinContext(inputPath)`. A first count made
from the record found 10,302 statements with changed names; the file text
has 1,093. Anything that reads `names` from the layout record (the diff
labeller's `repointed` rule reads declared names) reads the stale list.

## Tests

- `twins/init_pair`: the three points, in order.
- `naming/module_names/init_identity`: a look-alike of a departed module
  may carry no prior init name; a changed setup body is still the module's
  init; a unique init hash; a module cut out of a prior file; of two
  claimants the closer one; a statement of the file yields to the module
  that is the prior module; two prior modules of one name.
- `rename/prior_names`: the gate refuses a transfer tier and the
  reconcile, lets the model's answer through, leaves a binding that is no
  wrapper alone, and a later pass holds the wrapper under its new name.
- `naming/module_names` (whole naming runs with a prior): two empty-body
  inits where one module departed — the survivor keeps its name and the
  newcomer is asked; the same with a caller, where the family permute
  offered the departed name; an edited setup body keeps its init name; a
  small module whose one function was edited keeps its init name by the
  name the function kept; an init that is the prior's statement takes that
  statement's name.
- The existing rotation test changed: the transfer's two traded names are
  now refused and each wrapper takes its module's name directly.

No e2e fixture was added.

## What this does not show

- No real-model run. The stub answers every ask, so nothing here shows
  what names a model gives the refused inits, or how often it gives the
  same name again.
- One hop at a time on the walk's trees, and one second hop. A walk made
  by this binary was not run.
- The independent count reads statement hashes only. It counts as "name
  alone" the inits the carries named by their statements' names or by
  what they start, and as "shares half" look-alike modules.
- A module with no evidence of any kind is asked about on every hop (see
  "The next hop").
- The clone census lists one more advisory group than main (24, was 23).
- The per-file reconcile is not gated. A module the module match pairs
  with the wrong prior file still gets that file's init name there.
- A model answer that happens to be a prior init name is applied. On
  2.1.226 → 2.1.227 the 13 "name alone" inits of the branch are
  barrels the barrel rule named as it had named them before.
- A wrapper can still take a prior name that was no init's
  (`emptyCallback22`, from a prior `var emptyCallback22 = () => {}` that
  its callers still call). That is not this rule's question.
- The item 4 shares come from two trees per hop, not from a rename trail.
- `cargo dev eval neutrality` was not run; the change alters output.
