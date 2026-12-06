# exp274 — one owner for duplicated helpers in the core crate

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages, before each of the
13 code commits), and proven byte-neutral on one real hop and on every e2e
fixture with the stub model. Not merged. Branch `exp274-core-dedup`, cut
from main at 4a7fd0be0.

This carries out the findings of a structural review of
`crates/humanify-ag-core/src` that must not change output. Findings that
change output, and files another branch is rewriting (`libdetect/`,
`place/`, `split/`, `unpack/`, `layout*`, `naming/module_names*`), were left
alone.

## Totals

| | lines |
| --- | --- |
| removed / added, whole branch | 1,254 / 786 (net -468) |
| code, non-test | -341 |
| comment lines | -136 |
| blank lines | -11 |
| test code | +11 |
| `docs/responsibility.md` | +9 rows |

The duplication census went from 31 unreviewed groups to 24, and the core
crate's clone share from 2.7% to 2.2%.

This is far below the review's estimate (about 5,300 lines) for three
reasons: the large findings change output and were out of scope, several
duplicated copies live in the folders this pass could not touch, and two
findings promised more than a neutral change can deliver (see "Where the
review was wrong").

## Proof that nothing changed

The binary of main (4a7fd0be0) against the binary of this branch
(066169e50), stub model, library index 4736dcfa.

| run | result |
| --- | --- |
| Claude Code 2.1.286 with the 2.1.285 tree as prior: `diff -r` of the two trees, `.humanify` included | 0 files differ, 0 lines, 3,662 files each |
| the same hop: `stats.json`, 23,499 values | 28 differ, all of them output paths, the stub's port and call timings; every count is equal |
| the same hop: the two run logs (1,817,892 lines) with timestamps and timings masked, as sorted lines | equal |
| the 10 Bun e2e fixtures, fresh (9 of them also with a prior), names mode: 19 trees | 0 differ |
| 22 e2e fixtures, fresh (15 of them also with a prior), library matching off: 37 trees | 0 differ |
| the removed binding-pattern walk against oxc's own, on the 337,984 patterns of the 2.1.285 tree (16,760 destructured) | the same names in the same order |

The e2e stage compares launches, determinism and the export surface, not
bytes against another binary, so the fixtures were also run through both
binaries directly.

## What was done

| finding | result | lines |
| --- | --- | --- |
| 3 close tier through the dump builder | partly: the dead evidence surface is gone | -24 |
| 5 the two reconcile option sets | done: one constructor declares the difference | +7 |
| 7 comments that mirror the TypeScript | partly: citations stripped, four module docs rewritten | -109 |
| 8 copies of the Statement list | done: one list (there were four, not three) | -159 |
| 10 the library-span hold | done | -30 |
| 12 "what does a statement declare" | partly: the two pattern walks call oxc | -34 |
| 13 dispatch wrappers | not done: two of the four are in `place/` | 0 |
| 17 ESTree JSON accessors | partly: one paren strip outside `place/`, `unpack/` | -30 |
| 18 identifier-syntax checks | partly: the one exact copy calls the owner | -8 |
| 19 dead options and fields | partly: the unused session-id argument | -11 |
| 20 fingerprint builders, caller inversion | done | -26 |
| 21 session-id strings as identity | partly: one session-to-row map | -20 |
| 22 sha256-to-hex helpers | done outside the excluded folders | -19 |
| 23 argument-count allowances | partly: five stale allowances removed | -5 |
| 24 word helpers and counters | not done: the real twins are in `place/` | 0 |

## Where copies disagreed, and what each site kept

1. **The Statement list (finding 8).** Three copies (the matcher's
   statement contexts, the naming graph, the sweep) held the same list.
   The CJS emit's copy added `FunctionBody` and lacked the import and
   export declarations. Its one caller climbs from an identifier's parent:
   it meets a real statement before any function body, and nothing above
   an export declaration is a declarator, so neither difference could be
   reached. All four now read one list, without `FunctionBody`.
   **Open:** the naming graph's doc said a function body is Babel's
   BlockStatement, but its list never included it, so
   `find_statement_ancestor` and the usage-snippet climbs pass a function
   body and stop at the enclosing declaration. Babel would stop at the
   body. Making it a statement changes prompts, so it was left and
   recorded in `docs/responsibility.md`.
2. **The statement-parent climb (finding 8).** The naming graph and the
   sweep answer "none" when the climb reaches the root; the matcher's
   statement contexts answer the root itself. Kept: the matcher wraps the
   shared climb and adds its fallback.
3. **The statement-list test (finding 8).** The matcher's copy also
   listed TypeScript's module block; the other two did not. The shared one
   lists it. It cannot occur in JavaScript input.
4. **The reconcile options (finding 5).** The split-file pass runs the
   mixed-hunk tier and skips require bindings; the bundle pass does
   neither. Kept, now written in `ReconcileOptions::pipeline`. **Open:**
   nothing records why the bundle pass leaves the two off.
5. **The JSON paren strip (finding 17).** The aligner's copy also stopped
   at a null inner expression; the other two did not test for it. A paren
   node always has an expression, so the shared one does not test.
6. **Identifier checks (finding 18).** The rename owner is ASCII only.
   Three readers accept any Unicode letter (`char::is_alphabetic`), which
   is neither that rule nor the language's. One is in
   `modules/identity/readers.rs`, one in `modules/vendor_pairing.rs`, two
   in `unpack/`. Left as they are and listed in `docs/responsibility.md`.
7. **The fingerprint builders (finding 20).** Their callee HASH lists
   differ on purpose (a binding adds its binding callees' hashes); only
   the shared neighbour shapes were merged.

## Where the review was wrong

- **Finding 3.** It says the close dump's rows feed only the `match`
  verb. The naming era reads each pair's hints and snaps from those rows
  for the prompts, `stats.json` reads the stats row, and the shingle probe
  reads the aligned counts. Only the candidate rows, the outcome replay
  and the drift check are dump-only (about 130 lines), and the dump and
  the `match` verb still need them, so moving them saves no lines.
- **Finding 7.** About 1,350 comment lines mention the TypeScript in the
  files this pass may touch, but most carry a real reason in the same
  sentence (an order that is load-bearing, a tie rule). Deleting the
  citation is safe; deleting the line is not. A script removed the
  citations from 380 lines and deleted 57 that held nothing else.
- **Finding 23.** Five of the allowances sat on functions with at most
  seven arguments, under the lint's limit.

## Left for later

- **After exp272:** the copies under `place/`, `unpack/` and
  `naming/module_names*` of findings 12, 13, 17, 18, 22 and 24, and the
  `NamingConfig::source_map` option of finding 19 (always false; removing
  it needs one line of `naming/module_names/module_names_test.rs`).
- **Needs a decision:** `hash::forms::KPI_STATEMENT` has no caller outside
  its tests, but it is a stamped form with rows in
  `docs/responsibility.md` that name the harness.
- **Not attempted:** the rest of finding 21 (row indices instead of
  session-id strings across 27 files) and the context structs of finding
  23 (the sweep's go with finding 1).
- **Out of scope, output-changing:** findings 1, 2, 4, 6, 9, 14, 16; 11
  and 15 remove user-facing settings; 25 moves code without removing any.

## Merging

Main moved while this ran (the test and harness cleanup merged). A trial
merge has one conflict, in `matching/statement_align.rs`: main deleted a
test-only block in which this branch changed two lines. Take main's side.
