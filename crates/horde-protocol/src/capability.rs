use serde::{Deserialize, Serialize};

use crate::job::{ModelFingerprint, WorkKind};
use crate::support::VIDEO_MIN_VRAM_MB;
use crate::video::VideoPayload;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendKind {
    Stub,
    Cuda,
    Rocm,
    Cpu,
}

/// Software runtime advertised by a physical server.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeAdvert {
    /// `stub` or `comfyui`.
    pub executor: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comfyui_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comfyui_commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub torch_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu_api: Option<String>,
    #[serde(default)]
    pub custom_nodes: Vec<CustomNodeAdvert>,
}

impl Default for RuntimeAdvert {
    fn default() -> Self {
        Self {
            executor: "stub".into(),
            comfyui_version: None,
            comfyui_commit: None,
            torch_version: None,
            gpu_api: None,
            custom_nodes: Vec::new(),
        }
    }
}

/// Custom-node pack id + version only (never a filesystem path).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomNodeAdvert {
    pub id: String,
    pub version: String,
}

/// What a physical server advertises before accepting work.
///
/// Legacy peers omit the v2 fields. Those peers remain eligible for stub
/// fingerprint jobs and are excluded from `video_generate`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CapabilityAdvert {
    pub server_id: String,
    pub hostname: String,
    pub backend: BackendKind,
    pub vram_total_mb: u32,
    pub vram_free_mb: u32,
    pub agent_version: String,
    pub models: Vec<ModelFingerprint>,
    pub online: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advert_schema: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advertised_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepts_network_jobs: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draining: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub work_kinds: Vec<WorkKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<RuntimeAdvert>,
}

impl CapabilityAdvert {
    pub fn stub_local(server_id: impl Into<String>, hostname: impl Into<String>) -> Self {
        Self {
            server_id: server_id.into(),
            hostname: hostname.into(),
            backend: BackendKind::Stub,
            vram_total_mb: 0,
            vram_free_mb: 0,
            agent_version: env!("CARGO_PKG_VERSION").to_string(),
            models: vec![
                ModelFingerprint {
                    model_id: "stub/echo".into(),
                    revision_hash: "deadbeefcafebabe".into(),
                    tokenizer_revision: None,
                    precision: "fp16".into(),
                },
                ModelFingerprint {
                    model_id: "stub/tokenizer".into(),
                    revision_hash: "deadbeefcafebabe".into(),
                    tokenizer_revision: Some("tok-rev-1".into()),
                    precision: "fp16".into(),
                },
            ],
            online: true,
            advert_schema: Some(CAPABILITY_SCHEMA_V2.into()),
            advertised_at: None,
            accepts_network_jobs: Some(false),
            draining: Some(false),
            busy: Some(false),
            work_kinds: vec![
                WorkKind::StubEcho,
                WorkKind::TextGenerate,
                WorkKind::Tokenize,
                WorkKind::Embed,
            ],
            runtime: Some(RuntimeAdvert::default()),
        }
    }

    pub fn is_v2(&self) -> bool {
        self.advert_schema.as_deref() == Some(CAPABILITY_SCHEMA_V2)
    }

    pub fn supports_fingerprint(&self, fp: &ModelFingerprint) -> bool {
        self.models.iter().any(|m| fingerprints_match(m, fp, false))
    }

    pub fn supports_fingerprint_with_precision(&self, fp: &ModelFingerprint) -> bool {
        self.models.iter().any(|m| fingerprints_match(m, fp, true))
    }
}

pub const CAPABILITY_SCHEMA_V2: &str = "horde.capability.v2";

fn fingerprints_match(have: &ModelFingerprint, need: &ModelFingerprint, check_precision: bool) -> bool {
    if have.model_id != need.model_id || have.revision_hash != need.revision_hash {
        return false;
    }
    match (&need.tokenizer_revision, &have.tokenizer_revision) {
        (None, _) => {}
        (Some(n), Some(h)) if n == h => {}
        (Some(_), _) => return false,
    }
    if check_precision && !need.precision.is_empty() && have.precision != need.precision {
        return false;
    }
    true
}

/// Why a mesh video job cannot be assigned.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoMatchCode {
    MeshNotEnabled,
    NoConnectedPeers,
    AdvertStaleOrMissing,
    NoFingerprintMatch,
    NoVideoBackend,
    VramShort,
    ComfyuiUnavailable,
    CustomNodeMissing,
    PeersNotAccepting,
    AllPeersDeclined,
}

