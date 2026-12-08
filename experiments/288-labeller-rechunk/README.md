# exp288 — the labeller reads code that Bun moved to another chunk

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages). A change to the
diff labeller only (`cargo dev diff label`); the pipeline's output does not
change. Eleven stored hops were labelled again with main's labeller and
with this one. Label cards are now `scorerVersion` 5: a card of version 4
reads a hop with re-chunked code differently and does not compare with one
of version 5. Branch `exp288-labeller-rechunk`, cut from main at 11e7b2e2e.

## Totals

Lines outside `.humanify`, main's labeller → this one. The trees are the
stored real-model walk of main (2.1.270 to 2.1.278); nothing was run again
but the labeller. Every card's labels add up to the diff's count.

| hop | real | kept | input-moved | noise | wiring | unknown | all lines |
| --- | --- | --- | --- | --- | --- | --- | ---: |
| 2.1.270 → 2.1.271 | 49,890 → 49,662 | 3,719 → 3,708 | 541 → 801 | 2,714 → 3,140 | 162 → 151 | 839 → 403 | 57,865 |
| 2.1.271 → 2.1.272 | 5,320 → 5,330 | 20 → 20 | 0 → 14 | 681 → 774 | 62 → 57 | 150 → 38 | 6,233 |
| 2.1.272 → 2.1.273 | 21,616 → 21,603 | 1,280 → 1,279 | 2,546 → 2,657 | 1,237 → 2,288 | 148 → 128 | 1,315 → 187 | 28,142 |
| 2.1.273 → 2.1.274 | 31,296 → 30,600 | 2,694 → 2,638 | 312 → 15,901 | 11,445 → 4,532 | 410 → 230 | 7,986 → 242 | 54,143 |
| 2.1.274 → 2.1.275 | 41,017 → 41,004 | 3,157 → 3,154 | 2,871 → 3,125 | 4,477 → 4,448 | 134 → 132 | 539 → 332 | 52,195 |
| 2.1.275 → 2.1.276 | 1,587 → 1,587 | 0 → 0 | 0 → 0 | 178 → 178 | 2 → 2 | 0 → 0 | 1,767 |
| 2.1.276 → 2.1.277 | 38,749 → 38,649 | 2,869 → 2,866 | 172 → 516 | 3,762 → 4,290 | 172 → 116 | 874 → 161 | 46,598 |
| 2.1.277 → 2.1.278 | 2,204 → 2,204 | 29 → 29 | 0 → 0 | 51 → 51 | 8 → 8 | 2 → 2 | 2,294 |
| all eight | 191,679 → 190,639 | 13,768 → 13,694 | 6,442 → 23,014 | 24,545 → 19,701 | 1,098 → 824 | 11,705 → 1,365 | 249,237 |

- Unknown falls from 11,705 lines to 1,365 over the eight hops.
- On 2.1.273 → 2.1.274, where Bun moved about 500 KB of code out of the main
  chunk, noise falls from 11,445 to 4,532 and unknown from 7,986 to 242.
  15,589 lines are now read as the input's own move.
- On four hops noise goes UP (by 426, 93, 1,051 and 528 lines). Those
  lines were unknown before. They now have a certain pair, and the pair
  says what happened: most are code that changed chunk in the input and
  that the pipeline printed in the same file at another position.
- Three hops from before Bun split the bundle into chunks (2.1.149 → 150,
  2.1.200 → 201, 2.1.229 → 231, trees of the stored full walk) give the
  same card and the same label on every line as main's labeller. So does
  2.1.275 → 2.1.276. On 2.1.277 → 2.1.278 one more unit pairs and no line
  changes label.

There are no bands for these labels. The numbers above compare two
labellers on the SAME trees, so no model draw is in them.

## What was wrong

The labeller pairs two units of the two inputs when their text is the same
with identifiers ignored and the names they read from outside agree. A
name was `(input file, byte of its declaration)`, and an import binding
counted as a declaration of the file that imports.

Bun moved code from the main chunk to other chunks at 2.1.274. A function
that read `g` in its own chunk now reads it through
`import{G as h}from"/$bunfs/root/chunk-….js"`. Its `h` was a name of the
new chunk, every unit that stayed voted for the old `g`, and the function
lost the vote. Three things followed.

1. **The function was not paired.** Its lines were `input-duplicate`
   (unknown): 7,888 lines on that hop, 127 now. A function inside a
   statement that Bun had cut differently read as changed code
   (`input-changed`, real): 719 lines.
2. **A statement with no known module stayed `moved-file`.** The module
   rule needs a module on both sides. 2,510 `moved-file` lines on that hop
   had changed chunk: the earlier diagnosis counted 2,357 inside a
   statement that was not paired and 153 whose module was not known.
3. **One crossing cost a whole stretch its label.** A stretch of code is
   `input-reordered` when every stretch it changed order with is of its
   own input file and the input swapped them too. One crossing with code
   that had left the chunk broke the rule: 7,059 lines were `moved-in-file`
   (noise) for an order the input had chosen.

## The rules

**A. An import binding is the declaration it reads.** Before the vote, a
name that is an import binding is followed to the file it imports from and
to the declaration that file exports under that name
(`truth::Side::declaration`; `units::InputFile` keeps each file's import
bindings and what each export name declares). It is followed again when
that file only passes the name on. A namespace import, and an import from
a file that is not an input (`node:fs`), stay names of their own file.

This also makes the vote stricter in one case. A unit whose import now
names ANOTHER export had the same binding on both sides and used to pair.
It reads other code now, and it no longer pairs. Three pairs of the
2.1.273 → 2.1.274 hop are lost this way.

