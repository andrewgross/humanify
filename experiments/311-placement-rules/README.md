# exp311 — one placement rule less

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages). Measured without
the model: ten steps and three heavy ones. Branch `exp311-placement-rules`,
cut from main at ee0d2817a.

## Totals

At 2.1.248, the release that changed the bundle format, all changed lines
fall by **8,337 (241,593 → 233,256, 3.5%)**, and the noise in them from
14,497 to 9,467. Nothing much changes elsewhere: +31 lines over five calm
releases in a row, +495 over the three heavy steps (0.1%).

Lines are lines outside `.humanify` (`vendor/` included), labelled by
`cargo dev diff label`.

## What changed

A statement whose code changed can still be placed by its name: it goes to
the file that name was in. This was refused when the shape the old statement
had still stood anywhere in the new bundle, on the thought that the old
statement might live on under another name.

Many small statements share one shape, so the shape being there says little.
Where the old statement plainly does live on (the new bundle has its shape
exactly once, under another name), the name is already left out earlier.
The refusal is gone. The tests that guard against a new statement wearing an
old name still pass.

## Gates

| gate | result |
| --- | --- |
| new test, before the change | failed, as it should |
| `cargo dev check` | all 14 stages passed |
| exit codes, all runs of main and exp311 | all 0 |
| boot (`--version`), all runs | all ok |
| `cargo dev layout check`, all runs | every rule holds |
| replay from the split against the full run, 4 steps | same files |

## Results

No model, main → exp311. In the first two groups each binary continues from
its own earlier trees.

| step | all changed lines | noise |
| --- | --- | --- |
| 2.1.247 → 2.1.248 | 241,593 → 233,256 (−8,337) | 14,497 → 9,467 |
| 2.1.248 → 2.1.250 | 1,777 → 1,776 (−1) | 17 → 17 |
| 2.1.250 → 2.1.251 | 147,540 → 147,499 (−41) | 5,485 → 5,450 |
| 2.1.251 → 2.1.252 | 2,426 → 2,420 (−6) | 68 → 64 |
| 2.1.273 → 2.1.278, five steps | 123,852 → 123,883 (+31) | 1,756 → 1,754 |
| 2.1.268 → 2.1.269 | 100,700 → 100,717 (+17) | 25,091 → 25,085 |
| 2.1.284 → 2.1.285 | 177,679 → 177,692 (+13) | 19,080 → 19,072 |
| 2.1.252 → 2.1.257 | 178,773 → 179,238 (+465) | 25,336 → 25,327 |
| 2.1.270 → 2.1.271, one replay | 56,947 → 56,775 (−172) | 461 → 453 |

The 465 lines at 2.1.257: a function that goes back to its old file changes
the neighbours of the new code beside it, and that new code is filed
elsewhere or gets a file of its own. Of the 2,197 lines of functions filed
differently there, 2,165 are functions whose name the old tree does not
have. No function of the step left the file its name was in.

The heavy steps start from cold trees named by the model stand-in, so their
noise totals hold lines a real tree would not have. The difference between
the two sides counts, the totals do not.

## Tried and dropped

Changed lines against main, replayed from the split:

| variant | 2.1.248 | 2.1.271 + 2.1.275 + 2.1.277 |
| --- | ---: | ---: |
| refusal gone (kept) | −8,337 | −147 |
| refusal gone, and such a statement never counts as new code | −8,337 | −132 |
| refuse only when the old shape was there once | −8,286 | −147 |
| refuse only when the shape is there at least as often as before | −4,812 | −108 |
| the older per-statement rules first, module rules for the rest | −11,077 | +495 |

The second one fails two placement tests. The last one was measured on top of
the kept change. It raises the noise of the three calm steps from 1,762 to
2,488, breaks a layout rule for five statements, and sends module inits to
unrelated files.

## Open

- No real-model run.
