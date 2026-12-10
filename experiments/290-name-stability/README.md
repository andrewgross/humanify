# exp290 — a binding keeps one name: the leftover list, and the file against the bundle

STATUS: MERGED to main at f70a2bb5e. BUILT, GATED (`cargo dev check`, all
14 stages, on the tree of each code commit but one: 197377e63 was gated
together with the test commit after it), run on four real Claude Code hops
with the stub model plus a second hop on its own tree, and then walked
with the real model over 2.1.270 to 2.1.278 (section "The real-model
walk"). Branch `exp290-name-stability`, cut from main at 6960d464a.

An unchanged statement lost its name in two ways.

- The tree's list of names "still the minifier's" refused real short
  names. A cold tree listed 26 names (`ref`, `src`, `uri`, `doc`) that a
  model had also given to hundreds of bindings, and the first warm run
  took the name off every one of them. That is 761 of the 805 renamed
  lines of the first warm hop of the last real-model walk, and most of
  the calm hops after it.
- A split file and the bundle of one tree held two names for one binding
  (465 statements of one real tree), so the name flipped on a later hop.
  The layout record held a third list that was wrong for 3,411
  statements.

Both are fixed, and `cargo dev layout check` and e2e now fail a tree
where a placed statement has other names in its file than in the bundle
or the record.

## Totals

Stub runs on the trees of the last real-model walk
(`/work/mini-286/init3/trees/2.1.N`). "main" is main's binary
(6960d464a), "this branch" the tip's (450f60758, frozen at
`/work/build-bin/450f60758f38/target/release/humanify-ag`). The branch's
runs read a copy of each walk tree with its leftover list rewritten to
what the new writer would have written (26 names fewer for 2.1.270, one
fewer for 2.1.275 and 2.1.277, none for 2.1.273; see "What this does not
show").

| | main | this branch |
| --- | --- | --- |
| **2.1.270 → 2.1.271, the first warm hop** | | |
| `renamed` lines outside `.humanify` | 1,574 | 120 |
| `renamed-by-change` | 148 | 50 |
| `kept-renamed` | 3,756 | 3,652 |
| `linker-renamed` | 83 | 80 |
| all noise / all changed lines outside `.humanify` | 3,517 / 60,322 | 1,966 / 58,630 |
| previous names refused as leftovers: bindings in the transfer / attempts in all passes / names | 255 / 1,607 / 39 | 1 / 9 / 3 |
| bindings left under a short input name | 962 | 676 |
| carried by the transfer: exact / close / statement twin | 278,014 / 25,180 / 10,069 | 278,197 / 25,193 / 10,096 |
| asked of the stub: functions / module bindings / single identifiers | 3,166 / 473 / 10,387 | 3,156 / 472 / 10,369 |
| previous names the per-file pass restored / of them in the bundle too | 1,032 / 717 | 1,040 / 1,031 (+ 9 the file names by itself) |
| statements whose file and bundle declare different names | 219 | 0 |
| statements whose recorded names the bundle does not declare | 843 | 0 |
| previous names the bundle refused, taken back out of the file | not a rule there | 5 |
| boots and answers a prompt | not tried | yes |
| **2.1.275 → 2.1.276, calm** | | |
| `renamed` lines outside `.humanify` | 206 | 202 |
| `renamed-by-change` | 0 | 0 |
| `kept-renamed` | 0 | 18 |
| `linker-renamed` | 0 | 6 |
| all noise / all changed lines outside `.humanify` | 238 / 1,826 | 242 / 1,864 |
| previous names refused as leftovers: bindings in the transfer / attempts in all passes / names | 14 / 42 / 1 | 0 / 0 / 0 |
| bindings left under a short input name | 760 | 758 |
| carried by the transfer: exact / close / statement twin | 324,803 / 9 / 11,961 | 324,817 / 9 / 11,961 |
| asked of the stub: functions / module bindings / single identifiers | 8 / 0 / 14 | 8 / 0 / 14 |
| previous names the per-file pass restored / of them in the bundle too | 538 / 5 | 526 / 516 (+ 10 the file names by itself) |
| statements whose file and bundle declare different names | 367 | 0 |
| statements whose recorded names the bundle does not declare | 2,837 | 0 |
| previous names the bundle refused, taken back out of the file | not a rule there | 12 |
| boots and answers a prompt | not tried | yes |
| **2.1.277 → 2.1.278, calm** | | |
| `renamed` lines outside `.humanify` | 62 | 104 |
| `renamed-by-change` | 1 | 1 |
| `kept-renamed` | 16 | 32 |
| `linker-renamed` | 0 | 8 |
| all noise / all changed lines outside `.humanify` | 69 / 2,328 | 121 / 2,404 |
| previous names refused as leftovers: bindings in the transfer / attempts in all passes / names | 2 / 4 / 2 | 1 / 1 / 1 |
| bindings left under a short input name | 783 | 782 |
| carried by the transfer: exact / close / statement twin | 329,593 / 1,411 / 11,921 | 329,594 / 1,411 / 11,921 |
| asked of the stub: functions / module bindings / single identifiers | 59 / 3 / 132 | 59 / 3 / 132 |
| previous names the per-file pass restored / of them in the bundle too | 737 / 72 | 724 / 712 (+ 12 the file names by itself) |
| statements whose file and bundle declare different names | 463 | 0 |
| statements whose recorded names the bundle does not declare | 2,801 | 0 |
| previous names the bundle refused, taken back out of the file | not a rule there | 13 |
| boots and answers a prompt | not tried | yes |
| **2.1.273 → 2.1.274, busy** | | |
| `renamed` lines outside `.humanify` | 214 | 234 |
| `renamed-by-change` | 111 | 111 |
| `kept-renamed` | 2,314 | 2,320 |
| `linker-renamed` | 150 | 156 |
| all noise / all changed lines outside `.humanify` | 5,619 / 57,333 | 5,639 / 57,375 |
| previous names refused as leftovers: bindings in the transfer / attempts in all passes / names | 0 / 0 / 0 | 0 / 0 / 0 |
| bindings left under a short input name | 866 | 866 |
| carried by the transfer: exact / close / statement twin | 294,478 / 20,793 / 11,593 | 294,478 / 20,793 / 11,593 |
| asked of the stub: functions / module bindings / single identifiers | 1,651 / 307 / 5,596 | 1,651 / 307 / 5,596 |
| previous names the per-file pass restored / of them in the bundle too | 790 / 297 | 781 / 771 (+ 10 the file names by itself) |
| statements whose file and bundle declare different names | 280 | 0 |
| statements whose recorded names the bundle does not declare | 2,223 | 0 |
| previous names the bundle refused, taken back out of the file | not a rule there | 9 |
| boots and answers a prompt | not tried | yes |

- **First warm hop.** `renamed` falls from 1,574 lines to 120 and all
  noise from 3,517 to 1,966. 255 bindings were refused their previous
  name in the transfer, now 1; 286 fewer bindings are left under a short
  input name.
- **One name per binding.** Every tree the branch writes has 0 statements
  whose file and bundle declare different names and 0 recorded names the
  bundle does not declare. Main's trees have 219 to 463 of the first and
  843 to 2,837 of the second.
- **The three later hops have MORE changed lines than main: 38, 76 and
  42.** They are the 9 to 13 names a hop that the walk's tree held in the
  file only and that the bundle cannot take, because another binding has
  the name there. Main put the file's name back every hop; the branch
  leaves the bundle's name in the file, once. Eleven of them are the
  same names on both calm hops, because both hops start from a walk
  tree; a tree the branch wrote has one such name left (next table).
- **The leftover list does nothing on the later hops of this walk**
  (`cmd` on 2.1.275 → 2.1.276 apart). Its trees were written by the old
  rule, which had already taken the listed names off every binding, and
  the bindings it left minified are asked about again on every hop by
  both binaries.

The first hop again, the branch's binary on the 2.1.270 tree as the walk
wrote it (the old list of 123 names): the same 255 bindings are refused
as on main, `renamed` is 1,574 lines again and all changed lines 60,334
(main 60,322), with 0 statements of two names. The reader takes a tree's
list as written, so the new list starts with the first tree the branch
writes.

A second hop, each binary on its own stub tree of 2.1.271:

| | main, on main's tree | this branch, on its own tree |
| --- | --- | --- |
| **2.1.271 → 2.1.272 on the binary's own 2.1.271 tree** | | |
| `renamed` lines outside `.humanify` | 654 | 572 |
| `renamed-by-change` | 24 | 24 |
| `kept-renamed` | 22 | 22 |
| `linker-renamed` | 46 | 44 |
| all noise / all changed lines outside `.humanify` | 967 / 6,618 | 876 / 6,525 |
| previous names refused as leftovers: bindings in the transfer / attempts in all passes / names | 70 / 114 / 95 | 70 / 114 / 95 |
| bindings left under a short input name | 869 | 611 |
| carried by the transfer: exact / close / statement twin | 311,418 / 253 / 12,009 | 311,583 / 253 / 12,034 |
| asked of the stub: functions / module bindings / single identifiers | 290 / 116 / 1,137 | 290 / 116 / 1,137 |
| previous names the per-file pass restored / of them in the bundle too | 315 / 2 | 12 / 3 (+ 9 the file names by itself) |
| statements whose file and bundle declare different names | 217 | 0 |
| statements whose recorded names the bundle does not declare | 847 | 0 |
| previous names the bundle refused, taken back out of the file | not a rule there | 1 |
| boots and answers a prompt | not tried | yes |

- The per-file pass has 12 names to restore where main's has 315: on
  main's tree 313 of them are names the bundle never got, put back hop
  after hop.
- The 70 refused leftovers are the same on both. They are real ones: the
  stub leaves hundreds of bindings unnamed, and the next version draws
  other names for them.
- All five trees the branch wrote boot and answer a prompt.

## The real-model walk

After the merge the coordinator walked main's code (binary 9365e8019)
with the real model over 2.1.270 to 2.1.278, eight hops
(`/work/mini-286/names`), against the last walk of the code before this
branch (`/work/mini-286/init3`, binary 8020bc8f9). Lines outside
`.humanify`, all eight hops added up:

| | before (`init3`) | this branch (`names`) |
| --- | --- | --- |
| all changed lines | 246,803 | 243,890 |
| noise | 17,496 | 15,116 |
| `renamed` | 2,789 | 872 |
| `renamed`, first warm hop (270 → 271) | 1,608 | 81 |
| noise, the two calm hops | 218 and 73 | 24 and 29 |
| trees that boot and answer a prompt | 9 of 9 | 9 of 9 |
| identifiers left under a short input name, three of the trees | 577 / 864 / 776 | 578 / 577 / 584 |

- `renamed` falls to a third over the walk and to a twentieth on the
  first warm hop, which is the hop the leftover list damaged.
- The calm hops' noise falls from 218 and 73 lines to 24 and 29.
- The count of names left under a short input name no longer jumps after
  the cold tree (577 → 864 before, 578 → 577 now): the first warm run no
  longer takes real short names off their bindings.
- That count stays near 580 on every tree. exp291 read the cold tree's
  578 one by one: 573 are names the library index restored (`cmd`,
  `buf`, `rel` in `vendor/@anthropic-ai/sdk`), which the count took for
  leftovers, 2 are frozen by a direct `eval`, and 3 are real leftovers
  (`experiments/291-no-leftovers/README.md`).

There are no bands for these labels: the two walks are one run each, and
how far a walk's totals move between two runs of one binary was not
measured. The first-hop and calm-hop differences are far larger than
anything a redraw has shown; the 2,913 lines of difference in "all changed
lines" are not.

## What was wrong

The walk read here is the third real-model walk of exp287
(`/work/mini-286/init3`, 2.1.270 to 2.1.278, binary 8020bc8f9, the same
code as main). Every `+` line the labeller calls `renamed` outside
`.humanify` was paired with its `-` line, the names that differ were read
off the two lines, and each renamed binding was looked up in the trail of
a stub run of main's binary on the same previous tree (the transfer runs
before any model answer, so a stub run repeats its decisions).

