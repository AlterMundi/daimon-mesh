#!/bin/sh
# CPU-only end-to-end smoke through the real `mesh` binary:
# fixture generate -> Blender cleanup (voxel remesh, anchors) -> preview.
# Needs Blender (DAIMON_MESH_BLENDER or `blender` on PATH). No GPU, no network.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
MESH=${MESH:-$ROOT/target/release/mesh}
OUT=$(mktemp -d)
trap 'rm -rf "$OUT"' EXIT
export DAIMON_MESH_SCRIPTS="$ROOT/blender"

"$MESH" backends
"$MESH" generate --prompt "casco orgánico" --backend fixture --output "$OUT/helmet.glb" \
    --target-tris 800 --remesh voxel --anchors "$ROOT/tests/fixtures/anchors-helmet.json" --preview \
    > "$OUT/result.json"
cat "$OUT/result.json"
for f in helmet.glb helmet.low.glb helmet.low.report.json helmet.low.preview.png \
         helmet.low.viewer.html helmet.low.a2ui.json; do
    test -s "$OUT/$f" || { echo "smoke: missing $f" >&2; exit 1; }
done
grep -q '"anchor_visor"' "$OUT/helmet.low.report.json" || { echo "smoke: anchor missing" >&2; exit 1; }
echo "smoke: ok"
