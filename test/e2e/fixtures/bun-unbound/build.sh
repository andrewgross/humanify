#!/usr/bin/env bash
# Rebuild bun-unbound's two committed builds from source/ (PINNED: Bun
# 1.3.14; `--format=cjs --minify`, Claude Code's own layout). The app is ES
# modules: one tests a free `module` the way lodash's _nodeUtil.js does, so
# Bun rewrites that name to a renamer name nothing declares, and one keeps a
# function after a `return` whose variables the minifier dropped
# (FEATURE_GROUPING is defined false). v1.1.0 uses `module` once more, which
# makes the renamer draw another name for it. No npm dependencies.
#   PATH="$HOME/.bun/bin:$PATH" bash test/e2e/fixtures/bun-unbound/build.sh
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
if [ "$(bun --version)" != "1.3.14" ]; then
  echo "bun 1.3.14 required, found $(bun --version)" >&2
  exit 1
fi
SCRATCH=$(mktemp -d)
trap 'rm -rf "$SCRATCH"' EXIT
for v in 1.0.0 1.1.0; do
  cp -r "$HERE/source/v$v" "$SCRATCH/v$v"
  mkdir -p "$HERE/build/v$v/build"
  (cd "$SCRATCH/v$v" && bun build src/main.js --target=bun --format=cjs --minify \
    --define FEATURE_GROUPING=false \
    --outfile="$HERE/build/v$v/build/index.js" > /dev/null)
done
sha256sum "$HERE"/build/v*/build/index.js | sed "s#$HERE/##"