impl NoMatchCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::MeshNotEnabled => "mesh_not_enabled",
            Self::NoConnectedPeers => "no_connected_peers",
            Self::AdvertStaleOrMissing => "advert_stale_or_missing",
            Self::NoFingerprintMatch => "no_fingerprint_match",
            Self::NoVideoBackend => "no_video_backend",
            Self::VramShort => "vram_short",
            Self::ComfyuiUnavailable => "comfyui_unavailable",
            Self::CustomNodeMissing => "custom_node_missing",
            Self::PeersNotAccepting => "peers_not_accepting",
            Self::AllPeersDeclined => "all_peers_declined",
        }
    }
}

/// Candidate snapshot used by the submitter matcher (blocklist/mute already applied).
#[derive(Clone, Debug)]
pub struct MatchCandidate {
    pub peer_id: String,
    pub capability: Option<CapabilityAdvert>,
}

/// Classify why no peer matched a video job, preferring the most specific miss.
pub fn classify_video_no_match(
    candidates: &[MatchCandidate],
    fingerprint: &ModelFingerprint,
    requested_vram_mb: Option<u32>,
    payload: Option<&VideoPayload>,
) -> NoMatchCode {
    if candidates.is_empty() {
        return NoMatchCode::NoConnectedPeers;
    }
    let with_cap: Vec<_> = candidates
        .iter()
        .filter(|c| c.capability.is_some())
        .collect();
    if with_cap.is_empty() {
        return NoMatchCode::AdvertStaleOrMissing;
    }

    let mut saw_fingerprint = false;
    let mut saw_video_backend = false;
    let mut saw_vram = false;
    let mut saw_runtime = false;
    let mut saw_nodes_ok = false;
    let mut saw_accepting = false;

    for cand in &with_cap {
        let cap = cand.capability.as_ref().unwrap();
        if !cap.supports_fingerprint_with_precision(fingerprint) {
            continue;
        }
        saw_fingerprint = true;
        if !video_backend_ok(cap) {
            continue;
        }
        saw_video_backend = true;
        if !video_vram_ok(cap, requested_vram_mb) {
            continue;
        }
        saw_vram = true;
        if !video_runtime_ok(cap, payload) {
            continue;
        }
        saw_runtime = true;
        if !video_custom_nodes_ok(cap, payload) {
            continue;
        }
        saw_nodes_ok = true;
        if video_accepting_ok(cap) {
            saw_accepting = true;
        }
    }

    if !saw_fingerprint {
        NoMatchCode::NoFingerprintMatch
    } else if !saw_video_backend {
        NoMatchCode::NoVideoBackend
    } else if !saw_vram {
        NoMatchCode::VramShort
    } else if !saw_runtime {
        NoMatchCode::ComfyuiUnavailable
    } else if !saw_nodes_ok {
        NoMatchCode::CustomNodeMissing
    } else if !saw_accepting {
        NoMatchCode::PeersNotAccepting
    } else {
        NoMatchCode::NoFingerprintMatch
    }
}

pub fn peer_matches_video_job(
    cap: &CapabilityAdvert,
    fingerprint: &ModelFingerprint,
    requested_vram_mb: Option<u32>,
    payload: Option<&VideoPayload>,
) -> bool {
    cap.supports_fingerprint_with_precision(fingerprint)
        && video_backend_ok(cap)
        && video_vram_ok(cap, requested_vram_mb)
        && video_runtime_ok(cap, payload)
        && video_custom_nodes_ok(cap, payload)
        && video_accepting_ok(cap)
}

fn video_backend_ok(cap: &CapabilityAdvert) -> bool {
    if !cap.is_v2() {
        return false;
    }
    if !matches!(cap.backend, BackendKind::Cuda | BackendKind::Rocm) {
        return false;
    }
    cap.work_kinds.iter().any(|k| k == &WorkKind::VideoGenerate)
}

fn video_vram_ok(cap: &CapabilityAdvert, requested_vram_mb: Option<u32>) -> bool {
    let need = requested_vram_mb
        .unwrap_or(VIDEO_MIN_VRAM_MB)
        .max(VIDEO_MIN_VRAM_MB);
    cap.vram_free_mb >= need
}

fn video_runtime_ok(cap: &CapabilityAdvert, payload: Option<&VideoPayload>) -> bool {
    let Some(runtime) = &cap.runtime else {
        return false;
    };
    if runtime.executor != "comfyui" {
        return false;
    }
    if let Some(min) = payload.and_then(|p| p.min_comfyui_version.as_deref()) {
        let have = runtime.comfyui_version.as_deref().unwrap_or("");
        if !version_at_least(have, min) {
            return false;
        }
    }
    true
}

