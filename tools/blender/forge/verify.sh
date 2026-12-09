#!/usr/bin/env bash
# Builds a spec twice and checks the two GLBs are byte-identical, then
# compares with the committed content id if there is one.
# Usage: tools/blender/forge/verify.sh assets/specs/survivor.toml [assets/models/survivor.glb]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
blender="${BLENDER:-blender}"
spec="$1"
committed="${2:-}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
for i in 1 2; do
  "$blender" -b --factory-startup --python-exit-code 1 -P "$here/build.py" -- --spec "$spec" --out "$tmp/$i.glb" >"$tmp/$i.log" 2>&1 \
    || { tail -20 "$tmp/$i.log"; exit 1; }
done
a="$(python3 "$here/contentid.py" "$tmp/1.glb" | cut -d' ' -f1)"
b="$(python3 "$here/contentid.py" "$tmp/2.glb" | cut -d' ' -f1)"
echo "build 1: $a"
echo "build 2: $b"
[ "$a" = "$b" ] || { echo "NOT DETERMINISTIC"; exit 1; }
if [ -n "$committed" ] && [ -f "$committed.contentid" ]; then
  c="$(cat "$committed.contentid")"
  echo "committed: $c"
  [ "$a" = "$c" ] || { echo "committed asset differs from a fresh build"; exit 1; }
fi
echo "deterministic"