Bindings / `+` lines per cause. Each line is counted once, under its first
differing name; the label's own count is both sides, so twice the lines.

| cause | 270 → 271 | 273 → 274 | 275 → 276 | 277 → 278 |
| --- | --- | --- | --- | --- |
| a real short name refused as a leftover (the list holds names, not bindings) | 173 / 761 | 0 | 9 / 21 | 1 / 1 |
| the previous tree left it minified; asked again, named now | 0 | 4 / 12 | 31 / 70 | 7 / 24 |
| two names: the file and the record disagreed | 1 / 2 | 3 / 16 | 0 | 2 / 4 |
| the linker gave it another collision name (`x$1`) | 0 | 3 / 10 | 0 | 2 / 4 |
| a library import took another number or per-file name | 2 / 16 | 4 / 23 | 0 | 0 |
| not carried by the transfer (no match, or refused for a taken name); asked again or left | 10 / 16 | 6 / 7 | 0 | 0 |
| the transfer carried another previous binding's name | 0 | 1 / 1 | 0 | 0 |
| its pair is a line of another file: the statement was written to another file (placement) | 6 / 6 | 52 / 52 | 0 | 0 |
| a bare declaration list the labeller paired with another list of the same length | 1 / 1 | 3 / 3 | 1 / 1 | 0 |
| not attributed | 3 / 3 | 0 | 0 | 0 |
| **all** (bindings / `+` lines) | 196 / 805 | 76 / 124 | 41 / 92 | 12 / 33 |

