# exp276 — the harness hands Claude Code's own packages to every launch

STATUS: BUILT and GATED (`cargo dev check`, all 14 stages). Harness only: no
pipeline code changed. Not merged, not pushed. Branch
`exp276-own-packages-default`, cut from main at 319f34591. No eval, walk or
real-LLM run was made; the proof is the launch goldens and the unit tests.

## Totals

- 4 verbs now pass `library.own_packages` without it being typed: `eval
  score`, `eval walk`, `eval neutrality`, `run stub`.
- 1 new field in `dev/eval/pairs.json`: `ownPackages`
  (`@anthropic-ai/claude-agent-sdk`, `@anthropic-ai/claude-code`).
- 4 launch goldens changed: 13 added lines, every one the same
  `own_packages = [...]` line after an `index = ...` line, and 6 recorded
  `configToml` texts that gained the same line.

Without the key about 20,000 lines of Claude Code's own code were placed
under `vendor/@anthropic-ai/claude-agent-sdk/` (measured by exp272).

## What changed

Every launch that reads the library index now has this in its config file:

```toml
[library]
index = "/work/library-index/4736dcfa…"
own_packages = ["@anthropic-ai/claude-agent-sdk", "@anthropic-ai/claude-code"]
```

- `runners::score::naming_mode_of` resolves the list once per run, next to
  the naming mode and the index. All four verbs already called it.
- `launch::library_settings` writes the index, the own packages and then
  the run's `--pipeline-set` entries. The three places that wrote
  `library.index` by hand (score, walk, neutrality) now call it.
- `--pipeline-set library.own_packages=a,b` replaces the list. An empty
  value (`library.own_packages=`) hands none. Both `a,b` and a JSON list
  are read. Before this change `eval score` and `eval walk` wrote the
  `a,b` form into the file as a string, which the binary refuses for a
  list key; it is now written as a list.
- An off-mode launch (`library.matching=off`) reads no index and gets no
  default. The binary would accept the key there; it has nothing to act
  on.

Goldens changed (`dev/eval/goldens/`): `run-launch` (8 config lines and
the 6 recorded `configToml` texts), `neutrality-names` (2),
`neutrality-baseline-pre-rename` (2), `neutrality-legacy-refused` (1).
`neutrality-off` and `neutrality-legacy-leg` did not change.

## What was not done

- The label identity (`pipeline.json`, the comparison guard) does not
  record the own packages. They are in each run manifest's `configToml`
  only. `pipelineSettings` still lists what was typed.
- `eval neutrality` hands the key to both legs. A baseline built from a
  commit before the key existed (before exp272) refuses its config file.
  Pass `--pipeline-set library.own_packages=` for such a baseline.
- The stub batches over the bun-dev corpus pass no own packages: those
  bundles are not Claude Code.
- `run stub` gets the Claude Code list for any bundle, as it already gets
  the eval's index for any bundle.
- No scored run shows the 20,000 lines back in app files.
