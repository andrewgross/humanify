# The pipeline, stage by stage

What actually runs, in order, and which stages can have their strategy swapped.

This exists because the working mental model was **four** stages — detect,
unbundle, name, place — and the code had **twelve** (thirteen now: stage 0,
reading the input layout, was added later). The four that were named are real; the eight that were not are where most of the measured noise has come
from. `vendor/` alone went unscored for thirteen experiments at 2.4× the entire
measured `src/` noise (measurement-pitfalls rule 8), and it is a stage nobody
had written down.

The tuned numbers each stage runs with — where each lives, what it was
measured on (almost always Claude Code, often nothing), and whether it depends
on the app, the bundler or the model — are in
[`tuning-values.md`](./tuning-values.md).

## The stages

Ordered as they execute. "Pluggable" means a strategy can be selected without
editing the caller.

| #   | stage                    | entry point (`humanify_ag_core::…`, driven by `humanify_ag_cli::unified`) | pluggable?                                                                                                                                                  |
| --- | ------------------------ | ------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0   | Read the input (layout)  | `unpack::input::read_input` → `choose_input_layout` (before detection)    | **yes** — registry of 2 (bun-chunks, single-file), `supports()`, single-file last                                                                           |
| 1   | Detect bundler/minifier  | `detect` → `toolchain::resolve_toolchain` (every plugin piece, once)      | **yes** — `--bundler` / `--minifier` override detection                                                                                                     |
| 2   | Select unpack adapter    | `unpack::choose_adapter` (called by the toolchain)                        | **yes** — registry of 4 (webcrack, bun, esbuild, passthrough), `supports()`, passthrough last                                                               |
| 3   | Unpack the bundle        | `unpack::run_adapter` (the ONE dispatch site; webcrack via its shim)      | via stage 2 — bun and esbuild share the one vendor-extraction flow (`unpack::bun::unpack_bun`)                                                              |
| 4   | Detect libraries         | `libdetect`                                                               | **yes** — registry of 3, `supports()`, default last                                                                                                         |
| 5   | Name vendor files        | `modules` (vendor manifest + namer, prior carry-over, declared identity)  | **partly** — the bundler's identity piece (P17) is chosen by the toolchain; the package readers are a registry (`identity::readers`); the namer is injected |
| 6   | Format                   | `format` (`core::format`, the native formatter)                           | **no** — deliberately; output shape is a fixed point (frozen spec: test/parity/format-goldens.json)                                                         |
| 7   | Build the function graph | `graph`                                                                   | **no**                                                                                                                                                      |
| 8   | Match against the prior  | `matching` + `twins` (the fingerprint cascade)                            | **no** — the cascade is hard-coded order, see below                                                                                                         |
| 9   | Name identifiers         | `naming` (LLM waves + prior transfer, `rename`)                           | **partly** — the name profile registry (bun/esbuild/terser/swc/none); levers toggle passes                                                                  |
| 10  | Place statements         | `place::tiers` (`PLACEMENT_TIERS`)                                        | **partly** — a real registry, but not selectable from outside                                                                                               |
| 11  | Split (one path)         | `emit::stable_split`                                                      | **no** — prior present → inherit layout; no prior → clustered fresh grouping                                                                                |
| 12  | Emit + finish (in memory)| `emit::cjs`, `finish` (scaffold, relink, ledgers)                         | **no**                                                                                                                                                      |

