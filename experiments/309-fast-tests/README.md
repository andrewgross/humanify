# exp309 — a faster way to test a change without the model

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages, before each
commit). Branch `exp309-fast-tests`, cut from main at 079148a60. The output
of the pipeline does not change.

## Totals

A full run without the model fell from **475 s to 304 s** on an ordinary
release (2.1.276 → 2.1.277) and from **788 s to 420 s** on the step where
Bun's output changes form (2.1.247 → 2.1.248). A change to placement,
emission or the finish no longer needs a full run: **a replay with its layout
check and labels takes 88 s and 102 s**, or 66 s and 74 s with `.humanify`
left out of the labels.

Each time is one run, alone on the host.

## What changed

- **Speed.** The model stand-in was never the cost: one thread did nearly all
  the work. Searches over whole lists became lookups, pure reads run on all
  cores, and the bundle's signature is handed on instead of worked out again.
- **Replay.** `cargo dev replay save` keeps the state after the naming of one
  full run. `replay run` starts a rebuilt binary from it. `replay prove`
  holds a replay to the same binary's full run, byte for byte.
- **One change of behaviour.** A round of the finish with a refused rename no
  longer writes the bundle. Both callers threw that bundle away. A rewrite
  that is unsound in such a round is now found in a later round.

A replay does not run the linker, the vendor paths, library matching,
function matching or naming, and says so. The binary holds one hash of all
source that runs before the split and refuses a state saved by other code,
or from another input, previous tree or setting.

## Gates

| gate | result |
| --- | --- |
| `cargo dev check` before each commit | all 14 stages passed (`census:clones` REVIEW, advisory) |
| final binary against main's, whole trees, 2.1.276 → 2.1.277 | identical |
| the same, 2.1.247 → 2.1.248 | identical |
| the same, 2.1.275 → 2.1.276 | identical (4,667 files) |
| the same, cold 2.1.277 | identical (4,593 files) |
| replay against the full run, both steps and cold 2.1.277 | identical |
| replay with a placement rule changed, 2.1.247 → 2.1.248 | the changed binary's own full run; 1,384 files differ from the unchanged tree |
| replay with two late switches off, 2.1.276 → 2.1.277 | that full run; 611 files differ from the unchanged tree |
| replay after a change to earlier code | refused within 5 s, with the reason |

The changed-rule, switches and refusal rows ran on a build of the replay from
before its last small edits.

## Results

| | before | after |
| --- | ---: | ---: |
| full run, 2.1.276 → 2.1.277 | 475 s | 304 s |
| full run, 2.1.247 → 2.1.248 | 788 s | 420 s |
| cold full run, 2.1.277 | 2,467 s | 1,617 s |
| replay, layout check and labels, 2.1.276 → 2.1.277 | – | 88 s (66 s with `--code-only`) |
| replay, layout check and labels, 2.1.247 → 2.1.248 | – | 102 s (74 s with `--code-only`) |
| replay and layout check, cold 2.1.277 | – | 32 s |

The cold "before" shared the host with another run for part of its time, so
its gain is overstated. A cold run puts about 280,000 questions to the stand-in.

## Open

- Building `humanify-ag-dev` and the pipeline in one cargo command turns on
  serde_json's `float_roundtrip` in both, so `cargo test --workspace` parses
  floats another way than the shipped binary. Not fixed.
- No real-model run. The trees and the questions' code are the same with the
  stand-in, but the time with a real model was not measured.
