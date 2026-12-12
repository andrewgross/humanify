# exp297 — an import keeps its name when one of its readers is edited, and the linker's `$k` does not make a helper

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
commit). Measured with the stub model on the real previous trees of the
stored real-model walk `/work/mini-286/decl` (the walk of main's code):
four first hops and one second hop on the branch's own tree.
Every tree the branch's binary wrote passes the layout check and answers
`--version` and one prompt. No real-model run was made. Not merged.
Branch `exp297-import-binding-identity`, cut from main at 5c7bbdfe8.

## Totals

Lines are lines outside `.humanify`. There are no bands for these
labels. Every before/after below is the same input, the same previous
tree and the same stub, so no model draw is in it.

Main's binary (`/work/build-bin/447bb8c2efb8/target/release/humanify-ag`,
the code of 5c7bbdfe8) → the branch's (ed582c820,
`/work/build-bin/ed582c820353/target/release/humanify-ag`). Each run is
`cargo dev run stub <bin> <input> <out> <previous tree's humanified.js>
--library-index <the full index>`, labelled by `cargo dev diff label`.
The code tip is one commit later (1dac9cb69,
`/work/build-bin/1dac9cb69e2b/target/release/humanify-ag`): it adds the
`owedElsewhere` counter to the stats file and nothing else. Its tree of
2.1.276 → 2.1.277 is the measured one byte for byte (`diff -rq`: 0
files).

| hop | all changed lines | real | kept | input-moved | noise | `renamed` | `reshaped` | `linker-renamed` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.276 → 2.1.277 | 42,557 → 43,283 | 37,835 → 38,203 | 3,267 → 3,371 | 189 → 199 | 982 → 1,240 | 317 → 185 | 85 → 30 | 65 → 62 |
| 2.1.273 → 2.1.274 | 39,229 → 39,062 | 31,222 → 31,172 | 3,425 → 3,417 | 2,241 → 2,241 | 1,867 → 1,757 | 122 → 45 | 74 → 54 | 118 → 111 |
| 2.1.271 → 2.1.272 | 5,737 → 5,731 | 5,511 → 5,511 | 30 → 30 | 5 → 5 | 87 → 81 | 28 → 24 | 24 → 24 | 4 → 2 |
| 2.1.277 → 2.1.278 (calm) | 2,276 → 2,270 | 2,225 → 2,225 | 24 → 24 | 0 → 0 | 17 → 11 | 16 → 10 | 0 → 0 | 0 → 0 |
| the four hops | 89,799 → 90,346 | 76,793 → 77,111 | 6,746 → 6,842 | 2,435 → 2,445 | 2,953 → 3,089 | 483 → 264 | 183 → 108 | 187 → 175 |
| second hop: 2.1.278 after each binary's own 2.1.277 tree | 2,256 → 2,240 | 2,205 → 2,205 | 24 → 24 | 0 → 0 | 17 → 1 | 16 → 0 | 0 → 0 | 0 → 0 |

- **The three labels this experiment aimed at fall on every hop:**
  `renamed` 483 → 264, `reshaped` 183 → 108, `linker-renamed` 187 → 175.
- **The total is 547 lines higher, and all of it is one statement on
  2.1.276 → 2.1.277.** `moved-in-file` reads 156 → 604 there: one
  statement of 416 lines (`var copyFromModule = {…}` in
  `src/executor-wrapper.js`) stands at another place in its file, and
  because upstream edited it, its lines also count once more under real
  and kept. The other three hops are 179 lines lower than main between
  them. Why it moved is under "What got worse"; it is not a rule of this
  experiment that moved it.
- Lines of those labels (and of `kept-renamed`, `renamed-by-change`)
  that hold a numbered import name (`pathModule347`): 239 → 68 on
  2.1.276 → 2.1.277, 98 → 52 on 2.1.273 → 2.1.274, 12 → 10 on
  2.1.271 → 2.1.272, 0 → 0 on the calm hop.
- The second hop does not go back: 0 `renamed` lines, 1 noise line.
  Main's own second hop has 16 `renamed` lines; they are names the stub
  could not give, left as the linker wrote them (`Mf$1`), which move by
  one from version to version.
