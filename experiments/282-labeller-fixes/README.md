# 282: six fixes to the diff labeller

STATUS: done. Harness only (`crates/humanify-ag-dev`); the pipeline's output
is untouched. Branch `exp282-labeller-fixes`.

A full walk with the real model showed where `cargo dev diff label`
mislabels a line or cannot label a hop. This fixes those cases. All numbers
below come from labelling stored trees of that walk again; no model was
called.

## Totals first

Six stored hops, labelled by `main` (before) and by this branch (after).
"Code" is every line outside `.humanify/`. On every hop the labels add up to
the diff's count.

| hop | changed lines | noise, code: before → after | input-moved, code: after | unknown, code: before → after |
| --- | ---: | ---: | ---: | ---: |
| 2.1.90 → 2.1.91 (control) | 17,250 | 71 → 44 | 16 | 0 → 0 |
| 2.1.226 → 2.1.227 | 274,680 | 5,013 → 4,267 | 338 | 0 → 0 |
| 2.1.251 → 2.1.252 | 264,102 | 4,663 → 362 | 4,300 | 12 → 12 |
| 2.1.246 → 2.1.247 | 146,879 | 837 → 2,265 | 300 | 34,612 → 1,710 |
| 2.1.241 → 2.1.242 | 2,438,587 | not labelled → 24,197 | 845 | not labelled → 19,669 |
| 2.1.247 → 2.1.248 | 2,465,381 | not labelled → 119,422 | 32,689 | not labelled → 33,279 |

What moved, in one line each:

- 2.1.251 → 2.1.252: 4,300 of the 4,353 code lines that were `moved-in-file`
  are `input-reordered`. Bun reordered them; the pipeline followed.
- 2.1.226 → 2.1.227: of 819 `moved-in-file` code lines, 408 are `displaced`,
  328 `input-reordered`, 83 still `moved-in-file`.
- 2.1.246 → 2.1.247: 128,567 `no-origin` lines became 48, because the `_N.js`
  input files are now read. Noise went UP (837 → 2,265 in code): those lines
  had no label before, and some of them are noise.
- 2.1.241 → 2.1.242 and 2.1.247 → 2.1.248 could not be labelled at all.
  They now finish in about a minute each.
- The control moved by 27 code lines out of 17,250 (11 `displaced`, 13
  `input-regrouped`, 3 require lines that follow those).

## Group totals, all lines (`.humanify/` included)

| hop | | real | kept | input-moved | noise | wiring | unknown |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 90 → 91 | before | 10,064 | 1,000 | – | 5,866 | 308 | 12 |
| | after | 10,064 | 1,011 | 5,762 | 93 | 308 | 12 |
| 226 → 227 | before | 185,287 | 20,000 | – | 66,655 | 2,720 | 18 |
| | after | 185,287 | 20,408 | 60,852 | 5,395 | 2,720 | 18 |
| 251 → 252 | before | 15,002 | 1,780 | – | 244,742 | 2,328 | 250 |
| | after | 15,002 | 1,781 | 123,457 | 121,284 | 2,328 | 250 |
| 246 → 247 | before | 11,830 | 480 | – | 1,566 | 4,172 | 128,831 |
| | after | 74,954 | 6,025 | 368 | 55,139 | 2,596 | 7,797 |
| 241 → 242 | before | not labelled | | | | | |
| | after | 1,446,556 | 188,368 | 974 | 564,305 | 44,607 | 193,777 |
| 247 → 248 | before | not labelled | | | | | |
| | after | 747,473 | 110,857 | 33,214 | 1,233,588 | 69,336 | 270,913 |

## The labels that changed, all lines (code lines in brackets)

