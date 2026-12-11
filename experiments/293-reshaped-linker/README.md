# exp293 — where `reshaped` and `linker-moved` come from, and three fixes

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages; see "Gate").
Measured by relabelling the stored real-model walk
`/work/mini-286/order2` (2.1.270 to 2.1.278) and by stub runs on that
walk's real previous trees. No real-model run was made. Not merged.
Branch `exp293-reshaped-linker`, cut from main at dc1cddaf3.

## Totals

Lines are lines outside `.humanify`. There are no bands for these
labels; every comparison below is the same trees under two labellers, or
the same input, previous tree and stub under two binaries.

**1. Most of `reshaped` was the input's doing, and the labeller now says
so.** 1,131 of the 1,465 `reshaped` lines on the four hops looked at are
lines of a statement the input moved to another module. The statement is
printed in another file, and a name it reads from its old file is now
written through that file's import name. Nothing else differs. The
labeller gives such a line the label its statement's other lines already
have, `input-regrouped` (label cards are `scorerVersion` 7). The stored
walk, eight hops, old labeller → new:

| | before | after |
| --- | ---: | ---: |
| noise | 7,313 | 5,708 |
| `reshaped` | 1,613 | 405 |
| `export-follows-noise` + `require-follows-noise` | 624 | 227 |
| input-moved | 16,053 | 17,667 |
| real | 189,509 | 189,502 |
| all changed lines | 228,119 | 228,119 |

**2. `linker-moved` is the pipeline's doing: modules that only re-export
another module trade names.** 1,317 of the 1,489 `linker-moved` lines on
the four hops are export tables printed in another file, because the
table's namespace (470 lines) or its namespace and its init (847 lines)
took the names of another such module. The pipeline now tells these
modules apart by the keys of their export tables. Stub runs on the
walk's real previous trees, main's binary → the branch's:

| hop | noise | `linker-moved` | `export-moved` | `moved-in-file` | all changed lines |
| --- | --- | --- | --- | --- | --- |
| 2.1.273 → 2.1.274 | 2,021 → 1,790 | 266 → 68 | 12 → 6 | 1,155 → 1,155 | 48,818 → 48,580 |
| 2.1.276 → 2.1.277 | 1,648 → 1,516 | 579 → 41 | 22 → 0 | 156 → 608 | 44,000 → 44,426 |
| 2.1.277 → 2.1.278 (calm) | 43 → 49 | 0 → 0 | 10 → 16 | 0 → 0 | 2,290 → 2,296 |
| 2.1.277 → 2.1.278, each binary on its own 2.1.277 tree | 41 → 17 | 0 → 0 | 24 → 0 | 0 → 0 | 2,280 → 2,256 |

Two numbers go the wrong way and both are explained under "Measured":
452 `moved-in-file` lines on 2.1.276 → 2.1.277 are one statement the
stub left unnamed, and 6 `export-moved` lines on the calm hop are three
export lines of a tree the walk's binary wrote, moved once to their
sorted place. Every tree passes `cargo dev layout check` against its
previous tree, no paired statement moved to another file in any run, and
the branch's four trees boot and answer a prompt.

**3. An export line now stands where the next run puts it.** When the
per-file reconcile gave a binding its previous name, the file's export
line took the name and kept the place the emit had sorted the old name
to. The next run sorted it by the name it then had, so the line moved
twice. `export-moved` is 74 lines over the walk's eight hops, 10 of the
27 noise lines of the calmest hop. On a second hop, each binary on its own tree, it is 24
lines with main and 0 with the branch.

**4. A gate in the bundle's name reconcile counted moved text as changed
text, and was silent.** It is in this write-up because the second fix
ran into it: see "The reconcile's gate".

What is left, and whose it is, is in "What is left".

## Attribution

The four hops with the most of both labels, from the stored walk,
labelled by main's labeller. How each line was classified is in "How the
lines were classified"; the classes marked (inferred) rest on a text
rule, not on the labeller's own facts.

### `reshaped`

