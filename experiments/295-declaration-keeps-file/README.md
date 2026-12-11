# exp295 — a declaration keeps its file when one of its bindings takes a new name, and so do the start-up statements that set its names

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
commit). Measured with the stub model on the real previous trees of the
stored real-model walk `/work/mini-286/cross` (the walk of exp294's
binary): three first hops and one second hop on the branch's own tree.
Every tree the branch's binary wrote passes the layout check and answers
`--version` and one prompt. No real-model run was made. Not merged.
Branch `exp295-declaration-keeps-file`, cut from main at 69ddf1afe.

## Totals

Lines are lines outside `.humanify`. There are no bands for these
labels. Every before/after below is the same input, the same previous
tree and the same stub, so no model draw is in it.

Main's binary (69ddf1afe,
`/work/build-bin/69ddf1afe305/target/release/humanify-ag`) → the
branch's (95abb479d,
`/work/build-bin/95abb479d01f/target/release/humanify-ag`). Each run is
`cargo dev run stub <bin> <input> <out> <previous tree's humanified.js>
--library-index <the full index>`, labelled by `cargo dev diff label`.

| hop | all changed lines | real | kept | input-moved | noise | `moved-file` | `moved-in-file` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.276 → 2.1.277 | 48,936 → 44,593 | 39,148 → 38,372 | 3,579 → 3,484 | 293 → 293 | 5,631 → 2,159 | 3,193 → 1 | 612 → 612 |
| 2.1.274 → 2.1.275 | 50,809 → 50,012 | 41,684 → 41,309 | 4,107 → 4,055 | 1,794 → 1,794 | 2,752 → 2,383 | 307 → 19 | 1,203 → 1,203 |
| 2.1.277 → 2.1.278 (calm) | 2,288 → 2,288 | 2,213 → 2,213 | 24 → 24 | 0 → 0 | 41 → 41 | 0 → 0 | 0 → 0 |
| second hop: 2.1.278 after each binary's own 2.1.277 tree | 2,284 → 2,286 | 2,205 → 2,205 | 24 → 24 | 0 → 0 | 45 → 47 | 0 → 0 | 0 → 0 |

- `moved-file` is gone on both hops but for what was never this
  experiment's: one function line on 2.1.276 → 2.1.277, and on
  2.1.274 → 2.1.275 one function whose name did not carry (9 lines a
  side) and one arrow (1 line).
- Real falls too (776 and 375 lines). A start-up statement that upstream
  edited and that moved file was in main's diff whole, on both sides; it
  is now only its edited lines.
- Other labels that fall on 2.1.276 → 2.1.277: `reshaped` 336 → 136 (names
  that were written through a require in the other file), export lines
  that follow noise 105 → 60, `linker-changed` 156 → 123, `kept-moved`
  862 → 779. Nothing rises but `export-moved`, 26 → 28.
- On the calm hop the two trees are the same, byte for byte, `.humanify`
  included (`diff -rq`: 0 files).
- The second hop is 2 lines longer on the branch (one export line of
  `src/remote-file-access.js` that stands at another place among the
  export lines, a side each). No statement moves and nothing goes back.
- The trees hold fewer pieces of start-up functions: 263 → 254 on
  2.1.277, 239 → 235 on 2.1.275. Statements kept in another file than
  their start-up function: 160 → 191 and 149 → 164. 0 statements and 0
  files held by the load order in every run.
- Layout check: every rule holds on all four branch trees. Boot
  (`cargo dev boot-gate`): OK on all four.

The stub's numbers on main are above the real walk's (3,193 against 665
on 2.1.276 → 2.1.277) for a reason that is part of the cause; see below.

### The real-model walk

Eight hops, 2.1.270 to 2.1.278, real model, each binary on its own
trees, one labeller, lines outside `.humanify`. Main here holds the
cross-file startup rule and the export-table pairing.

