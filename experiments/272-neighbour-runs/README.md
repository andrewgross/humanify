# exp272 — neighbour runs: library code leaves the chunks it shares

STATUS: BUILT, GATED (`cargo dev check`, all 13 stages), measured with
the stub model on a chain of three releases (2.1.285 cold, then 2.1.286
and 2.1.287 each on the tree before it), once per binary. Precision
checked against source-map truth on the bun-dev corpus (89 apps) and
against the labelled sample of Claude Code 2.1.216. Not run with a real
model. Branch `exp272-neighbour-runs`, not merged.

## Totals

Claude Code, stub model, the binary of main (`4a7fd0be0`) against this
one. Each binary made its own chain, so no hop pays for a tree written
by the other.

| check | main | this branch |
| --- | --- | --- |
| runs exit 0 (2.1.285 cold / 286 / 287) | yes / yes / yes | yes / yes / yes |
| boot check with prompt (285 / 286 / 287) | OK / OK / OK | OK / OK / OK |
| layout record holds (285 / 286 / 287) | not run | yes / yes / yes |
| lines under `vendor/` (2.1.285 / 286 / 287) | 237,204 / 237,229 / 237,229 | 297,269 / 297,297 / 297,299 |
| files under `vendor/` | 1,496 / 1,497 / 1,497 | 1,643 / 1,644 / 1,644 |
| lines under `src/` | 1,556,933 / 1,573,159 / 1,600,115 | 1,499,741 / 1,515,964 / 1,542,923 |
| files under `src/` | 2,007 / 2,011 / 2,032 | 2,008 / 2,012 / 2,033 |
| packages with a folder under `vendor/` | 159 | 197 (39 new, 1 gone) |
| lines the labeller files as moved between `vendor/` and `src/`, hop 285→286 / 286→287 | 0 / 0 | 0 / 0 |

`vendor/` grows by about 60,000 lines in 147 new files and `src/`
shrinks by about 57,000 lines (3.7%), the same in each of the three
releases. The placement trail records 2,825 statements placed by a run
in each tree (2,319 statements of the input; the formatter splits a
multi-declarator `var`). The
model was asked the same number of times (301,139 requests cold against
301,117; 12,673 and 14,464 on the hops in both binaries).

