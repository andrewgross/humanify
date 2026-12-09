# exp287 — an init wrapper carries a prior init name only when its module is that prior module

STATUS: BUILT, GATED (`cargo dev check`, all 14 stages), run on real
Claude Code hops with the stub model and on three real-model walks. Branch
`exp287-init-names`, cut from main at 21b7b1aef: the first rule (two code
commits), a merge of main at 5ab98480f, the place rule, and the callers
rule. Two real-model walks were made over 2.1.270 to 2.1.278, one with the
first rule and one with the place rule. The first showed wrappers renamed
on calm hops (answered by the place rule); the second showed four files
rewritten on 2.1.270 → 2.1.271 (answered by the callers rule). A third
walk with the callers rule passed: see "What the third real-model walk
found".

A lazy module's init wrapper (`var initX = __esm(() => { … })`) was given
the init name of a prior module that had nothing to do with it. This
branch counts those names inside the pipeline, finds the three passes that
hand them out, and refuses them at one gate (the first rule). A module that
is unchanged but looks like many others then keeps its init name by where
it stands (the place rule), and a module whose own statements changed
keeps it by the functions that start it (the callers rule).

## Totals

### The callers rule: a changed look-alike module keeps its init name and its file

Stub runs. "main" is main's binary (5ab98480f), "before" the place rule
(fe3356cbb), "after" this branch's tip. 2.1.270 → 2.1.271 runs on the
second real-model walk's tree (`/work/mini-286/init2/trees/2.1.270`), the
other hops on the first walk's trees as in the next table.

| | main | before | after |
| --- | --- | --- | --- |
| **2.1.270 → 2.1.271** (1,655 modules) | | | |
| `linker-moved` lines under `src/` | 48 | 1,631 | 44 |
| `src/policy-settings.js`, lines (98 in 2.1.270) | 100 | 499 | 100 |
| wrappers asked about (declaring + barrels) | not counted | 42 + 5 | 43 + 4 |
| carried by: callers / the names the statements kept / place | none | none / 337 / 28 | 265 / 97 / 5 |
| inits wearing another prior module's name in another file (independent count) | not counted | 2 | 0 |
| namespace modules with an unchanged table whose init wears another module's init name | 1 | 2 | 1 |
| all changed lines outside `.humanify` | 60,207 | 62,091 | 60,339 |
| boots and answers a prompt | not tried | not tried | yes |
| **2.1.277 → 2.1.278**, calm | | | |
| wrappers asked about | not run | 0 | 0 |
| `linker-renamed` / `linker-moved` lines | not run | 0 / 0 | 0 / 0 |
| all changed lines outside `.humanify` | not run | 2,290 | 2,290 |
| boots and answers a prompt | not run | yes | yes |
| **2.1.275 → 2.1.276**, calm | | | |
| wrappers asked about | not run | 0 | 0 |
| `linker-renamed` / `linker-moved` lines | not run | 0 / 0 | 0 / 0 |
| all changed lines outside `.humanify` | not run | 1,727 | 1,727 |
| boots and answers a prompt | not run | yes | yes |
| **2.1.273 → 2.1.274**, busy | | | |
| wrappers asked about | 93 + 0 | 73 + 2 | 79 + 2 |
| `linker-renamed` lines outside `.humanify` | 170 | 138 | 152 |
| `linker-moved` lines under `src/` | 176 | 458 | 234 |
| another prior module's name in another file | not counted | 3 | 2 |
| all changed lines outside `.humanify` | 57,682 | 57,872 | 57,632 |
| boots and answers a prompt | not tried | yes | yes |
| **2.1.226 → 2.1.227** | | | |
| wrappers asked about | not run | 175 + 7 | 182 + 7 |
| another prior module's name in another file | not run | 9 | 9 |
| all changed lines outside `.humanify` | not run | 111,343 | 111,373 |

On the two calm hops the trees are the same as before, file for file,
outside `.humanify`. On 2.1.270 → 2.1.271 the four rewritten files are
back at main's level. The busy hop had the same fault at lower volume
(458 `linker-moved` lines where main has 176) and is at 234; it asks
about six more wrappers than before, because names the callers contradict
are no longer carried. The lines left over main are in two files (34 and
33 lines) of modules the branch asks about and main carries; which
condition refused those two was not traced.