| | main | this branch |
| --- | ---: | ---: |
| all changed lines | 213,572 | 213,635 |
| real | 188,125 | 189,022 |
| kept | 12,632 | 12,764 |
| input-moved | 6,795 | 6,655 |
| noise | 3,810 | 2,998 |
| unknown | 1,338 | 1,327 |
| of noise: `moved-file` | 882 | 153 |
| of noise: `moved-in-file` | 448 | 529 |

`moved-file` reads 649 → 1 on 2.1.276 → 2.1.277 (the hop is 1,214 lines
shorter) and 127 → 45 on 2.1.274 → 2.1.275. The two calm hops read 2 → 4
and 17 → 17 noise lines. All nine trees boot.

The total did not fall: 2.1.273 → 2.1.274 and 2.1.274 → 2.1.275 are
about 630 and 660 lines longer, nearly all of it labelled real. Four
other walks of those two hops spread over about 1,000 lines each with
no change to this code, so that difference is inside what two runs of
one binary give. It was not traced further.

## What was wrong

The brief said: upstream edits a declaration `var a, b, c;`, it is new to
placement, and its start-up statements follow it. The stored trees say
something a little different. Upstream did not touch the declaration.

Bun writes a module's consecutive constants as one statement,
`var A = …, B = …, tool = …;`. The chunk linker splits it into a bare
declaration `var A, B, tool;` and three start-up statements. On
2.1.276 → 2.1.277 upstream added one line (`backgrounding: "never"`) to
many tool definitions. A tool binding whose statement changed, and that
no matched function reads, gets no name from the previous tree, so the
model names it again:

```
2.1.276  src/file-operations.js:188265    var DynamicLoopInputSchema, DynamicLoopOutputSchema, DynamicLoopCommandDefinition;
2.1.277  src/remote-file-access.js:980    var DynamicLoopInputSchema, DynamicLoopOutputSchema, scheduleWakeupTool;
```

Two things then went wrong, one after the other.

1. **Placement paired a declaration by its names only when every name
   carried** (`place::assign::fossil`, `CarriedEvidence::by_name`). Every
   bare declaration of one length has one shape, so the hash says
   nothing. With one new name the declaration had no previous file and
   went to its module's file, which is the file of the chunk's start-up
   function. A declaration that gained or lost a name was not paired
   either, for a second reason: the rule refused a name whose previous
   statement's shape is still in the bundle as another statement, and a
   declaration of the old length always is.
2. **exp294 keeps a start-up statement in the file that declares its
   name.** The declaration had moved, so all three statements went with
   it, the two unchanged ones and the edited tool statement (150 lines,
   one of them changed).

The real model often gives a tool the name it had, so on the real walk
only some declarations lost a name. The stub never does, so on the stub
every edited tool did: 30 statements a side on 2.1.276 → 2.1.277 against
6 on the real walk.

### The split of the real walk's `moved-file` lines

The stored cards of `/work/mini-286/cross`, each `moved-file` line looked
up in its tree's layout record.

| hop | `moved-file` | start-up statements that followed a declaration with one new name | other |
| --- | ---: | ---: | ---: |
| 2.1.276 → 2.1.277 | 665 | 664 (6 statements a side, 2 declarations of three names) | 1 |
| 2.1.274 → 2.1.275 | 243 | 174 (3 statements a side, one declaration of three names and one of two) | 69 |

Of the 664 lines, 608 are the two edited tool statements themselves (123
and 181 lines a side) and 56 are the four unchanged statements beside
them. So keeping the declaration alone would have recovered 56 lines;
the tool statement sets a name the previous file never set, and exp294's
rule had nothing to keep it by. That is why there are two rules below.

The other 69 lines of 2.1.274 → 2.1.275 are functions: one that took a
new name and was filed in another file (27 lines and 23), one more of
the same kind (9 and 9), and one arrow line. The walk before exp294
(`/work/mini-286/all`) has the same kind on that hop (72 lines). They
are another case (see "Known failure cases").

## The rules