The packages that are new under `vendor/`: `@alcalzone/ansi-tokenize`,
`@anthropic-ai/sandbox-runtime`, `@anthropic-ai/sdk`, four
`@aws-sdk/credential-provider-*` packages, `@aws-sdk/token-providers`,
both `@aws-sdk/client-bedrock*`, `@azure/core-rest-pipeline`,
`@azure/identity`, `@azure/logger`, `@azure/msal-common`,
`@azure/msal-node`, `@growthbook/growthbook`,
`@modelcontextprotocol/client`, `@opentelemetry/api-logs`,
`@opentelemetry/sdk-trace-base`, `@pondwader/socks5-server`,
`@typespec/ts-http-runtime`, `axios`, `chalk`, `chokidar`, `diff`,
`dom-mutator`, `eventsource`, `eventsource-parser`, `execa`, `fflate`,
`jsonc-parser`, `lodash`, `lodash-es`, `marked`, `open`, `parse5`,
`react`, `scheduler`, `turndown`. Gone: `@anthropic-ai/claude-agent-sdk`
(40 lines of app code on main, now declared the app's own).

The largest gains in lines (2.1.286): sandbox-runtime 8,391, parse5
6,547, `@modelcontextprotocol/client` 5,821, zod 4,887, the Anthropic
SDK 4,095, msal-common 3,558, jose 3,267, axios 2,613, growthbook 2,365.

Diff labels of the two hops (all lines / without `.humanify`):

| group | 285→286 main | 285→286 this branch | 286→287 main | 286→287 this branch |
| --- | --- | --- | --- | --- |
| real | 87,040 / 42,467 | 87,040 / 42,467 | 90,907 / 44,432 | 90,920 / 44,445 |
| kept | 16,694 / 5,557 | 16,694 / 5,557 | 15,282 / 6,273 | 15,278 / 6,269 |
| noise | 145,873 / 37,142 | 146,013 / 37,282 | 83,067 / 27,803 | 83,221 / 27,957 |
| wiring | 2,421 / 84 | 2,421 / 84 | 1,959 / 152 | 1,959 / 152 |
| unknown | 6,718 / 682 | 6,718 / 682 | 4,330 / 463 | 4,330 / 463 |

The hops read the same in both binaries. The one label that moves is
`export-follows-noise` (+148 and +156 lines): an export line whose only
readers are lines the labeller files as noise. Library code that was
renamed on the hop now sits in a file of its own and is read across
files. The noise totals belong to a stub chain; they compare the two
binaries and say nothing about a real walk.

Precision of what the rule moves:

| truth | moved by a run | library, right package | library, other package | app code |
| --- | --- | --- | --- | --- |
| bun-dev corpus, 89 apps, source maps (bytes under `vendor/` outside bundled CommonJS modules; main already places 1,130,283 of them) | 7,466,149 | 7,147,808 | 318,337 (4.3%) | 0 |
| Claude Code 2.1.216, labelled sample of 620 statements (511 app, 108 library) | 40 statements | 38 | 2 (`lodash` for `lodash-es`) | 0 |
| Claude Code 2.1.286, the exp256 study's labels (lines; noisy, see Precision) | 55,110 labelled | 55,064 | — | 46 (library by reading) |
| read by hand, 2.1.285 tree: 69 of the 148 run files, the 11 of `@anthropic-ai/sdk` among them | 69 files | 69 | not judged | 0 |

## What was wrong

The library index recognises most of the library code that still sits in
`src/` on a current Claude Code. It stayed there because of the rule that
decides what may move: one package has to claim every statement of a
group, and since 2.1.242 a group is a whole chunk of the Bun build. A
chunk with one unclaimed statement, or with two libraries in it, moved
nothing. On 2.1.286, 25 of 1,983 groups passed.

## What was built

1. **The run rule** (`libdetect::runs`, the one owner of a run's extent;
   row in `docs/responsibility.md`). Inside one chunk, in the order the
   input had its statements, a run is a maximal stretch of neighbouring
   statements all claimed for the same package.
   - A statement under the index floor (under 20 nodes: `var x;`, a
     re-export, a bare call) between two claims of that package belongs
     to the run. The index holds no row for such a statement, so it can
     never be claimed.
   - Any other unclaimed statement, a claim of another package, a
     bundled CommonJS module or the end of the chunk ends the run.
   - A run needs at least 5 claimed statements.
   - A multi-declarator `var` is one statement: one package among its
     declarators, and every unclaimed declarator small.
   - Text the chunk linker wrote is no statement of the chunk. It
     neither joins nor ends a run.
2. **Which claims count.** A claim counts when it stands on the
   statement itself: the index knows its print, or every caller of it
   is the package's (the DOWN rule), or it wraps a body that is all the
   package's (GLUE). A claim grown by the MODULE rule counts as none.
   That rule fills a module whose other claims are one package's, and a
   module is now a whole chunk. This was added after reading the first
   build's output; see Precision.
3. **What moves.** The run's plain top-level statements go to
   `vendor/<package>/module-<hash8>.js`. The name is the content key of
   the statements that move, the same scheme a moved lazy module has.
   Two kinds of statement count for the run and stay where they are:
   - statements the linker put inside the chunk's init (in a lazily
     loaded chunk, every statement that runs code);
   - a lazy module's wrapper, which is that module's init.
4. **Where it plugs in.** No second pipeline.
   - Discovery lists the runs beside the placement groups
     (`placementRuns` in the report). The chunk linker's map says which
     chunk and offset a span of the linked program came from
     (`LinkMap::first_source_in`); a single-file bundle is one chunk.
   - The naming era converts a run to its statements through the same
     raw-to-era bridge as the groups, drops what a whole-module move
     already takes and every module's init, and asks the one planner
     (`place::library_layout::plan`) for the path.
   - The split files a run's statements last, over the file a
     statement had before (trail tier `library-run`). The module keeps
     its own file and its ledger row.
5. **Carry between releases.**
   - An edited run keeps its file when more than half of its
     statements lived in one content-named file of the same package.
   - An unchanged statement that the previous tree held in a run's
     file stays there when its run is gone. A claim that comes and goes
     between releases then moves no code. A changed statement is
     judged anew.
   - A module that upstream newly cuts out of a run's statements is
     not filed into the run's file.
6. **The app's own packages** (`library.own_packages`, a new key).
   Packages listed there claim nothing: their matches are set apart
   exactly as the own-package fence sets apart the package it finds.
   `cargo dev run stub` takes the key through `--pipeline-set`.

## The own-package fence

The pilot saw `@anthropic-ai/claude-agent-sdk` claim about 24,000 app
lines with no own package reported. That is not a fault of the pilot's
standalone `discover` run: a full run on main reports none either, and
already writes `vendor/@anthropic-ai/claude-agent-sdk/module-9ed0ff4d.js`
(40 lines of app code).

Why the fence does not fire:

- The fence has one rule. The bundle's trailing glue runs an entry
  module, and the index claims most of that module as one package. Then
  the bundle is that package.
- A chunked Bun build has no such entry. The linked entry chunk is
  plain statements at the top level, and an existing test says so on
  purpose (`a_package_the_app_only_uses_is_still_claimed`).
- The agent SDK is not the app either. It is built from part of the
  same sources: 3,074 statements of 2.1.286 (725 KB, about 2% of the
  app) spread over 67 chunks. It could never be most of an entry. The
  single-file 2.1.216 shows the same thing at a smaller size (17 KB
  claimed, no own package).
- No structure in the bundle separates it from a real library. Its
  claimed code reads 99 unclaimed statements; zod's reads 48 and
  msal-common's 45. It reads 14 other packages; some AWS clients read
  11.

So the run is told: `library.own_packages = ["@anthropic-ai/claude-agent-sdk",
"@anthropic-ai/claude-code"]`. The measured runs of this branch pass it.
The eval and the walk do not pass it yet (see Decisions).

## Stability before the move

Counted with the `discover` verb (no model), final rule, own packages
declared. Lines are estimated at 19.9 input bytes per output line.

| version | runs | claimed statements | statements that move | bytes (lines, est.) | statements that stay in an init | bytes (lines, est.) | packages |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2.1.285 | 149 | 2,867 | 2,319 | 1,044,069 (52,500) | 685 | 450,790 (22,700) | 48 |
| 2.1.286 | 149 | 2,867 | 2,319 | 1,044,350 (52,500) | 685 | 451,203 (22,700) | 48 |
| 2.1.287 | 149 | 2,867 | 2,319 | 1,044,222 (52,500) | 685 | 451,212 (22,700) | 48 |

