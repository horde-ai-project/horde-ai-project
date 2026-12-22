# Glossary

Plain-English meanings for abbreviations, acronyms, and jargon used in Horde docs, the OpenAPI contract, and the operator UI Help guide.

Copyright (c) 2026 Adam Webber.

Horde is an invite-bounded P2P GPU compute substrate for AI studios. There is **no cryptocurrency**, no spendable credits, and no paid queue. Soft reputation is a local score among invite-trusted peers — not money.

Replace placeholders such as `<api_key>` and `<set-your-own-passphrase>` with your own values. Never put real secrets in docs or commits.

---

## A–C

**Accept / reject**  
Operator or studio action on a finished job result. Accepting or rejecting an attested result updates **soft reputation** for mesh peers only (local scores). Attestations are for audit, not payment.

**API (Application Programming Interface)**  
The HTTP interface studios and operators call (default `http://127.0.0.1:8787`). Studio/admin routes live under `/v1/*`. Authenticated calls use `Authorization: Bearer <api_key>` except `/health` and `/v1/meta`.

**API key**  
Secret bearer token printed at startup (and optional extras minted via admin). Treat like a password. Docs use placeholders such as `<api_key>` only.

**Attestation**  
Worker-signed proof attached to a successful job result (Ed25519). Used for audit trails — not payment or credits.

**Bind**  
A listen address (`host:port`). Horde has two separate binds:
- **HTTP bind** (`HORDE_BIND`) — admin/studio API and operator UI
- **Mesh bind** (`HORDE_MESH_BIND` at startup, or runtime via UI / `POST /v1/admin/mesh/bind`) — invite peer channels only

**Blocklist**  
Local operator deny list of node IDs. Blocked peers stay denied even if soft reputation scores look fine. Blocklists override soft trust.

**Bootstrap peers**  
Optional publish-only dial list (`HORDE_BOOTSTRAP_PEERS` or admin mesh bootstrap). Helps discovery dialing only — does **not** grant job trust. Soft trust still requires an invite join.

**Collective**  
Logical node head: one peer identity that may schedule across one or more physical servers. Distinct from a single OS host.

**Collective join**  
Invite purpose (`collective_join`) used for collective bookkeeping / redeem flows. Mesh soft-trust normally uses `mesh_join`.

**Capability advert**  
Snapshot a peer sends after invite handshake and on refresh: backend, VRAM, model fingerprints, Horde version, and (v2) ComfyUI runtime, work kinds, and whether the peer accepts network jobs.

---

## D–J

**DHT (Distributed Hash Table)**  
Optional **public DHT stub** for discovery experiments. Default **off**. Opt in with `HORDE_PUBLIC_DHT=1` or `POST /v1/admin/mesh/dht`. The stub does not discover public peers; invite join remains the normal path. Related hooks include rate limits and **resource proof** challenges.

**Drain (graceful drain)**  
Stops accepting new jobs (local submit and inbound mesh). In-flight jobs finish, then the process exits. Host panel or `POST /v1/admin/drain`.

**Ed25519**  
Public-key signature scheme used for node identity and result attestations (worker signature over job output metadata).

**Fair-share**  
Local scheduling preference among invite-trusted mesh peers: prefer peers who recently completed accepted work for you; optionally ignore pure consumers after a configurable threshold. Not a credit ledger.

**Fingerprint (model fingerprint)**  
Required pin on every job: at least `model_id` + `revision_hash` (plus tokenizer/precision fields when applicable). Same pin + seed → deterministic chunk plans for tokenise/embed.

**`horde://`**  
URI scheme for invite join links (for example `horde://join?…`). Same invite as the plaintext token; the UI can show QR / copyable join URIs when mesh is bound to a reachable address. The `addr` query is the mesh host:port a joiner dials — a LAN/routable IP when the listener is `0.0.0.0` / `::`, not loopback unless the invite was minted `local_only`.

**Invite / invite-bounded**  
Short-lived token that grants soft trust (mesh join) or collective bookkeeping. Mesh is invite-bounded by default — peers must redeem a valid invite; public DHT is not a substitute.

**Invite plaintext**  
The one-time visible invite token returned when minting. Copy it once; treat it as a secret. Stored records keep hashed secrets only.

**Job**  
A unit of work submitted via `POST /v1/jobs` (kinds such as `stub_echo`, `tokenize`, `embed`, `text_generate`, `video_generate`). Must pin a fingerprint. Status includes optional **timeline** events.

---

## K–P

**Keystore**  
Local encrypted store for node keys, unlocked by `HORDE_PASSPHRASE`. Use the same passphrase whenever you reopen an existing data directory. The passphrase is never accepted or returned over HTTP.

**Local mode**  
Running without mesh enabled (no `HORDE_MESH_BIND` / no runtime mesh bind). Soft-reputation effects between peers do not apply.

**Loopback**  
Addresses such as `127.0.0.1` and `::1` that only accept connections from the same machine. Default HTTP bind is loopback for safety. A loopback **mesh** bind cannot accept joins from another computer.

