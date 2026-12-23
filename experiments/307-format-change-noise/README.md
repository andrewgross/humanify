# exp307 — noise on the release where Bun's output changes form

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
code commit). Measured with cold real-model walks over 2.1.247 → 2.1.250,
one per group of fixes, and over 2.1.270 → 2.1.278.
Branch `exp307-format-change-noise`, cut from main at 04bbef928.

## Totals

On 2.1.247 → 2.1.248 the branch writes **237,212 changed lines against
main's 326,827** (−89,615), and **noise is 14,373 against 33,702**
(−19,329, 57% less). The layout check, which failed on main's cold 2.1.247
tree, passes on all three.
On the eight calm hops 2.1.270 → 2.1.278 nothing got worse beyond the
run-to-run spread: all changed lines 205,685 against 206,248, noise 2,115
against 2,082, wiring 1,211 against 1,236.

Lines are lines outside `.humanify` (`vendor/` included), labelled by
`cargo dev diff label`. Each number is one walk; the spread of this hop
between two runs of one commit has not been measured.

## Were the fixes at the right level?

Mostly not, before this. The work so far had gone into matching, and only
one of the nine fixes here (62a2bf16b) changes a matching rule. Most other
causes were in the linker, which writes the program every later stage
reads, and in one fact the linker knew and did not pass on: **where each source module
ends**. The split and the naming stage rebuilt modules from the text as
"everything up to the next init". From 2.1.248 on most modules run no code
and have no init, so their code was counted as part of the next module, and
that module's init took their name and their file.

## What changed

| commit | level | what it does |
| --- | --- | --- |
| ff5d1a6b9 | linker | declarators beside a dropped `require` alias keep their own input bytes (the old layout bug: two statements recorded under one input byte) |
| 7e70888af | linker | `var x;` runs nothing, so its module gets no init |
| 62a2bf16b | naming | a look-alike's name must beat the name's own history, also where the prior declared that name beside others |
| c8e50d40c | linker | modules that each load one document, and modules of code that stands in two copies, keep their borders |
| 967663c43 | libraries | a run of bare declarations alone is no library region |
| 77847829e | placement | a bare declaration Bun writes twice goes to one file |
| d8d3dea44 | linker | Bun's export tables are filled at the top level, as in its single-file bundles, not in an init the linker adds |
| a462fcf82 | linker → naming, split | the linker's module borders are passed on; an init is judged by its own module's code |
| 05777633a | emit | a load loop is broken at one file, not at every file on it |

**05777633a was found by the calm walk.** A cold start still files code as
"everything up to the next init". Once `var x;` no longer earned a module
an init (7e70888af), the network-path code of 2.1.270 shared a file with
Bun's own init helper. 2.1.274 adds imports to that code, which closed a
loop of files that load each other, and the emit then made all 29 files on
the loop load their imports lazily: 543 `require` lines rewritten, wiring
1,236 → 2,703 over the eight hops, noise unchanged. An older walk (exp304)
has 16 to 33 such lines, so the weakness is not new. The loop needs one
lazy file. On that hop with the stub model: 670 lazy lines → 2, wiring
1,552 → 271. No tree of the 2.1.247 → 2.1.250 walks has a lazy line, so
those results hold for the final code.

## Gates

| gate | result |
| --- | --- |
| `cargo dev check` on each step and on the final tree (14 stages) | all passed (`census:clones` REVIEW, advisory) |
| walk exit codes, the 12 releases of the walks that decide (D, final calm walk) | all 0 |
| boot, the same 12 releases | all ok |
| cold: model-cache writes | 0 on every release |
| `cargo dev layout check`, the same 12 trees | every rule holds |

## Results

2.1.247 → 2.1.248. A is the first two fixes, B adds the next three, C the
repeated declaration and the export tables, D the module borders:

