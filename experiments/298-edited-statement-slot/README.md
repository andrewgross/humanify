# exp298 — a new statement between two neighbours the previous file has together stands between them

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
commit). Measured with the stub model on the real previous trees of the
stored real-model walk `/work/mini-286/decl` (the walk of main's code):
four first hops and one second hop on the branch's own tree. Every tree
the branch's binary wrote passes the layout check and answers
`--version` and one prompt. A run with no previous tree is byte for byte
main's. No real-model run was made. Not merged. Branch
`exp298-edited-statement-slot`, cut from main at 5c7bbdfe8.

## Totals

Lines are lines outside `.humanify`. There are no bands for these
labels. Every before/after below is the same input, the same previous
tree and the same stub, so no model draw is in it.

Main's binary (`/work/build-bin/447bb8c2efb8/target/release/humanify-ag`,
the same code as main) → the branch's (6f725c0de,
`/work/build-bin/6f725c0de330/target/release/humanify-ag`). Each run is
`cargo dev run stub <bin> <input> <out> <previous tree's humanified.js>
--library-index <the full index>`, labelled by `cargo dev diff label`.

| hop | all changed lines | real | kept | input-moved | noise | `moved-in-file` | `moved-file` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.273 → 2.1.274 | 39,229 → 35,919 | 31,222 → 29,478 | 3,425 → 3,107 | 2,241 → 2,241 | 1,867 → 619 | 1,288 → 43 | 13 → 13 |
| 2.1.274 → 2.1.275 | 49,218 → 46,810 | 41,049 → 39,934 | 3,963 → 3,777 | 1,811 → 1,813 | 1,927 → 821 | 1,194 → 93 | 19 → 19 |
| 2.1.276 → 2.1.277 | 42,557 → 42,339 | 37,835 → 37,709 | 3,267 → 3,275 | 193 → 195 | 978 → 882 | 156 → 68 | 1 → 1 |
| 2.1.277 → 2.1.278 (calm) | 2,276 → 2,276 | 2,225 → 2,225 | 24 → 24 | 0 → 0 | 17 → 17 | 0 → 0 | 0 → 0 |
| second hop: 2.1.275 after each binary's own 2.1.274 tree | 46,778 → 46,782 | 39,893 → 39,807 | 3,732 → 3,835 | 1,811 → 1,811 | 877 → 867 | 98 → 79 | 19 → 19 |

- The whole diff falls, not only the noise: 3,310, 2,408 and 218 lines
  on the three hops. A statement that upstream edited and that stood at
  another place was in main's diff whole, on both sides. Now it stays
  and only its edited lines are in the diff, so `input-changed` falls
  (1,790, 1,125 and 130 lines) and `kept-moved` falls (377, 221, 16).
- No label rises by more than the lines that now pair: `kept-renamed`
  +58, +34, +24 and `input-reindented` +46, +10, +8.
- On the calm hop the cards are equal. The two trees differ in one file
  (`src/file-system-operations.js`, 27 lines a side): statements that
  are new in 2.1.278 stand at another place, and the diff against the
  previous tree has the same number of lines either way.
- The second hop does not go back: `moved-in-file` is 79 on the
  branch's own tree. The hop is 4 lines longer on the branch;
  `displaced` (a kept label) reads 40 → 127, 38 lines a side in a
  start-up function of `src/executor-wrapper.js`. The two runs start
  from two different previous trees, and the cause was not traced.
- A run with no previous tree (2.1.277): the two binaries write the
  same tree, `.humanify` included (`diff -rq`: 0 files).
- Layout check: every rule holds on all five branch trees. Boot
  (`cargo dev boot-gate`): OK on all five.

The stub's numbers on main are far above the real walk's (1,288 against
162 on 2.1.273 → 2.1.274). The stub never gives a statement the name it
had, so every edited statement in a block the bundler moved has no
previous place; with the real model most of them keep their name and
their place. The real walk is still to be run.

### The real-model walk

Eight hops, 2.1.270 to 2.1.278, real model, each binary on its own
trees, lines outside `.humanify`. Main was walked twice with one
binary, which is the only measure there is of how far two runs differ.

| | main, run 1 | main, run 2 | this branch |
| --- | ---: | ---: | ---: |
| all changed lines | 213,635 | 212,873 | 212,394 |
| real | 189,022 | 188,271 | 187,879 |
| kept | 12,764 | 12,592 | 12,645 |
| input-moved | 6,655 | 6,724 | 6,841 |
| noise | 2,998 | 3,088 | 2,818 |
| unknown | 1,327 | 1,336 | 1,340 |
| of noise: `moved-in-file` | 529 | 512 | 281 |