- `minifiedLeftovers.total` is the same in every pair: 5 → 5, 3 → 3,
  4 → 4, 5 → 5, and 5 → 5 on the second hop (2 `evalFrozen` each, the
  rest `unboundEvidenceShort`; `notRenamed` and `neverRenameList` are 0
  everywhere). The count did not see the names this experiment is about,
  on either binary; see "Why the leftover gate did not see `__e$1`".
- The binding cascade on 2.1.276 → 2.1.277: pairs dropped because two
  prior bindings claimed one fresh binding 86 → 20; pairs refused
  because the fresh binding is owed to another (rule 3) 25; bindings
  left with several candidates 535 → 286.
- Layout check: every rule holds on all five branch trees. Boot
  (`cargo dev boot-gate`): OK on all five.

### The real-model walk

Eight hops, 2.1.270 to 2.1.278, real model, each binary on its own
trees, lines outside `.humanify`. Main was walked twice with one
binary; main here is the tree before a statement with no previous place
was written between its neighbours.

| | main, run 1 | main, run 2 | this branch |
| --- | ---: | ---: | ---: |
| all changed lines | 213,635 | 212,873 | 212,121 |
| real | 189,022 | 188,271 | 188,292 |
| kept | 12,764 | 12,592 | 12,626 |
| input-moved | 6,655 | 6,724 | 6,620 |
| noise | 2,998 | 3,088 | 2,443 |
| unknown | 1,327 | 1,336 | 1,321 |
| of noise: `renamed` | 812 | 824 | 429 |
| of noise: `reshaped` | 363 | 386 | 252 |
| of noise: `linker-renamed` | 334 | 335 | 317 |
| of noise: `moved-in-file` | 529 | 512 | 528 |

The stub's 416-line statement on 2.1.276 → 2.1.277 did not lose its
place: `moved-in-file` there is 154 and 150. The last tree of main's
walk holds 14 names of the `__e$1` kind in three files; this branch's
holds none. The two calm hops read 4 → 0 and 17 → 18 noise lines. All
nine trees boot. The total is inside what the two runs of main give.

## What was wrong

### A. The linker's suffix made a helper out of an app binding

Claimed: the linker's `$k` turns the minifier's short `__e` into `__e$1`,
which the never-rename rule takes for a bundler helper. Confirmed.

The chunk linker gives a top-level name that two chunks declare a `$k`
suffix (`unpack::chunk_link::names`). Bun's minifier reaches `__e`,
`__t`, `__n`, `__r` in some chunks, so the linked program holds `__e$1`.
`rename::eligibility` reserves every name that starts with two
underscores, a lower-case letter and two more word characters, and `$`
and `1` are word characters. `__e` is three units and was free to
rename; `__e$1` was reserved. No pass could name it, so:

```
2.1.273  src/file-system-operations.js   devNullRdev ??= fsPromisesModule244.stat(osModule112.devNull, {
2.1.274  src/file-system-operations.js   __t$1 ??= fsPromisesModule244.stat(osModule112.devNull, {
```