| hop | | moved-in-file | input-reordered | displaced | moved-file | input-regrouped | no-origin |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 90 → 91 | before | 5,761 (13) | – | – | 52 (33) | – | 12 (0) |
| | after | 4 (2) | 5,746 (0) | 11 (11) | 39 (20) | 13 (13) | 12 (0) |
| 226 → 227 | before | 61,535 (819) | – | – | 631 (604) | – | 18 (0) |
| | after | 285 (83) | 60,842 (328) | 408 (408) | 621 (594) | 10 (10) | 18 (0) |
| 251 → 252 | before | 235,467 (4,353) | – | – | 5 (5) | – | 20 (0) |
| | after | 112,009 (52) | 123,457 (4,300) | 1 (1) | 5 (5) | 0 | 20 (0) |
| 246 → 247 | before | 55 (1) | – | – | 0 | – | 128,567 (34,567) |
| | after | 50,721 (6) | 368 (300) | 191 (191) | 127 (90) | 0 | 48 (10) |
| 241 → 242 | after | 537,632 (91) | 0 | 463 (463) | 14,991 (14,891) | 968 (839) | 34,298 (14,487) |
| 247 → 248 | after | 1,087,777 (603) | 339 (339) | 254 (225) | 62,862 (62,648) | 32,647 (32,122) | 4,090 (1,342) |

The full cards, per-line listings and the script that makes these tables
are outside the repository, in the experiment's work folder (`before/`,
`after/`, `cmp.py`).

## The six fixes

### 1. The `_N.js` input files are read

The labeller read `index.js` and `chunk-*.js` from the input folder. Versions
2.1.246 and 2.1.247 name most chunks `_821.js`, `_822.js` and so on (840 and
854 files), so every output line from them was `no-origin`.

It now reads the files the tree's layout record lists in `inputs`, and
nothing else. A listed file that is missing is an error. `match score` reads
its inputs the same way.

### 2. The two hops that never finished

`diff --minimal` on `.humanify/humanified.js` ran past the ten-minute limit
on 2.1.241 → 2.1.242 and 2.1.247 → 2.1.248. The file is no bigger there than
elsewhere. What differs is how much of it changed place: the minimal search
takes time with the square of the lines it must change, about a minute at
250,000 and more than an hour at 1.3 million.

A threshold on file size cannot tell these hops from the others, and neither
can the plain diff's count (2.1.280 → 2.1.281 has 2.6 million plain-diff
lines and its minimal diff finishes). So before diffing a pair the labeller
computes a number the minimal diff cannot exceed: it pairs the lines both
texts hold exactly once, in order, lets each pair take the equal lines next
to it, and counts what is left. Measured on the named text:

| hop | bound | the minimal diff's real count |
| --- | ---: | ---: |
| 90 → 91 | 12,416 | 11,578 |
| 226 → 227 | 187,142 | 173,052 |
| 251 → 252 | 274,045 | 254,535 |
| 280 → 281 | 410,873 | (finishes) |
| 247 → 248 | 1,221,167 | (does not finish) |
| 241 → 242 | 1,327,464 | (does not finish) |

Above 500,000 the pair is counted by the plain diff. The bound reads only the
two texts, so the same trees always get the same diff; nothing depends on a
timeout. The total that the labels are held to counts each such file with the
same diff, and the other files still through one `diff -rN --minimal`.

The plain diff charges more lines than the minimal one (347,954 against
173,052 on 226 → 227), so a card that used it for a file is not comparable
with one that did not. The card lists the files in `lineDiff.plainFiles`, and
the report, the `eval score` summary and the walk's "hops to look at" name
them. On both hops the only such file is `.humanify/humanified.js`; the code
columns are still the minimal diff's.

### 3. `input-reordered`: the input moved it, the pipeline followed

Example: 2.1.251 → 2.1.252, `src/traffic-mode-queue.js`. Bun wrote the
chunk's top-level statements in another order. A block of about 1,200 lines
that stood before a block of about 700 lines now stands after it:

```
29554,30786d30054      1,233 lines removed here
31490a30764,31792      1,029 lines added there
```

Every one of those statements is unchanged. Before, 4,324 lines of this file
were `moved-in-file` (noise). Now 4,300 are `input-reordered` and 24 are
still `moved-in-file`.

The rule. The labeller cuts each file's unchanged lines into runs: lines of
one unit that stand next to each other in both trees. For the run a line is
in, it finds every other run that it changed order with between the two
trees. The line is `input-reordered` when each of those runs comes from the
same input file and also changed order with it in the input. If even one
of them kept its order in the input, or comes from another input file, the
line stays `moved-in-file`.

