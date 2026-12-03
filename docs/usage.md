# daimon-mesh: uso / usage

Genera mallas 3D (GLB) desde imagen o texto y las limpia a *low poly* con anclajes con nombre.
Generates GLB meshes from an image or text and cleans them to low poly with named anchors.

## Instalar / install

```sh
cargo build --release            # target/release/mesh, target/release/mesh-mcp
export DAIMON_MESH_SCRIPTS=$PWD/blender   # o copiar blender/ a <prefix>/share/daimon-mesh/blender
```

Necesita **Blender ≥ 4.2** para `cleanup` y `preview` (CI usa 4.5 LTS; probado también con 5.3).
`generate` necesita un backend (ver abajo). Sin GPU: `cleanup`/`preview` corren en CPU.

## CLI

```sh
# 1. Limpiar una malla existente a 800 triángulos con anclajes
mesh cleanup --input pieza.glb --output pieza.low.glb --target-tris 800 --anchors anclajes.json

# 2. Mallas generadas (densas, cerradas): remesh vóxel antes de decimar
mesh cleanup --input crudo.glb --output low.glb --target-tris 1500 --remesh voxel --anchors anclajes.json

# 3. Generar + limpiar + vista previa en un paso
mesh generate --image lamina-casco.png --output out/casco.glb --target-tris 3000 --anchors casco.json --preview

# 4. Vista previa (PNG + visor HTML + superficie A2UI)
mesh preview --input out/casco.low.glb --lang es

mesh backends     # qué backends y Blender hay en este cuerpo
mesh --list       # acciones con su JSON Schema
```

Cada `--flag valor` es un campo del JSON de entrada (`--target-tris` → `target_tris`); también
`--json '{...}'`. La salida es JSON en stdout (informe de triángulos por parte, anclajes, tiempos).

### Anclajes / anchors

Archivo JSON (lista o `{"anchors": [...]}`). Cada anclaje es un *empty* con nombre en el GLB:

```json
{"anchors": [
  {"name": "anchor_visor", "bbox": [0.5, 0.55, 1.0], "snap": "surface", "align": "normal",
   "extras": {"role": "visor"}},
  {"name": "anchor_neck", "position": [0.0, 0.0, 0.0]}
]}
```

- `position`: metros en ejes glTF (Y arriba). `bbox`: posición normalizada 0..1 dentro de la caja de
  la malla limpia (x, y=arriba, z=frente).
- `snap: surface` lleva el punto a la superficie más cercana; `align: normal` orienta +Y local según
  la normal. `extras` se copia a `extras` del nodo glTF.
- Los *empties* que ya traía la entrada se conservan (`keep_existing_anchors`, por defecto `true`).

### Qué hace `cleanup`

1. Importa el GLB (fuente de sólo lectura), aplica transformaciones y **suelda vértices duplicados**
   (exportaciones facetadas/con costuras) para que la decimación pueda colapsar.
2. Reparte el presupuesto de triángulos entre objetos según su proporción (`merge: per_object`,
   conserva materiales) o une todo (`merge: join`).
3. Opcional `remesh: voxel | quadriflow`. **Guardia**: si el remesh pierde la forma (cáscaras
   abiertas, paredes muy finas) se descarta y la parte sólo se decima; el informe lo dice
   (`voxel-rejected(...)`).
4. Decimación *collapse* hasta el presupuesto, normales suaves por ángulo, UV (Smart UV Project si
   se perdieron o se hizo remesh), anclajes, export GLB + `<salida>.report.json`.

## MCP

`mesh-mcp` habla MCP (JSON-RPC por stdio). Herramientas: `generate`, `cleanup`, `preview`,
`backends`, con los mismos campos que la CLI. Ejemplo de configuración de cliente:

```json
{"mcpServers": {"mesh": {"command": "/ruta/a/mesh-mcp",
  "env": {"DAIMON_MESH_SCRIPTS": "/ruta/a/daimon-mesh/blender"}}}}
```

Igual que toda herramienta de la tribu: se usa a pedido humano; no hay servicio de fondo.

## Backends de generación

| backend | qué es | configuración |
| --- | --- | --- |
| `service` | servicio GPU propio (ver [contrato](service-contract.md)) | `DAIMON_MESH_SERVICE_URL` |
| `fal` | API hospedada fal.ai (cola); **sin verificar con clave real** | `DAIMON_MESH_FAL_KEY_FILE` (o `FAL_KEY`), `DAIMON_MESH_FAL_MODEL` (def. `fal-ai/trellis-2`) |
| `fixture` | blob orgánico determinista en CPU; **no** usa la imagen ni el texto | ninguna — sólo pruebas |

Sin backend configurado, `generate` falla con un mensaje claro: nunca cae en silencio al
`fixture`. La clave de fal se pasa a `curl` por stdin, nunca en la línea de comandos ni en logs.

Otras variables: `DAIMON_MESH_BLENDER` (ruta a Blender), `DAIMON_MESH_TIMEOUT_SECS` (def. 900,
por paso; el proceso se mata al vencer), `DAIMON_MESH_PREVIEW_ENGINE` (`workbench` o `cycles`;
`auto` prueba workbench y cae a cycles en CPU).

## Vista previa y publicación

`preview` escribe junto al GLB: `<x>.preview.png` (vista 3/4 con malla de alambre y anclajes
como esferas), `<x>.viewer.html` (`<model-viewer>` 4.0.0 con los anclajes como *hotspots*) y
`<x>.a2ui.json` (superficie A2UI v1.0, Basic Catalog: imagen, resumen, botón "Abrir visor 3D").
Para publicar, subir la carpeta (GLB + PNG + HTML) con el flujo de daimon-home del cuerpo.

## Límites

- `target_tris` 12..2 000 000; ≤ 256 anclajes; nombres `[A-Za-z0-9_.-]{1,63}`; prompt ≤ 2000
  caracteres; imagen ≤ 20 MiB (fal).
- La salida nunca puede ser la misma ruta que la entrada.
- Mallas de una sola pieza por generación; piezas con partes (casco + visor) requieren generar
  por separado o un modelo por partes.

## Licencias

- Código: MIT OR Apache-2.0. Scripts de Blender (`blender/*.py`, usan `bpy`): GPL-2.0-or-later
  (`blender/COPYING`); se ejecutan como proceso aparte, no se enlazan.
- `<model-viewer>`: Apache-2.0, cargado desde la CDN de Google por la página del visor.
- Modelos: ver [comparación](model-comparison.md). La licencia de cada modelo/servicio aplica a sus
  salidas (p. ej. exclusión territorial de Hunyuan, umbral de US$1M de Stability).