(the stored real-model trees; main's stub tree of 2.1.274 has the same
line, the branch's keeps `devNullRdev`).

On the stored real-model walk 76 changed lines hold such a name and are
labelled `renamed` (the attribution's 152 counts the two sides of each).
The trees also hold class names of the same kind (`class dn$43 extends
…`): a class expression's inner name is renamed only when it is short,
and `dn$43` is five units.

### B. One edited reader voided an import's identity, and its place gave the name away

Claimed: a single edited reader makes the identity rule fail, and some
transfer tier hands the old number to a new import. Confirmed, and the
tier is now known: the binding cascade's **place rung**
(`enclosingStatement`), not a vote and not the numbering.

Traced on 2.1.276 → 2.1.277 with main's binary and
`--diagnostics-dump-artifacts`:

- All `require("path")` bindings have one fingerprint. The cascade tells
  them apart first by who reads them: a prior binding is a fresh one
  when **every** function that read it is matched and those functions'
  partners are exactly the fresh binding's readers. Of the functions
  that read `pathModule347`, 33 are matched exactly and at least one
  was edited, so it has no match, so the rule said nothing.
- The next rung pairs bindings whose neighbouring statements look the
  same, in source order, when the two versions hold equally many of
  them. One import of that kind was gone and a new one had come, so the
  counts were equal and the order was off by one. The rung paired
  `pathModule347` with the **new** import (one new reader):
  `{prior: pathModule347, fresh: Nar$1, tier: enclosingStatement}`.
- The real binding then had 34 votes for `pathModule347` from its
  matched readers (33 of them exact). The vote tier applied the name and
  was refused: the name was taken. The import pass gave it the first
  free number, `pathModule821`.

So every line that reads the import changed, 52 on each side in the
bundle. The same hop has two more
(`fsPromisesModule323`, 7 votes; `pathModule188`, 2 votes), and
2.1.273 → 2.1.274 has one (`pathModule453`, 20 votes), which the real
walk then gave back on the next hop (`pathModule798 → pathModule453`).

The same rung also mis-paired the linker's namespace objects and some
module wrappers on main (`initWorkflowTool` went to another module on
2.1.276 → 2.1.277); later passes repaired most of those.

## The rules

1. **A name is a reserved helper by the name the chunk declared**
   (`unpack::chunk_link::declared_name`, read by
   `rename::eligibility` and by `rename::floor::is_short_renamer_name`).
   The linker's `$k` is taken off before the shape is judged: `__e$1` is
   the short `__e` and may be renamed, `__esm$1` is still a helper. The
   same reading makes `__e$1` and `dn$43` short names, so the class-name
   floor, the sweep, the fallback names and the leftover count see them.
2. **A module binding is the one its matched readers read**
   (`matching::alternation::BindingMatchSetup::identity_pairs`). The old
   rule stays first. When it says nothing: every reader of the prior
   binding that has a match must read one and the same fresh binding of
   the same fingerprint, and every matched reader of that fresh binding
   must have read the prior one. An edited or new reader has no match
   and says nothing. A binding with no matched reader gets nothing from
   this rule. It is the old rule asked of the readers that can answer;
   it holds for every module binding, not only imports.
3. **A fresh binding owed to one prior binding is given to no other**
   (`MatchOptions::identity_owner`). When rule 2 (or the old rule) pairs
   a fresh binding with exactly one prior binding, the cascade refuses
   any other prior binding that would take it as the only candidate of
   its bucket or by a lower rung (place, caller shapes). The refused
   binding stays unmatched; before, both were dropped. Counted as
   `owedElsewhere` in the stats file.
4. **A numbered import name of the previous tree is carried or not
   given** (`naming::plumbing::name_library_imports`). An import that
   carried no name is numbered past every name a module binding of the
   previous tree had. Before, it took the lowest free number, which was
   the number of an import that was removed or of one still waiting for
   its name.

None has a threshold.

## What got worse

**One statement on 2.1.276 → 2.1.277 lost its place: +448
`moved-in-file`, and with it +352 `input-changed` and +64 `kept-moved`.**

`var copyFromModule = {…}` (416 lines, edited upstream) is a binding the
stub cannot name (`wc$9`). On both binaries it reaches the bundle-wide
reconcile unnamed. That pass diffs the previous bundle against the new
one with the system `diff` and restores a name where a changed line
differs from its partner only in names.

- Main: the declaration line was a one-line change, so the name came
  back before the split, and placement kept the statement where it was.
- Branch: the declaration line (new line 839,153) lies inside one change
  of 128 new lines against 9 previous lines that start at previous line
  842,423. The statement's own previous text is at line 826,481. The two
  bundles hold this stretch of code in another order, a line diff can
  keep only one of two stretches that cross, and with the branch's names
  the other stretch was kept. The statement went to the split unnamed
  and was placed beside its neighbours; the per-file reconcile then
  restored the name, at the new place.

The Fix A binary alone (b9c975d08) reads 42,578 lines on this hop
against main's 42,557, with `moved-in-file` unchanged, so the move comes
with the second commit. That commit does not touch the statement: it
changes names elsewhere in the bundle (the imports above, and bindings
that now carry their name from the transfer: the bundle-wide reconcile
restored 794 names with the first commit's binary and 425 with the
second's), and the diff aligns the region differently.

This is the reconcile's dependence on how `diff` aligns two bundles of
1.4 million lines whose code is not in one order, which any change of
names can move in either direction. It
is outside this experiment and was not changed. With a real model the
binding gets a name from the model or its previous name from the
transfer, and the case is rarer; that was not measured.

**An import that carried nothing no longer gets an old number.** By
rule 4 it always takes a new one. On main it took the lowest free
number, and when exactly one import of a family failed to carry, that
was its own. The measured hops show no cost (the lines that hold an
import name fall on every hop), but the rule gives up that luck on
purpose.

**The previous trees' `__e$1` names are still carried.** The stored
trees hold five or six such names. The transfer carries a previous name
whatever its shape unless the previous tree's record lists it as a
leftover, and those trees' records do not (their binary did not count
it). So `__e$1` stays in a tree made from them, on a binding whose
previous tree called it that. On the measured hops every binding whose
input name is `__e$1`, `__t$1` or `__r$1` now takes its previous name
(`devNullRdev`, `REPLY_ENOJOB_MSG`, `maxCacheSizeVal`). A tree made by
this binary from the start should have none to carry, since such a
binding is asked about and, failing that, named by the fallback rule;
that was not shown by a run (a cold stub run was stopped after 40
minutes to free the machine).

## Why the leftover gate did not see `__e$1`

Two reasons, both about the count, neither about e2e's rule.

1. The count (`naming::passes::leftovers`) reads a binding that still
   wears its input name only when the name is at most three units.
   `__e$1` is five. It was not counted under `neverRenameList` either,
   for the same reason, so `minifiedLeftovers.total` did not move and
   e2e's `total` above `evalFrozen` check had nothing to fail on. It
   should have counted, and now does: the name is judged without the
   linker's suffix.
2. No e2e fixture has two chunks that declare the same short top-level
   name. Bun reaches `__e` only after it has used the shorter names, in
   chunks far larger than a fixture's.

## Tests

Written first and seen to fail, except where said.

- `rename/names_test.rs`: `__e$1`, `__t$1`, `__n$2`, `__r$12` are
  eligible and short; `__esm$1`, `__export$2`, `__commonJS`, `__e$x` are
  not eligible; `dn$43`, `NAn$1` are short; `error$1`, `tokens$2`,
  `get$1` are not.
- `naming/passes/leftovers/leftovers_test.rs`: a binding left as
  `__e$1` is counted as `notRenamed`, not as `neverRenameList`.
- `unpack/chunk_link/chunk_link_test.rs`: two chunks that declare `__e`
  link to `__e$1`, and `declared_name` reads the suffix off (and leaves
  `a$b`, `$1`, `a$` alone).
- `matching/alternation/alternation_test.rs`: three `path` imports with
  the same neighbours; one is removed with its reader, a reader of the
  next is edited, a new import stands where the next one stood. Before
  the rule the edited reader's import was paired with the new import by
  place (the test's failure read `Some("q9")`). Three tests of what the
  rule leaves alone: readers that now read two imports, an import read
  by the readers of two, an import with no matched reader.
- `matching/cascade/cascade_test.rs`: two prior functions of one shape
  and one fresh one; with the fresh one owed to the second, the second
  keeps it and the first is unmatched (without it both are dropped).
- `naming/plumbing/library_imports/library_imports_test.rs`: with
  `pathModule`, `pathModule2`, `pathModule7` in the previous tree, two
  new `path` imports are `pathModule3` and `pathModule4`.
- No e2e fixture. Fix A needs Bun to mint `__e` in two chunks (see
  above). Fix B needs a family of like imports, one of them with an
  edited reader and an import removed and one added in the same hop; the
  unit test holds that shape.

## Known failure cases

- **The place rung still pairs by order.** A prior binding with no
  matched reader is still paired by its place among like neighbours
  when the counts are equal. Rule 3 keeps it from taking a binding that
  readers speak for; it can still take one that nobody speaks for.
- **An import whose readers were all edited** carries nothing and is
  numbered anew.
- **Module wrappers and namespace objects are paired by the same
  rules.** On the measured hops the new pairs agree with what main's
  later passes arrived at; no hop was found where they are worse, and
  none was looked for beyond these.
- **The frozen spec of the cascade's counters** (`ResolutionStats`) has
  no `owedElsewhere` key. The key is written only when it is above 0,
  so a pass with no reader evidence prints the same block as before.

## What this does not show

- No real-model run. The real walk's 152 and 321 lines were not
  re-measured; the stub leaves about 770 bindings unnamed on a busy hop
  (it cannot name a binding whose name has the linker's suffix), which a
  real model names.
- There are no bands for these labels, so the 6 and 16 line differences
  on the calm hops prove no more than that nothing went back.
- One second hop, on a calm version.
- No `cargo dev eval neutrality`: the change is meant to alter output.
- The cost of the cascade's new pass was not timed apart from the run
  (435 to 480 seconds a hop on both binaries).