Hop churn is the statements whose content is the same on both sides
(matched by the index's own print, identifiers ignored) and that are in
a run on one side only.

| hop | left a run | joined a run |
| --- | --- | --- |
| 2.1.285 → 286 | 0 | 0 |
| 2.1.286 → 287 | 0 | 0 |
| 2.1.300 → 301, 301 → 302, 302 → 303, 305 → 306, 307 → 308, 309 → 310 | 0 | 0 |
| 2.1.303 → 304 | 2 statements (12 lines) | 56 statements (711 lines) |
| 2.1.304 → 305 | 3 (13 lines) | 3 (12 lines) |
| 2.1.306 → 307 | 3 (36 lines) | 0 |
| 2.1.308 → 309 | 1 (2 lines) | 0 |

- **A package bump does not move its unchanged code.** 2.1.304 took a
  new `@anthropic-ai/sandbox-runtime` (claimed bytes 164 KB → 201 KB).
  Its runs gained 135 new statements and lost 58; of the statements
  that did not change, about 1 KB changed state.
- **The 711 lines are `fuse.js`.** Its code is the same in 2.1.303 and
  2.1.304, but discovery claims none of it in 2.1.300–303 and 83
  statements of it from 2.1.304 on. The run rule only shows what the
  claims do. The carry of point 5 keeps such code in place once it has
  moved; it cannot help the hop where the claim first appears.
- Over 70 releases the totals hold. Bytes that move: 1,220 KB on
  2.1.250 (198 runs), 1,010 KB on 2.1.270, 1,053 KB on 2.1.300,
  1,128 KB on 2.1.310, 1,094 KB on 2.1.322 (166 runs). The large
  packages keep their size (parse5 104–107 KB throughout, msal-common
  75 KB, jose 89 KB from 2.1.270 on). `fuse.js` (13 KB) is claimed on
  2.1.250 and 2.1.310 and not on 2.1.270, 2.1.300 or 2.1.322.

Per package on 2.1.286:

| package | runs | claimed | statements that move | bytes that move | bytes that stay in an init |
| --- | --- | --- | --- | --- | --- |
| @anthropic-ai/sandbox-runtime | 11 | 373 | 382 | 150,762 | 227 |
| parse5 | 5 | 183 | 169 | 105,801 | 21,778 |
| @modelcontextprotocol/client | 11 | 226 | 209 | 102,043 | 64,405 |
| jose | 7 | 252 | 198 | 89,126 | 4,768 |
| @azure/msal-common | 9 | 117 | 105 | 74,914 | 25,155 |
| zod | 14 | 310 | 212 | 70,559 | 72,095 |
| @anthropic-ai/sdk | 11 | 332 | 227 | 65,162 | 149,662 |
| @modelcontextprotocol/sdk | 6 | 71 | 59 | 42,245 | 16,242 |
| @growthbook/growthbook | 3 | 93 | 89 | 37,280 | 322 |
| @azure/identity | 6 | 70 | 57 | 35,848 | 5,498 |
| axios | 7 | 147 | 85 | 35,738 | 20,847 |
| @azure/msal-node | 3 | 64 | 38 | 32,339 | 38,049 |
| marked | 2 | 30 | 14 | 27,332 | 551 |
| 35 more packages | 54 | 599 | 475 | 175,201 | 31,604 |
| **all 48** | **149** | **2,867** | **2,319** | **1,044,350** | **451,203** |

## Precision

**bun-dev corpus (source-map truth, 89 apps, stub runs).** The check is
`cargo dev eval vendor-precision bun-dev`. It judges every statement
placed under `vendor/` outside the bundled CommonJS modules.

| | main | first build | final rule |
| --- | --- | --- | --- |
| bytes placed | 1,130,283 | 7,938,572 | 7,466,149 |
| library, right package | 1,037,690 | 7,606,212 | 7,147,808 |
| library, other package | 92,593 (8.2%) | 332,356 (4.2%) | 318,337 (4.3%) |
| app code | 0 | 0 | 0 |
| files | 1,026 | 1,664 | 1,671 |

- No app byte moved in any of the 89 apps.
- The other-package bytes are library code filed under another library.
  About 220 KB of them are one app (two builds of it) whose `mermaid`
  ships `dagre-d3-es`, `chevrotain`, `langium` and `d3` inside its own
  files.
- The bundled CommonJS modules are placed exactly as before.
- One app (`just-bash`) fails its run in all three binaries: the
  runnable emit declines on a redeclared wrapper parameter.

**Claude Code 2.1.216 labelled sample.** 620 statements labelled by
hand in an earlier experiment (511 app, 108 library). The final rule
finds 176 runs on that single-file bundle (2,577 statements, 951 KB).
40 labelled statements fall in a statement that moves: 38 are the
run's package, 2 are `lodash-es` code in a `lodash` run. None of the
511 app statements is in a run.

**Claude Code 2.1.286, the study's labels.** These are best guesses
from strings and too noisy to prove a figure, but they find errors.

| rule | runs | library lines | app lines | library share |
| --- | --- | --- | --- | --- |
| first build: 5 claimed statements | 164 | 56,933 | 233 | 99.59% |
| and at least one print claim in the run | 146 | 56,545 | 98 | 99.83% |
| **MODULE-grown claims do not count (final)** | **149** | **55,064** | **46** | **99.92%** |
| both | 140 | 54,769 | 46 | 99.92% |
| only print claims count | 117 | 29,843 | 46 | 99.85% |

- The first build moved real app code. `vendor/env-paths/` got four
  files of Claude Code's own tag-name constants (`"bash-stdout"`,
  `"task-notification"`, about 210 lines), and `vendor/@anthropic-ai/sdk/`
  got a 23-line file with the app's `CliUserError` class. Every
  statement in them was claimed by the MODULE rule and nothing else.
  The chunk's real `env-paths` code was the only claimed code in it,
  so the rule filled the rest of the chunk.
- Not counting MODULE claims removes all of them and costs 3.3% of the
  library lines. Asking for a print claim in the run on top of that
  removes nothing more, so it was left out.
- Counting only print claims halves the yield for no gain: the DOWN
  rule's claims (private helpers of a claimed function) hold up.
- The 46 lines left are `@anthropic-ai/sandbox-runtime` code the study
  filed under an app file name.

**Read by hand** (final rule, the cold 2.1.285 tree; 148 run files).

- All 11 files of `@anthropic-ai/sdk` (4,095 lines): request headers
  and platform detection, the fetch and query-string shims, log levels,
  `castToError`, the OAuth token endpoint helpers, the agent tool
  helpers (`betaReadTool`, `runRipgrep`), skill download, memory
  stores. All SDK code. The `CliUserError` file of the first build is
  gone.
- 58 more files, the smallest run of each of the other 47 packages and
  one more drawn at random for the eleven packages with four or more.
  Read as the declarations and the strings of each file. All library
  code of the folder's package or a close sibling.