Runs, not whole units, because the pipeline prints one input statement in
two places (`var x = …` becomes a declaration near the top and an assignment
in the startup function); judging by a unit's first line missed 2,200 of the
4,300 lines.

Which group. A new, sixth group, `input-moved`:

- not `real` or `kept`: the code is unchanged;
- not `noise`: noise is what the pipeline did to unchanged code, and here it
  did what the input did;
- not `wiring`: wiring is require and export lines of unknown cause. These
  are code lines of known cause, and 123,457 of them on one hop would bury
  the 2,328 wiring lines.

A require or export line used by such lines, and by no changed or kept
line, is `require-for-input-move` or `export-for-input-move` in the same
group.

Most `input-reordered` lines are in `.humanify/humanified.js`, also before
the split era (5,746 on the control). That file is the input's text in input
order, so a block that changed place there changed place in the input.

### 4. `displaced`: it did not move, the diff charged it anyway

Example: 2.1.226 → 2.1.227,
`src/hooks-command/hook-configuration/event-hooks-manager.js`. In 2.1.226 the
file is `processEventHooks` (line 13), three small statements, then a
300-line startup function. In 2.1.227 the startup function's body is a new
statement at line 12, and `processEventHooks` starts at line 327. The diff
matched the 300 lines that changed place and charged the 161 lines of
`processEventHooks` (80 removed, 81 added) as `moved-in-file`. It stands in
the same order with the other unchanged statements as before.

A line whose run changed order with no other run of unchanged code is now
`displaced`.

Why a label and not another diff. Anchoring the diff on unchanged code would
stop it charging these lines, but it would then charge other lines, and its
count would no longer be what `diff -rN` counts. Every other number in the
harness (neutrality, the self-hop, the walk's columns) is that count. So the
diff stays and the line is named for what it is.

Why the `kept` group. If the diff had left `processEventHooks` alone it would
have charged the 300 lines of the startup body instead: lines the other side
also has, in another place. That is `kept-moved`. A displaced line stands in
for such lines. The labeller does not check what code crossed it; when that
code was pipeline noise, `kept` flatters the pipeline by those lines.

### 5. `input-regrouped`: upstream moved the statement to another module

Example: 2.1.226 → 2.1.227, a four-line function leaves
`src/chat-message-cache/chat-message-cache.js` for
`src/context-hint-manager/error-and-feature-utils.js`. Its text is unchanged.

The layout record lists the split's modules, each with the names it declares.
A statement belongs to the one module that declares its names. Two modules
of two versions are the same module when each holds most of the other's
unchanged statements (the rule that already pairs input files). A
`moved-file` line whose statement has a module on each side, the two not the
same module, is `input-regrouped`.

It finds 10 lines on 226 → 227, 13 on the control, 968 on 241 → 242 and
32,647 on 247 → 248. That is fewer than the 13.8% the investigation
estimated, because the rule only judges what the record can say:

- a statement with no declared name has no module;
- a statement whose names several modules declare has none either;
- the record has no module per statement. A `module` number on each unit of
  the layout record would let every statement be judged.

### 6. The walk keeps the per-line listing

Scoring a walk hop now writes `cards/<from>__<to>.labels.lines.tsv` beside
the card: side, path, line number, label. `eval score` does not write it,
because its cards go into the repository's results folder and raw listings do
not belong there.

## What is not verified

- No band exists for any label, so none of the moves above is judged
  against run-to-run variation. They are relabellings of the same diff.
- 112,009 `moved-in-file` lines remain in `.humanify/humanified.js` on
  251 → 252. They changed order with code of another input file. Whether the
  order of chunks in that file follows the input was not looked at.
- `moved-in-file` is 537,632 and 1,087,777 lines on the two format-change
  hops, nearly all in `.humanify/humanified.js`, counted by the plain diff.
  These hops were never labelled before and nobody has read those labels.
- Only the six hops above were labelled. The other 191 hops of the walk were
  not run with this branch.
- The 500,000 limit comes from timings on a busy host. A pair just under it
  may take several minutes; past ten minutes the labeller fails with the
  diff's error and names the file.
- A unit that the two trees print on a different number of lines has no
  runs; its lines stay `moved-in-file`.
- A real walk and `eval score` were not run with this branch. The walk's
  listing is covered by a unit test only.
