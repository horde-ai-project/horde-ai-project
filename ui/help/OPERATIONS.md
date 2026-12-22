# Operations guide

How to run each day-to-day Horde operation in plain English. This page assumes you already have the source on disk. For first-time install, see [INSTALL.md](INSTALL.md). For a short first run, see [GETTING_STARTED.md](GETTING_STARTED.md).

Copyright (c) 2026 Adam Webber.

Horde is an invite-bounded P2P GPU compute substrate for AI studios. The localhost UI is for **operators**, not an AI studio. There is **no cryptocurrency** and no spendable credits. Soft reputation is a local score among invite-trusted peers — not money.

Replace placeholders such as `<api_key>` and `<set-your-own-passphrase>` with your own values. Never put real secrets in docs or commits.

Default HTTP address in examples: `http://127.0.0.1:8787`. Authenticated calls need:

`Authorization: Bearer <api_key>`

---

## 1. Install, build, passphrase, start, stop, open the UI

### Build and test

```bash
cargo check --workspace
cargo test --workspace
```

GPU hardware is not required for stub tests.

### Set passphrase and environment

`HORDE_PASSPHRASE` is required. There is no default.

```bash
cp .env.example .env
# edit .env — set HORDE_PASSPHRASE=<set-your-own-passphrase>
```

Or export in the shell:

```bash
export HORDE_PASSPHRASE='<set-your-own-passphrase>'
export HORDE_DATA_DIR=./horde-data
export HORDE_BIND=127.0.0.1:8787
```

```powershell
$env:HORDE_PASSPHRASE = '<set-your-own-passphrase>'
$env:HORDE_DATA_DIR = './horde-data'
$env:HORDE_BIND = '127.0.0.1:8787'
```

Use the **same** passphrase whenever you reopen an existing data directory. The passphrase is never accepted over HTTP.

Useful optional vars (full table in [INSTALL.md](INSTALL.md)):

| Variable | Role |
|----------|------|
| `HORDE_BIND` | HTTP API + UI (default `127.0.0.1:8787`) |
| `HORDE_MESH_BIND` | **Startup** mesh listen address (optional). Use `0.0.0.0` or a LAN IP if other machines will join; loopback is same-machine only |
| `HORDE_OPEN_BROWSER` | `1` opens the UI when using start scripts |
| `HORDE_UI_DIR` | Override path to `ui/` assets |

### Start and stop

Prefer the host scripts (they load `.env`, write `horde.pid` / `horde.log`):

```bash
./scripts/horde-start.sh
# optional: HORDE_OPEN_BROWSER=1 ./scripts/horde-start.sh
./scripts/horde-stop.sh
```

```powershell
.\scripts\horde-start.ps1
# optional: .\scripts\horde-start.ps1 -OpenBrowser
.\scripts\horde-stop.ps1
```

Or run in the foreground:

```bash
cargo run -p horde-api
```

The browser **cannot** start or stop the binary. Passphrase stays on the host (env / `.env`).

### Open the operator UI

1. Copy the studio API key from the startup log (`horde.log` or console).
2. Open `http://127.0.0.1:8787/ui/` (root `/` redirects there).
3. Paste the key in the top bar → **Save**.

Quick check without the UI:

```bash
curl -s http://127.0.0.1:8787/health
curl -s http://127.0.0.1:8787/v1/meta
```

Four panels: **Host**, **Nodes**, **Jobs**, **Monitor**, plus **Help** (`/ui/help/`) for this guide bundled with the binary.

---

## 2. Host panel

### Status

Open **Host** and click **Refresh** (or wait for the online pill).

You see health, mode (local vs mesh), node ID, member/job counts, HTTP bind, data directory, and whether mesh is enabled.

API equivalents:

```bash
curl -s http://127.0.0.1:8787/health
curl -s http://127.0.0.1:8787/v1/admin/status -H "Authorization: Bearer <api_key>"
curl -s http://127.0.0.1:8787/v1/admin/config -H "Authorization: Bearer <api_key>"
```

`GET /v1/admin/config` is redacted: it shows bind / data dir / mesh flags and **never** the passphrase.

### Server limits

Under **Server limits**, pick a server, set GPU %, time window hours, disk budget (MiB), and whether the server is enabled / accepts network jobs → **Save limits**.

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/servers/<server_id>/limits \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{
    "gpu_percent": 50,
    "time_window": { "start_hour": 22, "end_hour": 7, "max_gpu_minutes_per_day": 240 },
    "disk_budget_mb": 50000,
    "accept_network_jobs": true,
    "enabled": true
  }'
