#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
node scripts/build.mjs "$@"
