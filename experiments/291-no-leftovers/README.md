# exp291 — no binding is left under the minifier's name

STATUS: BUILT, GATED (`cargo dev check`, all 14 stages, on the tree of the
last code commit, on the merge of main at b5cc57ba0 and on the tree with
this write-up; the two code commits were gated together) and run on real
Claude Code bundles with the stub model and on one real-model walk (see
"The real-model walk"). Branch `exp291-no-leftovers`, cut from main at
f70a2bb5e, main merged in at d4460b65e.

The stats of every real tree said about 580 identifiers were still the
minifier's. Read one by one, 573 of them are names the library index had
restored, counted by mistake, and 3 are real leftovers. The count is
fixed, the 3 kinds of real leftover are asked about again, and what the
model still does not name gets a name made from its declaration. e2e now
fails a fixture that leaves a minified name outside a scope a direct
`eval` freezes.

## Totals

What a real tree's count holds (real-model walk `/work/mini-286/names`):

| | cold 2.1.270 | warm 2.1.278 |
| --- | --- | --- |
| reported as left under the minifier's name | 578 | 584 |
| of them a name the library index restored, no leftover | 573 | 574 |
| frozen by a direct `eval` | 2 | 2 |
| names nothing declares (not bindings) | 0 | 3 |
| real leftovers | 3 | 5 |

Stub runs, main's binary (f70a2bb5e) against this branch's (cbc6579d5,
frozen at `/work/build-bin/cbc6579d5782/target/release/humanify-ag`; the
later commits change no code):

