# ComfyUI Horde mesh adapter

Copyright (c) 2026 Adam Webber. PolyForm Noncommercial 1.0.0.

This folder is a ComfyUI custom node pack. It submits `video_generate` jobs to a **local** Horde studio API. Horde stays a P2P GPU substrate. This pack is not an AI studio and does not join the mesh itself.

## Install (operator copy)

Copy `horde_mesh_video` into the ComfyUI `custom_nodes` directory on the **submitter** machine, then restart ComfyUI.

## Secrets

- Set `HORDE_API_KEY` in the ComfyUI process environment, **or**
- Copy `horde_mesh_video.local.json.example` to `horde_mesh_video.local.json` and put the local studio key there.

Do not put the API key, invite token, or passphrase in the workflow JSON. The node refuses to run without a local key. `horde_mesh_video.local.json` is gitignored.

## Job

The node posts `POST /v1/jobs` with:

- `kind`: `video_generate`
- `routing`: `mesh`
- pinned `model_id` + `revision_hash`
- `requested_vram_mb` at least 12288
- payload schema `horde.comfy.video.v1`

It polls job status, then downloads `GET /v1/jobs/{id}/artifact`.

See [`docs/COMFYUI.md`](../../docs/COMFYUI.md).