**B. With no known module, the chunk decides.** A line with the same text
in another file is `input-regrouped` when both modules are known and
differ (as before), or when a module is not known and the input has the
code in another chunk. It stays `moved-file` otherwise.

**C. A crossing with code that left the chunk is not charged.** A stretch
that stayed in its chunk is `input-reordered` when it changed order with
at least one stretch of its own input file, the input swapped each of
those too, and every OTHER stretch it changed order with is code the input
moved to another chunk. Two limits keep this narrow:

- A stretch that only changed order with code that left the chunk stays
  `moved-in-file`. The input did not move it, and the pipeline chose where
  the other code went.
- Code that itself changed chunk gets nothing from this rule. When it is
  printed in the same file at another position, the pipeline chose that
  position: `moved-in-file`.

**Code changed chunk** (`truth::Truth::changed_chunk`, used by B and C)
when its two input files are not each other's partner and at least one of
them has a partner. Two input files are partners when each holds most of
the other's unchanged units. With no partner on either side nothing says
which file is which, and the answer is no.

## Is rule A pairing code that is not the same?

On 2.1.273 → 2.1.274 rule A makes 1,309 pairs main did not (925 KB of
input; 938 of them changed chunk) and loses 3.

- All 1,309 were read by a script that knows nothing of the labeller. With
  every word replaced by one mark, the two texts of every pair are equal:
  1,309 of 1,309.
- A stricter reading keeps strings, property names and keywords and lets
  only identifiers differ. 1,302 of 1,309 pass. The 7 that fail hold a
  regular expression with a quote in it, which the script's simple reader
  takes for a string; the texts it then reports differ only in identifiers
  (`coe()` and `rZ()`, `st` and `Ht`).
- A random sample of 40: 39 pass the stricter reading and the last is one
  of those 7. Eight of the 40 were read by eye and are the same code.

So 40 of 40 sampled pairs are the same code by text, and none of the 1,309
differs in anything but identifiers. What the script does NOT check is
that each outside name refers to the same code on both sides. That is the
vote's job; the unit tests hold it and nothing outside the labeller
re-checked it on the hop.

### The 719 lines that are no longer real

On that hop 719 lines go from `input-changed` to a label of unchanged
code (the first trial counted 716). All 719 come from a function that only
rule A pairs: 631 from a function that changed chunk, 88 from one that
stayed. Main read them as changed because the unpaired function sat
inside a statement whose text had changed (Bun cuts the `var` statements
differently when code moves), and a repeated text inside changed code
reads as that code. 664 of the 719 have the same line, byte for byte, on
the other side (`input-regrouped` 375, `moved-in-file` 289). The other 55
are `reshaped` 31, `input-reindented` 18, `renamed` 4, `shared-line` 2.

## What stays noise on 2.1.273 → 2.1.274

4,532 lines of noise and 242 unknown, outside `.humanify`:

| label | lines | why |
| --- | ---: | --- |
| `moved-in-file` | 2,653 | 2,467 are code that changed chunk and is printed in the same file at another position, which the pipeline chose. 186 stayed in their chunk and rule C does not excuse them. |
| `reshaped` | 857 | unchanged input printed on other lines |
| `linker-moved`, `linker-renamed`, `imports-reordered` | 473 | linker text of a paired chunk |
| `export-follows-noise`, `require-follows-noise`, `export-moved` | 303 | wiring that only noise lines use |
| `renamed`, `renamed-by-change` | 229 | names that did not carry |
| `moved-file` | 17 | another file, same module and same chunk |
| `input-duplicate` (unknown) | 127 | still no certain pair |
| `linker-unpaired` (unknown) | 114 | linker text of a chunk with no partner |
| `input-outside-units` (unknown) | 1 | input text outside every unit |

The first trial of rule C also called about 156 lines of the 2,467
`input-reordered`. This rule does not.

## Tests

Each test was written first and seen to fail, beside its module.

- `units_test`: an import binding names its source file and imported name;
  an export name gives the byte of its declaration; a namespace import
  gives nothing.
- `truth_test`: a unit moved to another file that imports the name it read
  is unchanged; one that imports another name is not; a unit whose import
  now names other code is not (this one paired on main); an import from a
  file that is not an input stays a name of its file; a unit whose file is
  paired with another file than it is now in changed chunk; a unit whose
  two files have no partner did not.
- `label_test`: a statement with no known module is `input-regrouped` when
  the input has it in another chunk and `moved-file` when it does not.
- `order_test`: a stretch the input moved that also crossed code that left
  the chunk is the input's doing; the code that left is the pipeline's; a
  stretch that only crossed such code is the pipeline's; a stretch the
  input kept in order is not excused; a crossing with code of another
  chunk that stayed in its chunk is not excused.

## What this does not show

- No pipeline run. The trees are the stored walk's; a run on another model
  draw would give other counts.
- Rule A's pairs were checked by text. That each name refers to the same
  code is held by the vote and its unit tests, not by a second reader.
- A stretch with one swap in its own chunk and many crossings with code
  that left the chunk is `input-reordered` as a whole. The line diff may
  have charged it for the second reason. A line has one label.
- An import from a file that is not an input still counts as a name of
  the importing file, so a unit that changed chunk and reads `node:fs`
  does not pair. Part of the 127 `input-duplicate` lines may be this; it
  was not measured.
- `.humanify/humanified.js` holds every chunk in one file. Its lines are
  outside these tables. On 2.1.273 → 2.1.274 none of them is
  `input-reordered` and 1.43 million are `moved-in-file`; why was not
  examined.
- Only Bun chunk imports were seen (`import{a as b}from"…/chunk-x.js"` and
  `export{a as b}`). A bundle that re-exports with `export … from` is not
  followed.
- Version 4 cards (every stored walk) need labelling again before they
  are compared with a version 5 card.
