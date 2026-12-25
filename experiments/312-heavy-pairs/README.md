# exp312 — the heavy steps, scored with the real model

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages). Two cold
real-model runs of one commit (8cd0f22fb). Branch `exp312-heavy-pairs`, cut
from main at ebb98e80d.

## Totals

- Noise is **1.6%** of the changed lines on the code-split steps (6,462 of
  400,790; the second run: 6,460 of 400,735).
- Two runs of the same commit differ by 55 changed lines and 2 noise lines in
  total. On a single step they differ by up to 248 changed lines and 98 noise
  lines.

Lines are lines outside `.humanify` (`vendor/` included), labelled by
`cargo dev diff label`.

## What changed

- The eval scores three more steps: 2.1.252 → 2.1.257, 2.1.268 → 2.1.269 and
  2.1.284 → 2.1.285. `--pairs` picks some of the nine.
- The report said the number of functions sent to the model must be equal
  between two runs of one commit. It need not be. A function with several
  look-alikes in the old tree takes their names only when they all have the
  same ones, and the model named that tree. The text is corrected.

## Gates

| gate | result |
| --- | --- |
| `cargo dev check` | all 14 stages passed |
| exit codes, both runs | all 0 |
| boot, both runs | ok |
| functions total, close-matched, unmatched, ambiguous | equal in both runs on all four steps |

## Results

Run 1 / run 2:

| step | all changed lines | real | noise |
| --- | --- | --- | --- |
| 2.1.252 → 2.1.257 | 145,084 / 145,302 | 125,508 / 125,936 | 3,595 / 3,497 |
| 2.1.260 → 2.1.261 | 29,004 / 29,038 | 27,133 / 27,078 | 301 / 353 |
| 2.1.268 → 2.1.269 | 70,542 / 70,483 | 63,218 / 63,175 | 903 / 863 |
| 2.1.284 → 2.1.285 | 156,160 / 155,912 | 143,728 / 143,521 | 1,663 / 1,747 |
| total | 400,790 / 400,735 | 359,587 / 359,710 | 6,462 / 6,460 |

The noise by cause:

| cause | run 1 | run 2 |
| --- | ---: | ---: |
| `renamed` | 1,409 | 1,855 |
| `moved-file` | 1,381 | 1,174 |
| `reshaped` | 1,182 | 1,261 |
| `renamed-by-change` | 1,055 | 768 |
| all others | 1,435 | 1,402 |

Single causes move far more between the runs than the noise as a whole:
`renamed` by 446 lines, `renamed-by-change` by 287 the other way. A gain read
from one cause in one run proves little.

The runs without the model showed about 25,000 noise lines at 2.1.269 and
19,000 at 2.1.285. With real names it is about 900 and 1,700: the rest came
from the stand-in names.

## Open

- Two runs give a lower bound of the spread, not a band.
- All nine pairs have not been run together. The four code-split pairs took
  137 minutes each time.
- 2.1.257 has 5,312 `unknown` lines, more than its noise.