Stage 0, the input layout (exp216, 2026-11-12): before detection, the one
reader of the input file (`unpack::input::read_input`, which reads the input
and its chunks and embedded files through the shell's `FolderReader`) asks the INPUT-LAYOUT
registry (`INPUT_LAYOUTS`: `bun-chunks`, then the `single-file` fallback)
which layout reads it. `bun-chunks` (`unpack::chunk_link`) recognises a Bun
code-split layout — an ESM entry under `// @bun` (not `@bun-cjs`) that
imports `/$bunfs/root/<chunk>.js` siblings present beside it, Claude Code's
shape from 2.1.242 — and LINKS the chunks into one program shaped like the
single-file `@bun-cjs` bundle before it: imports become direct references
to the exporting chunk's binding, colliding top-level names are renamed
apart, the entry's static closure runs in ESM order, a lazily loaded
chunk's effects move into an `__esm`-shaped init (one per source module
when the chunk holds several, cut where Bun's own marks are: a module
wrapper, an export table, an import of a built-in; with a prior, also
where the prior's run kept two modules apart, read from the prior tree's
`.humanify/input-modules.json`), and `import(chunk)`
becomes `Promise.resolve().then(() => (init(), ns))` (Bun's own single-file
form). Every other input takes `single-file` and is returned
byte-for-byte. It sits before detection, not in the adapter registry,
because detection, the library
recipe, the run-time index, the split's markers and the bun adapter all
read the input text: placed after detection, five of them would read the
20 KB loader. The linked program then takes the bun adapter like any Bun
bundle. The stats file's `inputLink` block records what was linked, and the Bun
build the decompiler names beside the entry (`bun-build.json`); the build
is recorded, never decided on.
From 2.1.246 the app also carries EMBEDDED FILES beside its chunks
(exp217, `chunk_link::embedded`): a text import read through
`import.meta.require` is written as the text; any other
`"/$bunfs/root/<name>"` string (Bun's `file` loader, a `.node` addon)
points at the output tree's copy, `embedded/<name>`, which the finish
stage places beside the scaffold (`finish::scaffold::write_embedded_files`).

The last step before the tree is written gives the React compiler's numbered
cache slots names (`emit::cache_slots`), in the written files only: a new slot
then changes the table of its component and not every line below it. The named
text (`.humanify/humanified.js`) has the numbers, and a tree read as the
previous release gets them back.

Every stage builds the output tree in memory (`core::output_tree`); the
shell writes it once, after the finish (cli `output_tree::write_tree`).

Between stages 6 and 7 the shell gives every UNBOUND renamer name a fixed
one (`unbound::name_unbound_in`): a short name no scope of the program
declares and no host defines, such as Bun's rewrite of an ES module's free
`module` (`typeof R4_ == "object" && R4_ && !R4_.nodeType && R4_`) or a
variable of unreachable code whose declaration the minifier dropped. The
renamer draws another name every build and no later stage renames a
reference without a binding; the match key keeps free names as written, so
the fixed name (`unbound1`, numbered innermost function first) has to be in
the text before the graph is built. A name the evidence does not cover is
left and counted; the stats file's `unboundNames` block lists both.

Stage 9 has a step that decides stage 11's FILE names (2026-10-06,
docs/design/module-naming.md): when the bundle's module markers describe
it (the rule the split method reads, `place::method::markers_describe_bundle`),
the **module step** (`naming::module_names`) marks every new, non-barrel
module before the first wave — so no wave asks its lazy-init wrapper — and,
after the waves and the library-prefix pass, before the naming floor and
sweep, asks the model what each module is FOR (8 per call, the file namer's
module kind) and names its wrapper `init<Name>`. The split then reads each
new module's file name back from its wrapper (`initColorUtils` →
`color-utils.js`) and names inferred folders from the same names; the old
warm-hop mint namer is gone. Inherited paths are never renamed.
Before it marks anything, the module step gives every wrapper whose module
is, by its statement hashes, one of the prior's app modules (mutual
strictly-best, Jaccard >= 0.5; `naming::module_names::init_identity`,
exp232) that module's init name from the prior split ledger: the
transfer's pairing of setup bodies can rotate names between neighbours,
and an edited setup body would otherwise be asked anew.
Before the transfer runs, the same step lists which prior init names each
wrapper may carry at all (`init_identity::init_name_hold`): the names of
the prior modules its module is, by the rule the split files a module by
(`twins::init_pair::init_evidence`: the init's unique hash, half the
statements, or a statement of that file). The validated rename refuses a
wrapper any other prior init name, from the transfer, the prior-diff
reconcile of the bundle and the family permute alike, so a departed
module's init name is not handed to a look-alike; the refused wrapper is
asked about like a new module's. A wrapper left unnamed whose init is the
prior's statement by its unique hash, or whose module's other statements
kept names one prior module declared, takes that prior init name first
(`init_identity::carry_by_own_statements`). Before that, a wrapper that
at least two exactly matched functions start under one prior init name,
with three in four of all the callers' votes, takes that name when its module
shares half its statements with the prior module of that name
(`init_identity::by_callers`). Modules of one shape, which
none of that tells apart (barrels that start the same module, a `var x;`
with an empty setup body), keep their init names by what they start
(`carry_barrels_by_loads`) and by where they stand: a stretch of unnamed
modules between the same two known modules as in the prior, of the same
length and the same statements (`init_identity::by_place`).
Before all of these, a module's EXPORT TABLE says which module it is
(`init_identity::export_tables`): the keys of `register(ns, { name: () =>
binding, … })` are the names the source exported, so a table of this
bundle and a table of the prior text that are each other's strictly best
match by shared keys (the content pairing's floor and tie rule) are one
module's. The namespace takes the prior namespace's name, and when the
statement after the table is the module's init on both sides, the wrapper
takes the name of the prior wrapper there; the content pairing does not
rename such a wrapper.

Stage 9 also names class-PRIVATE members (exp224,
`naming::private_members`), read from the rename state's class scopes:
the names that need no model before the first wave, so every prompt
shows them; the rest are targets of the coverage sweep with the leftover
variables, and get a number when the sweep leaves them. A private member is a binding of its class's
scope (`BindingKind::Private`), renamed through the validated rename like
any other; the minifier re-letters them every build. With a previous
version a member first takes the name its uses in matched functions had
there. Every other still-minted `#name` takes a name derived from its own
class — the public accessor that only returns or writes it, an object key
reading it, a property read assigned to it, a global constructor it is
built from. A member with neither is asked about by the sweep's
member groups (its declaration, assignments and uses, one class's members
per request), and one the model does not name gets its kind and ordinal
(`#field2`).

Stage 9 leaves no binding under the minifier's name. After the waves, the
coverage sweep asks about every binding that still wears the short name it
had in the input, whatever the ask ledger says of it: the model declined
it, a carry from the previous tree settled it under the same name, or the
previous name was refused as a leftover (`passes::leftovers::worn_input_name`,
per binding; a later text knows each binding by its symbol's place). What
the sweep still leaves gets a fallback name made from its declaration
(`passes::fallback`: `arg2`, `timeout`, `readFileResult`, `record_3fa2` at
the top level). Left alone: a name a direct `eval` or a `with` can see, and
a name the library index restored.

Stage 3 keeps a CommonJS app's OWN modules in the app (exp172,
`modules::app_factories`): Bun and esbuild wrap every CommonJS module, app
or library, and the unpack used to vendor every one. Before any name is
chosen it accepts the ENTRY (the factory the app text only runs, when that
text is nothing but helpers and bare factory calls), the modules the index
or their declared identity give the app's own package (derived: the
package and the entry's unattributed modules require each other, or the
entry's modules require its `package.json`), and every module reachable
from the entry that requires an accepted one — never one a library
reaches, never one a vendor file requires, never anything downward. Those
factories stay in the app text: named by the era, grouped by the split's
fresh grouping under `src/` (its vendor bucket skips them). Claude Code's
app text is far more than glue, so nothing moves there.

In names mode (exp169), stage 9 also names the vendored factory bodies' identifiers
the index did not restore: after the era, the bodies under `vendor/` are joined
(one statement per body, vendor-path order), formatted and named by the same
driver as app code, with the prior release's `.humanify/vendor-humanified.js` as
the prior (`naming::vendor_bodies`). Default mode never runs it.

Stage 5's ladder (2026-10-10, finding #95), per vendored module: the prior
release's name for the same structural hash → the prior module whose
DECLARED identity is equal and unique on both sides → the prior module
paired by content (#90) → the module's own declared identity → the model
→ `lib_<hash>`. The declared identity is read once, on the raw bundle,
before any name: the toolchain's `ModuleIdentitySource` (P17) hands over
what the bundler kept (Bun: `/*!` comments, inlined absolute paths;
esbuild: wrapper keys, the end-of-file legal block), and the package
readers (`modules::identity::readers`) read it and the module's text. The
record's `identity` field carries the reader and its evidence. The same
readers also run over the APP's top-level statements, report-only
(`identity::scan_app_declarations` → `--diagnostics` `appDeclaredLibraries`):
library code hoisted out of every module is listed, never named or moved. With
`--diagnostics`, library discovery (`libdetect::discovery`, exp095,
docs/design/library-discovery.md) goes further on the same raw bundle:
the statement reference graph (`graph::references`), declared and banner
seeds, the leaf-inward fixpoint, the isolation veto, the library class and
a candidate queue for the index, written as `libraryDiscovery` — also
report-only: nothing is named, moved or renamed by it. `--library-index

<dir>` adds the index's statement-unit claims as seeds and a targeted
lookup of the queue (`libindex::lookup`); `--library-discovery-units`
lists every unit (the default is totals and one row per package).

Since the cutover the pipeline is the Rust binary; the TypeScript names used
below (`stableSplitFromCode`, `PLACEMENT_TIERS`, …) are the historical names
of the same stages, kept because the experiment records use them; the
porting ledger (`git show 6c4b4d13f:PORTING.md`) maps each to its Rust module.

Stage 10 under the module markers files a statement with one previous
statement in that statement's file (`place::assign::fossil::prior_home`).
A NEW statement used to take its module's file. Since Bun writes a chunk as
plain module code, the linker writes one startup function per chunk and a
module is a whole chunk, so one file took every new statement of the main
chunk. A new statement (code the previous tree cannot have held, by its
names and its shape) now goes where the paired statements around it are
(`place_new_statements`): between two statements of one file it joins that
file; a long run of new statements between two files becomes a file of its
own, named by its first function; a short run joins the neighbour it reads
more of. A cold run has no paired statements and is unchanged.

Stage 12 writes a startup function in PIECES when the input moved some of
its statements to another startup function of the same output file
(`emit::startup_place`, written by `emit::cjs::startup`). The chunk linker
gathers every load-time statement of an input chunk in one startup
function; when Bun moves code to another chunk, the statements that run
at load go to that chunk's startup function, and their text used to move
with them (a new chunk's function stood at the head of the file). Each
startup statement is now written where the previous tree's file has it:
the function that held it is cut there, the other function's text takes
the place, and the first function goes on in a part (`function
initNamePart2() { … }`) that the piece before it calls as its last
statement. Every startup function still runs its own statements in the
input's order, one piece after the other, so the load is the input's by
construction; a part is a function declaration, which is hoisted, and the
startup functions themselves (`var init = helper(() => …)`) keep an order
the load allows (`emit::load_order`), else the file is written as before.
A statement is known by its text, else by the name it sets; a statement
that changed order inside the function or part it stood in follows the
input, and one the input moved past a cut keeps its place as a part of
its own; statements the input moved to ANOTHER startup function in
another order than they stood keep their place too, as a piece of their
own, when the run of them has five lines or more (`PART_MIN_LINES`; a
shorter run follows the order its function runs in, because the piece
would cost more lines than it keeps) and the statement that stood right
before it or right after it still stands there (when both left, there
is no place to keep); a
startup function that reads `this` or `arguments`, returns, or declares
something in its body is never cut. A part keeps its name while its first
kept statement stands in it; a part name that is left free that way goes
to the piece that holds another statement of that part, so a piece that
a statement of the function itself now leads is not given a new number.
The previous places are read from the
previous tree's layout record and files, where a later piece is a unit of
kind `initPart` (its `of` is the position of the statement it is a piece
of, so the one-name-per-binding check reads a function in pieces as the
one statement it is) and the call of the next piece one of kind `nextPart`.
Without a previous tree nothing is cut. `.humanify/placement-stats.json`
counts it under `startupPlaces`.

A piece may also stand in ANOTHER FILE than its startup function. When
Bun moves a module to a chunk whose startup function is in another output
file, the module's declarations stay in their file, and its load-time
statements used to go to the other file, each written as
`otherFile.name = …`. A startup statement `name = …` is now written in the
file that declares `name` when the previous tree's file sets `name` in one
startup statement, and a statement beside it that sets no name goes with
it when the previous file holds its text as the bundle has it
(`emit::cjs::startup`, `Plan::host_startup_statements`). A run of
such statements under five lines goes with its function, because a part
costs about ten lines of its own (`PART_MIN_LINES`); a part the
previous tree already has stays. The file is
chosen before any reference is rewritten, so every name in the statement
is written as that file reads it, which is how the previous tree had it.
The statements are a part of the startup function there
(`function initNamePart2() { … }`), which the file exports; the piece
before it calls it through the file's require, `(0, file.initNamePart2)()`,
and it calls the piece after it the same way. The pieces of a function
over all files hold each of its statements once and run them in the
input's order; the emit checks that before it writes. A call of a piece in
another file is a read of that file like any other: the load simulation
(`Plan::load_order_hazard`) counts the calling file's require of it. When
the tree cannot be written this way (the simulation finds a file read
before it ran and has nothing left to load on first use, or any other
decline), it is written again with every startup statement in its
function's file and the statements are counted
(`startupPlaces.statementsHeldByLoadOrder`). A part's name stands for one
piece in the whole tree. The layout record lists such a part in the file
that holds it, with the `of` of the function's statement; the
one-name-per-binding check reads the pieces of a statement from every
file. A rename inside a piece of a function with pieces in more than one
file has no place in the named text that one file can count, so it is
refused and the name stays.

Four stages sit _after_ placement and are easy to forget when reasoning about
output, because they run once the tree looks finished:

- **per-file library-import names** (`finish::library_names`, finding #91) —
  each split file renames its own `require("<package>")` bindings from the
  bundle-wide `pathModule54` to `path` (else `pathModule`; never a number).
  Deterministic, from the file's own text; the ledger and the bundle keep
  the bundle names, so nothing carries.
- **post-split reconcile** (`finish::reconcile`) — renames inside split
  files, after every prompt. Deterministic; this is why a draw-pinned A/B is
  licensed to measure it. A file's renames are a proposal until the bundle
  has taken them. It tells the carry where a rename stands by the file's
  statements; in a file that holds a startup function in pieces it reads
  which statement each written entry is a piece of
  (`emit::cjs::FileLines::pieces`).
- **carry into bundle** (`finish::carry`) — writes those names into
  `.humanify/humanified.js`, which becomes the NEXT release's prior. Every
  rename is carried or refused: a parameter or a local, a top-level binding
  the file does not export, and one whose export key moved with it
  (`finish::export_names`) are carried; one whose key is stuck, one the
  bundle's scopes refuse and one that cannot be located are refused.
  The driver (`finish::driver::reconcile_post_split`) then reconciles the
  files of the refused renames again without them, so a binding has ONE name
  in the split file, the bundle and the layout record's `names`
  (`cargo dev layout check` and e2e fail a tree where they differ). The
  names a file gives by itself are left out: a library import
  (`finish::library_names`) and what the `using` rewrite adds. The pass
  that puts a previous import alias back (`finish::alias_restore`) follows
  the same rule for a binding that makes way for the alias, and finds that
  binding's bundle statement the way the reconcile does, pieces of a
  startup function included. Its report line counts the files that took
  an alias back, the bindings that made way and the files the bundle
  refused.
- **finish** (over the in-memory output tree; the shell writes it once) — scaffold, the vendor factory relink (bun and esbuild trees alike: the relink reads the one manifest format both adapters write), ledgers, eval stats. The relink has two answers for a vendor body's out-of-body references (finding #51/#60): recognized Bun interop helpers are bound from `.humanify/__bun-runtime.js`, and app-scope READS recorded by the unpack's scope plan are bridged — a lazy `require(<owner file>).<accessor>` splice through the live getter the emit was forced to export. Writes and non-statement-level bindings keep the factory in the app; nothing else may leave a free name in a vendor file.

After those, the run's REPORTS are written, in this order: `--diagnostics`
(the naming report with the split's placement trail after the strategy
trail), `--stats-json`, `--dump-artifacts`. They observe decisions already
made. (`humanify_ag_cli::unified::RunReports`, the
dump's records in `humanify_ag_core::artifact_dump`, written through the
shell's `humanify_ag_cli::writers::DumpDir`.)

## What was missing from the four-stage model

Stages 4, 5, 7, 8, 12 and all three post-placement passes. In particular:

- **Matching (8) was folded into "naming".** It is a separate question with its
  own failure modes: naming decides what a thing should be called, matching
  decides whether it is the same thing as last release. Most cross-version
  noise is a matching failure, not a naming one. `cargo dev match score`
  judges the stage's decisions from a run's layout record.
- **Vendor (5) was absent entirely** — the rule-8 blind spot.
- **Carry (post-placement) was absent**, and it is the only stage whose output
  is consumed by a _future_ run.

## Strategy selection: where the seams actually are

**The toolchain (2026-10-04, finding #76).** Every plugin piece a run uses
is chosen ONCE, at stage 1, by `humanify_ag_core::toolchain::resolve_toolchain`
— from the detection verdict and the `--bundler` / `--minifier` flags — and
handed to the stages that need it as a value (`Toolchain`): the unpack
adapter, the vendor record's stamp, the library detector, the never-rename
lists, the name profile, the module-layout record, the per-bundler tuning,
the module wrapper grammar and the bundle layout (exp105, 2026-10-14: Bun
and esbuild share one grammar; webpack's — its module table, its `.cw()`
CommonJS wrapper, its entry IIFEs as scopes — and rollup's — the commonjs
plugin's guarded require functions — are their own, and webpack's bootstrap
IIFE is its own layout; `modules::inline_modules`), and two slots that hold
today's only implementation (the interop helpers, which unpacked file is
the app). No stage below it compares bundler or minifier names. Each choice
and its reason (flag / detected / fallback / only-implementation) is
written to the `--stats-json` `toolchain` block and logged at `-vv`, so a
run's plugin choice is visible. The registries below are what the
toolchain selects FROM. docs/plugin-spec.md is the per-piece status.

**Three** stages have a real registry — 0 (input layout, exp216), 2 (unpack)
and 4 (library detection) — all the same shape: an array, selection by name
or `supports()`, a fallback last. Stage 10 (`PLACEMENT_TIERS`) is a registry internally but is not
selectable from outside. Stage 9 gained a third, smaller one on
2026-10-03: the minifier **name profile** (`rename::name_profile`,
`NAME_PROFILES` — bun, esbuild, terser, swc, none), the shape knowledge
behind "does this name look minifier-made?". It is chosen once, next to the
unpack adapter (`select_name_profile`, from the `--minifier`/`--bundler`
flags or a definitive bun/esbuild bundler verdict; an unsure input stays on
bun), and passed down; it changes which names count as minted and which
answers are refused, not which passes run. (Stage 11's split-adapter registry was deleted with
the legacy splitter, 2026-08-12.) The unpack registry gained **esbuild** as
its second bundler (exp075's module form, ported 2026-10-02): the same
vendor-extraction implementation as bun — the two differ only in the factory
wrapper shapes (`modules::factory_arg_function`, the one unwrapping owner)
and in what esbuild's unminified builds hand over for free: each module's
original source path, recovered from the factory object's key and recorded
(`FactoryRecord::source_path`, the vendor manifest's `sourcePath`, the
ledger's `fossilModules[].sourcePath`) — recorded metadata ONLY; no name
source, no join key, no behavioral switch reads it.

**The second splitter is GONE (2026-08-12).** Until then a legacy
clustering splitter (`splitFromAst` + a 4-adapter registry + the
`cluster.ts`/`reference-cluster.ts` machinery, ~300 functions) survived as a
silent mid-run fallback when `stableSplitFromCode` declined the input — a
whole bespoke second path the execution census measured at zero runs outside
its own tests. There is now ONE split path: the stable split, which composes
itself upfront from what it knows (prior version → inherit layout; no prior →
seam-clustered fresh grouping via `assignClustered`, with the LLM naming
folders). An input it cannot handle FAILS LOUDLY instead of being re-split a
cruder way. The `--split-strategy` knob, its adapter registry, and the
standalone `split` command are all deleted; future input formats (webpack,
electron) should join as upfront detection + explicit pipeline pieces, not as
fallbacks.

[`plugin-spec.md`](./plugin-spec.md) (2026-10-03) inventories every place
the pipeline still assumes Bun (or another specific bundler/minifier) and
specifies what a new bundler or minifier plugin must supply, piece by piece,
marking which pieces are a real plug point today.

Everything else is a fixed call. That is not automatically wrong — a seam with
one implementation is speculative generality — but it is worth knowing which
is which before planning work that assumes a plug point exists.

Both corrections above were found by checking the table against the code after
writing it: stage 4 was credited with less structure than it has, and stage 11
with a CLI flag it does not have on this path.

**Not proposed: runtime-measured strategy selection** (trying several and
keeping the best by score). It needs a per-stage quality metric that is
trustworthy at single-run scale, and the repo's own measurement history is the
argument against believing we have one: rule 11 says the src/ per-hop draw band
is ±2,800 lines, so a selector scoring two strategies on one run would be
choosing noise and reporting a confident winner. Revisit only if a stage gets a
metric whose noise floor is known and smaller than the differences it must
resolve.

## The cascades

Fourteen ordered-fallback cascades run inside stages 8–10 — decide-by-first-hit
ladders that are distinct from the adapter registries above, which pick a
strategy once per run. Exactly one of the fourteen, `PLACEMENT_TIERS`, is
declared as an array with counters and a trail derived from it; the rest are
hand-written `if` ladders with no per-stage counter and no per-item trail, which
is why explaining a single decision has repeatedly needed offline
reconstruction.
Where a cascade _does_ have counters, they have paid for themselves: the
`singletonUnguarded` counter exists because a guard was structurally dead for
11,094 accepts and reported it as `singletonRejected: 0`.

See [`responsibility.md`](./responsibility.md) for who owns which question
within these stages.
