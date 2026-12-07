# exp284 — startup statements that Bun moved: measured, not built

STATUS: measurement and diagnosis only. The pipeline is unchanged; this
branch (`exp284-startup-order`, cut from main at 87272b320) adds this file
and nothing else. No real-model run was made.

The question was whether the pipeline can print a chunk's startup
statements in the previous tree's order when Bun moves a group of them,
whenever it can prove that the order does not matter. The answer on three
real hops is that it can prove this for almost no pair of statements, so no
rule was built. The measurement, the options and the diagnosis of the
83,000-line file follow.

## Totals

### The lines, reproduced without the model

Main's binary with the stub model, each hop on the walk's real previous
tree (`/work/walk-2396c85be/up/trees/2.1.N`), labelled by
`cargo dev diff label`. Code lines are lines outside `.humanify/`.

| hop | changed code lines | `input-reordered` | of it in `src/traffic-mode-queue.js` | `moved-in-file` | `displaced` |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2.1.251 → 2.1.252 | 13,550 | 4,300 | 4,300 | 26 | 1 |
| 2.1.260 → 2.1.261 | 43,092 | 5,564 | 5,547 | 40 | 27 |
| 2.1.268 → 2.1.269 | 145,744 | 82 | 0 | 7,323 | 40 |

The stub names every new identifier `<name>Renamed`, so the other labels
are far above a real run's. The reordered lines do not depend on names.

On 2.1.268 → 2.1.269 the same kind of move is labelled `moved-in-file`:
7,228 of the 7,323 lines are in `src/traffic-mode-queue.js`. The labeller
calls a line `input-reordered` only when every stretch of unchanged code
it changed order with also changed order with it in the same input file,
and on this hop that does not hold for most of them. Why was not looked
into; the statement counts below show the input moved 456 statements
there.

### How many statements could be put back

Counted on the main chunk's startup function and every other startup
function of the walk's two named texts (`.humanify/humanified.js`), with
the pipeline's own dependency model (`emit::load_order`, the model that
already bounds the order of top-level statements). Two statements are a
pair when the same text stands once in each version.

| hop | statements out of the previous order | lines | the model lets back | an optimistic bound lets back | reads and writes of names alone would let back |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2.1.251 → 2.1.252 | 254 | 2,442 | 0 | 1 (1 line) | 254 |
| 2.1.260 → 2.1.261 | 192 | 2,299 | 0 | 5 (17 lines) | 192 |
| 2.1.268 → 2.1.269 | 456 | 2,560 | 0 | 17 (33 lines) | 456 |

The same thing counted in pairs of statements that stand in another order
than in the previous version:

| hop | pairs in another order | the model proves independent | the optimistic bound | names alone |
| --- | ---: | ---: | ---: | ---: |
| 2.1.251 → 2.1.252 | 74,159 | 8 | 875 | 74,159 |
| 2.1.260 → 2.1.261 | 44,425 | 1 | 318 | 44,425 |
| 2.1.268 → 2.1.269 | 81,083 | 6 | 1,095 | 81,083 |

"Statements out of the previous order" is the smallest set of paired
statements that has to move to restore the previous order. The line diff
charges each of them on both sides and is not minimal, which is why the
labeller's count is about twice as high.

## What moves

From 2.1.248, Bun writes each chunk as plain module code: declarations and
the statements that run at load, one source module after the other, with
no wrapper per module. The pipeline's linker (`unpack::chunk_link`) moves
the statements that run at load into one startup function per chunk, in
the chunk's order. When upstream's imports change, Bun writes whole source
modules at another place in the chunk, and the startup function follows.

The walk's real trees, `src/traffic-mode-queue.js`:

```
2.1.251  15444:  semver = (0, moduleInterop.interopRequire)(lib_6c66352b.f(), 1);
2.1.251  15453:  addDirectoryCommandDefinition = addDirCommandDefinition;
2.1.251  15987:  maxWriteChunkSize = MAX_OVERSIZED_BYTES * 6 + 16384;
2.1.251  19153:  wordDiff = new WordDiff();

2.1.252  15576:  maxWriteChunkSize = MAX_OVERSIZED_BYTES * 6 + 16384;
2.1.252  15604:  addDirectoryCommandDefinition = addDirCommandDefinition;
2.1.252  16016:  semver = (0, moduleInterop.interopRequire)(lib_6c66352b.f(), 1);
2.1.252  16289:  wordDiff = new WordDiff();
```

None of the four statements changed. Two of them changed sides of the
third, and the fourth moved up by about 2,900 lines.

## The rule that was asked for, and what "independent" means

The rule: two statements that both have one partner in the previous tree
keep that tree's order, unless one depends on the other at load.

The pipeline already has one answer to "may these two statements change
order": `emit::load_order`, which `emit::align` uses for the top-level
statements of a file. For each statement it reads

