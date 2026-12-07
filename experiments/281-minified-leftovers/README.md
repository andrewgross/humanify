# exp281 — minified names left in the output

STATUS: BUILT, GATED (`cargo dev check`, all 14 stages, before each of the
commits) and run on real Claude Code bundles with the stub model. Not
merged. Branch `exp281-minified-leftovers`, cut from main at 6d63922f3.
No real-LLM run was made: a walk had the LLM server.

The goal is an output tree with no name the minifier chose. An earlier
scan of three real-LLM trees (2.1.91, 2.1.200, 2.1.270) found five kinds
of leftover. This branch removes four of them, explains the fifth, and
adds a count to the run's stats so the next one is seen.

## Totals

Leftovers in Claude Code 2.1.200, cold, stub model, main's binary
(6d63922f3) against this branch's:

| kind | main | branch |
| --- | --- | --- |
| names nothing declares (free `module`, dead code) | 7 names, 26 uses | 0 |
| vendor files left as one raw line | 11 | 0 |
| text assets with two minified parameters | 29 of 29 | 0 of 29 |
| class expressions named by the class-name rule | 53 | 376 |

The same counts hold on the hop to 2.1.202 (7 names and 11 files on main,
0 and 0 on the branch). Every tree boots (below).

The stub model cannot show the class-name result as a count of leftovers:
it leaves about 7,400 names of its own on this bundle (its answers
collide), and a class whose owner the stub left unnamed has nothing to
take a name from. The real-LLM trees are where the kind was counted: 51
class names at 2.1.200, 28 at 2.1.270, every one a three-letter name
without a digit.

## What each change does, with real lines

### 1. Names nothing declares get a fixed name

Bun rewrites an ES module's free `module` to a renamer name that no scope
declares, and draws a new one every build. 2.1.200 and 2.1.202, main:

```
_msRenamed = TmsRenamed && typeof tun == "object" && tun && !tun.nodeType && tun;
_msRenamed = TmsRenamed && typeof Kur == "object" && Kur && !Kur.nodeType && Kur;
```

Branch, both versions:

```
_msRenamed = TmsRenamed && typeof unbound1 == "object" && unbound1 && !unbound1.nodeType && unbound1;
```

Code after a `return` can also read variables whose declarations the
minifier dropped (`if (o && o.searchCount > 0) { r.push(...) } o = null;`
in the chat UI). That code is kept and its names become `unbound1`,
`unbound2`.

The rename happens on the formatted text before the function graph is
built, because the match key keeps free names as written. It is the only
rename that rests on a list of globals, so it needs all of this:

- the name is at most 3 characters of the renamer's alphabet;
- no scope of the whole program declares it;
- it is not a known global of any host;
- every use is in unreachable code, or is part of the free-module test
  (`typeof N == "object" && N && !N.nodeType && N`), or sits behind a
  `typeof N` test of the same name inside the same function;
- with only a `typeof` test, the name is not one a library or host
  installs (`$`, `_`, `L`, `Q`, `io`, `wx`, `fs`, …);
- an assignment to it is in unreachable code.

A name that fails one of these is left and counted. The stats file lists
every rename with its evidence (`unboundNames.renamed`) and every name
left with why (`unboundNames.left`). On 2.1.200: 3 by the free-module
test, 4 unreachable, 0 left.

Numbers start again in each function, innermost function first, so a
function's names depend on nothing outside it. Two names in one function
get two numbers. The name is never rewritten to `module`: in the emitted
CommonJS file that would switch on lodash's `freeModule.require` path.

Two judgement calls to review:

- `_` alone behind a `typeof` test is left (lodash installs it). In the
  free-module test or in dead code it is renamed. 2.1.270 has exactly that
  case (`typeof _ == "object" && _ && !_.nodeType && _`), which the
  free-module evidence covers.
- A use inside a closure is not covered by a `typeof` test outside it.

### 2. Vendor bodies with a lone surrogate are named

`"\uD800"` used to make `naming::vendor_bodies` skip the whole body,
because the ESTree JSON reader could not carry it. The reader was fixed
earlier; the skip is gone. A test holds a string, a template, a regex
class and a tagged template through the format, the naming and a second
run that reads the first as its prior.

### 3. Text assets get `exports, module`

Before:

```
exports.f = __commonJS((m2J,bJT)=>{bJT.exports=`#!/usr/bin/env node
```

After:

```
exports.f = __commonJS((exports, module) => {
  module.exports = `## Environment
```

Applied only to the shape the asset rule already requires: a factory of
two plain parameters whose whole body is `<module>.exports = <text>`.

### 4. Bodies with an over-long line are formatted and named

A body with a line over 20,000 characters (highlight.js keyword tables,
parse5) was left raw because no prompt could hold the line. Now the body
is formatted and named, and the prompt is cut instead: the one function
every naming prompt passes through shows an over-long line as its first
2,000 and last 500 characters, plus 200 characters each side of a name
the prompt asks about, with `… [N characters omitted] …` in each gap. A
prompt with no such line is returned byte for byte. Prompts of app code
that hold an over-long line change too.

2.1.200 vendor body naming: main `1594 bodies (1583 rewritten, 11 left as
extracted {"lone-surrogate": 5, "long-line": 6})`, branch `1594 bodies
(1594 rewritten, 0 left as extracted)`.

### 5. Class expressions, and the stray locals

Diagnosis: `CliUserError = class Fcn extends Error {}` kept `Fcn` because
the class-name rule took its candidates from the minted walk, and that
walk's shape rule leaves out three-letter names without a digit (they
read like words). Every surviving class name was one of those.

Fix: a class expression's inner name of at most three renamer characters
(no real short word) takes its owner's name when the owner is descriptive
and is not `exports` or `default`:

```
CliUserError = class CliUserError extends Error {};
```

This also covers a name carried from an older version, since the rule
reads the name, not where it came from.

The stray locals are diagnosed and NOT fixed. In the real-LLM trees they
are of two sorts:

- real names that look minified (`_Pr = "Provider"` in the AWS SDK, `p2s`
  in jose, `x86`): no leftover;
- a name the model failed to replace once and that every later version
  then carried (`Ql4` in vendor/sharp/lib/output.js since 2.1.91, `BUe`,
  `cAs`, `h5r`). The stub names `Ql4`, so the pipeline does ask about it;
  the previous version's name is then applied as if it were a real name.
  A fix needs the previous run's list of leftovers in its tree so the
  transfer can refuse them; that is a larger change.

Names frozen by a direct `eval` (vendor/long) stay, by design.

### 6. A count in the stats

`minifiedLeftovers` in the stats file counts by origin: the shipped text
is a pure rename of the formatted input, so a binding with the same name
on both sides kept its input name. It is counted when the name is short
enough to be the renamer's, under one of:

- `notRenamed` — no declared reason;
- `evalFrozen`, `neverRenameList`, `placeholder` (`_`, `$`);
- `unboundEvidenceShort` — unbound names left (change 1);
- `vendorBodyUnformatted` — bodies the formatter refused.

`tokenShapedNewNames` counts a changed name that still has the token
shape. That one is by shape: a carried leftover's origin is in the
previous run.

e2e holds `notRenamed` for a fixture that declares it (the new
`bun-unbound` fixture: 0). It is not a gate on every fixture: the stub
leaves 173, 52, 170 and 2 names on `bun-chunk-assets`, `bun-chunk-order`,
`bun-chunks` and `bun-cjs-app` (`r$1`, `$0`), which nobody has looked at.
To make it a gate: explain those four, declare each fixture's number, and
fail a fixture without one.

## Proof runs

Stub model, library index 4736dcfa, own packages from pairs.json. Each
binary ran 2.1.200 cold, then 2.1.201 and 2.1.202 with its own 2.1.200
tree as the previous tree.

Hop labels (`cargo dev diff label`):

| hop | binary | changed | real | kept | noise | wiring | unknown |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.200 → 2.1.201 | main | 2,503 | 2,500 | 0 | 0 | 0 | 3 |
| 2.1.200 → 2.1.201 | branch | 2,503 | 2,500 | 0 | 0 | 0 | 3 |
| 2.1.200 → 2.1.202 | main | 129,572 | 33,510 | 3,955 | 91,573 | 421 | 113 |
| 2.1.200 → 2.1.202 | branch | 129,554 | 33,510 | 3,937 | 91,573 | 421 | 113 |

2.1.201's input is 23 bytes longer than 2.1.200's and the minifier drew
the same names, so that hop cannot show a difference. 2.1.202 redraws them: the 18
lines the branch no longer reports are the lines of change 1 (`kept-renamed`
1,898 → 1,880). There are no bands for these labels; the 18 lines are
identified by reading them, not by the totals.

Boot (`cargo dev boot-gate`): 2.1.200, 2.1.201 and 2.1.202 trees of both
binaries all `BOOT GATE: OK (--version true, -p true)`.

Split era (2.1.270 → 2.1.271): not in this write-up; the runs had not
finished when it was written.

## What was not verified

- Nothing ran with the real model. The class-name change, the cut prompt
  and the newly named vendor bodies are untested for naming quality.
- The first hop from a tree made by an older binary: its free names
  differ (`tun` against `unbound1`), so those functions are unmatched once.
- The unbound rule on a bundle other than Claude Code and the fixture.
- Whether a host defines a short global missing from both lists.
- The leftover count is read at the end of the naming stage; renames made
  after the split are not in it.
