# exp313 — React cache slots have names

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages). Two full runs
without the model; the other steps by applying the rule to finished trees.
Branch `exp313-named-cache-slots`, cut from main at 23c8258c5.

## Totals

- Five ordinary releases in a row: **12,778 fewer changed lines (124,119 →
  111,341, −10.3%)**.
- Four code-split steps named by the real model: 15,282 fewer (401,404 →
  386,122, −3.8%).
- The format change at 2.1.248: 5,264 fewer (−2.3%).

Lines are those of `diff -rN` without `.humanify`.

## What changed

The React compiler keeps a component's values in an array and numbers the
slots in written order, so one more cached value renumbers every later slot.
The written files now name them:

```diff
- let memoCache = (0, srcMemoCache.useMemoCache)(3);
+ let slot = { close_onDone: 0, close: 1, empty: 2 }, memoCache = (0, srcMemoCache.useMemoCache)(3);
- if (memoCache[0] !== onDone) {
+ if (memoCache[slot.close_onDone] !== onDone) {
```

A slot that holds a result has the name of the variable it is read into. A
slot that holds a value to compare has that name and the value's. The table
holds the compiler's own numbers, so the program does what it did.

The names go on after everything else, in the written files only. The named
text keeps the numbers, and a tree read as the previous release gets its
numbers back first, so matching, naming and placement never see a slot name.
A file is left alone when its numbers would not come back exactly.

## Gates

| gate | result |
| --- | --- |
| new tests, before the change or with the hook off | failed, as they should |
| `cargo dev check` | all 14 stages passed |
| two full runs from trees with named slots, against the runs without the rule | the same files once the numbers are back (4,662 and 4,707) |
| exit codes, boot (`--version`), layout check, both runs | all ok |
| rule applied to finished trees and read back | exact on all trees checked, up to 5,083 files |
| components in the 2.1.277 tree | 1,071 of 1,071 have a table |

Booting with `--version` does not render a component. That the components
behave the same rests on the table holding the same numbers.

## Results

| step | before | after | |
| --- | ---: | ---: | ---: |
| 2.1.273 → 2.1.274 | 33,721 | 30,173 | −10.5% |
| 2.1.274 → 2.1.275 | 46,437 | 41,177 | −11.3% |
| 2.1.275 → 2.1.276 | 1,589 | 1,589 | 0 |
| 2.1.276 → 2.1.277 | 40,059 | 36,125 | −9.8% |
| 2.1.277 → 2.1.278 | 2,313 | 2,277 | −1.6% |
| 2.1.247 → 2.1.248 | 233,502 | 228,238 | −2.3% |
| 2.1.252 → 2.1.257, real names | 145,234 | 139,252 | −4.1% |
| 2.1.260 → 2.1.261, real names | 29,076 | 27,740 | −4.6% |
| 2.1.268 → 2.1.269, real names | 70,642 | 68,116 | −3.6% |
| 2.1.284 → 2.1.285, real names | 156,452 | 151,014 | −3.5% |

The table is on one line. One name a line cost about 700 to 900 changed lines
more on each of two steps in a prototype and made the tree 28,000 lines
longer.

The first run from a tree without tables changes the lines of all 1,071
components once.

## Open

- No real-model run of the pipeline with the rule. The model is not asked
  anything new.