| | main | A | B | C | D |
| --- | ---: | ---: | ---: | ---: | ---: |
| all changed lines | 326,827 | 307,294 | 252,154 | 246,554 | **237,212** |
| real | 228,281 | 219,924 | 184,898 | 187,569 | 182,342 |
| kept | 24,723 | 26,254 | 10,016 | 10,396 | 9,901 |
| input-moved | 2,390 | 2,396 | 2,386 | 1,734 | 621 |
| **noise** | 33,702 | 27,062 | 23,596 | 16,703 | **14,373** |
| wiring | 16,987 | 10,996 | 10,845 | 10,021 | 9,625 |
| unknown | 20,744 | 20,662 | 20,413 | 20,131 | 20,350 |

Noise by label, same hop:

| label | main | A | B | C | D |
| --- | ---: | ---: | ---: | ---: | ---: |
| `moved-file` | 7,132 | 7,343 | 7,198 | 4,196 | **1,985** |
| `require-follows-noise` | 7,730 | 4,268 | 4,234 | 1,920 | 1,745 |
| `linker-renamed` | 7,647 | 3,025 | 3,013 | 1,731 | 1,693 |
| `reshaped` | 3,848 | 3,757 | 3,488 | 3,651 | 3,250 |
| `renamed` | 3,178 | 3,932 | 3,000 | 2,556 | 3,034 |
| `renamed-by-change` | 2,304 | 2,972 | 1,042 | 1,120 | 1,151 |
| `export-follows-noise` | 1,108 | 1,020 | 970 | 802 | 766 |

- **"Real" fell too**, by 45,939 lines. Bun loads each built-in skill
  document in a module of its own, and those modules were being mixed up, so
  whole documents changed files. That is B's step.
- **Export tables cost some re-indented lines.** `input-reindented`, a real
  label, rose by about 4,400 at C. Not looked into; the total still fell.
- **2.1.248 → 2.1.250 is slightly noisier**: 42 on main, then 38, 72, 97
  and 107. Of the 107, 24 are two bundled copies of `jose` trading names.

Calm hops, main (exp305's walk) → the final code (05777633a):

| hop | all changed lines | noise | wiring |
| --- | --- | --- | --- |
| 2.1.270 → 2.1.271 | 55,162 → 55,218 | 531 → 546 | 225 → 207 |
| 2.1.271 → 2.1.272 | 5,636 → 5,628 | 19 → 19 | 69 → 65 |
| 2.1.272 → 2.1.273 | 23,690 → 23,692 | 177 → 177 | 208 → 214 |
| 2.1.273 → 2.1.274 | 32,255 → 31,991 | 460 → 410 | 275 → 276 |
| 2.1.274 → 2.1.275 | 44,287 → 44,021 | 638 → 630 | 285 → 272 |
| 2.1.275 → 2.1.276 | 1,590 → 1,604 | 2 → 16 | 2 → 2 |
| 2.1.276 → 2.1.277 | 41,343 → 41,208 | 254 → 278 | 159 → 162 |
| 2.1.277 → 2.1.278 | 2,285 → 2,323 | 1 → 39 | 13 → 13 |
| **eight hops** | **206,248 → 205,685** | **2,082 → 2,115** | **1,236 → 1,211** |

The walk of a462fcf82, before the load-loop fix, read noise 1,914 and
wiring 2,703 on the same hops.

## Open

- A cold start files code as "everything up to the next init", though the
  linker now knows the real borders. Filing by them would give many more,
  smaller files.
- 2.1.275 → 2.1.276 and 2.1.277 → 2.1.278 read 16 and 39 noise lines in
  both walks of this branch, 2 and 1 on main: start-up pieces
  (`init…Part2`, `init…Part3`) that take another place in their own file.
- The two `jose` copies above: which step swaps the names is not known.
- Bun's own change of nesting (one `ajv` file is 14,392 re-indented lines)
  is real change and stays.
- 360 inits that set one variable still take another module's name in the
  stub-model run (436 wrong names in all, 610 before the borders).
- With library matching off no module borders are passed on, and a module is
  again everything up to the next init.
