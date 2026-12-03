# daimon-mesh GPU service contract (v1)

The `service` backend talks to one HTTP service that wraps the selected model on a GPU host. The
contract is deliberately small so the model behind it can change (TRELLIS.2 today, another one
later) without touching the CLI/MCP.

## Endpoints

`GET /v1/health` → `200` JSON:

```json
{"model": "trellis2-4b@<weights-sha256-prefix>", "gpu": "RTX 3090", "busy": false}
```

`POST /v1/generate` (multipart/form-data):

| field | type | notes |
| --- | --- | --- |
| `image` | file | PNG/JPEG/WebP, optional if `prompt` is given |
| `prompt` | text | optional; the service may run text→image first |
| `seed` | text (integer) | always sent by the client |

Response: `200` with `Content-Type: model/gltf-binary` and the GLB as the body. Optional headers
the client records in its receipt: `X-Mesh-Model`, `X-Mesh-Seconds`, `X-Mesh-Vram-Peak-MiB`.
Errors: non-2xx with a short JSON body `{"error": "..."}`; `503` + `Retry-After` when busy.

The client is `curl` with `--max-time DAIMON_MESH_TIMEOUT_SECS`. Reach a remote host through an
existing authorised tunnel (for example an SSH local forward to a loopback port) and set
`DAIMON_MESH_SERVICE_URL=http://127.0.0.1:<port>`. The service itself listens on loopback only.

## Deployment shape (not deployed yet)

Status 2026-12-03: **no service is deployed.** The only existing route to the 3090 host on this
body is a restricted file-transfer key; shell access and a current GPU-use agreement with the
host's operator are required first. The intended shape, to be verified on the host:

- Own user-level venv or container with pinned versions; weights downloaded once with their
  SHA-256 recorded next to the unit.
- **On demand**: systemd user `.socket` (loopback) activating the `.service`; the service exits
  after an idle period (for example 10 minutes) so the GPU is released and never pinned.
- **Bounded**: `MemoryMax=`, `CPUQuota=`, `RuntimeMaxSec=` per request batch, journald
  rate-limited/size-capped logs, one request at a time (`503` otherwise).
- **Polite**: before loading, check free VRAM (`nvidia-smi`) and refuse with `503` when another
  workload is using the GPU; follow whatever GPU priority policy the host operator sets (an earlier,
  expired policy required a wrapper and treated exit 75 as preemption).
