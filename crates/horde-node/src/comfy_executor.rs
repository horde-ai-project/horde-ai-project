//! Peer-local ComfyUI executor. Talks only to loopback ComfyUI.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use horde_protocol::{
    artifact_content_type, JobRecord, JobResult, VideoArtifactMeta, VideoPayload,
    VIDEO_ARTIFACT_MAX_BYTES,
};
use sha2::{Digest, Sha256};
use tracing::info;

use crate::keystore::IdentityKeys;
use crate::loopback_http::{http_get, http_post_json, LoopbackEndpoint};

pub struct ComfyUiExecutor {
    pub data_dir: PathBuf,
    pub comfy_url: String,
}

impl ComfyUiExecutor {
    pub fn new(data_dir: PathBuf, comfy_url: String) -> Self {
        Self { data_dir, comfy_url }
    }

    pub fn artifact_path(&self, job_id: &str, artifact_id: &str) -> PathBuf {
        self.data_dir
            .join("artifacts")
            .join(sanitize_id(job_id))
            .join(sanitize_id(artifact_id))
    }

    pub async fn execute(&self, job: &JobRecord, keys: &IdentityKeys) -> Result<JobResult> {
        let started = Instant::now();
        let payload = VideoPayload::parse(&job.payload).map_err(|e| anyhow!(e.to_string()))?;
        if payload.workflow_is_empty() {
            bail!("video workflow is empty; peer will not invent a graph");
        }
        let ep = LoopbackEndpoint::parse(&self.comfy_url)?;
        let prompt_body = serde_json::json!({
            "prompt": payload.workflow,
            "client_id": format!("horde-{}", job.id),
        });
        let (status, body) = http_post_json(&ep, "/prompt", prompt_body.to_string().as_bytes()).await?;
        if status != 200 {
            bail!("ComfyUI /prompt returned HTTP {status}");
        }
        let queued: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
        let prompt_id = queued
            .get("prompt_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow!("ComfyUI /prompt missing prompt_id"))?
            .to_string();

        let history = wait_history(&ep, &prompt_id).await?;
        let (filename, subfolder, folder_type) = first_output_file(&history, &prompt_id)
            .ok_or_else(|| anyhow!("ComfyUI history contained no output file"))?;
        let view = format!(
            "/view?filename={}&subfolder={}&type={}",
            urlencoding_minimal(&filename),
            urlencoding_minimal(&subfolder),
            urlencoding_minimal(&folder_type)
        );
        let (vstatus, bytes) = http_get(&ep, &view).await?;
        if vstatus != 200 {
            bail!("ComfyUI /view returned HTTP {vstatus}");
        }
        if bytes.len() as u64 > VIDEO_ARTIFACT_MAX_BYTES {
            bail!("video artifact exceeds size cap");
        }
        if bytes.is_empty() {
            bail!("ComfyUI returned an empty artifact");
        }

        let container = payload.output.container.clone();
        let artifact_id = format!("{}.{}", job.id, container);
        let path = self.artifact_path(&job.id.to_string(), &artifact_id);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, &bytes)?;
        let sha = hex::encode(Sha256::digest(&bytes));
        let meta = VideoArtifactMeta {
            schema: "horde.comfy.video.artifact.v1".into(),
            artifact_id: artifact_id.clone(),
            content_type: artifact_content_type(&container).into(),
            byte_length: bytes.len() as u64,
            sha256_hex: sha,
            container,
        };
        let output = serde_json::to_string(&meta)?;
        let wall_time_ms = started.elapsed().as_millis() as u64;
        let attestation = keys.sign_attestation(
            &job.fingerprint,
            "comfyui-loopback/0.1",
            wall_time_ms,
            &output,
        );
        info!(job_id = %job.id, bytes = bytes.len(), "comfy executor finished");
        Ok(JobResult {
            output,
            attestation,
        })
    }
}

async fn wait_history(ep: &LoopbackEndpoint, prompt_id: &str) -> Result<serde_json::Value> {
    let path = format!("/history/{prompt_id}");
    for _ in 0..900 {
        let (status, body) = http_get(ep, &path).await?;
        if status == 200 {
            let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            if v.get(prompt_id).is_some() {
                return Ok(v);
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    bail!("ComfyUI prompt timed out")
}

fn first_output_file(history: &serde_json::Value, prompt_id: &str) -> Option<(String, String, String)> {
    let outputs = history.get(prompt_id)?.get("outputs")?;
    let obj = outputs.as_object()?;
    for node in obj.values() {
        for key in ["gifs", "videos", "images"] {
            if let Some(arr) = node.get(key).and_then(|v| v.as_array()) {
                for item in arr {
                    let filename = item.get("filename")?.as_str()?.to_string();
                    let subfolder = item
                        .get("subfolder")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let folder_type = item
                        .get("type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("output")
                        .to_string();
                    if filename.contains("..") || subfolder.contains("..") {
                        continue;
                    }
                    return Some((filename, subfolder, folder_type));
                }
            }
        }
    }
    None
}

fn sanitize_id(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
        .collect()
}

fn urlencoding_minimal(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn read_artifact_file(data_dir: &Path, job_id: &str, artifact_id: &str) -> Result<Vec<u8>> {
    let path = data_dir
        .join("artifacts")
        .join(sanitize_id(job_id))
        .join(sanitize_id(artifact_id));
    let bytes = std::fs::read(&path).with_context(|| "artifact missing")?;
    if bytes.len() as u64 > VIDEO_ARTIFACT_MAX_BYTES {
        bail!("video artifact exceeds size cap");
    }
    Ok(bytes)
}

pub fn write_artifact_file(
    data_dir: &Path,
    job_id: &str,
    artifact_id: &str,
    bytes: &[u8],
) -> Result<()> {
    if bytes.len() as u64 > VIDEO_ARTIFACT_MAX_BYTES {
        bail!("video artifact exceeds size cap");
    }
    let path = data_dir
        .join("artifacts")
        .join(sanitize_id(job_id))
        .join(sanitize_id(artifact_id));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)?;
    Ok(())
}
