//! Live capability probe: GPU, loopback ComfyUI, and local model fingerprints.
//!
//! Paths stay on this host. Adverts carry ids, hashes, and versions only.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use horde_protocol::{
    BackendKind, CapabilityAdvert, CustomNodeAdvert, ModelFingerprint, RuntimeAdvert, WorkKind,
    CAPABILITY_SCHEMA_V2, VIDEO_MIN_VRAM_MB,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tracing::warn;

use crate::loopback_http::{http_get, LoopbackEndpoint};

#[derive(Clone, Debug, Default)]
pub struct ProbeConfig {
    /// When false, the adapter stays configured but is not advertised or executed.
    pub enabled: bool,
    pub comfy_url: String,
    pub models_dir: Option<PathBuf>,
    pub custom_nodes_dir: Option<PathBuf>,
    pub hash_cache_path: Option<PathBuf>,
}

impl ProbeConfig {
    pub fn from_env(data_dir: &Path) -> Self {
        let comfy_url = std::env::var("HORDE_COMFYUI_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:8188".into());
        // Model scan is opt-in so CI does not hash operator checkpoints.
        let models_dir = std::env::var("HORDE_COMFYUI_MODELS")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        let custom_nodes_dir = std::env::var("HORDE_COMFYUI_CUSTOM_NODES")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .or_else(default_custom_nodes_dir);
        Self {
            enabled: true,
            comfy_url,
            models_dir,
            custom_nodes_dir,
            hash_cache_path: Some(data_dir.join("capability-hash-cache.json")),
        }
    }
}

pub(crate) fn default_custom_nodes_dir() -> Option<PathBuf> {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let desktop = PathBuf::from(&local)
            .join("Comfy-Desktop/ComfyUI-Installs/ComfyUI/ComfyUI/custom_nodes");
        if desktop.is_dir() {
            return Some(desktop);
        }
    }
    None
}

#[derive(Clone, Debug)]
pub struct GpuSnapshot {
    pub backend: BackendKind,
    pub vram_total_mb: u32,
    pub vram_free_mb: u32,
}

pub fn probe_gpu() -> Option<GpuSnapshot> {
    if let Some(gpu) = probe_nvidia() {
        return Some(gpu);
    }
    probe_rocm()
}