- the names it assigns,
- the names it reads outside function bodies,
- whether it does anything else that can be observed: a call, `new`, a
  write through a property, a destructuring, a spread, `await`, `delete`,
  a tagged template, any statement that is not a declaration or an
  expression.

Two statements are independent when neither reads or assigns a name the
other assigns, and neither does "anything else". A statement that does
"anything else" keeps its place against every other statement, because a
call can read or write anything.

What this model cannot see, also at the top level today: a getter or a
proxy behind a property read, `toString` and `valueOf` behind an operator
or a template, an iterator behind `for…of`, a global written by code
outside the bundle, `eval`.

## Why nothing comes back

In the main chunk's startup function, 829 of 1,143 statements (2.1.252)
do "anything else": 926 of 1,294 in 2.1.261 and 1,018 of 1,398 in 2.1.269.
A group that Bun moved has to pass 50 or more such statements to return to
its old place, and each of them holds it.

The optimistic bound asks what the best possible analysis of called code
could add. It treats as harmless, without reading any body: every call of
a function or class declared in the bundle, every `new`, every static call
on `Object`, `Array`, `String`, `Symbol`, `Number`, `Math` and `JSON`, and
every spread. No sound analysis can prove more than that. Under the bound
155 statements of the 1,143 still hold their place (227 and 262 on the
other two hops), and they stand all through the function. From 2.1.252:

```
pathMatcher = interopRequire(lib_1d7a5d0d(), 1);
initAsyncMapConcurrency();
defaultBundlePricingTiers = [2500, 5000, 7500, 15000].map(minorUnits => ({
promptSectionManager.setPromptSectionResolver(promptSectionResolver);
pluginSkillSafeToolNames = (initPluginSearch(), pluginConstants).PLUGIN_SKILL_SAFE_TOOL_NAMES;
getPowerShellTool = (() => {
```

The first runs a whole vendored library module. The second and the fifth
run another chunk's whole startup function. The third and the fourth call
a method on a value; which code that runs is not known from the text. The
last runs a function written in place.

The last column of the tables is the opposite end: order by assigned and
read names alone, as if a call did nothing else. Every statement comes
back, on all three hops. That shows the names never contradict the
previous order. It does not show the previous order is safe: when
upstream moves an import so that one module's setup call runs before
another module reads what it set up, both statements are unchanged, no
name connects them, and the previous order is the bug upstream fixed.
Following calls into declared functions can only add constraints to this
column; it cannot remove the guess.

## Options for the startup order

1. **Leave it.** The lines are labelled `input-reordered` (group
   `input-moved`) and are not charged as noise. No risk, no gain.
2. **The proven rule.** Measured above: 0 statements on three hops. Not
   worth its code.
3. **Order by names alone.** Returns every statement on the three hops and
   would remove about 4,300 to 5,600 code lines a hop in these stub runs.
   It reorders executed code on a guess. A boot check and one prompt would
   not find a setup call that now runs too late on a path the check does
   not take.
4. **Keep the order of execution, move the text.** Each run of startup
   statements whose variables live in one file becomes a startup part
   written in that file, and the chunk's startup function becomes the list
   of calls to the parts, in the input's order. The emit already writes
   such a list for the leading init calls (`.humanify/load-order.js`).
   Execution is the input's, statement for statement, so nothing has to be
   proven. When Bun moves a module, one call line moves in the list and
   the part's text stays. Estimated from the walk's trees, by the file
   that declares what each statement assigns:

   | hop | startup statements | runs of one file | list lines that differ between the two versions |
   | --- | ---: | ---: | ---: |
   | 2.1.251 → 2.1.252 | 1,143 | 341 | 121 |
   | 2.1.260 → 2.1.261 | 1,294 | 408 | 119 |
   | 2.1.268 → 2.1.269 | 1,398 | 399 | 326 |

   The catch is the next section: 703 of the 1,143 statements (859 of
   1,294, 947 of 1,398) assign a variable that lives in the chunk's own
   file, in about a hundred separate runs. Parts are only as good as the
   files, so the file problem comes first.

## The file that takes everything

`src/traffic-mode-queue.js` in the walk: 265 lines in 2.1.246, 26,193 in
2.1.248, 31,886 in 2.1.252, 50,112 in 2.1.261, 71,239 in 2.1.269, 82,971
in 2.1.277, 178,632 in 2.1.322.

**Which decision.** The split method is still "module markers"
(`place::method`): every statement up to a startup function is that
function's module (`twins::fossil::extract_fossil_modules`), and
`place::assign::fossil::assign_fossil` writes each module to one file.
Until 2.1.247 Bun wrote one startup function per source module. From
2.1.248 the linker writes one per chunk, so a module is a whole chunk:
the walk's layout records list 7,137 modules in 2.1.247 and 1,724 in
2.1.248, and the largest module grew from 1,607 statements to 10,178.
A statement with one previous statement stays in that statement's file
(`prior_home`). Every other statement, which is every new one, gets the
module's file, and for the main chunk that is `src/traffic-mode-queue.js`.