The label's totals for these hops are 1,608, 244, 184 and 66: the `+`
lines above and 803, 120, 92 and 33 `-` lines.

### 1. The leftover list refused real names

A tree records which of its names are still the minifier's
(`.humanify/layout.json`, `inputNames.leftover`), and the next run refuses
to carry them (exp285). The list holds names, not bindings, and a name
went on it when ANY binding still wore it from the input. The cold 2.1.270
tree lists 123 names. 26 of them are also names the model gave to other
bindings: `ref` to 192 bindings, `cmd` to 116, `doc` to 73, `uri` to 53,
`top` to 30, `low` to 25.

The first warm run then refused every one of those bindings its name. The
stub run's trail has 225 refused bindings in the app text (255 refusals in
the transfer's tiers, 1,607 with the reconciles' attempts), over 27 names.
209 of the 225 are never asked about afterwards. The real run's stats say
the same: 860 bindings left under their input name in 2.1.271 against 575
in the cold tree.

```
2.1.270  src/app-config.js:107:   let src = getEnabledSettingByName(settingKey)?.source;
2.1.271  src/app-config.js:107:   let s = getEnabledSettingByName(settingKey)?.source;
2.1.276  src/app-config.js:107:   let settingSource = getEnabledSettingByName(settingKey)?.source;

2.1.270  src/app-provider.js:1816:  function isFocusWithin(ref) {
2.1.271  src/app-provider.js:1816:  function isFocusWithin(o) {
```