```

### Mesh bind (runtime change)

Mesh uses a **separate** address from the HTTP API. You can set it at startup **or** while running (no process restart).

**At start:** set `HORDE_MESH_BIND`. Use `127.0.0.1:9797` only when every joiner is on **this** machine. For another computer, bind `0.0.0.0:9797` or this host’s LAN IP. Omit `HORDE_MESH_BIND` to stay local-only until you enable mesh later.

**While running:**

1. **Host → Mesh bind** — enter `host:port` (for example `0.0.0.0:9100`, or `127.0.0.1:0` for same-machine only) → **Apply bind**.
2. Or **Nodes → Set bind** the same way.

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/mesh/bind \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"bind":"0.0.0.0:9100"}'
```

That is a true in-process rebind. Port `0` asks the OS for a free port; the response shows the real address. Existing peer/trust/blocklist state is kept. `HORDE_MESH_BIND` remains only the startup default for the next process start.

A bind of `127.0.0.1` / `::1` is loopback: another machine that dials it gets connection refused. Bind a reachable address before minting a cross-machine invite.

### Theme

**Host → Theme** — pick a stylesheet (coffee, business blue/white, night-slate / charcoal dark themes, and others). Choice is stored in the browser only. Optionally enable **Sync with OS light/dark** so the UI follows `prefers-color-scheme` while remembering the last light and dark theme separately (`localStorage`).

### Keyboard shortcuts

Documented on **Host → Keyboard shortcuts** and in Help:

| Shortcut | Action |
|----------|--------|
| `Ctrl`/`⌘`+`Enter` | Submit job (Jobs panel) |
| `Ctrl`/`⌘`+`Shift`+`R` | Refresh mesh |
| `Ctrl`/`⌘`+`Shift`+`C` | Copy invite join link |
| `?` or `Ctrl`/`⌘`+`/` | Open Help |

### Offline / throttle banners

If `horde-api` is unreachable, an **API unreachable** banner appears and destructive actions (submit, mint, join, block, mute, drain, limits, bind, …) stay frozen until the API returns. A separate **Throttling** banner shows when the UI backs off polls after HTTP 429 / network errors, or when a mesh peer RTT is slow (≥ 250 ms). This is visibility only — it does not change server security policy.

### First-run checklist

On first open, a dismissible checklist tracks: save API key → bind mesh → mint invite → join → submit a job. Progress is stored in `localStorage` and can use join diagnostics. **Dismiss** hides the checklist until you clear site data.

### Extra API key

**Host → Extra API key** — enter a label → **Mint key**. Copy the new key when shown; treat it like a password.

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/api-keys \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"label":"operator"}'
```

### Graceful drain

**Host → Graceful drain → Begin drain** stops accepting new jobs (local submit and inbound mesh). In-flight jobs finish, then the process exits.

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/drain \
  -H "Authorization: Bearer <api_key>"
curl -s http://127.0.0.1:8787/v1/admin/drain \
  -H "Authorization: Bearer <api_key>"
```

### Why can’t I join? (diagnostics)

**Host → Why can’t I join?** checks API key presence, mesh bind, peer address parse, invite validity on this node, and clock skew vs the server.

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/diagnostics/join \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"peer_addr":"127.0.0.1:9797","token":"<invite_token>","client_time":"2026-11-19T12:00:00Z"}'
```

### Export (local-only)

**Host → Export** (also on Monitor) downloads jobs + peer stats as JSON or CSV. Nothing is uploaded.

```bash
curl -s http://127.0.0.1:8787/v1/admin/export \
  -H "Authorization: Bearer <api_key>" -o horde-export.json
```

---

## 3. Nodes panel (invite mesh)

Mesh is invite-bounded by default. Bootstrap peers are **publish-only** (they do not grant job trust). Soft trust still requires an invite join. Local blocklists always win over soft reputation.

### Mesh status

**Nodes → Refresh mesh** (or open the panel with a saved API key).

Shows bind, peers, bootstrap list, blocklist, and DHT flag.

```bash
curl -s http://127.0.0.1:8787/v1/admin/mesh/status \
  -H "Authorization: Bearer <api_key>"
```

### Mesh health strip

**Nodes → Mesh health** shows per-peer last-seen, RTT (Ping→Pong), and accept/reject rates from local soft reputation (read-only).

```bash
curl -s http://127.0.0.1:8787/v1/admin/mesh/health \
  -H "Authorization: Bearer <api_key>"
