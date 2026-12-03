# daimon-mesh

Tribe tool for 3D meshes: **generate** a GLB from an image or a prompt through a pluggable backend,
then **clean it up** with headless Blender to a low-poly triangle budget with smooth normals, UVs
and **named anchor empties**, and **preview** it (PNG, model-viewer page, A2UI surface).

Herramienta de la tribu para mallas 3D: generar GLB desde imagen o texto, limpiarlo a *low poly*
con anclajes con nombre y previsualizarlo. Ver [uso](docs/usage.md).

```sh
mesh cleanup --input piece.glb --output piece.low.glb --target-tris 800 --anchors anchors.json
mesh generate --image sheet.png --output out/helmet.glb --target-tris 3000 --anchors helmet.json --preview
mesh preview --input out/helmet.low.glb --lang en
```

| crate | role |
| --- | --- |
| `mesh-core` | IO-free types, validation, Blender job plan, `GenerateBackend` trait, fixture GLB |
| `mesh-ui` | IO-free A2UI v1.0 surface and viewer page |
| `mesh-runtime` | the single action table, backends (`fixture`, `service`, `fal`), bounded Blender runs |
| `mesh-cli` | `mesh` binary: one subcommand per action |
| `mesh-mcp` | `mesh-mcp` binary: one MCP tool per action (stdio) |
| `blender/` | `cleanup.py`, `preview.py` (GPL-2.0-or-later) |

Status: cleanup/preview verified on CPU; the GPU service is specified in
[docs/service-contract.md](docs/service-contract.md) but **not deployed**; the `fal` backend is
implemented but **not yet exercised with a real key**. Model choice:
[docs/model-comparison.md](docs/model-comparison.md).

## Development

```sh
git config core.hooksPath .githooks
cargo xtask fmt && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                 # Blender smoke tests skip if Blender is missing
DAIMON_MESH_REQUIRE_BLENDER=1 cargo test -p mesh-runtime --test blender_smoke
cargo build --release && sh scripts/smoke.sh
```

CI runs everything CPU-only with a pinned Blender 4.5 LTS (checksum-verified) and the fixture
backend. Licensed MIT OR Apache-2.0, except `blender/*.py` (GPL-2.0-or-later).
