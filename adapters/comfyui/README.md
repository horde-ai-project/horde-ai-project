# ComfyUI Horde mesh adapter

Copyright (c) 2026 Adam Webber. PolyForm Noncommercial 1.0.0.

This folder is a ComfyUI custom node pack. It submits `video_generate` jobs to a **local** Horde studio API. Horde stays a P2P GPU substrate. This pack is not an AI studio and does not join the mesh itself.

## Install (operator copy)

Copy `horde_mesh_video` into the ComfyUI `custom_nodes` directory on the **submitter** machine, then restart ComfyUI.

## Secrets

- Set `HORDE_API_KEY` in the ComfyUI process environment, **or**
- Copy `horde_mesh_video.local.json.example` to `horde_mesh_video.local.json` and put the local studio key there, **or**
- In the operator UI, open `http://127.0.0.1:8787/ui/`, paste the studio API key from the Horde startup log, and click **Save**. Click **Adapters**, edit the ComfyUI settings, click **Save adapter**, then click **Rescan models**. Set the custom node install directory and a write-only studio API key on that page. Horde writes `horde_mesh_video.local.json` and never returns the key. Directory paths must be absolute, must not contain `..`, and must stay inside the Horde data directory, the process directory, the user profile, or `HORDE_ADAPTER_PATH_ROOTS`.

`HORDE_BASE_URL` and `HORDE_COMFY_OUTPUT` override the local file. The Adapters page edits the Horde base URL and artifact output directory, and writes them into the local file when the install directory is set.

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