```

### Mint an invite

**Nodes → Mint invite**

1. Purpose: usually `mesh_join` (or `collective_join` for collective bookkeeping).
2. TTL in seconds (default 3600).
3. Optional note → **Mint**.
4. Copy the plaintext token **once** — it is not shown again.
5. The `horde://join?…` link and `mesh_addr` advertise a **reachable** mesh host:port. If the listener is `0.0.0.0` or `::`, the invite uses this host’s LAN/routable IP, not the unspecified address. Loopback (`127.0.0.1` / `::1`) and unbound mesh **refuse** mint unless you check **Local-only invite** (API: `"local_only": true`) for a same-machine join. The UI does not invent a localhost join URI from the bind fields.
6. The UI shows an **expiry countdown** from `expires_at`. **Renew (re-mint)** mints a fresh invite with the same purpose/TTL (plaintext shown once again).

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/invites \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"purpose":"mesh_join","ttl_secs":3600,"note":"lab peer"}'
```

Same-machine only (mesh may stay on loopback):

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/invites \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"purpose":"mesh_join","ttl_secs":3600,"local_only":true}'
```

### Join with an invite

On the joining node (**Nodes → Join with invite**):

1. Paste a `horde://join?…` link (or fill peer mesh address + token).
2. Peer mesh address is the inviter’s advertised mesh address from the join URI (`mesh_addr`), not the HTTP bind. Use a LAN/routable IP for another machine — `127.0.0.1` only works when both nodes share one host.
3. **Join**.

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/mesh/join \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"peer_addr":"127.0.0.1:9797","token":"<invite_token>"}'
```

Two-node loopback demo: `./scripts/demo-two-node.sh`.

### Bootstrap peers

**Nodes → Bootstrap peers** — comma-separated addresses → **Set bootstrap**.

This only replaces the publish-only dial list. It does **not** replace invite join.

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/mesh/bootstrap \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"peers":[{"addr":"127.0.0.1:9797","note":"seed"}]}'
```

### Blocklist

**Nodes → Blocklist** — enter a node ID → **Block** or **Unblock**.

Blocked peers stay denied even if soft scores look fine.

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/mesh/blocklist \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"node_id":"<node_id>"}'

curl -s -X DELETE http://127.0.0.1:8787/v1/admin/mesh/blocklist/<node_id> \
  -H "Authorization: Bearer <api_key>"
```

### Per-peer mute / pause accept

**Nodes → Per-peer mute / pause accept** soft-pauses **accepting inbound jobs** from one peer without kicking or blocklisting. The invite mesh session and reconnect trust stay intact. Muted peers show on the mesh health strip.

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/mesh/mute \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"node_id":"<node_id>"}'

curl -s http://127.0.0.1:8787/v1/admin/mesh/mute \
  -H "Authorization: Bearer <api_key>"

curl -s -X DELETE http://127.0.0.1:8787/v1/admin/mesh/mute/<node_id> \
  -H "Authorization: Bearer <api_key>"
```

### Public DHT stub (advanced, default off)

Under **Advanced: public DHT stub**, check enable → **Apply**. Or set `HORDE_PUBLIC_DHT=1` before start. The stub does not discover public peers; invite join remains the normal path.

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/mesh/dht \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"enabled":true}'
```

---

## 4. Jobs panel

The Jobs panel is a thin submit/poll tool for operators and integrators — not a full AI studio.

Every job must pin `model_id` and `revision_hash`. For `tokenize` / `embed`, also pin `tokenizer_revision`.

### Submit

**Jobs → Submit**

1. Choose kind (`stub_echo`, `tokenize`, `text_generate`, `embed`, `video_generate`).
2. Routing: `local` (this node), `mesh` (invite peers), or `auto` (local first, else mesh).
3. Fill fingerprint fields and payload → **Submit job**.
4. The new job ID is filled into **Track job**.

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

Optional soft `priority_hint` (0–100) mildly prefers reciprocal mesh peers. It is **not** a paid queue jump.

### Job templates / presets

**Jobs → Templates** saves common payload shapes (model id, VRAM/timeout hints, routing, payload) in **local browser storage** only. Apply a preset to fill the submit form.

### Poll, cancel, result, timeline, accept, reject

**Jobs → Track job** — paste a job ID:

| Button | What it does |
|--------|----------------|
| **Poll** | Latest status (includes timeline when available) |
| **Timeline** | State history: queued → scheduled → running → succeeded/failed/cancelled, with timestamps and peer/server |
| **Cancel** | Stop if not already finished |
| **Result** | Output + worker attestation when succeeded; small text/JSON shows an **inline preview** with optional download |
| **Accept** | You accept the attested result (updates soft reputation for mesh peers) |
| **Reject** | You reject it (same — local soft scores only) |

```bash
curl -s http://127.0.0.1:8787/v1/jobs/<job_id> \
  -H "Authorization: Bearer <api_key>"

curl -s http://127.0.0.1:8787/v1/jobs/<job_id>/timeline \
  -H "Authorization: Bearer <api_key>"

curl -s http://127.0.0.1:8787/v1/jobs/<job_id>/result \
  -H "Authorization: Bearer <api_key>"

curl -s -X POST http://127.0.0.1:8787/v1/jobs/<job_id>/cancel \
  -H "Authorization: Bearer <api_key>"