| cause | 272→273 | 273→274 | 274→275 | 276→277 | four hops | whose doing |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| R1. a statement the input moved to another module, printed in another file: a read of its old file goes through an import name | 43 | 752 | 58 | 278 | 1,131 | upstream. Labeller fixed: `input-regrouped` |
| R2. the line reads a declaration that took the name and the file of another declaration with the same text (inferred) | 6 | 44 | 6 | 0 | 56 | pipeline: which of several same-text statements is which |
| R3. the line reads a declaration that is in another file now, name kept: a qualifier added or dropped (inferred) | 12 | 6 | 40 | 110 | 168 | mixed, see below |
| R4. a statement in another file whose module the input kept, or with a name changed too | 0 | 12 | 2 | 8 | 22 | pipeline: follows `moved-file` and `renamed` |
| R5. a unit printed on another number of lines: the closing line of a startup function written in pieces | 8 | 15 | 11 | 8 | 42 | follows the pieces (exp289); 33 of them in statements the input moved |
| R6. other: a local with another name on a line that differs otherwise, a closing `}` against `});` | 9 | 5 | 23 | 9 | 46 | not classified |
| total | 78 | 834 | 140 | 413 | 1,465 | |

Formatter width plays no part: no `reshaped` line of the four hops is a
line that wrapped differently. The formatter prints a long line whole
(the examples below have lines of several hundred characters).

**R1, the real example.** 2.1.273 → 2.1.274. Bun moved the startup
statements of a block of tool definitions out of the main chunk
(`chunk-nq62bgfy.js`) into `chunk-2mcbhq23.js`. The pipeline prints a
startup statement with its chunk's startup function, so the statements
went from `src/file-system-exit-github.js` to
`src/remote-file-access.js`, while the variables they assign stayed
declared where they were:

```
2.1.273  src/file-system-exit-github.js:277420    eventDispatcher = new EventDispatcher();
2.1.274  src/remote-file-access.js:22036          fileSystemExitGithub.eventDispatcher = new fileSystemExitGithub.EventDispatcher();

2.1.273  src/file-system-exit-github.js:276469        return emptySchemaFactory();
2.1.274  src/remote-file-access.js:22214              return (0, fileSystemExitGithub.emptySchemaFactory)();
```

The lines of the same statements that read nothing of the old file have
the same text on both sides and were already `input-regrouped`. Whether a
startup statement should follow its chunk's startup function or stay with
its declaration is exp294's question, not this experiment's: either way
the input moved the statement and the label says so.

**R2, the real example.** 2.1.273 → 2.1.274,
`src/artifact-member-executor.js`:

```
2.1.273 :16892    artifactRoomManager?.leaveArtifactRoom(slug);
2.1.274 :17545    fileSystemExitGithub.optionalToolSet?.leaveArtifactRoom(slug);
```

