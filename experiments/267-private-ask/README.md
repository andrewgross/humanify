# exp267 — the model names the private members no rule can name

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages), measured on a
real-LLM walk 2.1.285 → 2.1.286 → 2.1.287 (cold, no cache). One fix
made after the walk (a previous name that is also a global is now
carried) is covered by tests and a stub run, not by a second walk.
Branch `exp267-private-ask`. Follows exp266.

## Totals

Private members, per version of the walk:

| | 2.1.285 (cold) | 2.1.286 | 2.1.287 |
| --- | ---: | ---: | ---: |
| members | 1,314 | 1,328 | 1,344 |
| keep a previous name | 0 | 1,313 | 1,327 |
| named by a word the class implies | 521 | 6 | 12 |
| named by the model | 793 | 9 | 5 |
| numbered (`#field3`) | 0 | 0 | 0 |
| renames refused | 0 | 0 | 0 |
| model requests for them | 176 | 5 | 3 |

Before this change the same walk numbered 793, 134 and 86 members. No
tree of this walk holds a numbered private name.

The walk against the previous one (same versions, previous binary):

| | previous walk | this walk |
| --- | ---: | ---: |
| runs that exit 0 and boot | 3 of 3 | 3 of 3 |
| changed lines, both hops | 85,699 | 85,840 |
| real | 78,430 | 78,530 |
| kept | 5,726 | 5,722 |
| noise | 870 | 903 |
| wiring | 208 | 213 |
| unknown | 465 | 472 |

Two cold walks never agree to the line, and nobody has measured how far
apart two of the same commit land, so the 33 lines of noise are not a
finding either way. What can be counted exactly: across both hops, 4
changed lines differ from their previous version only by a private
member's name, all from one member (see "The flaw the walk showed").

## What was built

A private member with no previous name and no word its class implies
is put to the model. The question is the one that names top-level
variables: the member's declaration, the statements that assign it and
the statements that use it. One class's unnamed members go in one
request, ten at most, with the class's other private names listed as
taken.

The existing leftover-naming pass sends the requests, checks the
answers, asks again when an answer collides, and applies the names
through the one validated rename. There is no second set of ask code.
A member the model does not name gets its number, as before.

The order is now: previous name, word the class implies, model, number.

## What the names look like

The same class fields in the cold 2.1.285 tree, previous walk and this
one:

| previous walk | this walk |
| --- | --- |
| `#field1;` | `#optionsProvider;` |
| `#field13 = null;` | `#savePayload = null;` |
| `#field4 = null;` | `#latchClearHandler = null;` |
| `#field15 = null;` | `#prevRequest = null;` |
| `#field2 = Object.create(null);` | `#chainStartTimes = Object.create(null);` |

## The flaw the walk showed

One member of unchanged library code changed name on the first hop:
`#crypto` became `#cryptoUtil`. The step that carries a previous name
used the rule for variables, which refuses the name of a global, so it
dropped `crypto` and the member was asked about again. A private name
cannot hide a global, and the rename itself already allowed it.

Fixed after the walk: one rule (`is_valid_private_word`) now decides a
legal private name for a carried name, a derived word and a model
answer. Two tests were written failing first.

## Findings

- The model named every member it was asked about; none fell back to a
  number in any of the three runs.
- Model names carry to the next version like any other name: of the
  1,328 members of 2.1.286, 1,313 keep their previous name, the same
  count as with numbers.
- The members asked on a hop are the new ones and the ones in rewritten
  classes, 9 and 5.
- A cold run names a private member afresh, so two cold runs of one
  version differ in these names. That is accepted: a hop keeps them.

## Not done

- No second walk after the `#crypto` fix.
- Private members are still decided by their own pass beside the
  naming waves; folding it in is the next step.