curl -s -X POST http://127.0.0.1:8787/v1/jobs/<job_id>/accept \
  -H "Authorization: Bearer <api_key>"

curl -s -X POST http://127.0.0.1:8787/v1/jobs/<job_id>/reject \
  -H "Authorization: Bearer <api_key>"
```

Attestations are for audit, not payment.

### Job history

**Refresh list** loads recent jobs from the server. This browser also remembers recent IDs locally; **Clear local history** drops only that browser list.

```bash
curl -s 'http://127.0.0.1:8787/v1/jobs?limit=50' \
  -H "Authorization: Bearer <api_key>"
```

---

## 5. Monitor panel

**Monitor** is a live snapshot of collective health. It refreshes while the panel is open.

### What you see

- Counts: members online, job count, mesh peers, mode
- **Members** table: server ID, host, GPU %, enabled, network jobs
- **Soft reputation**: local per-peer scores and fair-share settings — **not currency**, not transferable, not a global ban list
- **Recent jobs**: id, kind, status, routing, updated time

```bash
curl -s http://127.0.0.1:8787/v1/admin/status -H "Authorization: Bearer <api_key>"
curl -s http://127.0.0.1:8787/v1/admin/reputation -H "Authorization: Bearer <api_key>"
curl -s 'http://127.0.0.1:8787/v1/jobs?limit=30' -H "Authorization: Bearer <api_key>"
```

Optional: set a per-peer priority hint (0–100) among invite-trusted peers:

```bash
curl -s -X POST http://127.0.0.1:8787/v1/admin/reputation/<node_id>/priority \
  -H "Authorization: Bearer <api_key>" \
  -H 'Content-Type: application/json' \
  -d '{"priority_hint":80}'
```

Local mode (no mesh) does not apply soft-reputation effects between peers.

---

## 6. Adapters panel

**Adapters** configures studio adapters on this host. ComfyUI is the first adapter.

How to use the page:

1. Open `http://127.0.0.1:8787/ui/`.
2. Paste the studio API key from the Horde startup log and click **Save**.
3. Click **Adapters**.
4. Edit the ComfyUI settings on the form.
5. Click **Save adapter**.
6. Click **Rescan models** to refresh the fingerprint list.

On the ComfyUI form you can set:

- Enablement
- Loopback ComfyUI URL used by the peer executor
- Models directory used to hash and advertise fingerprints
- Optional custom-nodes directory
- Loopback Horde base URL used by the custom node
- Artifact output directory
- Custom node install directory
- A write-only studio API key for the custom node

Leave the key field blank to keep the current local key. The page reports only whether a key is stored. **Rescan models** refreshes fingerprints. Copy `model_id` and `revision_hash` into the ComfyUI node. Do not put the API key in workflow JSON.

```bash
curl -s http://127.0.0.1:8787/v1/admin/adapters -H "Authorization: Bearer <api_key>"
```

Until the first save, environment values seed the form. After a save, settings persist in the data directory and apply without a process restart. Directory settings must be absolute paths inside the Horde data directory, the process directory, the user profile, or `HORDE_ADAPTER_PATH_ROOTS`. `..` is rejected. See the ComfyUI notes in the repository docs.

---

## 7. Help (bundled operations guide)

Open **Help** in the operator UI, or browse `http://127.0.0.1:8787/ui/help/`. The page serves this `OPERATIONS.md` so the guide travels with the binary (under `ui/help/`).

### Keyboard shortcuts {#keyboard-shortcuts}

Same bindings as the Host panel: submit job (`Ctrl`/`⌘`+`Enter`), refresh mesh (`Ctrl`/`⌘`+`Shift`+`R`), copy invite (`Ctrl`/`⌘`+`Shift`+`C`), open help (`?` or `Ctrl`/`⌘`+`/`).

---

## Safety reminders

- Keep the admin HTTP API on loopback unless you know what you are doing.
- Treat `HORDE_PASSPHRASE`, API keys, and invite plaintext as secrets.
- Soft reputation never replaces your local blocklist.
- There is no cryptocurrency, convertible credit, or paid queue in Horde.

## Related docs

| Doc | Use when |
|-----|----------|
| [INSTALL.md](INSTALL.md) | Full install (Windows + Linux), env table |
| [GETTING_STARTED.md](GETTING_STARTED.md) | Short path from zero to first call |
| [GLOSSARY.md](../../docs/GLOSSARY.md) | Abbreviations, acronyms, and jargon |
| [api/README.md](api/README.md) | Endpoint reference |
| [openapi.yaml](../../docs/openapi.yaml) | Machine-readable contract |
| [README.md](../README.md) | Project overview |

## License

Horde is licensed under the [PolyForm Noncommercial License 1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0). See [`LICENSE`](../LICENSE).
