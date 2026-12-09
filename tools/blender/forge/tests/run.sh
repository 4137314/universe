#!/usr/bin/env bash
# Runs every forge test inside headless Blender; non-zero on any failure.
# Usage: tools/blender/forge/tests/run.sh [test_name ...]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
blender="${BLENDER:-blender}"
tests=("$@")
if [ ${#tests[@]} -eq 0 ]; then
  for f in "$here"/test_*.py; do tests+=("$(basename "$f" .py)"); done
fi
failed=0
for t in "${tests[@]}"; do
  if "$blender" -b --factory-startup --python-exit-code 1 -P "$here/_boot.py" -- "$here/$t.py" >"${TMPDIR:-/tmp}/forge-$t.log" 2>&1; then
    echo "ok   $t"
  else
    echo "FAIL $t"
    grep -E "Error|assert|Traceback|File \"" "${TMPDIR:-/tmp}/forge-$t.log" | tail -15
    failed=1
  fi
done
exit $failed
