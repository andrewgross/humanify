# exp268 — private members are read from the one list of names, and named before the prompts

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages), checked on a
stub run of one real hop (2.1.286 on the real-LLM 2.1.285 tree of the
exp267 walk). Not run on a real-LLM walk: the change moves no naming
decision, only what the prompts show. Branch `exp268-private-fold`.
Follows exp267.

## Totals

The same hop, previous binary against this one:

| check | result |
| --- | --- |
| run exits 0, boot check with prompt | yes |
| private members: kept / carried / from the class / asked / numbered | 1,115 / 198 / 6 / 9 / 0, unchanged |
| private members whose name changed | 0 |
| variables whose name changed | 0 |
| output lines that differ | 28, all one new file's name |

The one difference is the name the stub model gives a new file. The
stub makes that name from the prompt's text, and the prompt now shows
the private members under their names.

Code: the private-member module went from 700 lines to 619, and no
longer walks classes on its own.

## What was wrong

The private-member pass ran at the very end, after every model request.
So on any run, each prompt about a method showed its class's private
members under the minifier's letters (`this.#a.set(k, v)`), even when
the pipeline already knew the name (`#map`). It also found classes,
members and their uses with its own walk of the code, a second copy of
what the list of names already holds.

## What was built

1. **Members come from the list of names.** The classes, their private
   members and every use are read from the rename state. The pass's own
   class walk and use resolver are gone.
2. **Known names are applied before the first prompt.** The previous
   name and the word the class implies need no model, so they are set
   before any request is built. A prompt now reads
   `this.#map.set(k, v)`.
3. **The model and the number stay last.** A member still unnamed is
   asked about after the other names are in, so the code the ask shows
   has its names. A member the model does not name gets a number.

## Findings

- The names decided are the same, member for member, on the real hop.
- A test written failing first holds the new order: a method's prompt
  shows the class-implied private name and never the letter.

## Not done

- No real-LLM walk. Prompts with better names should help the model a
  little, but one walk cannot show an effect that small.
- The model ask for private members is still its own call beside the
  ask for leftover variables; they share all code but not one call.
