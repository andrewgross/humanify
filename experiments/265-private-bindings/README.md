# exp265 — class-private members join the one list of names

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages), proven to
change no output on a stub run of a real bundle. Branch
`exp265-private-bindings`. Follows exp264.

## Totals

| check | result |
| --- | --- |
| files that differ, stub run of 2.1.286 on a real 2.1.285 tree, against the exp264 binary | 0 |
| same run, cold 2.1.285 | exits 0 |
| code changed | 13 files, +366 / -99, 125 of the added lines are tests |

This step is meant to change nothing in the output. It moves who
renames a private member, not what the member is called.

## Why

A private member (`#count`) was the only kind of name the pipeline
changed outside its list of names. A side pass picked a name and wrote
it into the text directly. Nothing checked that the name was free, and
none of the matching that carries a variable's previous name could
reach a private member.

## What was built

1. **A private member is an entry in the list of names.** It is kept
   with its `#`, in the scope of its class, with every `this.#count`
   and `#count in x` recorded as a use. A getter and setter of one name
   are one entry.
2. **Renaming one goes through the same checked step as a variable.**
   The step refuses a name the class already has, a name an enclosing
   class's member would hide or be hidden by, and a name that is not a
   legal private name (`#constructor`, a name with no `#`). A variable
   and a private member may share a word; they never collide.
3. **The private-member pass decides as before and applies through
   that step.** A refusal is counted (`privateNames.refused`); the
   real bundle produced none, which the byte-identical output shows.
4. **Callers that mean variables still get variables.** The rename
   ledger and the list of names offered to the model leave private
   members out; a separate query lists a scope's private members.

## Findings

- Adding the case needed a new kind, one registration pass over
  classes and one legality rule. No refactor of the list was needed.
- The pass still reads a matched statement's previous spelling from
  text. That is the next thing to move.

## Open

- Carry a private member's previous name through the matcher's other
  pairings (edited methods, paired classes), measured before any model
  ask.
- Ask the model for a member with no carried name and no name its
  class implies. 134 members of 2.1.286 are numbered today.
- The rename ledger does not record private members.