| | main | this branch |
| --- | --- | --- |
| **2.1.270, cold** | | |
| `minifiedLeftovers.total` | 5,422 | 2 (both frozen) |
| of it `notRenamed` | 5,420 | 0 |
| restored library names, counted apart | in `notRenamed` | 1,851 |
| asked by the sweep as still unnamed | not counted | 4,848 |
| named by the fallback rule | no rule | 4,846 |
| naming requests / identifiers asked | 281,945 / 752,387 | 281,945 / 752,387 |
| boots and answers a prompt | not tried | yes |
| **2.1.271 on the walk's real 2.1.270 tree** | | |
| `total` / `notRenamed` | 677 / 673 | 4 / 0 (2 frozen, 2 undeclared names) |
| named by the fallback rule | no rule | 104 |
| naming requests / identifiers asked | 5,340 / 13,347 | 5,478 / 13,555 |
| changed lines outside `.humanify`: all / noise / `renamed` / `kept-renamed` | 58,579 / 1,929 / 56 / 3,588 | 58,582 / 1,929 / 56 / 3,586 |
| boots and answers a prompt | not tried | yes |
| **2.1.272 on the binary's own 2.1.271 tree** | | |
| `total` / `notRenamed` | 612 / 608 | 4 / 0 |
| previous names refused as leftovers | 114 | 0 |
| named by the fallback rule | no rule | 1 |
| naming requests / identifiers asked | 620 / 1,593 | 515 / 1,442 |
| changed lines outside `.humanify`: all / noise / `renamed` | 6,527 / 878 / 572 | 5,833 / 224 / 48 |
| `renamed` line pairs with a fallback name on either side | no rule | 0 of 24 |
| boots and answers a prompt | not tried | yes (third try; the first two replies were the account's session limit) |

- **The count was wrong, not the trees.** 573 of 578 were the library's
  own names. A real cold tree has 3 real leftovers.
- **After the change nothing is left** outside the frozen scope: 0
  `notRenamed` on every stub run, cold and warm.
- **The stub's numbers for "named by rule" are not a model's.** The stub
  answers `r$1Renamed` for the chunk linker's names; that answer is
  refused, so the stub leaves about 4,850 bindings to the rule. The real
  model left 3. The requests are the same on the cold run because main's
  sweep already asked about them.
- **No churn from the rule on the first hop**: 3 more changed lines of
  58,579, the same noise and the same `renamed`.
- **Fallback names are carried.** On the second hop no `renamed` line
  has a fallback name on either side, and one new function is named by
  rule. Main's second hop has 694 more changed lines: the stub's
  unnamed bindings are redrawn by the next build, their previous names
  are refused, and they are named again.

## What the 578 "leftovers" of a real tree are

The walk read is the real-model walk of main's code
(`/work/mini-286/names`, 2.1.270 to 2.1.278, model gpt-oss-20b). Every
binding of a tree's named texts was paired with the same binding in a stub
run of the same input (a rename moves no symbol, so the two texts declare
the same symbols in the same order), which gives each binding's input
name. The asks and answers were read from the walk's own log.

The cold tree, 2.1.270 (`minifiedLeftovers.total` 578):

| cause | bindings |
| --- | --- |
| no leftover: a name the library index restored (`vendor/@anthropic-ai/sdk`, jose, zod), counted by mistake | 573 |
| a scope a direct `eval` can see (`vendor/long`) | 2 |
| asked 4 times, the answer keyed under a misspelled identifier each time | 1 |
| asked 6 times (waves and sweep), every answer refused | 1 |
| asked once, the model handed the single letter back; taken as a keep and not asked again | 1 |
| not asked at all | 0 |
| **all** | **578** |

The warm tree, 2.1.278 (`total` 584): 574 restored library names in the
app text, 2 frozen, 3 names nothing declares, and 5 real leftovers. The
5 are in the vendored bodies by subtraction (the app text has none
outside the 574); two were found, both single letters the model left
(`} catch (e) {}` and `for (var j = 0; j < wordSize; ++j)`). The other
three were not pinned: the walk's vendored text does not pair with a
cold stub run's symbol by symbol. The three leftovers of 2.1.270 are not
among them: `LXo` and `VCs` were refused as previous leftovers on the
next hop, asked again and named; `v` was carried as if it were a name
once the build drew another letter for it.

### The 573: the library's own names

Library code the index recognises has its names restored before the
naming stage, so the input the naming stage sees already holds them:

```
vendor/@anthropic-ai/sdk/module-5f964cbb.js:237   async function runArchiveTool(cmd, args) {
vendor/@anthropic-ai/sdk/module-5f964cbb.js:310       let buf = Buffer.alloc(byteCount);
vendor/@anthropic-ai/sdk/module-cbae673b.js:38        let jwt = await config.identityTokenProvider();
```

The count takes "same name in the input and in the output, at most three
characters" for a leftover. It had a list of restored names for the
vendored factory bodies only; the app text, where most restored library
code stands, had none. So `cmd`, `buf`, `jwt`, `rel`, `tmp`, `top` (the
first names of every stats file's examples) are the Anthropic SDK's own
words. The 335 such names in the vendored bodies (`def` 186 times, `adj`
100) were already left out. None of the 573 was a name a model gave: a
name a model gives differs from the input name and was never counted.

### The 3 real leftovers

```
src/file-operations.js:102159   async function LXo(fileBuffer, filePath, authParams, uploadAbortSignal) {
src/file-operations.js:185054   var VCs = "v2s";
src/file-operations.js:228439         let v = pathModule530.join(nativeHostPaths[0], extensionConfigFileName);
```

- **`LXo`.** Asked with its function, then alone three more times. The
  last answer was `{"LXO": "handleFileUpload"}`: a good name under a key
  in the wrong letter case. A key that is no asked identifier is not
  read, and the retry budget ran out.
- **`VCs`.** The model answered `apiVersionV2s`, `v2sHeader` and
  `v2sHeaderKey`, in the waves and again in the sweep. The bundle also
  has a minified variable called `v2s` (`var v2s = 5000000`), so every
  answer was refused as one that copies a minified name. The variable
  holds the string `"v2s"`; the model was right each time.
- **`v`.** The model answered `{"v": "v"}`. A single letter handed back
  was a keep, and the sweep does not ask about a keep.

So the earlier reading "the model is not asked about them" (exp290, from
a stub run) does not hold for the cold real tree: all three were asked.
It does hold for the warm path, in two ways the code shows and the stub
runs reproduce: the deferred sweep knew "was this asked?" by NAME, so a
binding named `e` counted as asked when any `e` had been; and a binding
whose previous name was the same as its input name was settled as
carried.

### Two smaller counts in the same block

- `tokenShapedNewNames` (119 to 125 a tree) are names that CHANGED and
  have a minifier token's shape: `fd`, `iv`, `op`, `x0`, `p2s`. They are
  the model's short answers and are not in `total`. They were not
  changed here.
- `unboundEvidenceShort` (0 to 3 a tree) are names nothing declares and
  that are used without a guard (`h`, 63 uses from 2.1.274 on, in code
  kept as text inside `src/vm-engine.js`). They are not bindings; the
  unbound rule of exp281 leaves them because renaming a name that may be
  a real global is not safe. They stay, counted apart.

## The rules

**One rule says whether a binding still wears the minifier's name**
(`naming::passes::leftovers::worn_input_name`). A binding does when its
name is the one it had in the run's input and that name is short enough
to be the renamer's (at most three characters of its alphabet, no real
short word such as `id` or `key`). Why it may: the library index restored
the name; a direct `eval` or a `with` sees the binding; the name is on a
skip list; it is `_` or `$`. Otherwise it is unnamed. The count, the
sweep and the fallback names all read this one rule. A binding is known
by its symbol's place in the program, which no rename changes, so the
rule gives the same answer in the input text and in every later naming of
it.

**The count reads the run's own record of restored names**, per binding,
for both named texts (`RenameState::library_named_symbols`). Restored
names are counted apart as `libraryHeld` and are not in `total`.

**The sweep asks about every unnamed binding**, whatever the ask ledger
says of it: one the model declined or handed back in the waves, one a
carry from the previous tree settled under the same name, one whose
previous name was refused as a leftover. With a previous version the
sweep runs on a later text; it now knows these bindings one by one
(`sweep::SweepOrigin`), not through the join by name. Everything else
about the sweep's targets is as before.

**An answer to an ask of one identifier, under one key in another letter
case, is that identifier's** (`naming::answer_keys`). With two
identifiers asked or two keys answered, `a` and `A` stay two bindings.

**What the sweep leaves gets a fallback name**
(`naming::passes::fallback`), read off the declaration alone:

| the binding | its name |
| --- | --- |
| destructured from a property, `{ timeout: Kq1 }` | `timeout` |
| the second parameter | `arg2` |
| a rest parameter, a catch parameter | `rest`, `error` |
| `= reader.readFile(p)`, `= await load()` | `readFileResult`, `loadResult` |
| `= new Map()` | `mapInstance` |
| `= options.encoding`, `= options.encoding \|\| "utf8"` | `encoding` |
| `= options` | `optionsAlias` |
| a string, number, boolean, array, object, function, regex | `text`, `number`, `flag`, `list`, `record`, `callback`, `pattern` |
| the variable of a for-in, of a for-of | `key`, `item` |
| a function, a class | `helperFunction`, `LocalClass` |
| anything else | `value` |

A name the scope cannot take gets the first free number from 2
(`list2`, `arg1_2`).

**Its stability.** The name depends on the declaration and on nothing
else of the program, with two exceptions that are both local:

- the number counts clashes inside what the binding's scope can see, so
  it moves only when that same function gains another unnamed binding of
  the same shape before it;
- a word taken from a callee or an aliased variable is that binding's
  current name (`loadResult` follows `load`).

The top level of the bundle is one scope for all modules, and a number
there would count the whole program. A top-level binding therefore
always carries a mark of its own declaration: four hex digits of a hash
of the declaration's text with every binding's name blinded, plus its
first assignment when it has no initializer (`record_3fa2`,
`helperFunction_9c1e`). Only two declarations of exactly one shape share
a mark, and only those are numbered.

The next run carries a fallback name like any other name, so a binding is
named by rule once.

**Nothing is named by rule when the model could not be asked.** The
fallback runs only after a sweep whose requests were all answered. With
a dead endpoint the bindings stay as they are and stay counted
(`fallbackNames.notAsked`): otherwise one outage would write rule names
into the tree and every later run would carry them unasked.

**What may stay.** A name in a scope a direct `eval` or a `with` can see
(`evalFrozen`; 2 in a Claude Code tree, both in `vendor/long`). Counted
apart and not bindings: the unbound names above. Class-private members
(`#field2`) and unbound names (`unbound1`) keep the rules they had.

**The gate.** e2e holds every bundle fixture's fresh run and its next
release's run to `minifiedLeftovers`: `total` above `evalFrozen` fails
the fixture and prints the reasons and the first names. The per-fixture
`notRenamedLeftovers` key is gone. With main's binary four fixtures fail
it: `bun-chunks` (170 names), `bun-chunk-assets` (173),
`bun-chunk-order` (52), `bun-cjs-app` (2). The names are the chunk
linker's collision names (`r$1`, `o$1`) and `$0`, `_0`: the stub answers
`r$1Renamed`, which is refused as an answer that copies a minified name,
so the stub never names them. With this branch all 25 pairs pass; those
names get fallback names (162 of the 170 are functions,
`helperFunction_…`). That is the stub's limit, not a known gap of the
pipeline: a real model names `Jwt$2` `processCommandQueue`.

## Measured

Every number is a stub run (`cargo dev run stub`, library index
4736dcfa) and is in the totals table. How each was read:

- Leftovers, restored names, sweep asks and fallback names: the run's
  stats file, `minifiedLeftovers` (`total`, `reasons`, `libraryHeld`,
  `askedAsUnnamed`, `fallbackNames`).
- Requests: `llmCalls.outcomes.naming` (`calls`, `answers.asked`). The
  warm hop on the real tree costs 138 requests more (208 identifiers):
  the bindings the stub could not name are asked again before the rule
  names them.
- Changed lines: `cargo dev diff label` on the two trees and their two
  inputs, lines outside `.humanify`.
- Hop-to-hop stability: every `renamed` line of the second hop was
  paired with its other side by shape, and the names that differ were
  held against the fallback names of both runs' trails (101 in the
  2.1.271 run's app text, 1 in the 2.1.272 run's). 0 of 24 pairs.
