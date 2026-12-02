# exp263 — a new copy of a repeated callback keeps the names its copies had

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages), measured on
two real-LLM walks of two hops (2.1.285 -> 286 -> 287) against the last
walk of exp260. Branch `exp263-repeated-copies`. Follows exp262.

## Totals

Changed lines outside `.humanify/`, real-LLM walk, cold first version,
all three walks labelled by the labeller of exp262. "Before" is walk 18.
Walk 19 has the first form of the rule, walk 20 the final one.

| hop | walk | real | kept | noise | wiring | unknown |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 2.1.285 -> 286 | before | 36,176 | 3,416 | 419 | 76 | 153 |
| 2.1.285 -> 286 | walk 19 | 36,155 | 3,413 | 392 | 74 | 153 |
| 2.1.285 -> 286 | walk 20 | 35,979 | 3,417 | 386 | 73 | 151 |
| 2.1.286 -> 287 | before | 42,455 | 2,291 | 522 | 135 | 313 |
| 2.1.286 -> 287 | walk 19 | 42,642 | 2,237 | 619 | 136 | 313 |
| 2.1.286 -> 287 | walk 20 | 42,451 | 2,309 | 484 | 135 | 314 |

- Every version of all three walks boots and every run exits 0.
- Two walks of one pipeline differ by up to about 500 noise lines
  (exp257), so these totals do not show the change. The case it was
  built for does: see below.

## The case

The bundle holds one small callback, `x => x.clear()`, many times.
2.1.286 has 35 copies and 2.1.287 has 38. In walk 18 the previous tree
named 34 of them `timer`; the next tree named 13 `timer` and 24
`memoryCache`, in ten files, though none of those lines changed
upstream.

Every step that pairs identical functions across versions needs the
same number of copies on both sides. With 35 against 38 none of them
could pair the copies whose surroundings had changed, so those went to
the model, which chose another name.

## What was built

A function left without a pair takes the names of its previous copies
when all of these hold:

- it is an arrow function and every name in it is declared inside it;
- the previous version has at least two functions with the same code;
- the previous copies that found no pair all have the same names (when
  every copy found a pair, all of them must agree).

The function gets names only. No pair is recorded for it, so nothing
else in matching changes.

The first form asked every previous copy to agree. One of the 35 copies
had another name, so the rule did not fire (walk 19: still 24
`memoryCache`). That copy had found its pair, so it says nothing about
the ones that had not; the final form leaves it out.

| tree | copies named `timer` | other names |
| --- | ---: | --- |
| walk 19, 2.1.286 | 34 | 1 `obj` |
| walk 19, 2.1.287 | 13 | 24 `memoryCache`, 1 `obj` |
| walk 20, 2.1.286 | 34 | 1 `resource` |
| walk 20, 2.1.287 | 37 | 1 `resource` |

## Findings

- **`moved-file` on the second hop read 30, 118 and 26** in the three
  walks. The rule cannot move a statement to another file, and the
  count came back, so the 118 is the difference between two walks.
- **The stub model does not produce this case.** It names from the
  minified names, so a run of the stub on a tree the real model named
  was used to check the rule before the walk.

## Open

- No counter says how many functions the rule named in a run.
- Functions that are not arrows, or that use a name from outside, are
  left to the model as before.
