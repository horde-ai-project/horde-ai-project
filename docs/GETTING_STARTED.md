# Getting Started

One page to go from zero to a running Horde node.

Copyright (c) 2026 Adam Webber.

## What Horde is

Invite-bounded **P2P GPU compute** for AI studios. Studios call the HTTP API. Horde ships a **localhost operator UI** (Host / Nodes / Jobs / Monitor) — not an AI studio — and does not use cryptocurrency.

## 1. Install Rust

Get a stable toolchain from [https://rustup.rs](https://rustup.rs), then confirm:

```bash
cargo --version
```

## 2. Clone and build

```bash
git clone https://github.com/horde-ai-project/horde-ai-project.git
cd horde-ai-project
cargo test --workspace
```

## 3. Set `HORDE_PASSPHRASE` and run

Pick your own passphrase (required; no default). Never commit it.

**Windows (PowerShell):**

```powershell
$env:HORDE_PASSPHRASE = '<set-your-own-passphrase>'
$env:HORDE_DATA_DIR = './horde-data'
$env:HORDE_BIND = '127.0.0.1:8787'
cargo run -p horde-api
```

**Linux (bash):**

```bash
export HORDE_PASSPHRASE='<set-your-own-passphrase>'
export HORDE_DATA_DIR=./horde-data
export HORDE_BIND=127.0.0.1:8787
cargo run -p horde-api
```

Copy the studio API key from the startup log. Check liveness:

```bash
curl -s http://127.0.0.1:8787/health
```

Open the operator UI at `http://127.0.0.1:8787/ui/`, paste the API key from the startup log, and click **Save**. To configure ComfyUI, click **Adapters**, edit the settings, click **Save adapter**, then click **Rescan models**. Directory paths must be absolute, must not contain `..`, and must stay inside the Horde data directory, the process directory, the user profile, or `HORDE_ADAPTER_PATH_ROOTS`. A dismissible first-run checklist walks bind → mint → join → submit. Day-to-day ops (shortcuts, theme OS sync, drain, invite TTL/QR, mute peer, result preview, mesh health, templates, export, join diagnostics, offline/throttle banners) are in the UI and in the bundled guide at `http://127.0.0.1:8787/ui/help/`. Or use `./scripts/horde-start.sh` / `.\scripts\horde-start.ps1` (optional browser open via `HORDE_OPEN_BROWSER=1`).

## 4. Call the API

Authenticated routes need:

`Authorization: Bearer <api_key>`

Example job (local stub):

```bash
curl -s -X POST http://127.0.0.1:8787/v1/jobs \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{
    "fingerprint": {
      "model_id": "stub/echo",
      "revision_hash": "deadbeefcafebabe",
      "precision": "fp16"
    },
    "kind": "stub_echo",
    "payload": "hello horde",
    "routing": "local"
  }'
```

Every job must pin `model_id` + `revision_hash`.

## 5. Optional: join an invite mesh

Mesh traffic uses its **own** listen address (not `HORDE_BIND`).

### Set the mesh bind

**At start (env default):**

```bash
# Same-machine demo only:
export HORDE_MESH_BIND=127.0.0.1:9797
# Other machines on the LAN (recommended for real joins):
# export HORDE_MESH_BIND=0.0.0.0:9797
```

Omit it to stay in local-only mode until you enable mesh later. A loopback mesh bind (`127.0.0.1` / `::1`) cannot accept joins from another computer (connection refused).

**While Horde is already running (no process restart):**

1. Open `http://127.0.0.1:8787/ui/` and paste your API key.
2. On **Host**, use **Mesh bind** → enter `host:port`. For another machine, use `0.0.0.0:9100` or this host’s LAN IP. Use `127.0.0.1:0` only for same-machine tests → **Apply bind**.
3. Or on **Nodes**, use **Set bind** the same way.

Same change over HTTP:

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/mesh/bind \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"bind":"0.0.0.0:9100"}'
```

`HORDE_MESH_BIND` is only the **startup** default. A runtime bind overrides it for the running process. Host status reads redacted `GET /v1/admin/config` (current `mesh_bind` / `mesh_enabled`). The passphrase is never sent or shown over HTTP.

### Invite and dial

1. Inviter mints `purpose: "mesh_join"` via `POST /v1/admin/invites` (or Nodes → Mint invite). The join URI / `mesh_addr` uses a **reachable** host:port. If mesh is bound to `0.0.0.0` or `::`, Horde puts this host’s LAN/routable IP in the invite. Mint **refuses** unbound or loopback-only mesh unless you pass `"local_only": true` (or check **Local-only invite** in the UI) for a same-machine join.
2. Joiner dials `POST /v1/admin/mesh/join` with the peer mesh address from the invite (not the HTTP bind, and not `127.0.0.1` unless both nodes share one machine).
3. Bootstrap peers are publish-only; invite join is still required for soft trust.

Quick demo script: `./scripts/demo-two-node.sh`.

## Where next

| Doc | Use when |
|-----|----------|
| [INSTALL.md](INSTALL.md) | Full install notes (Windows + Linux), env table, mesh safety |
| [OPERATIONS.md](OPERATIONS.md) | Plain-English how-to for Host, Nodes, Jobs, Monitor, and curl |
| [GLOSSARY.md](GLOSSARY.md) | Abbreviations, acronyms, and jargon in plain English |
| [api/README.md](api/README.md) | Endpoint reference for studios and admins |
| [openapi.yaml](openapi.yaml) | Machine-readable API contract |
| [README.md](../README.md) | Project overview and Phase D features |