The coverage test that chooses the method does not notice. It measures
the share of the code that is a startup function or a declaration that
does nothing at load, up to the last startup function
(`twins::fossil::marker_coverage`). The linker moves everything that runs
at load into the chunk's startup function, so the share is 99.41% on
2.1.252 whether or not a module is still a source file.

**What lands there.** New or renamed-and-edited statements written to the
file, per hop of the walk, and what stands next to them in the input:

| hop | new statements | lines | both neighbours in one other file | neighbours in two files | both neighbours in the chunk's file | runs of 50 lines or more | lines in those runs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 2.1.251 → 2.1.252 | 57 | 288 | 14 | 34 | 8 | 2 | 168 |
| 2.1.260 → 2.1.261 | 339 | 3,817 | 121 | 198 | 19 | 15 | 2,942 |
| 2.1.268 → 2.1.269 | 648 | 10,013 | 105 | 418 | 124 | 33 | 8,078 |
| 2.1.276 → 2.1.277 | 475 | 5,251 | 82 | 268 | 124 | 25 | 3,890 |

A neighbour is the nearest statement before or after, in the same input
chunk, that has one previous statement. A run is a stretch of new
statements with no such statement between them. Bun writes a source
module's statements together, so a long run between two files is most
likely a new source module, and a new statement between two statements of
one file most likely belongs to that file.

**Signals and options.**

1. **The neighbours' file.** A new statement whose two neighbours are in
   one file joins that file. Decides 14 of 57, 121 of 339, 105 of 648 and
   82 of 475 statements. One function beside `prior_home` and its tests.
2. **A long run is a new file.** A run of new statements between two
   files, above a size, becomes its own file. The runs of 50 lines or more
   hold 58%, 77%, 81% and 74% of the new lines. The file needs a name: the
   module step (`naming::module_names`) names a module through its startup
   function today, and a run has none, so this needs a second way to ask
   for a name. A short run joins a neighbour's file.
3. **Import edges** (`graph::references`) to choose between the two
   neighbouring files for a short run: the file whose code the statement
   reads, or that reads it. Not sized: it needs a run of the pipeline.
4. **The names the model gives** only help after a grouping exists; they
   name a file, they do not find its edges.
5. **What is already there stays.** The rule that keeps unchanged code in
   its file also keeps the 26,000 lines that landed in 2.1.248 and
   everything since. Emptying the file means grouping it once by the
   fresh grouping (`place::assign::cluster`) and accepting one hop where
   that code changes file.
6. **The coverage test** should stop counting a linker-written startup
   function as a marker of a source file. With that, 2.1.248 and later
   would fall under 99% and take the previous-layout method
   (`place::tiers`), whose last tiers place a statement nothing else
   claims in the file of the statement before it. That changes the method
   for the whole bundle and was not measured here.

Options 1 and 2 together would keep about 80% of new lines out of the
chunk's file from the hop they are built on. Option 1 is small. Option 2
is a new path through naming, placement and the layout record, with an
e2e fixture of a code-split Bun app whose chunk gains a module.

## How it was measured

- Stub runs: `cargo dev run stub` with main's binary (commit 87272b320,
  sha256 eef1990a…) and the full library index, previous tree's
  `.humanify/humanified.js` as the prior.
- The statement counts: a test that was written for this and is not in
  the repository. It parses the two named texts, takes every
  `var init = helper(() => { … })` body after its leading init calls,
  pairs statements by text, asks `emit::load_order` for each statement's
  facts and its dependency edges (export registrar recognised), and orders
  with `emit::align::align_file_statements`. The optimistic bound is the
  same run with the callee kinds above not counted as effects.
- The landing counts: a script over the walk trees' layout records.

The test, the scripts, the label cards and the per-line listings are in
the experiment's work folder, outside the repository.

## What this does not show

- No rule was built, so there are no unit tests, no e2e fixture, no
  counter in the stats and no comparison of trees. Main's three stub trees
  answer `node run.cjs --version`; the boot gate was not run on them.
- The statement counts are on the walk's real-model text, the label
  counts on stub runs. Pairing by text misses a statement whose names
  changed, so the counts of statements out of order are a little low.
- The optimistic bound was not checked against a real analysis of called
  functions. It is an upper limit, and it is already near zero.
- The estimate for option 4 counts runs by the file of the first assigned
  name; a statement that assigns nothing was counted with the statement
  before it. No such emit exists, and its cost in the layout record and
  the labeller was not looked at.
- The landing table reads a walk made before exp283. With exp283 a few
  statements more stay in their previous files; the new statements are the
  same.
- No band exists for any label.