fn video_custom_nodes_ok(cap: &CapabilityAdvert, payload: Option<&VideoPayload>) -> bool {
    let Some(payload) = payload else {
        return true;
    };
    let have = cap
        .runtime
        .as_ref()
        .map(|r| r.custom_nodes.as_slice())
        .unwrap_or(&[]);
    payload.required_custom_nodes.iter().all(|need| {
        have.iter().any(|n| {
            n.id == need.id
                && (need.version.is_empty()
                    || n.version == need.version
                    || n.version == "unknown")
        })
    })
}

fn video_accepting_ok(cap: &CapabilityAdvert) -> bool {
    if !cap.online {
        return false;
    }
    if cap.draining.unwrap_or(false) || cap.busy.unwrap_or(false) {
        return false;
    }
    cap.accepts_network_jobs.unwrap_or(false)
}

/// Loose dotted version compare (`0.42.1` >= `0.42.0`). Non-numeric tails are ignored.
pub fn version_at_least(have: &str, need: &str) -> bool {
    fn parts(s: &str) -> Vec<u32> {
        s.trim()
            .trim_start_matches('v')
            .split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse().ok())
            .collect()
    }
    let h = parts(have);
    let n = parts(need);
    let len = h.len().max(n.len());
    for i in 0..len {
        let hv = *h.get(i).unwrap_or(&0);
        let nv = *n.get(i).unwrap_or(&0);
        if hv > nv {
            return true;
        }
        if hv < nv {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::RequiredCustomNode;

    fn video_fp() -> ModelFingerprint {
        ModelFingerprint {
            model_id: "comfy/checkpoints/demo.safetensors".into(),
            revision_hash: "abcd1234ffff".into(),
            tokenizer_revision: None,
            precision: "fp16".into(),
        }
    }

    fn video_advert() -> CapabilityAdvert {
        let mut cap = CapabilityAdvert::stub_local("s", "h");
        cap.backend = BackendKind::Cuda;
        cap.vram_total_mb = 24_576;
        cap.vram_free_mb = 20_000;
        cap.accepts_network_jobs = Some(true);
        cap.work_kinds.push(WorkKind::VideoGenerate);
        cap.models.push(video_fp());
        cap.runtime = Some(RuntimeAdvert {
            executor: "comfyui".into(),
            comfyui_version: Some("0.42.1".into()),
            comfyui_commit: None,
            torch_version: Some("2.12.1+cu130".into()),
            gpu_api: Some("cuda".into()),
            custom_nodes: vec![CustomNodeAdvert {
                id: "example_pack".into(),
                version: "1.0.0".into(),
            }],
        });
        cap
    }

    #[test]
    fn stub_advert_does_not_match_video() {
        let cap = CapabilityAdvert::stub_local("s", "h");
        assert!(!peer_matches_video_job(&cap, &video_fp(), Some(12_288), None));
    }

    #[test]
    fn v2_cuda_advert_matches_video() {
        let cap = video_advert();
        assert!(peer_matches_video_job(&cap, &video_fp(), Some(12_288), None));
    }

    #[test]
    fn classifies_vram_short() {
        let mut cap = video_advert();
        cap.vram_free_mb = 1024;
        let code = classify_video_no_match(
            &[MatchCandidate {
                peer_id: "p".into(),
                capability: Some(cap),
            }],
            &video_fp(),
            Some(12_288),
            None,
        );
        assert_eq!(code, NoMatchCode::VramShort);
    }

    #[test]
    fn classifies_missing_custom_node() {
        let cap = video_advert();
        let payload = VideoPayload {
            schema: crate::video::VIDEO_PAYLOAD_SCHEMA.into(),
            min_comfyui_version: None,
            required_custom_nodes: vec![RequiredCustomNode {
                id: "missing_pack".into(),
                version: String::new(),
            }],
            workflow: serde_json::json!({}),
            inputs: serde_json::json!({}),
            output: crate::video::VideoOutputSpec {
                container: "mp4".into(),
            },
        };
        let code = classify_video_no_match(
            &[MatchCandidate {
                peer_id: "p".into(),
                capability: Some(cap),
            }],
            &video_fp(),
            Some(12_288),
            Some(&payload),
        );
        assert_eq!(code, NoMatchCode::CustomNodeMissing);
    }

    #[test]
    fn version_compare() {
        assert!(version_at_least("v0.42.1", "0.42.0"));
        assert!(!version_at_least("0.41.9", "0.42.0"));
    }
}
