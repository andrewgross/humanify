# exp310 — an edited library file keeps its path

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages). Measured without
the model: ten usual steps and three heavy ones. Branch
`exp310-library-paths`, cut from main at 640639154.

## Totals

On the three releases that change many library files, all changed lines fall
by **104,574 (561,726 → 457,152)**. On the eight calm steps they fall
by 2,314 (1.1%), and at 2.1.248 by 4,204 (1.7%). 135 library files that used
to move now stay where they were.

Lines are lines outside `.humanify` (`vendor/` included), labelled by
`cargo dev diff label`.

## What changed

The library index can know a module's package without knowing which file of
it the module is. The module then got a path made from its own content
(`vendor/<package>/module-<hash>.js`), so any edit moved it. The pairing by
content, which keeps other edited modules in place, never looked at it,
because the index had already named it.

Such a module may now be paired too, and takes the name, file and identifier
of the module it pairs with. Two limits: the file must be of the same
package, and a module the index places in an exact file goes to that file.

## Gates

| gate | result |
| --- | --- |
| `cargo dev check` | all 14 stages passed (`census:clones` REVIEW, advisory) |
| exit codes, 13 steps | all 0 |
| boot (`--version`), 13 steps | all ok |
| `cargo dev layout check`, 13 steps | every rule holds |
| the eight steps with no such module | trees byte-identical to main's |
| each kept file against every old library file | its own old text is the closest for 135 of 135 |

## Results

No model, main → exp310:

| step | all changed lines | of these in `vendor/` | files that stay |
| --- | --- | --- | ---: |
| 2.1.252 → 2.1.257 | 216,767 → 178,773 | 77,467 → 39,505 | 15 |
| 2.1.268 → 2.1.269 | 157,280 → 100,700 | 66,449 → 9,899 | 108 |
| 2.1.284 → 2.1.285 | 187,679 → 177,679 | 26,399 → 16,399 | 8 |
| 2.1.247 → 2.1.248 | 245,797 → 241,593 | 17,542 → 13,338 | 3 |
| 2.1.276 → 2.1.277 | 42,218 → 39,904 | 2,376 → 62 | 1 |
| the other seven calm steps | 170,869 → 170,869 | 297 → 297 | 0 |
| 2.1.248 → 2.1.250 | 1,799 → 1,799 | 8 → 8 | 0 |

The heavy steps start from cold trees made without the model by main's
binary. The others start from exp308's walks. The model stand-in builds names
from the minifier's, which change with every release, so the heavy steps'
totals hold lines a real tree would not have: 86% to 88% of their lines
labelled `renamed` carry a stand-in name. Both sides of each comparison hold
them. The difference between the sides counts, the share does not.

## Open

- The noise of the heavy steps is not known: reading it needs starting trees
  the real model named.
- No real-model run. The model is never asked for these modules' names.