That is 761 of the 805 renamed lines of the first hop. It is also most of
the calm hops: of the 31 bindings that 2.1.275 → 2.1.276 names again after
the previous tree left them minified, 27 had a real name in the cold tree
(`src`, `low`, `ref`, `ttl`) and lost it on the first hop. The sweep asks
about a few of them on every later hop, and each one the model then names
is two more renamed lines or more.

Later trees of this walk list no name that some binding was given (0 of
112 in 2.1.273): by then every such binding had been refused once.

### 2. Two names for one binding

After the split, each file is held against the previous copy of the file
and takes its names back (`finish::reconcile`). Those renames were then
written into `.humanify/humanified.js`, the next run's previous version
(`finish::carry`), except the ones the carry counted as top-level: it
left those out unless the file's export key had moved. "Top-level" there
includes the parameters of every top-level function, and a parameter has
no export key. So no parameter rename was ever carried:

```
Post-split reconcile: carried 72/739 name(s) into the bundle for the next release
  (667 abstained: top-level-would-move-an-export-key x649, binding-not-found x11, …)
```

The walk's 2.1.278 tree has 465 statements whose split file declares
another name than the bundle (2.1.277: 527). The next run carries the
bundle's name, the per-file reconcile puts the file's name back, and the
hop on which it does not, the name flips:

```
2.1.277  src/feature-status-ui.js:144:   function getIdFromObject(entity) {
2.1.277  .humanify/humanified.js:        function getIdFromObject(obj) {
2.1.278  src/feature-status-ui.js:147:   function getIdFromObject(obj) {
```

On this walk that is 0 to 16 renamed lines a hop. On the stored full walk
exp287 counted it as 34% of the renamed functions, classes and variables.

### 3. The record's names

The layout record lists the names each statement declares. The per-file
reconcile patched that list by NAME over the whole file: one function's
parameter renamed from `artifactSlug` to `request` rewrote the recorded
names of every statement of the file that has a parameter `artifactSlug`.

```
src/artifact-consent.js:147   async function fetchArtifactCapabilities(artifactSlug, options) {
record                        names: ["fetchArtifactCapabilities", "options", "request"]
```

3,411 statements of the 2.1.278 tree record a name that neither the file
nor the bundle declares there. The split reads these names for the
previous file of a name and to keep statements in their previous order.

### 4. Bare declaration lists

exp287 counted `var a, b, c;` lists as 58% of the renamed bindings of
unchanged statements. That count paired statements by hash, and the hash
of such a list is its length. The pipeline does not carry these names by
place: the statement-twin tier holds each variable against what it is
assigned (`twins::role`), and the list in `src/file-system.js` that
gained one variable at place 208 on 2.1.276 → 2.1.277 has 296 of its 297
names on the same variable. Nothing was changed; a test now pins it.
On this walk the labeller pairs one to three such lists a hop with
another list of the same length.

### 5. What was read and not changed

`kept-renamed` (changed code whose other side has the same line under
other names) is 2,640 lines on the first hop and 1,738 on
2.1.273 → 2.1.274, outside `.humanify`. On those two hops, by the name
that differs on each `+` line:

| the name that differs | 270 → 271 (names / lines) | 273 → 274 |
| --- | --- | --- |
| a local or a parameter of a changed function | 832 / 1,043 | 523 / 636 |
| both names are declared in both trees: the line uses another binding now | 93 / 129 | 97 / 165 |
| the old name is still declared, the new name is new | 36 / 72 | 28 / 43 |
| one binding under a new name (old gone, new new) | 27 / 29 | 9 / 9 |
| the new name was another statement's in the previous tree | 3 / 3 | 2 / 2 |
| no pair of names on the line | 0 / 44 | 0 / 14 |

Four in five are names inside functions that upstream changed. In the
stub trail about two thirds of those bindings were named by the close-match
tier, from the function it paired, and about a fifth were asked of the
model.
Whether a line of a changed function is "the same line under another
name" or another line of the same shape, the labeller cannot tell, and
neither can this count. This is the close-match tier's question (which
name does a binding of a changed function keep) and was not looked into
further.

Three small classes of the first table were not changed either:

- **The linker's collision names.** The chunk linker renames colliding
  top-level names apart (`__r$1`, `__t$1`), and which binding gets the
  suffix differs from version to version. Such a binding gets one vote
  from the transfer, is not named by it, and is not asked about:
  `var maxCacheEntryCount = 200;` in 2.1.277 is `var __r$1 = 200;` in
  2.1.278, and the same hop names another `__t$1`. Two or three bindings
  a hop. Owner: the linker's names (`unpack::chunk_link`) or the rule
  that says which names are asked about.
- **A library import with a number.** A file whose import could not take
  the package's plain name keeps the bundle's numbered one
  (`pathModule347`), and the number changes when the bundle's imports do.
- **A statement written to another file** is spelled through an import
  there (`(0, fileSystemExitUtils.skillInputSchema)()`), and the labeller
  pairs it with its old line as renamed. That is placement.

## The rules

**A name is a leftover only when no binding was given it.**
`naming::passes::leftovers`: the count of names still worn from the input
now also notes the short names some binding wears as another name than
its input name (`Leftovers::given`). A name on both lists is not written
to the tree's `leftover` list. A token-shaped name (`fd`, `zH`, `Ql4`) is
never counted as given: a model does not choose one, so a binding that
wears it under another input name got it from an older tree's carry.

