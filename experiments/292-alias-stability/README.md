# exp292 — a file keeps its import alias when a new binding takes the alias's name

STATUS: BUILT, GATED (`cargo dev check`, all 14 stages, before each
commit). Measured by a count over three stored walks, by a replay of the
fixed pass on the three real files that showed the fault, and by stub
runs of two real hops. No real-model run was made. Not merged. Branch
`exp292-alias-stability`, cut from main at b5cc57ba0; main (exp291,
bf977f69e) was merged in at 07c215d28.

## Totals

- **The rule was already in the pipeline and one fault kept it from
  working.** A file's alias for a module is the previous tree's alias, and
  a new binding that took that name is renamed out of the way
  (`finish::alias_restore`). In a file that holds a startup function in
  pieces the pass looked for that binding in the wrong statement of the
  bundle, the bundle refused the rename, and the alias stayed changed.
  The fix is the locator; no rule changed.
- **How often an alias changed for a (file, module) pair that both trees
  have:**

  | walk | hops | pairs compared | changed | lines that carry it | all in a file with pieces |
  | --- | ---: | ---: | ---: | ---: | --- |
  | `/work/mini-286/order2` (binary 7f442aebe) | 8 | 180,827 | 3 | 793 | yes, 3 of 3 |
  | `/work/mini-286/names` (binary 9365e8019) | 8 | 180,699 | 0 | 0 | |
  | `/work/walk-2396c85be/up`, every hop | 197 | 8,745,393 | 7 app aliases, 523 vendor hash names | 24 and 1,057 | no |

  The three in `order2` are this fault. The other two walks were written
  by binaries from before files held pieces. Their causes are in
  "Frequency, by cause".
- **Before and after, stub runs on real previous trees.** The stub's
  names never clash with a real alias, so on the walk's own trees both
  binaries write the same bytes. On a copy of the previous tree in which
  one alias has the name the stub gives the new binding (see "Measured"),
  main loses the alias and the branch keeps it:

  | hop, previous tree | binary | aliases changed | lines that carry them | `renamed` | `require-renamed` | all noise | all changed lines |
  | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
  | 2.1.274 → 2.1.275, walk tree | main | 0 | 0 | 129 | 0 | 2,395 | 50,754 |
  | | branch | 0 | 0 | 129 | 0 | 2,395 | 50,754 |
  | 2.1.274 → 2.1.275, alias made to clash | main | 1 | 788 | 1,335 | 2 | 3,627 | 52,262 |
  | | branch | 0 | 0 | 129 | 0 | 2,395 | 50,754 |
  | 2.1.276 → 2.1.277, walk tree | main | 0 | 0 | 299 | 0 | 2,011 | 44,000 |
  | | branch | 0 | 0 | 299 | 0 | 2,011 | 44,000 |
  | 2.1.276 → 2.1.277, alias made to clash | main | 1 | 2 | 301 | 2 | 2,015 | 44,004 |
  | | branch | 0 | 0 | 299 | 0 | 2,011 | 44,000 |

  Every one of the eight trees passes `cargo dev layout check <tree>
  <previous tree>` (0 statements with other names in the file than in the
  bundle or the record). The branch's two trees on the clashing copies
  boot and answer a prompt (`cargo dev boot-gate`).

"main" is b5cc57ba0
(`/work/build-bin/b5cc57ba0c51/target/release/humanify-ag`), "branch" is
a25d9c8c6 (`/work/build-bin/a25d9c8c661f/target/release/humanify-ag`).
Both are from before the merge of exp291.

## The real example

Real-model walk `/work/mini-286/order2`, hop 2.1.274 → 2.1.275, file
`src/screen-message-utils.js`:

```
2.1.274   161: const renderState = require("./render-state.js");
2.1.275   176: const srcRenderState = require("./render-state.js");
```

and 787 more lines changed from `renderState.x` to `srcRenderState.x`.
2.1.275 has two new functions, and the model named a local in each of
them `renderState`:

```
7278:  let renderState = (0, srcRenderState.getRenderState)();
```

What happened, step by step:

1. The emit picks each alias (`emit::import_alias`). It asks the
   previous tree's file first, and the answer was `renderState`. A local
   of that name stands where the file reads the module, so the name was
   not free and the emit took the next one, `srcRenderState`. This is as
   designed: the emit may not rename a local.
2. After the per-file reconcile, `finish::alias_restore` puts the
   previous alias back. It renames each local in the way
   (`renderState` → `renderStateVal`) and then the alias. A local's new
   name has to be in the bundle too, so that a binding has one name
   everywhere. The pass says where the local is as (statement of the
   file, which declaration of that name in it), and the bundle carry
   finds the same statement in the bundle.