- The fallback names by rule on the cold run: function 2,272, loop or
  bare variable 905, literal 796, parameter 235, call 210, property 183,
  class 80, alias 56, new 54, array element 39, member 16.
- The top-level mark holds across versions: the linker's `r$1` is
  `helperFunction_4bb6` in the cold 2.1.270 tree and in a cold 2.1.278
  tree. Two functions of one shape are numbered, and that number moved:
  `c$1` is `helperFunction_33da2` in one and `helperFunction_33da` in
  the other.

### With start-up parts (main merged in)

Main now keeps a module's start-up statements in place as part functions
(`initFooPart2`). They are written when the tree is emitted, after the
naming stage, and are named from the module's init name, so the count,
the sweep and the fallback rule do not see them, and a top-level mark is
made from the bundle's text before any part exists. Nothing had to
change. One stub run of the merged binary (d4460b65e, frozen at
`/work/build-bin/d4460b65e97d/target/release/humanify-ag`), 2.1.275 on
the real-model tree `/work/mini-286/order2/trees/2.1.274`, which has
parts:

| | |
| --- | --- |
| `total` | 5: 2 frozen, 3 names nothing declares |
| `notRenamed` | 0 |
| restored library names, counted apart | 1,808 |
| asked by the sweep as still unnamed / named by rule | 144 / 142 |
| naming requests / identifiers asked | 4,185 / 10,083 |
| part functions in the tree / of them built on a fallback name | 155 / 0 |
| `cargo dev layout check` against the previous tree | every rule holds |
| boots and answers a prompt | yes |