### The place rule: an unchanged look-alike module keeps its init name

Stub runs on the trees of the real-model walk of the first rule
(`/work/mini-286/init/trees/2.1.N`). "before" is the first rule alone
(binary 9dd9892c1), "after" is the code commit of the place rule (binary
60bf7c11d). "after" also holds main's later changes, so each hop was run a
third time on a binary of the merge alone (1dcac7acb): it reads as
"before" on every row but the line totals of the two busy hops, which are
given beside them. For 2.1.226 → 2.1.227 "before" is the first rule's run
of the table further down, on the full walk's 2.1.226 tree, and "after"
is a build of the working tree before it was committed (on the three other
hops that build and the commit's binary wrote the same trees, byte for
byte).

| | before | after |
| --- | --- | --- |
| **2.1.277 → 2.1.278**, calm (1,843 modules, 1,776 with the same statements at the same place) | | |
| wrappers asked about again (modules that declare something + barrels) | 2 + 28 | 0 |
| unchanged modules whose wrapper has another name than in 2.1.277 | 24 | 0 |
| carried by: unique hash / half the statements / a statement of the file or its names | 682 / 793 / 334 | 682 / 793 / 334 |
| carried by: what it starts / its place | 3 / none | 0 / 33 |
| wrappers wearing a prior init name on the name alone, after the module step | 6 | 0 |
| inits whose name is another prior module's, in another file than that module's (independent count) | 1 | 1 |
| `linker-renamed` lines outside `.humanify` | 96 | 0 |
| all changed lines outside `.humanify` | 2,448 | 2,290 |
| boots and answers a prompt | not tried | yes |
| **2.1.275 → 2.1.276**, calm (1,817 modules, 1,755 unchanged in place) | | |
| wrappers asked about again | 2 + 27 | 0 |
| unchanged modules whose wrapper has another name | 23 | 0 |
| carried by: unique hash / half the statements / a statement of the file or its names | 667 / 786 / 330 | 667 / 786 / 330 |
| carried by: what it starts / its place | 4 / none | 0 / 33 |
| name alone, after the module step | 6 | 0 |
| another prior module's name, in another file | 1 | 1 |
| `linker-renamed` lines outside `.humanify` | 92 | 0 |
| all changed lines outside `.humanify` | 1,879 | 1,727 |
| boots and answers a prompt | not tried | yes |
| **2.1.273 → 2.1.274**, busy (1,786 modules, 1,087 changed, new or gone) | | |
| wrappers asked about | 76 + 27 | 73 + 2 |
| unchanged modules whose wrapper has another name (rough: see below) | 32 | 8 |
| carried by: unique hash / half the statements / a statement of the file or its names | 373 / 912 / 395 | 373 / 912 / 395 |
| carried by: what it starts / its place | 3 / none | 0 / 31 |
| name alone, after the module step | 4 | 0 |
| another prior module's name, in another file | 3 | 3 |
| `linker-renamed` lines outside `.humanify` | 234 | 138 |
| all changed lines outside `.humanify` (the merge alone: 57,990) | 57,824 | 57,872 |
| boots and answers a prompt | not tried | yes |
| **2.1.226 → 2.1.227**, the hop of the first rule's totals (5,230 modules) | | |
| wrappers asked about | 181 + 46 | 175 + 7 |
| unchanged modules whose wrapper has another name (rough) | 32 | 1 |
| carried by: what it starts / its place | 134 / none | 16 / 163 |
| name alone, after the module step | 13 | 1 |
| another prior module's name, in another file | 9 | 9 |
| `linker-renamed` lines outside `.humanify` | 0 | 0 |
| all changed lines outside `.humanify` (the merge alone: 111,574) | 108,231 | 111,343 |

On the two calm hops no wrapper is asked about and none is renamed. The
wrong carries of the first rule's totals did not come back: the
independent count of inits that wear another prior module's name in
another file is the same on all four hops.

