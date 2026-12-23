# exp305 — what makes a module the same module as last release

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
code commit). Measured with cold real-model walks: one of main and one per
step over 2.1.247 → 2.1.250, and one of all three steps over 2.1.270 →
2.1.278. Branch `exp305-module-identity`, cut from main at 5b889cf22.

## Totals

On 2.1.247 → 2.1.248, where Bun's output changes form, the branch writes
**326,827 changed lines against main's 373,925** (−47,098), and **noise is
33,702 against 50,089** (−16,387, a third). On the eight calm hops 2.1.270 →
2.1.278 nothing moves beyond the run-to-run spread: all changed lines
206,248 against 206,318, noise 2,082 against 1,980.

Lines are lines outside `.humanify` (`vendor/` included), labelled by
`cargo dev diff label`. Each number is one walk. The spread of 2.1.247 →
2.1.248 between two runs of one commit has not been measured; on 2.1.270 →
2.1.271 two walks of one commit differed by 65 and 114 noise lines (exp304).

## The problem

A module was compared by the hashes of its whole top-level statements. At
2.1.248 a new Bun build kept the code and changed the statements around it:
`x = class x extends E {}` inside a module's init became `class y extends E
{}` outside it, `var a, b, c = 2000` became `var c = 2000`, and calls that
start other modules became chunk imports. The same code then had other keys,
so modules lost their boundaries, their names and their files.

## What changed

| step | commit | what it does |
| --- | --- | --- |
| 1 | 93ea2c339 | calls that start another module, and the module wrapper, are no part of what a module is |
| 2 | 5e356d1ac | an init is matched by the code it runs, start-up calls left out |
| 3 | 0d8bf7ef7 | a module's code is keyed per binding: the class, the value or the function, whatever statement holds it |

867b6c4aa rewords one comment. The ledger's module records gained two
required fields, `code` and `initCode`.

## Gates

| gate | result |
| --- | --- |
| `cargo dev check` on each step and on 867b6c4aa (14 stages) | all passed (`census:clones` REVIEW: 291 groups on main and on the branch) |
| walk exit codes, 21 releases in five walks | all 0 |
| boot, 21 releases | all ok |
| cold: model-cache writes | 0 on every release |
| `cargo dev layout check`, the 12 trees of step 3 | 11 hold; 2.1.247 fails (2 units with the identity of an earlier unit), and fails the same way on main |

## Results

2.1.247 → 2.1.248, each step on top of the one before:

| | main | step 1 | step 2 | step 3 |
| --- | ---: | ---: | ---: | ---: |
| all changed lines | 373,925 | 367,556 | 362,820 | **326,827** |
| real | 252,783 | 249,108 | 248,371 | 228,281 |
| kept | 25,434 | 25,476 | 25,200 | 24,723 |
| input-moved | 6,691 | 6,360 | 5,596 | 2,390 |
| **noise** | 50,089 | 46,173 | 45,224 | **33,702** |
| wiring | 17,888 | 19,426 | 17,742 | 16,987 |
| unknown | 21,040 | 21,013 | 20,687 | 20,744 |

Noise by label, same hop:

| label | main | step 1 | step 2 | step 3 |
| --- | ---: | ---: | ---: | ---: |
| `moved-file` | 22,265 | 17,951 | 17,563 | **7,132** |
| `require-follows-noise` | 7,349 | 7,316 | 7,249 | 7,730 |
| `linker-renamed` | 6,335 | 6,373 | 6,321 | **7,647** |
| `reshaped` | 5,061 | 4,844 | 4,840 | 3,848 |
| `renamed` | 3,672 | 4,169 | 3,886 | 3,178 |
| `renamed-by-change` | 3,054 | 3,232 | 3,215 | 2,304 |
| `export-follows-noise` | 1,438 | 1,437 | 1,396 | 1,108 |

2.1.248 → 2.1.250 stays quiet in all four walks: noise 36, 26, 36, 42.

- **Step 3 gives most of it** (−11,522 noise), nearly all as code that
  stays in its file. The linker alone, with no model, says the same: modules
  of 2.1.247 kept whole and separate in 2.1.248 are 6,110 on main, 6,142 at
  step 1 and 6,877 at step 3.
- **Step 3 costs init names.** `linker-renamed` rises by 1,326. The linker
  keeps more module inits at 2.1.248 (2,557 against step 1's 2,096), so
  there are more init lines that can be renamed.
- **Step 2 is not proven.** −949 noise may be the draw, and
  `linker-renamed`, the label it aims at, did not move. It is kept so that
  modules and inits follow one rule.

Calm hops, main's code (exp304's walk of b591e8865) → step 3:

| hop | all changed lines | noise | wiring |
| --- | --- | --- | --- |
| 2.1.270 → 2.1.271 | 55,311 → 55,162 | 470 → 531 | 231 → 225 |
| 2.1.271 → 2.1.272 | 5,706 → 5,636 | 42 → 19 | 71 → 69 |
| 2.1.272 → 2.1.273 | 23,579 → 23,690 | 164 → 177 | 201 → 208 |
| 2.1.273 → 2.1.274 | 32,586 → 32,255 | 506 → 460 | 282 → 275 |
| 2.1.274 → 2.1.275 | 44,065 → 44,287 | 495 → 638 | 289 → 285 |
| 2.1.275 → 2.1.276 | 1,588 → 1,590 | 0 → 2 | 2 → 2 |
| 2.1.276 → 2.1.277 | 41,210 → 41,343 | 302 → 254 | 165 → 159 |
| 2.1.277 → 2.1.278 | 2,273 → 2,285 | 1 → 1 | 11 → 13 |
| **eight hops** | **206,318 → 206,248** | **1,980 → 2,082** | **1,252 → 1,236** |

## Open

- 7,132 `moved-file` and 7,647 `linker-renamed` lines remain on 2.1.247 →
  2.1.248.
- The layout record of 2.1.247 gives two units one identity, on main too.