`moved-in-file` reads 162 → 33 on 2.1.273 → 2.1.274, 117 → 78 on
2.1.274 → 2.1.275 and 154 → 82 on 2.1.276 → 2.1.277. The total is
inside what the two runs of main give, so the walk does not show the
diff as shorter. The two calm hops read 4 and 4, 17 and 21 noise
lines. All nine trees boot.

## What was wrong

The brief said: an edited statement has no slot, because the slot key is
fingerprint plus name, and so it follows its bundle neighbour. The stored
trees say two things differently.

1. An edited statement that keeps its name does have a slot (the name
   rule of `emit::align`, `name_claims`). The lines in the diff are from
   statements that have NO previous statement to be: one half of a
   function that upstream split in two, a function that was edited and
   that the model named again, a small function whose fingerprint
   several statements share and that got another name. The matcher
   paired none of them (the layout record holds no match row for them
   and the match map does not list them), so there is no pairing to
   reuse.
2. Such a statement did NOT follow its bundle neighbour. It followed
   the nearest earlier statement that the bundle did not move. Bun
   writes the statements of a chunk in another order from version to
   version, so on these hops whole blocks of a file count as moved
   (about 6,000 of 15,000 statements of `src/file-system-operations.js`
   are in the longest run that kept its order). The block goes back to
   its previous place; the new statement inside it was left behind,
   tens of thousands of lines away.

The largest example, 2.1.273 → 2.1.274. Upstream split
`syncMemoryWithRemote` into a short outer function and an inner one that
holds the old body. In the bundle the two are next to each other:

```
bundle order            previous place   written at (main)
checkMountDirCanonicity     8390         line 126834
getUnsavedNoticeList        8391         line 126849
syncMemoryWithRemote        8392 (name)  line 126880   the new outer half
syncMemoryWithRemoteV2      none         line  68218   the old body, 58,000 lines away
resyncIntervalMinutes       8393         line 126900
```

The old body, about 370 lines, was in the diff on both sides; 58 lines
a side were labelled `moved-in-file`, the rest paired with other code.

The others are the same picture: `getSimpleCommandTexts` (2.1.277, 13
new statements between previous places 2652 and 2653),
`createSpawnLimiter` (between 12248 and 12250), `returnBlankString`
(between 6280 and 6282).

## The rule

`emit::align::between_neighbours`. A statement with no previous place
looks at the nearest statement before it and the nearest after it, in
bundle order, that have one. When those two hold previous places in a
row (no statement with a previous place stands between them in the
previous file), the new statement is written between them, whether the
bundle moved them or not. There is one such place, and both neighbours
agree on it.

Any other statement with no previous place does what it did: it stays
after the nearest earlier statement the bundle did not move. So a new
statement beside ONE statement that moved alone still does not follow it
(the existing test `a_novel_statement_does_not_follow_a_statement_that_moved`
holds unchanged).

No pairing, no threshold and no text comparison is in the rule; it reads
only the previous places `emit::align` already gives. The load order
still wins over it.

Tests (`emit/align/align_test.rs`): new statements between two moved
neighbours go with them; the new half of a split function stays beside
the half that kept the name; a new statement between two moved
statements that stood apart stays. The first two failed before the
change. No e2e fixture shows the case: it needs a bundler that writes a
block of statements at another place in the next version, and none of
the small fixtures does that.

## What is left

`moved-in-file` on the branch's stub trees: 43, 93 and 68 lines.

- Top-level statements, 16 lines a side on 2.1.274 → 2.1.275: a new
  statement whose two neighbours do NOT stand together in the previous
  file (`createPromptContextHandler`: the statement before it stood at
  place 4261, the one after it at 3881). Upstream moved code there and
  the positions do not say where the statement belongs.
- Start-up statements, the rest. These are not the same mechanism and
  were not changed. Three causes, all in `emit::startup_place`:
  - The input has two statements of one start-up function in another
    order (`envWatcherFactory = …` and `OUTPUT_TAIL_SIZE = …` on
    2.1.273 → 2.1.274 swap places in the input chunk). A start-up
    function runs its statements in the input's order, so the one that
    is not in the longest run of kept order is written at its new place.
  - The input moved a statement to another chunk's start-up function
    (`pathJoiner = …`, `knownDomainHosts = …` on 2.1.276 → 2.1.277).
  - The input split one start-up function in two
    (`src/shell-config.js` on 2.1.276 → 2.1.277, 32 lines a side on
    the stub, 3 a side on the real walk). The name `initShellConfig`
    went to the second half, which `emit::align` then writes at the
    previous place, the end of the file. But `startup_place` says the
    first half is the previous function (it holds more of its
    statements) and writes both halves at the first half's place, and
    the first half is a new statement to `emit::align`. Two owners
    answer "which function is the previous start-up function"
    differently. A fix would give the previous place to the function
    `startup_place` names; it was not built here.