"Unchanged in place" is counted from the two trees' layout records: the
modules in bundle order, a module being its sorted statement hashes, the
two orders aligned. On a busy hop that alignment pairs look-alike modules
with each other, so the counts marked rough hold some modules that are not
the same module. The place rule counts are the pipeline's own.

The line totals of the two busy hops rise with the merge of main (new code
goes to files of its own since exp286), not with the place rule: against
the merge alone the place rule reads 57,990 → 57,872 and
111,574 → 111,343.

The stub gives every asked module four random words, so a wrapper it is
asked about always changes name. With no wrapper asked, the model has no
part in the wrappers' names on a calm hop, and the stub run says what a
real run would do there.

### The first rule: no init name on the name alone

Stub runs on the walk's real previous trees
(`/work/walk-2396c85be/up/trees/2.1.N`). "main" is main's code plus the
counter and nothing else; "branch" is the first rule, before the place
rule.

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

## What the real-model walk found

Two walks over 2.1.270 to 2.1.278 with the real model: main's binary
(`/work/mini-286/main`) and the first rule (`/work/mini-286/init`, binary
9dd9892c1). `linker-renamed` lines outside `.humanify`, 8 hops: 488 on
main, 905 on the first rule. On the calm hops 2.1.275 → 2.1.276 and
2.1.277 → 2.1.278: 0 and 0 on main, 76 and 84 on the first rule.

The renamed wrappers, from the two trees of each hop (modules with the
same statements at the same place in the module order whose init has
another name):

| hop | unchanged modules | renamed, main | renamed, first rule | of them barrels | of them written to another file |
| --- | --- | --- | --- | --- | --- |
| 2.1.275 → 2.1.276 | 1,755 | 0 | 20 | 20 | 2 |
| 2.1.277 → 2.1.278 | 1,776 | 0 | 23 | 22 | 5 |

Every one of these modules is unchanged in the input, and the previous
tree holds its name. The first rule refuses that name because nothing of
the module is its own:

- 42 of the 43 are barrels: one statement, `var X = __esm(() => { a(); })`,
  that declares nothing. The 2.1.277 tree has 34 barrels, and 21 of them
  are in four groups that start exactly the same modules: 14 start only
  `initModuleResolver`, 3 only `initCertificateStore`, and two pairs. The
  rule that names a barrel by what it starts gives no name to a set that
  two prior modules started. The other barrels start barrels of those
  groups, which are unnamed when the rule looks.
- one is a module of three statements (`initEnvConfig`), each of a shape
  that 70 to 840 modules of the bundle hold.

So the refused wrapper is asked of the model again on every hop, and the
model answers differently. The earlier text of this write-up said such a
module "starts no module"; nearly all of them start one. What they start
does not tell them apart.

```
2.1.277  src/cert-store.js:5:  var initCertStoreIndex = (0, globalContext.__esm)(() => {
2.1.278  src/cert-store.js:5:  var initCertificateStoreEntrySetup = (0, globalContext.__esm)(() => {
```

That barrel starts two barrels (`initCertStore`, one of the 3, and
`initCoreBoot`, one of the 14), and both were themselves asked about again.

The model's answer can also be the name another module had, and an answer
is not held against the rule. The split then files the module where the
init of that name was. `initCoreBoot` was the barrel of `src/core-boot.js`
in 2.1.277. In 2.1.278 the model named it `initEntryPoint`, the 2.1.277
name of a barrel sixteen modules later, and it was written to that
barrel's file, `src/certificate-store-exports-chain/init-chain.js`;
`src/core-boot.js` got a third barrel under a new name.

## What the second real-model walk found

The walk with the place rule (`/work/mini-286/init2`) is clean on the calm
hops, and on 2.1.270 → 2.1.271 it has 1,622 `linker-moved` lines under
`src/` where main has 50. The walk with the first rule alone has 1,624, so
this comes from the first rule. Four files hold most of them:
`src/policy-settings.js` 564, `src/session-metrics.js` 481, `src/oauth.js`
224, `src/oauth-utils.js` 185.

