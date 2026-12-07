# exp278 — a function called at load ran before its file's requires

STATUS: BUILT, GATED (`cargo dev check`, all 14 stages) and proven on the
real failing hop with the stub model. Not merged. Branch
`exp278-boot-cycle`, cut from main at 6d63922f3.

## Totals

| | |
| --- | --- |
| walk trees that did not boot (2.1.285 to 2.1.314; 297, 298 and 313 are not in the walk) | 27 of 27 |
| distinct errors among them | 1 (same message, same eight-file load stack) |
| stub run of 2.1.285 on the real 2.1.284 tree, walk binary | does not boot, same error |
| the same run, this branch's binary | boots (`node`, `bun`, and the boot gate with a prompt) |
| files that differ between those two trees | 8 of 7,216 |
| lines that differ | 486: 242 require lines became first-use lines, and one entry line moved |
| control, 2.1.284 on the real 2.1.283 tree (boots with both binaries) | 7 files and 478 lines differ: the same hazard, hidden there by the entry order |
| code | 1 new module (`emit/cjs/call_needs.rs`), 4 tests, 1 row of `docs/responsibility.md` |

## The rule that was broken

A function that is called while the tree loads needs its own file's
requires to have run, and the files it reads values from to have run their
bodies.

The owner is the runnable emit's load simulation, `emit::cjs`
`Plan::load_order_hazard` with `Plan::settle_load_order`. It replays Node's
load of the tree from the entry and looks for a body that reads a file
still in its header. It let every read of a hoisted function pass, because
a function declaration is readable before its file's first line runs. That
is true for reading it. It is not true for calling it.

## What happened, with the real lines

The 2.1.285 walk tree fails on its first line of real work:

```
ReferenceError: Cannot access 'hexIdValidator' before initialization
    at getSessionIdentity (src/session-manager/session-manager.js:2256:75)
    at src/path-normalizer.js:145
    at src/agent-context.js:21
    at src/anthropic-transport.js:39
    at src/anthropic-gzip-manager.js:18
    at src/artifact-tool-registry/artifact-deployer.js:359
    at src/session-manager/session-manager.js:666
    at src/hex-id-validator.js:11
    at index.js:7
```

Read from the bottom. The entry requires `hex-id-validator.js`. Its header
requires `session-manager.js`, whose header requires `artifact-deployer.js`
at line 666, and so on down to `path-normalizer.js`. None of these files
needs the next one at load: each uses it only inside functions. But
`path-normalizer.js` runs this at load:

```js
// src/path-normalizer.js:145
var sessionIdentityData = (0, sessionManager.getSessionIdentity)();
```

`getSessionIdentity` is a function declaration, so the call works even
though `session-manager.js` is still at line 666 of its header. Its body
then reads a require binding that is declared eleven lines further down:

```js
// src/session-manager/session-manager.js
666: const artifactDeployer = require("../artifact-tool-registry/artifact-deployer.js");
677: const hexIdValidator = require("../hex-id-validator.js");
...
2256:   if (... && typeof hexIdValidator.fsModule.realpathSync === "function") {
```

Line 677 has not run, so the read throws. Had it run, the read would still
have failed: `hex-id-validator.js` is also still in its header, and its
`fs` variable is not assigned yet.

### What changed between 2.1.284 and 2.1.285

Only the entry order. Every require line in the stack above is in the
2.1.284 tree too, and `hex-id-validator.js` is the same 33 lines in both.

```
2.1.284 index.js:1114   require("./src/hex-id-validator.js");
2.1.285 index.js:7      require("./src/hex-id-validator.js");
```

In 2.1.284 the entry loaded `vendor/lodash-es/module-6e7b02dd.js` first,
which loaded `path-normalizer.js` directly, with `session-manager.js`
fully loaded before the call. Proof that the entry line is the whole
difference: a copy of the 2.1.284 tree with that one line moved from 1114
to 7 fails with the same error.

The line moved because of the entry-order rule (`emit::entry_order`): the
entry keeps the previous tree's order unless Node would then run the
files' load-time effects in another order than the bundle's, and the entry
lines that disagree go back to their bundle places. On 2.1.285 the two
orders disagreed on the very first effect
(`vendor/@modelcontextprotocol/client/module-ac42fcc1.js` against
`src/mcp-client-core/ajv-core.js`), so `hex-id-validator.js`, which holds
the bundle's first statements, went back to the top. That rule did its
job. The bundle-order entry had been unsafe for this placement all along,
and the previous tree's order had been hiding it.

The neighbour-run rule, the lazy-helper change and the hex-id code are not
the cause. No statement changed file between the two trees in this stack.

### Why 2.1.315 boots

By luck. On 2.1.315 the simulation found a hazard of the kind it already
knew (a load-time read of a value in a file still in its header) on a load
stack that happened to include `session-manager.js` and
`artifact-deployer.js`. Its fix for that stack is to make those files load
their lazily used files on first use, which also cut the chain above:

```js
// 2.1.314 src/session-manager/session-manager.js:806
const artifactDeployer = require("../artifact-tool-registry/artifact-deployer.js");
// 2.1.315 src/session-manager/session-manager.js:808
const artifactDeployer = new Proxy({}, { get: (_, k) => require("../artifact-tool-registry/artifact-deployer.js")[k], ... });
```

`hex-id-validator.js` is still at entry line 7 in 2.1.315.

## The fix

`emit/cjs/call_needs.rs` works out, for every call a file makes at load,
which files that call needs loaded:

- the file that holds the called function, past its header, when the
  function's body reads any other file (the read goes through a require
  binding);
- the file that declares each value the body reads, with its body run;
- the same for every function that body calls, and so on.

The simulation treats such a need on a file still in its header as a
hazard, exactly like a value read, and settles it the way it already
settles those: every file on that load stack loads its lazily used files
on first use. A tree with no hazard is written byte for byte as before.
When there is nothing left to defer, the emit declines and the run fails
with `load-order hazard: <reader> reads <read> at load before its body
runs`, as it already did for value reads.

What counts as a call: a top-level binding in callee position (`f()`,
`new F()`, a tagged template). It runs the functions written one level
deep in the statement that declares the binding. Not followed: a function
stored at load and called later, a method called through its object, a
callback handed to another function.

After, the same lines in the stub tree made by this branch's binary:

```js
// src/session-manager/session-manager.js
const artifactDeployer = new Proxy({}, { get: (_, k) => require("../artifact-tool-registry/artifact-deployer.js")[k], set: (_, k, v) => { require("../artifact-tool-registry/artifact-deployer.js")[k] = v; return true; } });
const hexIdValidator = new Proxy({}, { get: (_, k) => require("../hex-id-validator.js")[k], set: (_, k, v) => { require("../hex-id-validator.js")[k] = v; return true; } });
```

```
index.js:1112   require("./src/hex-id-validator.js");
```

With the headers shortened, the previous tree's entry order agrees with
the bundle's effect order again, so the entry line stays where 2.1.284 had
it.

## Proof on the real hop

All runs: stub model, library index 4736dcfa, input Claude Code 2.1.285,
previous tree the real walk's 2.1.284.

| binary | tree | `node run.cjs --version` |
| --- | --- | --- |
| the walk's (2396c85be) | `/work/exp278/base-285/tree` | `Cannot access 'hexIdValidator' before initialization`, entry line 7 |
| this branch | `/work/exp278/new-285/tree` | `2.1.285 (Claude Code)`; `bun` the same; boot gate OK on the second try (the first reply was the connectors notice) |

The second row was made by a build from before the code was formatted. A
rerun with the binary built from the committed code (870efb93d,
`/work/exp278/final-285/tree`) gives the same tree, 0 files differ, and
boots.

The seven files whose requires changed, and how many lines each:
`artifact-deployer.js` 100, `anthropic-transport.js` 60,
`session-manager.js` 39, `anthropic-gzip-manager.js` 19,
`path-normalizer.js` 18, `agent-context.js` 5, `hex-id-validator.js` 1.

## Control

2.1.284 on the real walk's 2.1.283 tree, a hop that boots today, run with
both binaries (`/work/exp278/base-284/tree`, `/work/exp278/new-284/tree`).

| | walk binary | this branch |
| --- | --- | --- |
| `node run.cjs --version` | boots | boots |
| entry line of `hex-id-validator.js` | 1115 | 1115 |
| files that differ | | 7 of 7,233 |
| lines that differ | | 478 (239 require lines became first-use lines) |

So the fix is not silent on a tree that boots. The hazard is in 2.1.284
too, hidden by its entry order, and the simulation settles the load on the
bundle-order entry before it considers the previous tree's order. The same
seven files change. On a real walk this is a one-time change of about 480
header lines on the first hop made with the new binary; later hops write
the same header lines, so the change does not show again.

## Tests

`emit/cjs/cjs_test.rs`, each emits a small tree and runs it under Node:

- a function called at load in a file still in its header finds its
  require binding (the real error, `Cannot access 'hexId' before
  initialization`, before the fix);
- the same call finds the values its body reads (`Cannot read properties
  of undefined` before the fix);
- the need is followed through a second call (`Cannot access 'session'
  before initialization` before the fix);
- a function only stored at load defers nothing.

## Not verified

- No real-model run. The stub run reproduces the break and the fix on the
  real previous tree; a real walk from 2.1.284 was not rerun.
- Only 2.1.285 was rerun. The other 26 trees have the same stack, so the
  same fix applies, but none was rebuilt.
- Which require edge changed at 2.1.285 so that the two entry orders
  disagreed on the first effect was not traced; the pin itself was read
  from a scratch build that prints it.
- A hazard that cannot be settled fails the run. How often the new rule
  reports one on other apps or other versions is not measured beyond the
  runs above and the e2e fixtures, which are unchanged.
- The simulation still does not follow a load that starts inside a body
  (a first-use require). 2.1.250's prompt-only boot failure was not
  looked at.
