# exp264 — a numbered private member keeps its number

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages), measured with
the stub model on the trees of the last real-LLM walk of exp263
(2.1.285 -> 286 -> 287). Branch `exp264-private-numbers`. Follows
exp263.

## Totals

Lines that mention a numbered private member (`#field3`, `#method1`),
compared between a tree and the tree before it with every other name
set aside. "Before" is the walk's own next tree; "after" is this
binary run on the same previous tree.

| hop | run | lines that went | lines that came |
| --- | --- | ---: | ---: |
| 2.1.285 -> 286 | before | 18 | 51 |
| 2.1.285 -> 286 | after | 8 | 41 |
| 2.1.286 -> 287 | before | 14 | 34 |
| 2.1.286 -> 287 | after | 3 | 23 |

- About 20 changed lines fewer on each hop. Both runs exit 0 and boot,
  the prompt check included.
- No real-LLM walk was run. Private members are named without the
  model, so the model does not affect these lines.

## The case

A class's private member with no better name is named by its place
among the class's private members: the fifteenth field is `#field15`.
Between 2.1.285 and 2.1.286 upstream added two private fields near the
top of one class, and every numbered field below them changed name
(`#field15` -> `#field17`, `#field22` -> `#field23`) on lines upstream
had not touched.

## What was built

With a previous version, a private member first takes the name it had
there. Its previous name is read from its uses inside functions the
matcher paired exactly: the two functions have the same code, so each
`#name` in one stands where a `#name` stands in the other. A member
takes the name when all such uses had one name, no other unnamed
member of the class had it, and the class may take it. Every other
member is named as before.

The run's statistics count these members (`privateNames.carried`).

## Findings

- **The first size given for this was wrong.** 255 and 50 changed
  lines mention a numbered member, but most of them are edits. The
  lines that changed only by the number are about 20 per hop.
- **About one private member in ten is numbered** (134 of 1,328 in
  2.1.286; 1,039 keep the name the input has and 155 take a name from
  their class).

## Open

- A member used only in functions that changed has no previous name
  to read and is numbered by its place.
- Private members are still outside the matching and naming the rest
  of the code goes through: they are never matched one to one, and the
  model is never asked about them.
