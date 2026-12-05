# exp269 — one ask for leftover variables and unnamed private members

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages), checked on a
stub run of one real hop (2.1.286 on the real-LLM 2.1.285 tree of the
exp267 walk). Not run on a real-LLM walk. Branch `exp269-one-ask`.
Follows exp268.

## Totals

The same hop, previous binary against this one:

| check | result |
| --- | --- |
| run exits 0, boot check with prompt | yes |
| output files that differ | 0 |
| output lines that differ | 0 |
| private members: kept / carried / from the class / asked / numbered | 1,115 / 198 / 6 / 9 / 0, unchanged |
| model requests for private members | 5, unchanged |

## What was wrong

The leftover-naming pass asked the model in two separate calls: one for
variables no earlier step named, one for private members. They shared
their code but ran at different times. On a version hop the variable
call waits until the output has been lined up with the previous
version's text; the private call did not wait.

## What was built

1. **A private member that is still unnamed is a target of the one
   call**, beside the leftover variables. On a first run that call runs
   before the output is written; on a hop it runs after the line-up,
   for both kinds.
2. **The number comes after that call.** A member the model does not
   name gets its number (`#field2`) wherever the call ran.
3. **The separate entry point is gone**, with the hand-over between the
   private-member step and the ask.

## Findings

- On the real hop the output is byte for byte the same. The nine
  members asked about are in new or rewritten classes, so asking later
  shows the model the same code.
- The count of names the leftover pass gave (`swept`) now includes
  private members: 13 on this hop, of which 9 are private.

## Not done

- No real-LLM walk: the stub run shows the same requests are made, and
  a walk could not resolve a difference this small.
- If a hop's output fails its validity check, the late call does not
  run, so an unnamed private member keeps the minifier's letter in that
  (already failed) run instead of a number.
