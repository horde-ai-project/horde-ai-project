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

Model fingerprints are advertised only when `HORDE_COMFYUI_MODELS` points at a local models directory. Horde does not download checkpoints.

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
3. Run ComfyUI on `127.0.0.1:8188` (override with `HORDE_COMFYUI_URL`, loopback only).
4. Set `HORDE_COMFYUI_MODELS` to the models directory so fingerprints can be hashed and advertised.
5. Optionally set `HORDE_COMFYUI_CUSTOM_NODES`.

The stub executor still rejects `video_generate` (CI).

## Artifact

The attested result `output` is metadata (artifact id, length, SHA-256). Bytes move over the Noise mesh in chunks. The submitter saves them and serves `GET /v1/jobs/{id}/artifact` on localhost with the studio API key.

## Custom node

See [`adapters/comfyui/README.md`](../adapters/comfyui/README.md). The studio API key stays in `HORDE_API_KEY` or a local config file. Placeholders only in docs: `<api_key>`.

## Out of scope

Built-in Horde AI studio, public DHT join, credits, shipping model weights, installing ComfyUI from a job, and the unrelated AI Horde Comfy node.