1. **A bare declaration is paired by the names it carries**
   (`CarriedEvidence::by_name`). Each of its names is one of three
   things. A name the previous tree never declared says nothing. A name
   the previous tree declared in one statement of one file names that
   file. Anything else (a name two statements of the previous tree
   declared, a name in two files, a name this bundle declares twice)
   means no pair, as before. The declaration goes to the file when all
   the names that name a file name the same one. A declaration whose
   names come from two files stays with its module, as before, and one
   with no carried name is new code, as before. The refusal of a name
   whose previous statement is still here stays for a previous statement
   that was code; a previous bare declaration is not such a statement.
2. **A start-up statement that sets a new name of the file goes with the
   kept statement beside it** (`emit::cjs::startup`,
   `Plan::sets_new_name_of`, read by `host_neighbours`). The statement
   is `name = …`, the file of the kept statement beside it declares
   `name`, and no start-up statement of the previous tree sets `name`,
   in any file, under the name alone or through a require. Then the
   previous tree has its text nowhere under this name, and the file that
   declares the name is where its siblings stood. A name some previous
   statement set is left to exp294's rule: its text was somewhere.

Both are checks of names and files. Neither has a threshold.

With the declaration back in its file the post-split reconcile sees the
file against the previous one and gives the binding its previous name
back: the branch's 2.1.277 tree has
`var DynamicLoopInputSchema, DynamicLoopOutputSchema, DynamicLoopCommandDefinition;`
in `src/file-operations.js`, where main's stub tree has
`var DynamicLoopInputSchema, DynamicLoopOutputSchema, Qm$3;` in
`src/remote-file-access.js`.

## Tests

Written first and seen to fail, except where said.

- `place/assign/fossil/fossil_test.rs`: a declaration with one name
  changed, one that gains a name, one that loses a name and one with one
  carried name of two each stay in the previous file; the kept
  declaration holds on the next hop. Each bundle also holds declarations
  of two and three names in another file, as a real bundle does (without
  them the shape is unique and the hash pairs the statement). Two tests
  of what the rule leaves alone passed when written: names from two
  files, and a declaration that wears the name of a function this bundle
  still holds under another name.
- `emit/cjs/cjs_test.rs` (with Node): a moved statement that sets a new
  name of the file stays beside the kept statement, and the tree prints
  what the plain tree prints. One test of what the rule leaves alone
  passed when written: such a statement not beside a kept one, and one
  whose name a previous statement set through a require.
- No e2e fixture. Five variants of the `rehome` app were built with Bun
  1.3.14 and run (a third constant in dial's declaration, its statement
  edited, its reader edited or removed, the label statement edited): in
  each the name carried from the previous tree, so the declaration was
  paired on main too and the fixture showed nothing. The case needs a
  binding that the transfer does not carry, and a small app did not
  produce one.

## Known failure cases

- **A function or arrow that takes a new name can still change file.**
  A statement with no carried name and a changed body is new code to
  placement and is filed beside its neighbours. 19 lines on
  2.1.274 → 2.1.275 with the stub, 69 on the real walk. Not changed here.
- **A declaration of one name whose binding takes a new name** carries
  nothing and is still new code.
- **The cause before the cause is the name.** A binding whose statement
  upstream edited, and that no matched function reads, gets no name
  from the previous tree. This experiment makes the file not depend on
  that. It does not make the name carry; where the reconcile does not
  restore it, the declaration line and the lines that read the name are
  still renamed.
- **A declaration whose carried names came from two files** stays with
  its module. On the stored walk that is a declaration of 300 names with
  295 from one file and one from another; it stayed in the right file by
  its module.
- **A statement that sets a new name is kept only beside a kept
  statement.** One that stands alone goes with its start-up function.
- The cases of exp294 (a run under five lines, a statement that sets a
  property, a start-up function that is never cut) are as they were.

## What this does not show

- No real-model run. The real walk's 665 and 243 lines are expected to
  fall to about 1 and 69; that was not measured.
- There are no bands for these labels.
- One second hop, on a calm version. A second hop with a declaration
  that changes again was not run.
- No cold run and no `cargo dev eval neutrality`. Without a previous
  tree neither rule can fire (both read the previous tree), and on the
  calm hop the branch's tree is main's byte for byte.
- No e2e fixture holds the case (see "Tests").
