"""ComfyUI nodes that submit video_generate jobs to a local Horde studio API."""

from __future__ import annotations

import json
import os
import time
import urllib.error
import urllib.request
from pathlib import Path

DEFAULT_BASE = "http://127.0.0.1:8787"
CONFIG_NAME = "horde_mesh_video.local.json"


def _local_config() -> dict:
    path = Path(__file__).resolve().parent / CONFIG_NAME
    if not path.is_file():
        return {}
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {}


def _api_key() -> str:
    env = os.environ.get("HORDE_API_KEY", "").strip()
    if env:
        return env
    return str(_local_config().get("api_key", "")).strip()


def _base_url() -> str:
    env = os.environ.get("HORDE_BASE_URL", "").strip()
    if env:
        return env.rstrip("/")
    cfg = str(_local_config().get("base_url", "")).strip()
    return (cfg or DEFAULT_BASE).rstrip("/")


def _output_dir() -> Path:
    env = os.environ.get("HORDE_COMFY_OUTPUT", "").strip()
    if env:
        return Path(env).resolve()
    cfg = str(_local_config().get("output_dir", "")).strip()
    return Path(cfg or ".").resolve()


def _request(method: str, path: str, body: dict | None = None, raw: bool = False):
    key = _api_key()
    if not key:
        raise RuntimeError(
            "Horde API key missing. Set HORDE_API_KEY or a local config file; "
            "do not put the key in the workflow."
        )
    data = None if body is None else json.dumps(body).encode("utf-8")
    req = urllib.request.Request(
        _base_url() + path,
        data=data,
        method=method,
        headers={
            "Authorization": f"Bearer {key}",
            "Accept": "application/json" if not raw else "*/*",
        },
    )
    if body is not None:
        req.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(req, timeout=60) as resp:
            payload = resp.read()
            if raw:
                return payload
            return json.loads(payload.decode("utf-8"))
    except urllib.error.HTTPError as err:
        detail = err.read().decode("utf-8", errors="replace")
        raise RuntimeError(f"Horde HTTP {err.code}: {detail}") from err


class HordeMeshVideoSubmit:
    """Submit a video_generate job with routing mesh and wait for the artifact."""

    @classmethod
    def INPUT_TYPES(cls):
        return {
            "required": {
                "model_id": ("STRING", {"default": "comfy/checkpoints/example.safetensors"}),
                "revision_hash": ("STRING", {"default": ""}),
                "prompt": ("STRING", {"multiline": True, "default": ""}),
                "seed": ("INT", {"default": 0, "min": 0, "max": 2**31 - 1}),
                "workflow_json": ("STRING", {"multiline": True, "default": "{}"}),
                "requested_vram_mb": ("INT", {"default": 12288, "min": 12288, "max": 131072}),
            },
            "optional": {
                "precision": ("STRING", {"default": "fp16"}),
                "min_comfyui_version": ("STRING", {"default": ""}),
                "required_custom_nodes": ("STRING", {"default": ""}),
                "timeout_secs": ("INT", {"default": 900, "min": 30, "max": 7200}),
            },
        }

    RETURN_TYPES = ("STRING", "STRING")
    RETURN_NAMES = ("job_id", "artifact_path")
    FUNCTION = "submit"
    CATEGORY = "horde"
    OUTPUT_NODE = True

    def submit(
        self,
        model_id,
        revision_hash,
        prompt,
        seed,
        workflow_json,
        requested_vram_mb,
        precision="fp16",
        min_comfyui_version="",
        required_custom_nodes="",
        timeout_secs=900,
    ):
        try:
            workflow = json.loads(workflow_json or "{}")
        except json.JSONDecodeError as err:
            raise RuntimeError(f"workflow_json is not valid JSON: {err}") from err
        nodes = []
        for item in [p.strip() for p in (required_custom_nodes or "").split(",") if p.strip()]:
            if ":" in item:
                nid, ver = item.split(":", 1)
                nodes.append({"id": nid, "version": ver})
            else:
                nodes.append({"id": item, "version": ""})
        payload = {
            "schema": "horde.comfy.video.v1",
            "workflow": workflow,
            "inputs": {"prompt": prompt, "seed": int(seed)},
            "output": {"container": "mp4"},
            "required_custom_nodes": nodes,
        }
        if min_comfyui_version.strip():
            payload["min_comfyui_version"] = min_comfyui_version.strip()
        body = {
            "fingerprint": {
                "model_id": model_id,
                "revision_hash": revision_hash,
                "precision": precision or "fp16",
            },
            "kind": "video_generate",
            "payload": json.dumps(payload),
            "requested_vram_mb": int(requested_vram_mb),
            "routing": "mesh",
        }
        created = _request("POST", "/v1/jobs", body)
        job_id = created.get("id")
        if not job_id:
            raise RuntimeError(f"Horde did not return a job id: {created}")
        deadline = time.time() + int(timeout_secs)
        status = created
        while time.time() < deadline:
            status = _request("GET", f"/v1/jobs/{job_id}")
            state = status.get("status")
            if state in ("succeeded", "failed", "cancelled"):
                break
            time.sleep(2)
        else:
            raise RuntimeError(f"Horde job {job_id} timed out")
        if status.get("status") != "succeeded":
            raise RuntimeError(
                f"Horde job {job_id} ended as {status.get('status')}: {status.get('error')}"
            )
        artifact = _request("GET", f"/v1/jobs/{job_id}/artifact", raw=True)
        out_dir = _output_dir()
        out_dir.mkdir(parents=True, exist_ok=True)
        out_path = out_dir / f"horde-{job_id}.mp4"
        out_path.write_bytes(artifact)
        return (str(job_id), str(out_path))


NODE_CLASS_MAPPINGS = {"HordeMeshVideoSubmit": HordeMeshVideoSubmit}
NODE_DISPLAY_NAME_MAPPINGS = {"HordeMeshVideoSubmit": "Horde Mesh Video Submit"}