The marks agree with the other runs: a variable of the shape that is
`value_acf8` in the 2.1.271 tree is `value_acf8` here, and `record_a98d`
likewise.

## The real-model walk

A walk over 2.1.270 to 2.1.278 with the real model and the binary of the
last code commit before main was merged in, against the walk of the main
it was cut from. One run each, no band, same labeller on both sides.

| | main | this branch |
| --- | --- | --- |
| trees that boot and answer a prompt | 9 of 9 | 9 of 9 |
| bindings left under a short input name, per tree | 3 to 5 | 0 |
| names frozen by a direct `eval`, per tree | 2 | 2 |
| names given by the fallback rule, whole walk | none | 1 (`callback_302a`, cold tree) |
| bindings the last sweep asked about, per tree | none | 0 to 6 |
| all changed lines outside `.humanify`, eight hops | 243,890 | 244,094 |
| noise | 15,116 | 15,380 |
| of which renamed | 872 | 915 |

The model named every binding the sweep asked about except one, so the
fallback rule wrote one name in nine trees. The diff is level.

## Tests

- `naming/passes/leftovers`: a binding the run notes as wearing a
  restored name is not counted, by its symbol's place; its namesake
  beside it in one statement is. The old list by statement and name
  cannot express the second case (it hid both).
- `naming/passes/sweep`: a binding asked once and left under its short
  input name is a target again, a declined long name is not; the
  deferred sweep targets a binding that still wears its input name when
  a namesake was carried. Both seen failing first.
