# exp285 — which prior module a module continues, and which prior names are carried

STATUS: BUILT, GATED (`cargo dev check`, all 14 stages, on the tree of the
last code commit) and run on real Claude Code hops with the stub model.
Not merged. Branch `exp285-matcher-seed-leftover-carry`, cut from main at
87272b320. No real-model run was made.

Two jobs. The first one did not turn out as briefed: the modules that got
a fresh file name had been matched to the right prior file, and that file
was taken by another module wearing a wrong init name.

## Totals

Stub runs on the walk's real previous trees
(`/work/walk-2396c85be/up/trees/2.1.N`), main's binary against this
branch's. "Job 1 only" is the binary of the second commit, before the name
rule of job 2.

| | main | job 1 only | both jobs |
| --- | --- | --- | --- |
| 2.1.226 → 2.1.227, changed lines outside `.humanify` | 107,631 | 107,312 | 108,121 |
| of them noise | 2,832 | 2,569 | 2,710 |
| load-order file, changed lines | 2,869 | 2,737 | 2,737 |
| 2.1.259 → 2.1.260, changed lines outside `.humanify` | 137,280 | 137,307 | 137,472 |
| of them noise | 13,580 | 13,580 | 14,126 |
| load-order file, changed lines | 5,064 | 5,132 | 4,790 |
| 2.1.200 → 2.1.202, changed lines outside `.humanify` | 19,309 | (19,299) | 19,935 |
| prior names refused (bindings / distinct names), 200 → 202 | 0 | 0 | 64 / 59 |
| paired statements written to another file, all hops | 0 | 0 | 0 |
| trees that boot and answer a prompt | 1 of 1 tried | not tried | 4 of 4 (three hops, and 2.1.203 on the branch's own tree) |

The "both jobs" column is higher on every hop because a refused name is
then named again, and the stub names it `<input name>Renamed`: each line
that uses it changes once. That is the one-time cost of asking again, in
stub spelling. The (19,299) is the first form of job 1's rule.

There are no bands for these labels. The job 1 difference on 226 → 227 is
explained line by line below; the +27 on 259 → 260 is not explained.

## Job 1: a displaced module

### What was wrong

On 2.1.226 → 2.1.227 six modules were named as new files by main and had
been given a prior file before exp283. For all six the module matcher had
paired the module with the right prior file. The file had no room because
another module's init had been sent there by its NAME.

The naming stage names an init wrapper from its setup body, with every
name masked. Many setup bodies have one shape (`() => {}`, `x = new Map()`,
two `require` lines). When upstream removes or reshapes modules, the
transfer hands a freed init name to a look-alike. exp283's rule "a module
goes where its own init was" then follows that name.

| fresh file on main | its true prior file | who had taken that file |
| --- | --- | --- |
| `src/inlet-valley-orchid-zephyr.js` | `src/forked-skill-files.js` (8 of its statements stayed there) | the PowerShell detection module, whose init was named `initForkedSkillFiles` |
| `src/meadow-delta-kelp-willow.js` | `src/schema-builder/protocol-versions.js` | the keychain lock module, named `initZodSchemaBuilderIndex` |
| `src/zephyr-delta-orchid-orchid.js` | `src/keybindings-file-handler/keybindings-file-handler.js` | a new module named `initKeybindingsFileHandler` |
| `src/growthbook-manager/inlet-zephyr-basin-zephyr.js` | `src/growthbook-manager/growthbook-manager.js` | two modules named by its two prior inits |
| `src/summit-ember-zephyr-ridge.js` | `src/mcp-auth/mcp-auth.js` | a new module named `initAuthCache` |
| `src/birch-tundra-cedar-willow.js` | `src/conversation-resume-manager/auto-mode-gate.js` | a new plugin-state module named `initAutoModeGate` |

The same rule did more harm where no module was displaced. 2.1.227 has no
Dutch zod locale any more; the artifact resource cache's setup body became
empty and took the name. Main, 2.1.227:

```
vendor/zod/module-b5bc5d7c.js:
  function deleteFromMap(eRenamed) {
    (0, cedarTundraJuniperInlet.WaRenamed)().shareStatus.pendingNoticeSlugs.delete(eRenamed);
  }
  var initLocaleErrorNl = (0, moduleInterop.__esm)(() => {
```

That is app code in a zod file, and every `require("../src/artifact-tool-registry/resource-cache.js").initResourceCache()`
line became a `vendor/zod` line. The 18 statements of the module that have
a prior statement stayed in `resource-cache.js`, so the pipeline's own
counter read 0 moved. On this hop 43 modules were filed by such a name
against the matcher; every one shares less than half its statements with
the prior module of that name (the highest is 0.33).

### The rule

One answer to "which prior module does this module continue": the module
match, which now starts from the init pairs.

1. An init whose hash this bundle and the prior each hold once is the
   prior's statement, as before.
2. Any other init is paired by its name only when something of the module
   itself agrees: the module and the prior module that init closed share
   at least half their statement hashes, or another statement of the
   module is, by its own hash, one that prior file held.
3. Every init pair is handed to the matcher as a made match (tier
   `kept-by-init`). No tier offers that prior module to another module,
   the edge tiers read the pair, and a module whose init changed is
   matched among the prior modules no init has taken.
4. The per-file room count is gone.

The second half of point 2 was added after the first run on
2.1.259 → 2.1.260: there a module of 76 statements, cut out of a prior
module of 991, was refused although 20 of its statements had lived in the
init's file, and 361 lines of unchanged input moved.

Branch, 2.1.227: `resource-cache.js` holds its init again, six
`resource-cache.js").initResourceCache()` lines stand in the load-order
file (the prior has five, main none), and none of the six files in the
table exists.

### What it costs

A module that wears a wrong init name and that the matcher cannot pair is
now a new file, named after that wrong name (`src/locale-error-hu.js` for
code that is no locale). Main put it into the prior file of that name.
2.1.227 has 122 files the prior tree does not (main 108); 23 of them hold
an init with a prior name. The fix for those is in the naming stage: do
not hand a departed module's init name to a look-alike. Not built.

### The parity fixtures

`test/parity/wp51-fossil-match.json` is unchanged: with no seeds the
matcher's result is the tiers' alone. In
`test/parity/wp51-split-calls.jsonl`, call 75, seven module statements
read `fossil:kept-by-init` where they read `fossil:unique-signature`; the
assignment is the same.

### Label totals, lines outside `.humanify`, main → job 1 only

| hop | all | noise | kept | real | wiring | input-moved |
| --- | --- | --- | --- | --- | --- | --- |
| 2.1.226 → 2.1.227 | 107,631 → 107,312 | 2,832 → 2,569 | 10,109 → 10,003 | 94,027 → 93,985 | 306 → 397 | 357 → 358 |
| 2.1.259 → 2.1.260 | 137,280 → 137,307 | 13,580 → 13,580 | 9,040 → 9,038 | 110,444 → 110,433 | 1,069 → 1,094 | 1,325 → 1,325 |

`priorPlacement`: paired 37,247 → 37,114 and 57,774 → 57,757, moved 0 on
both hops with both binaries. Fewer are paired because a refused init is
no pair.

## Job 2: a name left minified is not carried

### What was wrong

A binding the model failed on keeps its input name. The next run's
transfer then applied that name over the new build's re-drawn name, and
recorded it as carried, so the sweep did not ask. Real walk, 2.1.200, and
main's stub run of 2.1.202 on it:

```
vendor/sharp/lib/output.js:508:  function Ql4(options) {
vendor/sharp/lib/output.js:838:      avif: Ql4,
```

Branch, same hop (the stub's spelling of "asked and named"; the input
name is `smp`):

```
vendor/sharp/lib/output.js:508:  function smpRenamed(options) {
```

### The rule

- The tree records which names of its named texts are still the input's
  own: `.humanify/layout.json`, `inputNames`. `leftover` is by origin: a
  binding still wears its input name, at most three characters of the
  minifier's alphabet, no real short word, no single letter. `kept` is
  described below.
- `rename::prior_names` answers "may this prior name be applied". The
  validated rename refuses it, reason `prior-leftover`, to every tier that
  applies a prior name: the transfer's tiers, the reconcile of the bundle
  and of each split file against the prior, the carried private-member and
  init names. A vendor file whose prior copy declares a refused name is
  not overwritten with the prior's bytes.
- The refused binding keeps its input name and stays "never asked", so the
  waves and the sweep ask the model about it like new code.
- A binding whose input name is the prior name is left alone. Library code
  the minifier did not rename (`cAs` in node-forge, `def` in zod) is not
  asked about.
- `kept`: a name refused once that the run then arrives at by itself. The
  model gave that name again, or the refused binding ended the run under
  its input name. A kept name is carried from then on, and the list is
  handed from tree to tree. So a real name spelled like a leftover costs
  one question, once.
- The lists hold names, not bindings, because the transfer's evidence is a
  pair of names.
- A previous tree with no record is judged by shape: a minifier token of
  three or four characters (`Ql4`, `h5r`), two characters that are not
  both lower-case letters (`zH`), three letters with a capital after the
  first (`BUe`). Not refused: single letters, constants with an
  underscore, and lower-case short names (`el`, `def`, `buf`).

The stats file counts it in `minifiedLeftovers.priorNames` and per tier in
`transferStats` (`rejected`, `prior-leftover`).

### The proof hop, 2.1.200 → 2.1.202 on the walk's 2.1.200 tree

That tree has no record, so this is the shape rule.

| | main | branch |
| --- | --- | --- |
| renames refused / distinct prior names | 0 | 64 / 59 |
| in the app text (exact-match 32, close-match 1, and votes) | 0 | 40 rows, 36 names |
| LLM calls | 697 | 704 |
| changed names that are still token-shaped | 119 | 96 |
| bindings that kept their input name | 827 | 836 |
| names recorded for the next run: leftover / kept | none | 214 / 2 |

Of the four names exp281 listed, the 2.1.200 tree holds two. `Ql4` is
refused and asked again. `cAs` is node-forge's own name
(`var cAs = forge.util.createBuffer()`); its input name is `cAs`, so it is
left alone. `BUe` and `h5r` are not in this tree.

Of the 36 refused app names, 28 are minifier draws that earlier versions
carried (`owH`, `awH`, `KDH`, `eWi`, `tWi`, `nJe`, …) and 8 are real
names: `BEL`, `ESC`, `STS`, `ZWJ`, `p2s`, `x1`, `y0`, `y1`. In the vendor
bodies the ten names `v0` … `v9` of node-forge's ed25519 are real and
refused too. So on the first hop from this old tree about 18 real names
are asked again, of 59. The other two hops refuse 83 bindings (75 names)
and 66 (61).

Label totals outside `.humanify`, main → branch: all 19,309 → 19,935,
kept 1,187 → 1,747 (`kept-renamed` 940 → 1,500), noise 356 → 426, real
17,694 → 17,690, wiring 61 → 61. The rise is the stub's new spelling of
the refused names.

A second hop, 2.1.203 on the branch's own stub 2.1.202 tree, read the
record (`rule: recorded`): 716 renames refused over 103 distinct names,
127 of them in the app text's transfer tiers, 8 names kept at its end
(2 before), and the tree boots. The count is high because the stub leaves
836 bindings under their input names, and the record lists a name, not a
binding: one listed lower-case name (`acc`, `ie`) refuses every prior
binding of that spelling until the name is kept. A real-model tree lists
far fewer names; how many was not measured.

## Tests

- `place/assign/fossil`: an init wearing another module's name does not
  take that module's file; a name-paired init keeps its file when its
  module is the prior module; a regrouped module keeps its init's file
  when its own statements lived there; every init pair reaches the
  matcher.
- `place/assign/fossil_match`: a seeded pair is recorded first and takes
  its prior module out of the pool; a seed for a taken or missing module
  is skipped.
- `rename/prior_names`: the record's rule, the shape rule, the refusal at
  the validated rename for a transfer tier and for the reconcile, the
  model's own answer applied, a binding already wearing the name left
  alone.
- `naming/driver/fast_test`: a whole naming run with a prior. With no rule
  `Ql4` is carried; with the record or the shape rule it is not and the
  other names of the function still are; kept once, it is carried again.
- `naming/passes/leftovers`, `layout_record`, `finish/vendor_inherit`: the
  record's two lists, the round trip, a prior vendor file with a refused
  name.

No e2e fixture was added. The fixtures' priors do hold leftovers (the stub
leaves some), so every pair now runs the record path, but nothing asserts
on it.

## What this does not show

- No real-model run. The stub names every refused binding, so nothing here
  shows what a model does when asked again.
- The shape rule misses a lower-case leftover of an old tree (`abc`). It
  is carried until a run on a recorded tree lists it.
- The `kept` list is joined by name at the end of the run, not per
  binding. A refused binding left under its input name is kept whether a
  model was asked about it or the ask ran out of retries.
- A prior name offered to the model as a hint is not filtered.
- The naming stage still hands a departed module's init name to a
  look-alike. Job 1 only stops the placement from following it.
- `cargo dev eval neutrality` was not run; both jobs change output.
- The first commit's gate ran on its own tree. The second commit was gated
  together with the third.