3. The pass worked out "statement of the file" by counting from the end
   of the file: the file's statements are its last N, N being the number
   the ledger lists. Since exp289 a file can hold a startup function in
   pieces, and each later piece is one more statement the ledger does not
   list. This file has 473 written statements for 472 ledger statements.
   Every position came out one too low. The bundle statement the pass
   pointed at was `var SLICE_LENGTH = 5;`, it declares no `renderState`,
   the carry answered `binding-not-found`, and the pass did the file
   again with nothing making way. The alias stayed `srcRenderState`. The
   run printed `Import aliases: 0 file(s) took a previous alias back` and
   nothing else.

The reconcile already located its renames through the file's written
statements. The alias pass now uses the same rule
(`finish::reconcile::Written::place`), and the driver hands it the
record of the pieces.

## Frequency, by cause

The count (`/work/exp292/count/alias_changes.py`) reads the require
lines of every `src/` and `vendor/` file two consecutive trees both
have, and compares the alias of every module both files require.

| cause | order2 | names | long walk (197 hops) |
| --- | ---: | ---: | ---: |
| a new local has the name, file holds pieces (this fault) | 2 pairs, 791 lines | 0 | 0 |
| a new top-level binding the file does not export has the name, file holds pieces (this fault) | 1 pair, 2 lines | 0 | 0 |
| a new top-level binding the file EXPORTS has the name | 0 | 0 | 7 pairs, 24 lines, 5 hops |
| two modules want the same alias | 0 | 0 | 0 |
| a vendor file's `lib_<hash>` name changed with its content | 0 | 0 | 523 pairs, 1,057 lines, 13 hops |

Beside those, pairs where the required file itself has another path in
the new tree (matched by the members the file reads through the alias,
at least half in common):

| the required file is | order2 | names | long walk |
| --- | ---: | ---: | ---: |
| a vendor file named by content hash (`module-<hash>.js`), alias follows | 1 pair, 2 lines | 1 pair, 2 lines | 520 pairs, 4,426 lines |
| a vendor file under a `lib_<hash>` name, alias follows | 0 | 0 | 1,136 pairs, 2,314 lines |
| a file with a written name, alias follows | 0 | 0 | 218 pairs, 884 lines |
| any of them, alias unchanged | 0 | 0 | 753 pairs, 1,704 lines |

These are not the rule of this experiment: the module did not exist
under that path in the previous tree. They are listed because they are
where import names move today: a vendor file named from its content gets
a new name, and a new alias in every importer, whenever one byte of the
library changes.

## The rule

A file's alias for a module is the alias the previous tree's file has
for it, when that file and that module both existed there. On a clash
the newcomer yields:

- a new local that can see a read of the module, or a new top-level
  binding the file does not export, is renamed in the file, the bundle
  and the ledger. Its new name is the old one with a fixed suffix
  (`Val`, then `Var`, …: `naming::validation::resolve_conflict`, the
  first that no name of the file has).
- a new alias (a module the file did not require before) takes the next
  name of the emit's ladder, as before.

**Why a suffix and not a second question to the model.** The pass runs
after the split, on the final file. A model call there would put a draw
after the last step that settles names against the previous tree, and
its answer could clash again. The suffix is the same on every run, and
the binding keeps it on later hops through the normal carry.

**Scoping.** The alias is a top-level `const`. A local of the same name
in a function that reads the module would shadow it, so the pass renames
exactly the bindings whose scope holds a read of the module, plus a
top-level binding of that name, and every rename goes through the
validated rename, which refuses a capture. The rewritten file must have
the same signature as the one it replaces (`vendor_inherit::file_signature`)
or the file ships as it was. A local of that name in a function that does
not read the module stays: it is legal and nothing changes.

**With no previous tree** the behaviour is unchanged: the model's local
keeps its name and the alias takes the next free one. Preferring the
alias there would mean renaming bindings in the bundle during a cold
run, with a rule for which of the two is used on more lines. It is not
needed for stability (the next hop keeps whatever the cold run chose),
so it was left out.

## What changed in the code

- `finish::reconcile::Written::place` is the one rule for "which ledger
  statement declares this binding of a split file, and which declaration
  of that name is it": the statement its piece belongs to, the name
  counted over the pieces in the order they run. `locate_renames` (the
  reconcile) and `locate_declaration` (the alias pass) both call it.