The input has `var z=null,Wt=null,Tr=null,…` in this chunk in both
versions, and the line reads its second variable (`Wt`, then `Kt`). The
pipeline prints one statement per variable and all of them are `var x =
null;`: one statement hash for all (`91b13ed565a22089`), one input byte
for all (the layout record places every one at the `var`). At 2.1.273 the
variable was `artifactRoomManager` in this file. At 2.1.274 it has the
name and the file of another `var x = null;`, `optionalToolSet` in
`src/file-system-exit-github.js`, and the name `artifactRoomManager` is
on a variable of the main chunk. The same happened to a chunk's `var x =
require("fs/promises")` on 2.1.276 → 2.1.277 (`fsPromises` in
`src/artifact-member-executor.js` became
`templateConsentManager.fsPromisesModule323`, 52 lines; the tool counts
them under R3 because the name is a library import's). Not fixed here:
it is the matcher's and the split's pairing of statements that have one
text, and `input-duplicate` (917 lines on the walk) is the same subject.

**R3** is three things. On 2.1.276 → 2.1.277: 52 lines are the
`fs/promises` case above; 36 lines read `DetailedMessageSchema`, whose
`var DetailedMessageSchema, …;` declaration the pipeline moved from
`src/file-system-exit-github.js` to `src/remote-file-access.js`, where
its startup statement and its readers already were (the pipeline's doing,
and the better place); 12 lines read `isVerificationRequiredError`, a
function the input edited and moved from `chunk-7fkwsct8.js` to
`chunk-afz31dc9.js` (upstream's doing). They were not split further.

### `linker-moved`

| cause | 272→273 | 273→274 | 274→275 | 276→277 | four hops | whose doing |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| L1. an export table in another file: its namespace has another module's name, its init kept its own | 0 | 0 | 2 | 468 | 470 | pipeline. Fixed |
| L2. an export table in another file: its namespace and its init both have another module's names | 188 | 174 | 345 | 140 | 847 | pipeline. Fixed |
| L3. the same text still in the same file: closing lines of a startup function's pieces, a `var` list | 12 | 56 | 60 | 30 | 158 | follows the pieces (exp289) and the input's order |
| L4. other (a table whose init is in another file on both sides, a chunk with no namespace) | 0 | 9 | 0 | 5 | 14 | not classified |
| total | 200 | 239 | 407 | 643 | 1,489 | |

No `linker-moved` line of these hops is an entry that changed place
inside its table, and none is there because the input's chunk order
changed: 1,317 are whole tables in another file, and the 158 lines of L3
are no table entries.

**The real example.** 2.1.276 → 2.1.277. Three chunks that only
re-export another chunk's bindings, each `var ns = {}; __export(ns, {…});
var init = __esm(() => { initOther(); })`:

| the table starts with | 2.1.276: namespace, init, file | 2.1.277: namespace, init, file of the table |
| --- | --- | --- |
| `ANGLE_BRACKET_RUN_RE` (119 keys, one new) | `artifactUtilities`, `initArtifactUtilities`, `artifact-utilities.js` | `pathSafety`, `initArtifactUtilities`, `path-safety.js` |
| `DANGEROUS_DIRECTORIES` (56 keys) | `pathSafety`, `initPathSafety`, `path-safety.js` | `errorExports`, `initPathSafety`, `error-classifier.js` |
| `BOOT_ORG_MISMATCH_CODE` (59 keys, unchanged) | `errorExports`, `initErrorClassifier`, `error-classifier.js` | `artifactUtilities`, `initErrorClassifier`, `artifact-utilities.js` |

Every `var ns = {}` is one statement hash (`7aed1725c3526c31`) and so is
every init that starts one module (`2374bc3b3ce34f33`). The transfer
names a namespace from the functions that read it, and those are all
`() => (init(), ns)`. The init rule holds the wrappers to their modules;
nothing held the namespaces. The split files a statement where the
previous tree declared its name, so each table went to another module's
file, and 468 lines of unchanged tables are in the diff twice.

### The follower labels

`export-follows-noise` and `require-follows-noise` are labelled from the
noise lines that use them. On the four hops they are 438 and 115 lines.
With R1 relabelled, 338 and 14 of them follow lines the input moved
(`export-for-input-move`, `require-for-input-move`); the 100 and 101
left follow `renamed`, `moved-file` and the classes above and were not
split further. `linker-renamed`
(394 on the four hops) is an export table's entry whose value was
renamed, and the last entry of a table that gained an entry (a comma);
`export-moved` is fix 3; `imports-reordered` (124) was not looked at.

### How the lines were classified

A copy of main's labeller that also prints, per changed line, its input
file and byte, its unit, the line it pairs with in the other tree and
whether the input regrouped the unit (scratch, not committed). R1 is the
set of lines the new labeller relabels. L1/L2 compare, per chunk and its
partner chunk, the names of the `namespace` and `init` statements in the
two layout records. R2 and R3 rest on a text rule: the names that differ
between the two lines, looked up in both trees' layout records; a
reference to a name both trees declare in different statements counts as
a swap.

## Rules

### The labeller (`difflabel::label`, card version 7)

A line of an unchanged unit is `input-regrouped` when

1. the input has the unit's statement in another module (the rule
   `input-regrouped` already had), and
2. the unit's line in the other tree is in another file, and
3. the two lines are the same text once every read through an import
   name of the line's own file is written as the plain name: `file.name`
   and `(0, file.name)(…)` both as `name`. The import names are the
   file's own `const x = require(…)` lines.

The same line of a statement the pipeline moved (the input kept its
module) stays `reshaped`. A line with another name in it, or a member of
something that is no import name of the file, stays what it was. A unit
the two trees print on different numbers of lines is compared against
the other tree's lines of the unit as a set.

Its export and require lines follow as they do for every label: an
export line read only by such lines is `export-for-input-move`.

### The export table (`naming::module_names::init_identity::export_tables`)

The keys of `__export(ns, { name: () => binding, … })` are the names the
source exported. No minifier writes them anew.

1. A table of this bundle and a table of the previous text are the same
   table when each is the other's strictly best match by shared keys, at
   the floor the module rule already has (multiset Jaccard 0.5,
   `twins::init_pair::SAME_MODULE_FLOOR`; the pairing is
   `pair_modules_by_content` over the sorted keys). Two tables with the
   same keys pair with nothing.
2. The namespace takes the previous namespace's name.
3. When the statement after the table is the module's init, in both
   texts, the wrapper takes the name of the previous wrapper there, if
   one previous app module has that init name. The content pairing
   (`carry_init_names`) then leaves that wrapper alone, and the callers'
   carry does not hand its name to another module.
4. A name another binding holds is refused, unless this step renames
   that binding too (three modules that traded names are put back
   together).

Point 3 reads the text, not the recorded module. A module is recorded as
every statement up to its init, so statements of no module that stand
before a re-export module are counted to it. On 2.1.276 → 2.1.277 eleven
`remoteControl…` constants stood before the `policyLimitsModule` table
where they had stood before the `authUtilities` table, and by half its
statements that module was the previous `initAuthUtilities` module. A
first version of the rule (a module that declares nothing but its
namespace) left that wrapper to the content pairing and to the model;
the test `a_wrapper_follows_its_table_past_statements_recorded_with_another_module`
is that case.

The step runs before the other init carries, in the module step's plan.
It decides names only. The previous tables are read from the previous
bundle text, because the ledger records no keys.

### The export line (`finish::export_names`)

A file with an export key that followed a renamed binding has its
accessor lines put back in the emit's order, by key, each in a place an
accessor line had.

## The reconcile's gate

The first stub run of the export-table rule had 452 more `moved-in-file`
lines than main's. The bundle's name reconcile had restored nothing: 984
names were restored per file, after the split, against main's 660, and
17 statements were placed while they still had the minifier's name.

The reconcile stops when fewer than half the previous text's lines "are
unchanged", counted as the previous lines the plain `diff` charges. Bun
reorders chunks between releases, and `diff` charges every line of a
moved block. For the two final bundle texts of this hop, which differ in
a few hundred lines, it charges 286,302 and 317,080 of 1,407,035
previous lines; 8,802 and 8,894 of them are lines whose text is not in
the new text. The count that decides the gate moves by tens of
thousands of lines with a rename elsewhere, and the run printed nothing.

The gate now counts a line the diff charges on both sides with the same
text as kept (`naming::reconcile::hunks::changed_prior_lines`), and a
bundle reconcile the gate stops prints a WARNING. With it the reconcile
ran again (680 names restored per file).

It did not bring the 452 lines back: see the next section.

## Measured

**Binaries.** main is dc1cddaf3
(`/work/build-bin/dc1cddaf36b6/target/release/humanify-ag`), the branch
is e97c2a25c (`/work/build-bin/e97c2a25cdff/target/release/humanify-ag`,
sha256 `a9617f30…0860b`), both from `cargo dev build-bin`. Each run is
`cargo dev run stub <bin> <input> <out> <previous tree's humanified.js>
--library-index <the full index>`; the previous trees are the stored
walk's. Both sides are labelled by the branch's labeller. main → branch.

| hop | all changed lines | real | kept | input-moved | noise | wiring | unknown |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.273 → 2.1.274 | 48,818 → 48,580 | 31,480 → 31,396 | 3,393 → 3,471 | 11,451 → 11,451 | 2,021 → 1,790 | 212 → 211 | 261 → 261 |
| 2.1.276 → 2.1.277 | 44,000 → 44,426 | 37,989 → 38,336 | 3,193 → 3,404 | 873 → 873 | 1,648 → 1,516 | 134 → 134 | 163 → 163 |
| 2.1.277 → 2.1.278 | 2,290 → 2,296 | 2,213 → 2,213 | 24 → 24 | 0 → 0 | 43 → 49 | 8 → 8 | 2 → 2 |

| label | 2.1.273 → 2.1.274 | 2.1.276 → 2.1.277 | 2.1.277 → 2.1.278 |
| --- | --- | --- | --- |
| `linker-moved` | 266 → 68 | 579 → 41 | 0 → 0 |
| `linker-renamed` | 158 → 118 | 111 → 83 | 0 → 0 |
| `reshaped` | 86 → 90 | 111 → 139 | 0 → 0 |
| `export-moved` | 12 → 6 | 22 → 0 | 10 → 16 |
| `export-follows-noise` | 41 → 42 | 52 → 52 | 0 → 0 |
| `require-follows-noise` | 43 → 25 | 27 → 13 | 0 → 0 |
| `imports-reordered` | 28 → 34 | 20 → 28 | 0 → 0 |
| `renamed` | 148 → 160 | 299 → 277 | 28 → 28 |
| `renamed-by-change` | 71 → 75 | 270 → 274 | 5 → 5 |
| `moved-in-file` | 1,155 → 1,155 | 156 → 608 | 0 → 0 |
| `moved-file` | 13 → 17 | 1 → 1 | 0 → 0 |
| `input-regrouped` | 8,995 → 8,995 | 650 → 650 | 0 → 0 |
| `input-reordered` | 2,228 → 2,228 | 137 → 137 | 0 → 0 |
| `linker-changed` | 197 → 197 | 108 → 108 | 7 → 7 |
| `input-duplicate` | 130 → 130 | 112 → 112 | 2 → 2 |
| `linker-unpaired` | 131 → 131 | 51 → 51 | 0 → 0 |

| hop | binary | paired statements | moved to another file | names restored per file after the split | layout check |
| --- | --- | ---: | ---: | ---: | --- |
| 2.1.273 → 2.1.274 | main | 66,487 | 0 | 641 | every rule holds |
| 2.1.273 → 2.1.274 | branch | 66,495 | 0 | 662 | every rule holds |
| 2.1.276 → 2.1.277 | main | 68,575 | 0 | 660 | every rule holds |
| 2.1.276 → 2.1.277 | branch | 68,541 | 0 | 680 | every rule holds |
| 2.1.277 → 2.1.278 | main | 70,192 | 0 | 92 | every rule holds |
| 2.1.277 → 2.1.278 | branch | 70,192 | 0 | 92 | every rule holds |

"Moved to another file" is `.humanify/placement-stats.json`
`priorPlacement.moved`. `cargo dev boot-gate` on the branch's trees of
2.1.274, 2.1.277, 2.1.278 and the second-hop 2.1.278: `BOOT GATE: OK
(--version true, -p true)`, four of four.

**The export-table rule** names about 300 namespaces and inits per hop
(328, 337, 301), 3, 1 and 0 refused. Most are wrappers the older carries
named too: on 2.1.276 → 2.1.277 the callers' carry fell from 279 to 41
names and the carry by statement names from 104 to 25. What changed in
the trees is `linker-moved`: 266 → 68 and 579 → 41. On 2.1.276 → 2.1.277
the three modules of the example have their own names again, and
`policyLimitsModule`, `authUtilities` and `commandUtilities`, which
main's run printed under each other's inits, each stand with the init
the previous tree had. The 41 lines left are 13 closing lines in
`src/file-system-exit-github.js` (L3) and one or two lines in each of 14
small files.

**The second hop.** Each binary ran 2.1.278 on the 2.1.277 tree it had
written itself:

| | main on main's tree | branch on the branch's tree |
| --- | ---: | ---: |
| all changed lines | 2,280 | 2,256 |
| real | 2,205 | 2,205 |
| noise | 41 | 17 |
| `export-moved` | 24 | 0 |
| `renamed` + `renamed-by-change` | 17 | 17 |
| paired statements moved to another file | 0 | 0 |
| layout check, boot | holds, not booted | holds, boots |

**The 452 `moved-in-file` lines of 2.1.276 → 2.1.277.** One statement,
`var copyFromModule = { … }` in `src/artifact-member-executor.js`, 416
lines, edited upstream. In both runs the stub's name for it clashed with
another stub name and it left the naming waves as `wc$9`. In main's run
the bundle reconcile gave it its previous name before the split
(`reconcile-asymmetric`), and the split kept its place. In the branch's
run the reconcile's diff paired the lines around it otherwise (it
abstained there: `consumer-single-hunk-occ1`), the split placed `wc$9`
beside its neighbours, 4,083 lines lower, and the per-file reconcile
named it afterwards. The diff then charges the statement on both sides:
452 lines as `moved-in-file`, 281 as changed and 61 as kept, which is
the whole rise of "all changed lines" on that hop (−538 `linker-moved`
on the other side). Twelve statements in all were placed beside their
neighbours in the branch's run and kept in main's; only this one was
traced. A real model is shown the previous name with the function
("Reuse these names from the prior version") and the stub ignores it, so
this case is the stub's; that a statement the bundle reconcile misses is
placed under the minifier's name is not (see "What is left").

**The 6 `export-moved` lines of the calm hop.** The walk's 2.1.277 tree
has export lines out of order in five files, left there by its own
per-file reconcile. Main's stub run puts three of
`src/proc-stats.js` back at the same unsorted places, because the stub
gives the bindings the same first name every run and the emit sorts by
it. The branch sorts them, once. With a real model the first name is a
new draw each run.

### The real-model walk

Eight hops, 2.1.270 to 2.1.278, real model, each binary on its own
trees, both sides labelled by this branch's labeller, lines outside
`.humanify`. Main here is the tree before the cross-file startup rule.

| | main | this branch |
| --- | ---: | ---: |
| all changed lines | 226,533 | 225,199 |
| real | 189,498 | 189,427 |
| kept | 12,559 | 12,827 |
| input-moved | 17,611 | 17,520 |
| noise | 4,618 | 3,176 |
| unknown | 1,338 | 1,348 |
| of noise: `linker-moved` | 1,515 | 269 |
| of noise: `linker-renamed` | 475 | 344 |
| of noise: `renamed` | 851 | 919 |
| of noise: `reshaped` | 400 | 430 |

The two calm hops read 16 → 0 and 27 → 17 noise lines. All nine trees
boot. The stub's 416-line statement on 2.1.276 → 2.1.277 did not occur:
`moved-in-file` there is 156 and 153. `renamed` rose on the first hop
(85 → 197), which was not traced.

## Tests

- `naming/module_names/module_names_test.rs`:
  `a_module_keeps_its_namespace_and_init_names_by_its_export_table` (two
  table modules that start the same module change places and each gains
  a key; red before: one wrapper was asked of the model),
  `a_wrapper_follows_its_table_past_statements_recorded_with_another_module`
  (red under the first version of point 3),
  `two_modules_with_one_export_table_keep_what_the_other_rules_gave`.
- `naming/module_names/init_identity/export_tables/export_tables_test.rs`:
  what a table is, and the name the next statement declares.
- `finish/export_names/export_names_test.rs`:
  `a_moved_key_stands_where_the_emit_sorts_it` (red before).
- `naming/reconcile/reconcile_test.rs`:
  `text_the_diff_moved_is_not_dissimilar_text` (red before);
  `naming/driver/driver_test.rs`:
  `a_reconcile_the_corpus_gate_stopped_says_so`.
- `difflabel/label_test.rs`:
  `a_regrouped_statement_that_reads_its_old_file_through_an_import_name_is_input_regrouped`
  (red before), `a_statement_the_pipeline_moved_stays_reshaped_where_it_reads_through_an_import_name`,
  `a_regrouped_line_with_another_name_or_other_code_stays_what_it_was`,
  `a_read_through_an_import_name_is_written_as_the_plain_name`.

**No e2e fixture was extended, and why.** The e2e stub names every
identifier from its input name, and a fixture is run on two versions
whose second run reads the first's names back unchanged, so no namespace
is misnamed and no export key follows a rename there. The module tests
above run the whole naming stage on two versions of a bundle; the real
hops were run with the stub ("Measured").

## Failure cases, and what this does not show

- **The table rule pairs nothing** for two tables with the same keys (the
  older rules decide, as before), for a table that kept fewer than half
  its keys, and for a table of one key that many tables have (`default`).
  A module whose table is not followed by its init gets its namespace
  named and keeps the older rules for its wrapper.
- **A name another binding holds is refused** when that binding is not
  one this step renames (1 refusal on the stub run of 2.1.276 → 2.1.277;
  the wrapper keeps what the older rules give it).
- **The labeller rule does not cover** a line that is requalified and
  renamed at once, or a line that stayed in its file while the
  declaration it reads changed file (R2, R3): those stay `reshaped`.
- **The stub hop 2.1.276 → 2.1.277 has 452 more `moved-in-file` lines
  with the branch** (see "Measured"). It is one statement, and it is the
  stub's doing together with the diff the bundle reconcile reads; it is
  still a line count that rose, and no real-model run says how often a
  real run meets the same thing.
- **No real-model run.** The stub names every new identifier from its
  input name. How many namespaces and inits a real run misnames, and
  what the reconcile's gate did on real hops, is read from the stored
  walk's trees (the attribution) but not re-run.
- **The reconcile's gate now lets the bundle pass run on hops where a
  reorder used to stop it.** The pass pairs lines inside a diff hunk and
  has its own guards; it ran on such texts before whenever the diff
  happened to charge less than half. Its effect on a real-model hop with
  a large reorder was not measured.
- **The newer real-model walk was not used.** `/work/mini-286/all`
  (main with the later naming fixes) finished while this was measured;
  its totals for these labels are close to the stored walk's (`reshaped`
  1,580, `linker-moved` 1,515), and it was neither attributed nor used
  as previous trees.
- **Four hops were attributed**, not eight; the other four have 148 of
  the walk's 1,613 `reshaped` lines and 59 of its 1,548 `linker-moved`.
- **No bands.** A difference of a few lines between two stub runs of two
  binaries is not a finding; the stub's file names for new modules come
  out in another order when the model is asked about fewer modules.

## What is left

By size on the stored walk, after the labeller fix (eight hops):

| label | lines | what it is | whose |
| --- | ---: | --- | --- |
| `linker-moved` | 1,548 | re-export modules trading names (about 1,320 on four hops) | fixed here, stub-measured |
| `input-duplicate` (unknown) | 917 | statements with one text; R2 is the same subject | the matcher and the split: which of several same-text statements is which. Not attempted |
| `linker-renamed` | 458 | a table entry whose value was renamed; the comma a new last entry adds | follows `renamed`; the comma follows a real edit and could be labelled so |
| `reshaped` | 405 | R2 to R6 | see the table |
| `linker-unpaired` (unknown) | 409 | linker text of a chunk with no partner | not looked at |
| `imports-reordered` | 146 | not looked at | |
| `export-moved` | 74 | fix 3 | fixed here, stub-measured |

Not done, and why:

- **R2 / `input-duplicate`.** Several statements of one text (`var x =
  null;`, `var x = require("fs/promises")` in two chunks) are told apart
  by nothing the split reads. The export-table rule is this idea for one
  shape; the general one needs the statement's place in its `var` list
  and the chunk it is in, in the matcher and in `place::assign`, which
  exp294 is changing now.
- **A statement the bundle reconcile leaves unnamed is placed under the
  minifier's name** (`place::assign`, `beside-neighbours`), and the
  per-file reconcile names it after it was placed. That is the 452-line
  case of the stub hop. The fix belongs to the placement: place by the
  name the per-file reconcile will give, or place after it.
- **Formatter decisions.** None was found behind these labels.

## Gate

`cargo dev check` ran green, all 14 stages (`census:clones` and
`census:comments` REVIEW, advisory), on the tree that holds the four code
commits, before the first of them. One comment line the comment census
listed was then reworded, and `cargo dev check --only
rust:fmt,rust:clippy,census:comments` was green before the commits. The
gate ran again, all 14 stages, on the tree with this write-up before its
commit.