- A scan of all 148 files for the app's own marks (`tengu`, `claude
  code`, `CLAUDE_…`, `.claude`, `claude.ai`, `anthropic`) hits 9 files,
  all in `@anthropic-ai/sandbox-runtime` and `@anthropic-ai/sdk`, and
  every hit is that library's own text (`CLAUDE_CODE_HOST_HTTP_PROXY_PORT`
  in the sandbox's proxy setup, `.claude/commands` in its list of
  protected folders).
- The large files were skimmed, not read line by line.

## Findings

- **A chunk that was almost all library is now almost empty.**
  `src/upland-birch-zephyr-prairie.js` holds the HTML parser's chunk:
  7,715 lines on main, 1,262 here. The rest is `vendor/parse5/` (five
  files, 6,547 lines). What stays is the chunk's init and the
  statements inside it.
- **The app file reads the vendor file, and the other way round.** A
  vendor file made by a run requires app files for the bindings its
  code reads and the app files require it:

      // src/tundra-juniper-valley-ridge.js
      const moduleDc0fbbf1 = require("../vendor/@anthropic-ai/sdk/module-dc0fbbf1.js");
      …
          if (received + value.length > moduleDc0fbbf1.Q$25) {

  The runnable tree was written for all three releases, the load-time
  cycle guard moved no statement, and each tree boots.
- **Hop churn is zero on the measured chain.** No line is filed as
  moved between `vendor/` and `src/` on either hop, as the count
  before the move said.
- **The stub cannot show how the moved code is named.** The index
  restores names on claimed statements where they stand, moved or not;
  the run files show names such as `requireSecureTokenEndpoint` and
  `castToError` beside the stub's `eRenamed`.
- **The first hop from a tree written by main pays once.** This binary
  on 2.1.286 with main's 2.1.285 tree as the previous one exits 0 and
  boots with the prompt (third try; the first two were answered by the
  account's session limit, not by the tree). Against main's
  own hop the labels read: noise 272,114 / 163,379 (main 145,873 /
  37,142), real 87,881 / 43,312 (main 87,040 / 42,467). The extra noise
  is 52,049 lines filed as moved from `src/` to `vendor/` (counted on
  both sides, 104,066), 15,182 more lines the labeller files as
  printed differently, and the requires and exports that follow. `vendor/@anthropic-ai/claude-agent-sdk/`
  keeps its 40-line file on that hop: the module is matched to the
  previous tree's and inherits its path, declared own or not.
- **Nothing was carried by the new keep rule on this chain.** The
  trail's `fossil:kept-statement` counts are the same in both binaries
  (478 and 810): no statement left a run, so the rule that keeps one
  in its file had nothing to do. It is covered by unit tests only.

## Decisions for the owner

1. **Who declares the app's own packages.** The key works; nothing
   sets it by default. The eval's and the walk's launches for Claude
   Code would have to pass it (`--pipeline-set
   library.own_packages=…` is accepted by both today, or a field in
   `dev/eval/pairs.json`). Without it this rule moves about 20,000
   lines of app code into `vendor/@anthropic-ai/claude-agent-sdk/`
   (396 KB of statements on 2.1.286 by the first build's rule).
2. **Keep or drop the carry of point 5.** It keeps unchanged code in a
   run's file after the claim that put it there is gone. That removes
   the churn of a claim that flickers (`fuse.js`), and it also keeps a
   wrong move in place until the code changes or the tree is rebuilt.
3. **The MODULE rule itself.** This change stops runs from standing on
   its claims. Discovery still makes them, and a module is still a
   whole chunk there: on 2.1.286 it claims Claude Code's tag-name
   constants for `env-paths`. Whether the rule should read a chunk as
   a module at all is a question for discovery, not for this rule.
4. **The init split** (first item below) is where the next 22,700
   lines are.

## Not done

- **Statements inside a chunk's init stay in `src/`.** A lazily loaded
  chunk runs its code in one init the linker writes, and a run's
  statements in it (685 on 2.1.286, about 22,700 lines) are not moved:
  class bodies and tables that are assigned there stay in the app file,
  while the functions around them go to `vendor/`. Moving them needs
  the init cut in two (the run's part as an init of the vendor file,
  called from the chunk's init in the same place). That is a change to
  what the linker emits, and it was not attempted.
- **A lazy module's wrapper never moves with a run.** A module whose
  group is one package's still moves as a whole, as before.
- **A bundled CommonJS module ends a run** even when it belongs to the
  run's package.
- **The eval and the walk do not declare the own packages.** Only
  `run stub` was wired.
- **No real-model run**, so nothing here says how the moved code is
  named. Library code that leaves `src/` is no longer in the app files'
  prompts.
- **The run's file name follows its content.** An edit keeps the file
  when most of the run was in it; a run that splits in two, or two
  that merge, get new names.
- **Copies.** A package that ships another package's code inside its
  own files takes that code into its own folder (4.3% of the moved
  bytes on bun-dev).
- **Per-file names.** A run's file is `module-<hash8>.js`; the index
  row's source file is not used to name or split it.