**Every rename of the per-file reconcile is in the bundle too, or it is
not made.** `finish::driver::reconcile_post_split`:

1. the per-file reconcile proposes (`finish::reconcile::reconcile_files`);
   nothing is written;
2. the export keys are followed over the proposed texts, and each rename
   of a top-level binding is marked: not exported, key moved, or key stuck
   (the file still exports the binding under its old key);
3. the carry tries every rename in the bundle. Carried: a local, a
   parameter, a top-level binding that is not exported, one whose key
   moved. Refused, with the reason: a stuck key, a rename it cannot
   locate, one the bundle's scopes refuse (another binding has the name
   there);
4. a refused rename is denied to its file and the file is reconciled
   again without it (rejection `named-text-refused`). After three rounds a
   file that still has a refused rename ships as the split wrote it;
5. the files, the bundle and the ledger are written once nothing is
   refused.

A binding the file names by itself has no name in the bundle and is left
out: a library import (`finish::library_names`), a require of another
file, and the context variables the `using` rewrite numbers per file
(`_usingCtx4`; `finish::using::is_context_name`).

**A binding that makes way for a restored import alias follows the same
rule.** After the reconcile a file's import alias goes back to the one
its previous copy used (`finish::alias_restore`), and a local of that name
in a function that reads the import, or a top-level binding the file does
not export, takes another name to make way (`pluginCache` →
`pluginCacheVal`). That new name was in the file only. It is now carried
into the bundle and the ledger like a reconcile rename; when the bundle
refuses it, the file is done again with nothing making way and the alias
stays where the emit put it.

**The ledger patch renames the names of the rename's own statement**
(`finish::reconcile::patch_ledger`), found by the same locator the carry
uses.

**The check.** `core::layout_record::agree::name_agreement` holds, for
every statement the split placed, the names the split file declares
against the names the bundle declares, in written order, and the record's
names against the bundle's. `cargo dev layout check` reports both, and
e2e runs it on every fixture's trees. Left out: a library import's name,
and the declarations the `using` rewrite adds to a file.

## Tests

- `naming/passes/leftovers`: a short name a binding was given is noted, a
  token-shaped one is not; a name some binding of either text was given is
  not listed for the next run. Seen failing first.
- `finish/driver`: a tree of two files where the previous file gives a
  parameter and a variable other names, and the bundle cannot take the
  variable's (another file's variable has it). The file gets the
  parameter's name and keeps the variable's, the bundle and the ledger say
  the same, and the report names the refusal. Seen failing first: the
  parameter was not carried.
- `finish/carry`: a top-level rename is carried unless its key is stuck; a
  parameter of a top-level function is carried; a rename the bundle cannot
  take is refused by its place in the list, and a per-file name is neither
  carried nor refused.
- `finish/reconcile`: a rename patches the ledger names of its own
  statement only (two functions with a parameter of one name); a denied
  rename is left out when the file is reconciled again, the others stay.
- `finish/export_names`: a key that did not follow its binding is seen.
- `finish/alias_restore`: a local that made way is a rename located in
  its statement, and with no binding allowed to make way the alias stays;
  on a tree, the local's new name is in the bundle and the ledger too;
  when the bundle already has that name in the function, the local and
  the alias stay as the emit wrote them. The two tree cases were seen
  failing first.
- `finish/reconcile`: a restored number of a `using` context variable is
  the file's own name. Seen failing first.
- `layout_record/agree`: agreeing texts; a parameter the file names
  otherwise; a recorded name the bundle does not declare; the `using`
  rewrite and a library import are no disagreement; a file that does not
  parse is listed.
- `layoutcheck` (harness): the three cases on a tree on disk.
- e2e: the check runs on every fixture pair. With main's binary the
  `bun-chunks` and `bun-chunk-parts` pairs fail it (one and two top-level
  renames left out of the bundle); with this branch all 25 pairs pass.
- `naming/driver/fast_test`: a bare list of four variables that lost one
  and gained one keeps each name on its variable. It passed before any
  change here: it pins what the pipeline already does.