- `finish::alias_restore::restore_import_aliases` takes the written
  statements of the files that hold pieces, and returns what it did. The
  run's report line is now `Import aliases: N file(s) took a previous
  alias back; M binding(s) made way; K file(s) done again with none
  making way (the bundle refused)`, so a pass that fails again is
  visible in the run's own output.

## Tests

Beside the module, `finish/alias_restore/alias_restore_test.rs`:

- `a_binding_that_made_way_is_located_past_a_startup_function_written_in_pieces`
  — the file-level case; red before the fix (statement 0 for a binding
  in statement 1).
- `a_local_makes_way_in_a_file_that_holds_a_startup_function_in_pieces`
  — a scratch tree with the file, the bundle and the ledger: the alias is
  back, the local has its new name in all three, the counts read 1 file,
  1 binding, 0 refused. Red when the pieces are not handed in.
- the refusal test now also holds the count of refused files.

**No e2e fixture was added, and why.** The e2e stub names every
identifier `<its input name>Renamed`. In the only fixture kind that
writes a startup function in pieces (a code-split Bun app split by
module markers) every file is named by the stub's four-word module
answer, so no alias can equal a name the stub gives a binding, and the
e2e runs two versions, so a file named in the second run has no third to
clash in. The whole pipeline was instead run on real hops with the
previous tree's alias set to the stub's name (next section), which goes
through the same code, the driver's hand-over of the pieces included.

## Measured

**Replay on the three real files.** The pass was run by itself on the
walk's file, the previous tree's file and the walk's bundle, with the
ledger read back from the tree's layout record, once with the old
locator and once with the new one:

| hop | file | binding in the way | old locator | new locator | new-side changed lines of the file against the previous tree |
| --- | --- | --- | --- | --- | --- |
| 2.1.272 → 2.1.273 | `src/file-system-exit-github.js` | local `permissionsAsset` | refused, `binding-not-found` | carried | 3,060 → 3,058 |
| 2.1.274 → 2.1.275 | `src/screen-message-utils.js` | two locals `renderState` | both refused, `binding-not-found` | both carried | 2,465 → 1,711 |
| 2.1.276 → 2.1.277 | `src/tool-state-registry.js` | top-level `usageLimitMessages` | refused, `binding-not-found` | carried | 3,087 → 3,085 |

In each replay the alias is the previous one again.

**Stub runs.** `cargo dev run stub` with the full library index, on the
walk's previous trees. In the stub's 2.1.275 the new local is
`cURenamed`, and in its 2.1.277 the new top-level binding kept the input
name `I6o$1`. For the second pair of runs the previous tree is a
hard-linked copy of the walk's tree with one file rewritten: the alias
of that module, on its require line and at each use, has that name
(the require line and 781 uses in `src/screen-message-utils.js` of
2.1.274, the require line and 1 use in `src/tool-state-registry.js` of
2.1.276). Nothing else differs, so the
run meets the real fault's situation: the previous alias is the name of
a new binding in a file with pieces.

- main, 2.1.275: the alias becomes `renderState` on 788 lines, `renamed`
  1,335 lines against 129, report line `0 file(s) took a previous alias
  back`.
- branch, 2.1.275: the alias stays `cURenamed`, the local is
  `cURenamedVal` in the file and in the bundle, every count equals the
  run on the walk's tree, report line `1 file(s) took a previous alias
  back; 1 binding(s) made way; 0 file(s) done again`.
- main, 2.1.277: the alias changes on 2 lines. Branch: the alias stays,
  the top-level binding is `I6o$1Val` in the file and the bundle.

On the walk's own trees the two binaries' output trees are byte for byte
the same (`diff -rq`, both hops).

## Failure cases

- **The name is taken by a binding the file exports.** The alias stays
  changed. An export's name is what other files read it by, so it does
  not make way. 7 pairs, 24 lines in 197 hops of the long walk.
- **The bundle refuses the binding's new name** (the suffixed name is
  one the bundle's scopes cannot take there). The file is done again
  with nothing making way and the alias stays changed. The pass does not
  try a second suffix. It is now counted in the report line; no stored
  walk shows a case that is not the fault above.
- **The rewritten file is not the same program** by its signature: the
  file ships as it was.
- **The required file has a new path.** The alias follows the path. See
  the second frequency table.

## What this does not show

- No real-model run. That the walk's three files are fixed is shown by
  the replay of the pass and by the stub runs on a copy of the previous
  tree, not by a walk.
- The replay reads the ledger back from the finished tree's layout
  record. The run itself reads the ledger the split wrote. They are
  taken to be the same; the stub runs, which use the run's own ledger,
  agree.
- The stub runs used binaries from before exp291 was merged. After it a
  binding is not left under its input name, so the 2.1.277 case would
  have another name to copy into the previous tree; the 2.1.275 case
  does not depend on it.
- The long walk was written by an older binary (2396c85be). Its counts
  say how often each cause came up, not what today's binary would write.
- The count pairs a required file that changed path by the members read
  through the alias; a file whose importers read few members can be
  missed or paired wrongly.