**Mesh**  
Noise-encrypted peer channels among invited nodes. Listens on a **separate** address from the HTTP API and never carries admin traffic.

**Mesh join**  
Invite purpose (`mesh_join`) and the dial action (`POST /v1/admin/mesh/join`) that establishes soft trust with a peer’s mesh address + invite token.

**Mute / pause accept**  
Soft-pauses accepting **inbound jobs** from one peer without kicking or blocklisting. The invite mesh session and reconnect trust stay intact. Shown on the mesh health strip.

**Node / node ID**  
A Horde peer identity (often shown as a fingerprint / Ed25519 public key hex). Physical machines under a collective are **servers**; the logical peer is the node.

**Noise / Noise XX**  
Cryptographic handshake protocol used for mesh peer channels (Noise XX pattern). Separates mesh traffic from the HTTP admin/studio API.

**OpenAPI**  
Machine-readable HTTP API description (`docs/openapi.yaml`). The human guide is `docs/api/README.md`.

**Operator UI**  
Localhost browser panels at `/ui/` (Host, Nodes, Jobs, Monitor, Help). For node operators — **not** a built-in AI studio.

**P2P (peer-to-peer)**  
Nodes exchange mesh traffic directly among invite-trusted peers rather than through a central job broker for that mesh path.

**Passphrase (`HORDE_PASSPHRASE`)**  
Required secret that unlocks or creates the local keystore. No embedded default. Never commit real values; docs use `<set-your-own-passphrase>`.

**Peer**  
Another Horde node on the invite mesh (or listed as bootstrap). Peers may be muted, blocklisted, or scored via soft reputation.

**Physical server**  
One OS host registered under a collective, with GPU caps, time windows, disk budget, and accept-network-jobs flags.

**PolyForm NC (PolyForm Noncommercial License 1.0.0)**  
Horde’s license. See [`LICENSE`](../LICENSE) and [polyformproject.org](https://polyformproject.org/licenses/noncommercial/1.0.0). Copyright (c) 2026 Adam Webber.

**Priority hint**  
Optional soft preference value `0–100` on a job or per trusted peer. Mildly amplifies fair-share preference among invite-trusted peers — **not** a paid queue jump or credit spend.

**Publish-only**  
Bootstrap peer role: addresses you may dial for publish/discovery convenience, without granting job authority or soft trust.

---

## R–Z

**Rebind (runtime rebind)**  
Changing the mesh listen address while `horde-api` keeps running (`POST /v1/admin/mesh/bind` or Host/Nodes UI). True in-process socket replace — no process restart. Peer/trust/blocklist state is kept.

**Redacted config**  
`GET /v1/admin/config` shows bind, data dir, and mesh flags and **never** the passphrase.

**Resource proof**  
Optional DHT-related challenge/response hook (`/v1/admin/mesh/dht/challenge`) meant to raise the cost of abusive lookups when public DHT is enabled. Part of the opt-in stub — not a currency.

**Routing**  
Where a job may run: `local` (this node), `mesh` (invite peers), or `auto` (local first, else mesh).

**RTT (round-trip time)**  
Latency measured on mesh health as Ping→Pong time to a peer. The UI may show a throttling banner when peer RTT is slow (≥ 250 ms). Visibility only — not a security policy change.

**Soft reputation**  
Local, non-transferable per-peer scores among invite-trusted mesh peers (Phase D). Prefer reciprocal workers; never a global ban authority; never credits. Local **blocklists** always win.

**Soft trust**  
Trust established by a successful invite mesh join. Required for fair-share / soft-reputation effects. Bootstrap and DHT do not create it.

**Stub**  
Built-in stand-in implementation used without real GPU work (for example stub executor, `stub_echo` job kind, public DHT stub). Stub tests always run; GPU hardware is not required to build or test.

**Support matrix**  
Admin view of which work kinds are supported, backend/VRAM floors, shardability, and hard gates (for example video).

**Timeline**  
Ordered job state history (queued → scheduled → running → succeeded/failed/cancelled) with timestamps and peer/server when available.

**Tokenise / tokenize**  
Job kind that chunks text under one pinned fingerprint + `tokenizer_revision` + seed. Deterministic chunk plans for the same inputs.

**TTL (time to live)**  
How long an invite remains valid (seconds; UI default often 3600). Expiry countdown uses `expires_at`.

**VRAM**  
GPU memory budget (often MiB). Jobs may request `requested_vram_mb`; support matrix and limits enforce floors/caps.

---

## Related docs

| Doc | Use when |
|-----|----------|
| [GETTING_STARTED.md](GETTING_STARTED.md) | Short path from zero to first call |
| [INSTALL.md](INSTALL.md) | Full install, env table, mesh safety |
| [OPERATIONS.md](OPERATIONS.md) | Day-to-day Host / Nodes / Jobs / Monitor how-to |
| [api/README.md](api/README.md) | Human endpoint reference |
| [openapi.yaml](openapi.yaml) | Machine-readable API contract |
| [README.md](../README.md) | Project overview |

## License

Horde is licensed under the [PolyForm Noncommercial License 1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0). See [`LICENSE`](../LICENSE).