- Two existing tests changed because the behaviour did. The frozen spec
  replay `reconcile_and_carry_match_the_ts` now expects the bundle to take
  the top-level rename the recorded run left out (`alphaNew` → `alpha`).
  The completion-order pin's ledger lists one slot per statement and has
  a new checksum.

Written with the code, not before it: the `layout_record/agree` cases and
the denied-rename case; the carry cases fail to compile against the old
types. The ledger patch case was written after the code and then run
against the commit before it, where it fails as described.

## Known failure cases

- **A leftover that is also a given name is carried.** The minifier draws
  `tmp` for a binding the model leaves unnamed, and the model gave `tmp`
  to another binding of the tree. The name is not listed, and the next run
  carries the draw as if it were a name. The earlier rule refused it, and
  with it every `tmp` the model had chosen.
- **A name listed in an older tree stays refused.** The reader takes the
  list as written. A run on a tree written before this branch refuses as
  before, once; the tree it writes has the new list.
- **A refused binding is not asked about.** exp285 says the waves and the
  sweep ask the model about a refused binding like new code. In the stub
  run 209 of 225 refused bindings were never asked. Not changed here;
  fewer bindings are refused.
- **A rename the bundle cannot take is lost.** The file keeps the name
  the naming stage gave, so that line differs from the previous file's.
  On 2.1.270 → 2.1.271 that is 5 renames: four lazy-init wrappers whose
  previous file name another module's wrapper wears in the bundle
  (`initContextHint`), and one variable. Before, the file had the previous
  name, the bundle another, and for the four wrappers two modules of the
  tree wore one init name.
- **Deny by a pair of names.** A file with two bindings renamed `e` →
  `options`, one of which the bundle refuses, loses both.
- **A bundle the carry cannot read takes no rename**, so no file gets one
  (a bundle that does not parse, or whose statements are not the
  ledger's).
- **The check reads declarations, not uses.** A use spelled otherwise than
  its declaration does not parse as the same program and is caught
  elsewhere (`file_signature`), not here.

## What this does not show

- **The totals table is stub runs.** The stub names an asked identifier
  `<input name>Renamed`, so its line counts say "fewer" or "the same",
  not what a model's names would cost. The real-model walk above was run
  after the merge, once.
- **The first hop was run on a copy of the walk's 2.1.270 tree with its
  leftover list rewritten**, because the reader takes the list as the
  tree wrote it and the walk's trees were written by the old writer. The
  rewritten list is the old one without the names some binding of the
  app text was given; which names those are was read off a stub run of
  the same input (the stub run's trail has every binding's input name)
  and the real tree's text, line by line. The vendor bodies were not
  read, so a name given only there stayed listed: the copy lists more
  than the new writer would. The run on the unchanged tree is in the
  totals too. The list the branch itself wrote for its stub 2.1.271 tree
  has 198 names; 25 more were left off because a binding was given them.
- **Later hops of that walk show nothing about the leftover list.** Its
  later trees list at most one name that is also given (`cmd`), because
  the old rule had already taken those names off every binding.
- **One second hop on this branch's own tree**, 2.1.272 on its stub
  2.1.271. A walk made by this binary was not run.
- **The labels have no bands.** Nobody has measured how far they move
  between two runs of one commit; the stub runs are deterministic, so
  the differences here are the code's.
- **`kept-renamed` was read, not reduced** (section 5), and so were the
  linker's collision names, the numbered library imports and the lines of
  statements written to another file.
- **A bundle that is not one wrapper function** (esbuild, webpack,
  rollup): no fixture of those kinds has the per-file reconcile restore a
  name, so the carry there, and what a refused carry costs, was not
  seen.
- **What the settling costs in time** was not measured cleanly. A run
  parses the bundle once per round and every hop here took two rounds or
  more. The branch's stub runs took 20 to 70 seconds longer than main's
  (which took 334 to 405 seconds), with other jobs on the machine during
  both.
- `cargo dev eval neutrality` was not run: the change alters output.
- The diagnosis pairs a `+` line with a `-` line of the same hunk and the
  same shape, and reads the first name that differs. A line with two
  renamed names is counted under the first.
