# ComfyUI video jobs on the Horde mesh

Copyright (c) 2026 Adam Webber. PolyForm Noncommercial 1.0.0.

Horde is a P2P GPU substrate. ComfyUI is the studio. A ComfyUI custom node on the submitter talks only to local Horde HTTP (`http://127.0.0.1:8787`). Horde assigns an invite-trusted peer whose capability advert matches the job. The peer runs ComfyUI on its own loopback.

There is no Horde studio UI for this path, no cryptocurrency, and no public DHT join.

## Capability advert

Each peer advertises:

- Horde `agent_version`
- backend (`cuda` / `rocm` when a GPU is probed; `stub` in CI)
- `vram_total_mb` / `vram_free_mb`
- model fingerprints (`model_id` + content `revision_hash`)
- v2 fields: `work_kinds`, `accepts_network_jobs`, `draining`, `busy`, and `runtime` (ComfyUI version, torch, custom-node ids)

Adverts are sent after the invite handshake, pushed when capability changes, refreshed about every 30 seconds, and answered on `CapabilityQuery`. Before a mesh `video_generate` assignment, the submitter queries stale adverts.

Model fingerprints are advertised only when a models directory is set. Use **Adapters** in the operator UI, or `HORDE_COMFYUI_MODELS` before the first save. Horde does not download checkpoints.

## Match and no-match

A mesh video job is offered only if a connected, unmuted, invite-trusted peer matches fingerprint (including precision), CUDA/ROCm, VRAM, `video_generate`, live ComfyUI runtime, required custom nodes, and `accepts_network_jobs`.

If none match, `POST /v1/jobs` returns HTTP 400 with `error` and `code` (`mesh_not_enabled`, `no_connected_peers`, `no_fingerprint_match`, `no_video_backend`, `vram_short`, `comfyui_unavailable`, `custom_node_missing`, `peers_not_accepting`, …). Routing `mesh` does not fall back to local stub execution.

## Payload

`payload` is a JSON string:

```json
{
  "schema": "horde.comfy.video.v1",
  "workflow": {},
  "inputs": { "prompt": "", "seed": 0 },
  "output": { "container": "mp4" }
}
```

The peer must already have the workflow nodes and the pinned checkpoint. Empty `workflow` is rejected at execute time. Secrets and submitter filesystem paths are rejected.

## Peer setup

1. Run Horde with mesh bound to a reachable address and invite-join.
2. Enable the member and set `accept_network_jobs`.
3. Run ComfyUI on `127.0.0.1:8188`.
4. Open the operator UI at `http://127.0.0.1:8787/ui/`.
5. Paste the studio API key from the startup log and click **Save**.
6. Click **Adapters**.
7. Edit the ComfyUI settings: enablement, loopback ComfyUI URL, models directory, optional custom-nodes directory, Horde base URL, artifact output directory, and custom node install directory.
8. Click **Save adapter**.
9. Click **Rescan models** to refresh fingerprints. Copy `model_id` and `revision_hash` into the ComfyUI node.

Until the first save, environment values seed the page: `HORDE_COMFYUI_URL`, `HORDE_COMFYUI_MODELS`, `HORDE_COMFYUI_CUSTOM_NODES`, `HORDE_BASE_URL`, and `HORDE_COMFY_OUTPUT`. After a save, `{data_dir}/adapters.json` is the source of truth. That file never stores the studio API key. ComfyUI and Horde URLs must be `http` loopback.

Directory settings must be absolute paths with no `..` segments. They must stay inside the Horde data directory, the process directory, the user profile, or an extra root listed in `HORDE_ADAPTER_PATH_ROOTS` (`;` on Windows, `:` elsewhere). Paths outside those roots are rejected.

The stub executor still rejects `video_generate` (CI). Disabling the adapter also stops video advertisement and execution.

## Artifact

The attested result `output` is metadata (artifact id, length, SHA-256). Bytes move over the Noise mesh in chunks. The submitter saves them and serves `GET /v1/jobs/{id}/artifact` on localhost with the studio API key.

## Custom node

See [`adapters/comfyui/README.md`](../adapters/comfyui/README.md). The studio API key stays in `HORDE_API_KEY` or the gitignored local config file. The Adapters page can write that local file when the node install directory is set. The key is write-only and is never returned by the API. Placeholders only in docs: `<api_key>`. Do not put the key in workflow JSON.

## Out of scope

Built-in Horde AI studio, public DHT join, credits, shipping model weights, installing ComfyUI from a job, and the unrelated AI Horde Comfy node.