Each is a namespace module: three statements, `var ns = {}`, an export
table `__export(ns, { … })` and a setup body that starts one module. On
this hop their export tables gained entries, so the table's hash is new
and the two statements left are ones hundreds of modules have. The first
rule finds no evidence and refuses the names the transfer offers, though
they are right. The stub run's trail for the two wrappers of the example
(the same on main's binary up to the refusal):

```
wrapper of the policy settings module
  13 exactly matched functions and 2 closely matched vote  initPolicySettings
  binding-cascade, module-vote: initPolicySettings          refused, prior-init-name
  module step                                               asked again
wrapper of the session metrics module
  13 + 4 matched functions vote                             initSessionMetrics
  binding-cascade, module-vote: initSessionMetrics          refused, prior-init-name
  its `var ns = {}`: binding-cascade                        policySettingsModule (applied, on main too)
  carry by the names the statements kept                    initPolicySettings (applied)
```

The binding matcher pairs the session metrics module's `var ns = {}` with
the policy settings module's, on main as well. On main that costs one
variable name, because the wrapper is named by its callers. On the branch
that one name was the module's only declared name, so the carry by the
names the statements kept read it as "this module was the policy settings
module" and named the init after it. The split then wrote the session
metrics module (490 lines) into `src/policy-settings.js` and the policy
settings module into a new file:

```
2.1.270  src/policy-settings.js:9:   AUTO_MODE_TRUSTED_SOURCES: () => gitIgnoreManager.AUTO_MODE_TRUSTED_SOURCES,
2.1.271  src/policy-settings.js:9:   NOTIF_ACTIVE_THRESHOLD_MS: () => idValidationMap.NOTIF_ACTIVE_THRESHOLD_MS,
2.1.271  src/settings-utils.js:9:    AUTO_MODE_TRUSTED_SOURCES: () => gitIgnoreManager.AUTO_MODE_TRUSTED_SOURCES,
```

So the cause is not a re-ask alone and not the place rule: a correct name
was refused for want of evidence, and a carry that reads one look-alike
statement then gave the module another module's name.

Later hops have it at lower volume. `linker-moved` under `src/`, main
against the second walk: 292 and 422 on 2.1.273 → 2.1.274, 507 and 555 on
2.1.276 → 2.1.277, level on the other five. 2.1.270 → 2.1.271 is hit
hardest because two of the modules whose tables changed are very large
(the session metrics table has about 480 entries) and their `var ns = {}`
was mispaired.

## What the third real-model walk found

The walk over 2.1.270 to 2.1.278 with all three rules, against the walk of
main's binary at 21b7b1aef, both labelled by the current labeller. Each is
one run from its own cold tree, with no band. Lines outside `.humanify`,
summed over the eight hops:

| | main | all three rules |
| --- | --- | --- |
| trees that boot and answer a prompt | 9 of 9 | 9 of 9 |
| real | 190,639 | 191,197 |
| kept | 13,694 | 13,047 |
| noise | 19,701 | 17,496 |
| of which linker text renamed | 488 | 479 |
| of which linker text moved | 1,406 | 1,514 |
| of which moved within a file | 12,440 | 9,904 |
| unknown | 1,365 | 1,370 |
| linker text renamed on the two calm hops | 0 and 0 | 0 and 0 |
| linker text moved on 2.1.270 → 2.1.271 | 50 | 42 |

Both faults of the earlier walks are gone. On 2.1.276 → 2.1.277 the walk
has 114 more moved linker lines than main (621 against 507); that hop was
not traced. Lines moved within a file are about 2,500 fewer, on two hops
(607 → 118 and 2,754 → 725), and all three walks of this branch show
those two figures; why was not traced.

## The callers rule

The functions that start a module know which module it is. A function the
matcher paired with a prior function votes, for each binding it reads,
the name that binding had at the same place in the prior text. The
transfer already had these votes; the first rule refused what they
applied.

`naming::module_names::init_identity::by_callers`, evidence `SameCallers`,
stats `initNames.*.moduleHasSameCallers`:

1. The rename state counts, for every wrapper the first rule holds, the
   votes of the matched functions that start it.
2. The callers vouch for a name when at least two functions matched
   exactly voted it and it has at least three in four of all the votes.
   One stray vote among many does not undo the rest: a function that
   starts two modules can be matched one call off.
3. The votes name one prior module, so the module is held against that
   module alone, as the split holds it: the two share at least half their
   statements. Votes alone carry nothing: a module that replaced another
   is started where the other was.
4. The prior module is app code, no other prior module has its init name,
   and no second unnamed wrapper's callers vouch for the same name.

It runs first of the carries. The same votes are asked in two more
places:

- the carry by the names the statements kept is refused when matched
  functions start the module and none of them votes that name, or they
  vouch for another;
- the pairing by content does not rename a wrapper whose callers vouch
  for another name.

How often the votes and the other evidence agree, counted on the stub
runs' trails before the rule was built: of the wrappers that two or more
exactly matched functions vote one name for, 917 ended with that name by
other evidence on 2.1.270 → 2.1.271 and 4 with another; 1,707 and 1 on
2.1.277 → 2.1.278; 820 and 3 on 2.1.273 → 2.1.274; 1,896 and 1 on
2.1.226 → 2.1.227. The ones looked at were the other evidence's mistakes
(the two modules above, a third namespace module, and a record that names
an init otherwise than the text).

The share of three in four was set from the stub runs' trails of four
hops (2.1.226, 2.1.270, 2.1.273, 2.1.277), made with the rule as it was
first built (every vote for one name). Among wrappers
whose callers split, with two exact votes for the leading name: at 90% or
more of the votes that name is the final one 179 times and not once; from
75% to 90%, 305 times and not 4; above half, 147 and 5; at half or less,
86 and 35. The one miss at 90% was a wrong carry of this branch:
on 2.1.273 → 2.1.274, 10 of 11 callers voted `initArtifactConstants`, one
voted `initBootOrg`, the name was refused and the module was named
`initBootOrg` by the names its statements kept (main names it by the
votes).

### What it can get wrong

- Upstream replaces a module by another that shares half its statements
  with it, and every function that started the old one starts the new one:
  the new module wears the old name. For a namespace module half the
  statements is `var ns = {}` and the setup body's shape, so a new
  namespace module that takes over all of an old one's callers would pass.
- It does not carry a name when less than half the module is left,
  whatever the callers say. Wrappers asked about again although their
  callers vouch for one name: 7 on 2.1.270 → 2.1.271, 7 on
  2.1.273 → 2.1.274 and 16 on 2.1.226 → 2.1.227 (one of them,
  `initLazySchema`, has 205 votes). Main keeps those names. Which of the
  rule's conditions refused each was not traced; relaxing the half for a
  module with many callers would carry them and would also carry a module
  that replaced another.
- One exactly matched caller is not enough, so a module only one function
  starts gets nothing from this rule.
- It does not correct a wrapper the transfer already named with some
  evidence. On 2.1.270 → 2.1.271 the retention cleanup module wears
  `initTeammateStart` (four callers vote `initRetentionCleanup`); main
  does the same.
- The mispaired `var ns = {}` keeps the other module's variable name, as
  on main.

## The place rule

What tells twenty modules of one statement apart is where they stand. The
bundler writes modules in one order, and on a calm hop that order does not
change.

`naming::module_names::init_identity::by_place`, evidence `SamePlace`,
stats `initNames.*.moduleInSamePlace`:

1. A module is KNOWN when its wrapper wears, with evidence of the first
   rule, an init name that one prior module had.
2. A stretch of unnamed modules with a known module directly before it and
   directly after it is set against the prior modules that stood between
   those two prior modules. The stretch must have the same length, so a
   module that came or went inside it is always seen.
3. Inside the stretch a module takes the init name of the prior module at
   its place only when it has the same statement hashes, starts as many
   modules, and every module it starts that has a name is one the prior
   module started. Every module between it and one of the two known
   modules must agree in the same way.
4. The prior module is app code, no other prior module has its init name,
   and no module of this bundle claims that name by its init or its
   content.

It runs before the module step plans its asks, in turn with the rule that
names a barrel by what it starts, until neither names another wrapper. The
gate of the first rule is unchanged: the place is one more kind of
evidence, recorded for the wrapper before the name is applied.

Before and after, the stub run of 2.1.278 on the walk's 2.1.277 tree:

```
2.1.277 (walk)  src/cert-store.js:5:  var initCertStoreIndex = (0, globalContext.__esm)(() => {
before          src/cert-store.js:5:  var init<four random words> = (0, globalContext.__esm)(() => {
after           src/cert-store.js:5:  var initCertStoreIndex = (0, globalContext.__esm)(() => {
2.1.277 (walk)  src/core-boot.js:5:   var initCoreBoot = (0, globalContext.__esm)(() => {
after           src/core-boot.js:5:   var initCoreBoot = (0, globalContext.__esm)(() => {
```

### What it can get wrong

- Upstream removes a module and adds another with the same statements at
  the same place, starting modules of the same names: the new module wears
  the old name. The length check does not see a one-for-one exchange.
- Upstream swaps two look-alike modules inside one stretch. When they start
  different named modules the rule refuses both; when they start the same
  ones, or nothing, each wears the other's name. Their text is the same, so
  the output is the same except for who calls which.
- It does not carry a name when a module beside the stretch is new or was
  itself refused. On 2.1.273 → 2.1.274 another module stands in front of
  two barrels (`initModuleDispatcher`, `initModuleDispatcherIndex`) than
  in 2.1.273, and both were asked about again. Pairing from one side only would carry
  them, and would shift every name when a look-alike is added at that end;
  it was not built.
- The names it keeps are the previous tree's, right or wrong. The walk's
  trees hold barrels that traded names on earlier hops; they now keep
  those.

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

## The first rule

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

The last row was a cost of the first rule. The real-model walk measured
it (see "What the real-model walk found": 20 and 23 wrappers renamed on
calm hops), and the place rule is the answer.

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
- `naming/module_names/init_identity/by_place`: a stretch between the same
  two known modules pairs in order; another length, a missing or unknown
  neighbour, or neighbours in another order pair nothing; a module pairs
  only through agreeing modules back to a neighbour.
- `naming/module_names` (whole naming runs with a prior): three barrels
  that start the same module keep their names and none is asked; two
  modules of a bare variable and an empty setup body keep theirs; a
  stretch that lost a barrel carries nothing by place; a barrel at the
  same place that starts another module is asked, and the two beside it
  keep their names.

- `naming/module_names/init_identity/by_callers`: two exact callers and
  no other name vouch; one exact caller, or a vote for another name, does
  not; when callers say otherwise and when they vouch for another name.
- `naming/module_names` (whole naming runs with a prior): two look-alike
  modules whose own statement changed keep their init names by their
  callers; the same callers do not hand a departed module's name to a
  module of other statements; callers that agree outweigh a record that
  names the module's content otherwise.

No e2e fixture was added: the whole naming runs above cover the rules, and
the committed fixtures hold no two modules of one shape side by side.

## What this does not show

- No real-model run of the callers rule. The second real-model walk was
  made with the place rule. On a calm hop no wrapper is left to ask, so
  the model has no part there; on a busy hop the wrappers still asked (80
  on 2.1.273 → 2.1.274) get whatever the model says.
- Four hops of two walks and one older hop, each run once on a walk's
  tree. A walk made by this binary was not run, so what the rules do on
  their own trees, hop after hop, is not measured.
- 2.1.276 → 2.1.277, where the second walk has 48 more `linker-moved`
  lines than main, was not run.
- The place rule on a hop where Bun changes the order of modules was not
  looked at. A stretch whose neighbours changed order is refused, so the
  expected cost is asks, not wrong names; that is inferred from the rule.
- The independent count reads statement hashes only. It counts as "name
  alone" the inits the carries named by their statements' names or by
  what they start, and as "shares half" look-alike modules.
- A look-alike module beside a new or refused module is still asked about
  (see "What it can get wrong").
- A previous tree's layout record can name an init the tree's text does
  not hold: 3 of the 1,843 modules of the walk's 2.1.277 tree (the record
  says `initMarketplaceUrl`, the bundle and the file say
  `initRuntimeInit`, on every hop). The names are stable; why the record
  differs was not looked into.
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