- `naming/passes/fallback`: each row of the table above; the first free
  number; a variable added elsewhere moves no name; a top-level name
  ends in its mark and two new top-level declarations before it move
  none, with the minifier's names redrawn; two declarations of one shape
  are numbered; a named, a restored and a frozen binding are left;
  nothing is named when the sweep was not answered (seen failing first).
- `naming/answer_keys`: a lone key in another letter case answers the
  one asked identifier (seen failing first); with two identifiers asked,
  or a key that is another binding's name, it stays stray.
- `naming/driver`: the model declines a letter twice and it ends as
  `value`, with `notRenamed` 0, one fallback name and one extra ask
  recorded.
- `e2e/expect` (harness): the gate's rule over a stats file.
- e2e: every bundle fixture, fresh and next release.
- Changed because the behaviour did: a letter the model hands back is no
  keep (`processor_test`, `driver_test`); a declined short name is asked
  again (`passes_test`); a test that used `v` as a real parameter name in
  both versions now uses `input`; the dump coverage test reads a fixture
  whose second release has new code, because a run with a prior now asks
  nothing when nothing was left unnamed.

Not written first: the fallback table's cases were written with the
code. The count's test for the app text was not possible as a unit (it
needs the index); the e2e gate on `bun-lazy-library` and `bun-mixed`
covers it.

## Known failure cases

- **A fallback name is worse than the name the model gave and the
  pipeline refused.** `VCs` becomes `text_…`; the model said
  `apiVersionV2s` three times. The refusal (an answer may not wear a
  minified name of the program) reads `v2s` in the answer as a copy of
  the unrelated variable `v2s`. Not changed: one binding a tree.
- **A restored name hides a namesake.** The index's restorations are
  known by statement and name. A binding that wears a restored name with
  a token's shape (`i`, `x1`) is treated as the library's, and so is an
  unrelated minified binding of the same name in the same statement. In
  a vendored body the statement is the whole module. Such a binding is
  still asked about by the waves; it is not swept again and gets no
  fallback name. The real cold tree has none (all 908 bindings that kept
  a restored name are three-letter words).
- **A previous name equal to the input name is asked about again.** A
  binding the previous tree called `i`, whose minified name in this build
  happens to be `i`, is unnamed by the rule. It is asked once more and
  may come back under another name. For trees this binary wrote that
  needs the minifier to redraw exactly the name a model chose.
- **An exported name cannot be renamed.** `export const ab = 1` keeps
  `ab`; it would be counted as `notRenamed` with a refused fallback. No
  fixture and no Claude Code bundle has one.
- **A word in a fallback name can be another fallback name**
  (`helperFunctionResult`), in walk order.
- **Top-level declarations of exactly one shape are numbered in order**
  (two empty helper functions, the variables of a bare `var a, b;`
  assigned alike), and that number moves when another of that shape is
  added before them. Seen between two cold stub trees. A warm run
  carries the names, so it shows only between two cold runs. Marks are
  four hex digits: two different shapes share one once in 65,536 pairs.
- **A single-letter leftover of a tree written before this branch is
  carried as a name** when the new build draws another letter for it
  (`v` of the real 2.1.270 tree). Single letters were never on a tree's
  leftover list.
- **The stub cannot show how many fallback names a model's run gets.**
  The stub's answer for a name with `$` or a digit in it is refused, so
  a stub run names thousands of bindings by rule; the real cold tree
  would have had 3.

## What this does not show

- **One real-model walk, no band.** It is eight hops of one app, and it
  ran on the binary from before main was merged in.
- **The first run on a tree written before this branch** asks about the
  bindings that tree left minified (the real 2.1.270 tree: 3) and about
  every binding whose previous name equals its input name. Measured with
  the stub only.
- **The labels have no bands.** The stub runs are deterministic, so the
  differences are the code's; what a model's redraw adds is not known.
- **Fallback names in a bundle that is not one wrapper function**
  (webpack, rollup) were not looked at beyond the fixtures passing.
- `cargo dev eval neutrality` was not run: the change alters output.
- The diagnosis read two of the walk's nine trees.
