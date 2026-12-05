# exp271 — read Bun 1.4.1's lazy-module helper

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages), measured on
stub runs of one real hop (2.1.286 on the real-LLM 2.1.285 tree of the
exp267 walk) and on cold stub runs of 2.1.286. Not run on a real-LLM
walk. Branch `exp271-bun141-lazy-helper`. Not merged.

## Totals

The hop 2.1.285 -> 2.1.286, stub model, previous binary against this
one. The previous tree was written by a binary that did not read the
helper.

| check | previous binary | this binary |
| --- | --- | --- |
| run exits 0 | yes | yes |
| boot check with prompt | OK (second try, see Findings) | OK |
| lazy modules the bundle is read as | 1,983 | 2,050 (+67) |
| functions: total / close-matched / sent to the model / unmatched / still ambiguous | 131,487 / 1,306 / 1,918 / 1,373 / 855 | the same |
| model requests | 3,496 | 3,497 |
| packages placed under `vendor/` (files) | 279 folders (1,453) | + `jose`, + `@smithy/credential-provider-imds` (1,498) |
| names from the previous tree refused because the code is now library code | 4 | 68 |

The two outputs against each other (without `.humanify`):

| | count |
| --- | --- |
| files that differ (`diff -rq`), of which only on one side | 54, of which 7 |
| lines that differ in files both have | 3,900 |
| lines that differ, new and removed files included | 12,358 |

Diff labels of the hop (all lines / without `.humanify`):

| group | previous binary | this binary |
| --- | --- | --- |
| real | 80,832 / 36,276 | 80,880 / 36,328 |
| kept | 10,095 / 3,995 | 10,121 / 3,995 |
| noise | 74,242 / 451 | 80,542 / 6,587 |
| wiring | 2,415 / 78 | 3,219 / 218 |
| unknown | 5,877 / 165 | 5,901 / 189 |

The extra noise is the cost of the first hop from a tree written before
this change: 3,925 lines moved to another file (was 48), 1,350 renamed
(was 130), 889 printed differently (was 59). Running this binary again
on the same input with its own tree as the previous one changes 8 files
and 20 lines, so the cost is paid once.

Cold stub runs of 2.1.286 (no previous tree):

| check | previous binary | this binary |
| --- | --- | --- |
| run exits 0 | yes | yes |
| boot check with prompt | not run | OK |
| lazy modules | 1,983 | 2,050 |
| files under `src/` | 1,986 | 2,008 |
| files under `vendor/` (lines) | 1,453 (234,645) | 1,498 (237,229) |
| model requests | 306,254 | 306,152 |

## What was wrong

Bun wraps a module that is loaded on first use as
`var init = HELPER(() => { …body… })`. The pipeline finds the helper by
its shape. Bun 1.4.1 (Claude Code 2.1.246 and later) changed the helper:
it has a third parameter that keeps an error thrown by the body, and
every later call throws that error again:

    var vi=(a,c,d)=>()=>{if(a)try{c=a(a=0)}catch(e){d=[e]}if(d)throw d[0];return c};

The shape check knew a third parameter only in esbuild's form, where
the rethrow is the first statement. Bun's form was refused, so each of
the about 67 modules wrapped with it per release was one opaque
statement: its body was not cut into units, it was not a module marker
for the split, and the library index never saw its contents.

Since 2.1.242 the bundle is several chunks and the pipeline links them
into one program with its own two-parameter helper (`__esm`). That one
was always read, which is why most modules were unaffected.

## What was built

1. **The shape check accepts the rethrow anywhere among the thunk's own
   statements** (`twins::fossil`, still the one owner of "is this the
   lazy-init helper"). A three-parameter helper must hold
   `if (third) throw third[0];`, an if on the first parameter and a
   final `return second`. Both esbuild's and Bun's forms pass, raw and
   formatted.
2. **The check is tighter than before on the throw.** It used to ask
   only for an `if (third)` as the first statement; it now asks that
   the if throws `third[0]`.
3. **Tests**: the real minified helper and its formatted form are
   helpers and give modules with import edges; five three-parameter
   look-alikes are not; the unit cutter makes a lazy module with body
   units from the real text; the module grammar names the helper.

Nothing else changed. The helper's own definition is copied to the
output as it is in the input, so the rethrow still happens in the
output. The linker's helper and `.humanify/__bun-runtime.js` are not
involved.

## Findings

- **Two packages are now recognised.** `jose` (41 files, 2,462 lines)
  and `@smithy/credential-provider-imds` (4 files) were inside modules
  the cutter could not open. `src/crypto-helpers.js` went from 2,633
  lines to 486 as the `jose` code left it.
- **On the first hop some module inits land in another file than their
  declarations.** Example: React's symbol module. Before:

      // src/react-element-utils.js
      var initializeReactSymbols = (0, exportDefiner.lazyInitializer)(() => {
        REACT_ELEMENT_TYPE = Symbol.for("react.transitional.element");

  After, the init is in `src/grapheme-utils.js` and writes through the
  other file's exports:

      // src/grapheme-utils.js
      var initializeReactSymbols = (0, exportDefiner.lazyInitializer)(() => {
        reactElementUtils.REACT_ELEMENT_TYPE = Symbol.for("react.transitional.element");

  In the previous tree that init was counted as part of the next
  module (the one whose file is `grapheme-utils.js`), so the new module
  inherited that file name while its declarations stayed where they
  were; the real grapheme module became a new file. Exports with a
  setter under `src/` rose from 28 to 56. The second run on its own
  tree keeps this placement (56 again): it is stable, it does not undo
  itself. The output boots.
- **A cold run does not have that split.** The cold tree has 17 setter
  exports against 1 before; the 16 new ones are one module (React's
  scheduler) whose variables another module writes in the input itself.
  Before, both sat in one file because the scheduler's init was not
  seen.
- **The matching counts did not move**, and one more model request was
  made on the hop.
- **The bundle's helper keeps a model-chosen name.** The linked program
  now holds two recognised helpers, the linker's `__esm` and the
  bundle's own. The step that names the helper `__esm` names one helper
  only and leaves two alone, so the bundle's helper is `lazyInitializer`
  on the hop (carried from the previous tree) and is asked of the model
  on a cold run. The module-name prompts mask every recognised helper
  as `__esm`, so the echo that rule was made for is not expected there.
- **The first boot check of the previous binary's tree failed on the
  prompt half** with a notice about connectors in place of the answer;
  the same tree passed on the second try. Not related to this change.

## Not done

- No real-LLM run. The effect on names (the 67 modules are now named by
  the module step, their bodies asked unit by unit) is not measured.
- The first-hop split of an init from its declarations is not fixed.
  Options: accept it once per walk; start walks at or after 2.1.246
  from a cold tree written by this binary; or teach the file choice to
  prefer the file that holds a module's declarations when the previous
  tree has no module of its own for it.
- The bundle's own helper is not given a pipeline-chosen name. It needs
  a decision on the name, since `__esm` is taken by the linker's.
- Which of the 1,350 renamed lines are `jose` code getting its library
  names was not counted; the examples read are of that kind and of
  names refused because the code is now library code.
- Cold trees of the two binaries cannot be compared line by line: the
  stub's file names shift with the module count (3,744 files exist on
  one side only), so the cold table gives counts.
- Only the 2.1.285 -> 2.1.286 hop was run.
