# exp266 — unchanged lines of an edited method line up when they use a private member

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages), measured on a
stub run of one real hop (2.1.286 on the real-LLM 2.1.285 tree of the
last walk). Not yet measured on a real-LLM walk. Branch
`exp266-private-carry`. Follows exp265.

## Totals

Private members of 2.1.286 (1,328; 14 more than 2.1.285 has):

| | before | after |
| --- | ---: | ---: |
| keep a previous name | 1,305 | 1,313 |
| named from scratch | 23 | 15 |
| renames refused | 0 | 0 |

Output of the same run, before against after:

| check | result |
| --- | --- |
| run exits 0, boot check with prompt | yes |
| source files that differ | 2 |
| changed lines | about 50 |
| local variables that now keep their previous name | 8 |
| local variables that stopped keeping it | 1 |
| private members whose name changed | 0 |

The diff labels of the hop move by under 15 lines in any group. The
stub model gives a variable with no carried name a placeholder, so the
line count says which names carry, not what a real run's diff saves.

## What was wrong

When a function was edited upstream, the matcher lines up its unchanged
lines with the previous version's and carries the names in them. It
compared private names letter for letter. The minifier re-letters
private members on every build, so a line such as
`this.#a.set(e.uuid, t)` never lined up with its previous version, and
neither the private member nor the locals in that line could carry.

## What was built

1. **A private name is a numbered slot when lines are lined up**, by
   first use in the line, the way a local is. The similarity measure
   over a binding's content ignores private names.
2. **A private member takes the name its uses had in those lines.** The
   rule of exp264 stands: all its uses must agree on one name, and no
   other unnamed member of the class may claim it.
3. **The stub runner writes the run's stats file**, which holds the
   private-member counts above.

## Findings

- Every private member that 2.1.285 already had now keeps a previous
  name, within one: 15 are named from scratch and 14 are new.
- The one local that stopped carrying (`apiError`) is a tie. Upstream
  merged two near-identical error blocks into one; with both blocks
  lining up, the variable has two previous names and the carry declines.
- No private member changed name, because numbered names were already
  stable on this hop. The carry matters once names come from the model.

## Open

- A real-LLM walk to confirm the effect on locals.
- Ask the model for members with no carried name and no name the class
  implies (793 on a cold 2.1.285).
- The rename ledger does not record private members.