fn probe_nvidia() -> Option<GpuSnapshot> {
    let out = Command::new("nvidia-smi")
        .args([
            "--query-gpu=memory.total,memory.free",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next()?.trim();
    let mut parts = line.split(',');
    let total: u32 = parts.next()?.trim().parse().ok()?;
    let free: u32 = parts.next()?.trim().parse().ok()?;
    Some(GpuSnapshot {
        backend: BackendKind::Cuda,
        vram_total_mb: total,
        vram_free_mb: free,
    })
}

fn probe_rocm() -> Option<GpuSnapshot> {
    let out = Command::new("rocm-smi")
        .args(["--showmeminfo", "vram", "--csv"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    // Best-effort: if ROCm is present but CSV parse fails, advertise the backend
    // with unknown free VRAM of 0 so the video gate still fails closed.
    Some(GpuSnapshot {
        backend: BackendKind::Rocm,
        vram_total_mb: 0,
        vram_free_mb: 0,
    })
}

#[derive(Clone, Debug, Default)]
pub struct ComfySnapshot {
    pub reachable: bool,
    pub version: Option<String>,
    pub commit: Option<String>,
    pub torch_version: Option<String>,
}

pub async fn probe_comfy(url: &str) -> ComfySnapshot {
    let Ok(ep) = LoopbackEndpoint::parse(url) else {
        warn!("ComfyUI URL rejected; loopback only");
        return ComfySnapshot::default();
    };
    let Ok((status, body)) = http_get(&ep, "/system_stats").await else {
        return ComfySnapshot::default();
    };
    if status != 200 {
        return ComfySnapshot::default();
    }
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body) else {
        return ComfySnapshot {
            reachable: true,
            ..ComfySnapshot::default()
        };
    };
    let version = v
        .pointer("/system/comfyui_version")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
        .or_else(|| {
            v.get("comfyui_version")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
        });
    ComfySnapshot {
        reachable: true,
        version,
        commit: v
            .pointer("/system/comfyui_commit")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
        torch_version: v
            .pointer("/system/pytorch_version")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
    }
}

pub fn list_custom_nodes(dir: &Path) -> Vec<CustomNodeAdvert> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name.ends_with(".example") || name == "__pycache__" {
            continue;
        }
        let path = entry.path();
        if path.is_dir() || name.ends_with(".py") {
            let id = name.trim_end_matches(".py").to_string();
            out.push(CustomNodeAdvert {
                id,
                version: "unknown".into(),
            });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct HashCache {
    files: HashMap<String, CachedHash>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CachedHash {
    size: u64,
    mtime_secs: u64,
    sha256_hex: String,
}

const MODEL_SUBDIRS: &[&str] = &[
    "checkpoints",
    "diffusion_models",
    "unet",
    "loras",
    "vae",
];

pub fn scan_model_fingerprints(models_dir: &Path, cache_path: Option<&Path>) -> Vec<ModelFingerprint> {
    let mut cache = cache_path
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<HashCache>(&s).ok())
        .unwrap_or_default();
    let mut models = Vec::new();
    for sub in MODEL_SUBDIRS {
        let dir = models_dir.join(sub);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let lower = name.to_ascii_lowercase();
            if !(lower.ends_with(".safetensors")
                || lower.ends_with(".ckpt")
                || lower.ends_with(".pt")
                || lower.ends_with(".bin"))
            {
                continue;
            }
            let Some(hash) = hash_file_cached(&path, &mut cache) else {
                continue;
            };
            models.push(ModelFingerprint {
                model_id: format!("comfy/{sub}/{name}"),
                revision_hash: hash,
                tokenizer_revision: None,
                precision: "fp16".into(),
            });
        }
    }
    if let Some(path) = cache_path {
        if let Ok(json) = serde_json::to_string_pretty(&cache) {
            let _ = fs::write(path, json);
        }
    }
    models.sort_by(|a, b| a.model_id.cmp(&b.model_id));
    models
}

fn hash_file_cached(path: &Path, cache: &mut HashCache) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    let size = meta.len();
    let mtime_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let key = path.to_string_lossy().to_string();
    if let Some(hit) = cache.files.get(&key) {
        if hit.size == size && hit.mtime_secs == mtime_secs {
            return Some(hit.sha256_hex.clone());
        }
    }
    let hash = sha256_file(path).ok()?;
    cache.files.insert(
        key,
        CachedHash {
            size,
            mtime_secs,
            sha256_hex: hash.clone(),
        },
    );
    Some(hash)
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 1024 * 64];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub async fn build_capability(
    server_id: &str,
    hostname: &str,
    accepts_network_jobs: bool,
    draining: bool,
    busy: bool,
    cfg: &ProbeConfig,
) -> CapabilityAdvert {
    let gpu = probe_gpu();
    let comfy = if cfg.enabled {
        probe_comfy(&cfg.comfy_url).await
    } else {
        ComfySnapshot::default()
    };
    let mut cap = CapabilityAdvert::stub_local(server_id, hostname);
    cap.advert_schema = Some(CAPABILITY_SCHEMA_V2.into());
    cap.advertised_at = Some(chrono::Utc::now().to_rfc3339());
    cap.accepts_network_jobs = Some(accepts_network_jobs);
    cap.draining = Some(draining);
    cap.busy = Some(busy);

    if let Some(gpu) = gpu {
        cap.backend = gpu.backend.clone();
        cap.vram_total_mb = gpu.vram_total_mb;
        cap.vram_free_mb = gpu.vram_free_mb;
        let mut runtime = RuntimeAdvert {
            executor: if comfy.reachable {
                "comfyui".into()
            } else {
                "stub".into()
            },
            comfyui_version: comfy.version.clone(),
            comfyui_commit: comfy.commit.clone(),
            torch_version: comfy.torch_version.clone(),
            gpu_api: Some(match gpu.backend {
                BackendKind::Rocm => "rocm".into(),
                _ => "cuda".into(),
            }),
            custom_nodes: cfg
                .custom_nodes_dir
                .as_deref()
                .map(list_custom_nodes)
                .unwrap_or_default(),
        };
        if !comfy.reachable {
            runtime.executor = "stub".into();
        }
        cap.runtime = Some(runtime);

        if cfg.enabled {
            if let Some(dir) = &cfg.models_dir {
                let hashed = scan_model_fingerprints(dir, cfg.hash_cache_path.as_deref());
                cap.models.extend(hashed);
            }
        }

        let video_ready = comfy.reachable
            && matches!(cap.backend, BackendKind::Cuda | BackendKind::Rocm)
            && cap.vram_free_mb >= VIDEO_MIN_VRAM_MB
            && cap.models.iter().any(|m| m.model_id.starts_with("comfy/"));
        if video_ready {
            cap.work_kinds.push(WorkKind::VideoGenerate);
        }
    }

    cap
}

