//! Versioned `video_generate` payload and artifact metadata.
//!
//! Horde stays a substrate: the payload names a ComfyUI workflow the peer already
//! knows how to run. Secrets, invite tokens, and submitter filesystem paths are
//! rejected.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{ProtocolError, ProtocolResult};

pub const VIDEO_PAYLOAD_SCHEMA: &str = "horde.comfy.video.v1";
pub const VIDEO_PAYLOAD_MAX_BYTES: usize = 256 * 1024;
pub const VIDEO_ARTIFACT_MAX_BYTES: u64 = 64 * 1024 * 1024;
pub const VIDEO_ARTIFACT_CHUNK_BYTES: usize = 24 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VideoPayload {
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_comfyui_version: Option<String>,
    #[serde(default)]
    pub required_custom_nodes: Vec<RequiredCustomNode>,
    #[serde(default)]
    pub workflow: Value,
    #[serde(default)]
    pub inputs: Value,
    #[serde(default)]
    pub output: VideoOutputSpec,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RequiredCustomNode {
    pub id: String,
    #[serde(default)]
    pub version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VideoOutputSpec {
    #[serde(default = "default_container")]
    pub container: String,
}

impl Default for VideoOutputSpec {
    fn default() -> Self {
        Self {
            container: default_container(),
        }
    }
}

fn default_container() -> String {
    "mp4".into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VideoArtifactMeta {
    pub schema: String,
    pub artifact_id: String,
    pub content_type: String,
    pub byte_length: u64,
    pub sha256_hex: String,
    pub container: String,
}

impl VideoPayload {
    pub fn parse(payload: &str) -> ProtocolResult<Self> {
        if payload.len() > VIDEO_PAYLOAD_MAX_BYTES {
            return Err(ProtocolError::InvalidVideoPayload(
                "video payload exceeds size cap".into(),
            ));
        }
        let parsed: Self = serde_json::from_str(payload).map_err(|e| {
            ProtocolError::InvalidVideoPayload(format!("video payload must be JSON: {e}"))
        })?;
        parsed.validate()?;
        Ok(parsed)
    }

    pub fn validate(&self) -> ProtocolResult<()> {
        if self.schema != VIDEO_PAYLOAD_SCHEMA {
            return Err(ProtocolError::InvalidVideoPayload(format!(
                "unsupported video payload schema {}",
                self.schema
            )));
        }
        if self.workflow.is_null() {
            return Err(ProtocolError::InvalidVideoPayload(
                "workflow must be a JSON object".into(),
            ));
        }
        reject_secrets_and_paths(&self.workflow)?;
        reject_secrets_and_paths(&self.inputs)?;
        Ok(())
    }

    pub fn workflow_is_empty(&self) -> bool {
        match &self.workflow {
            Value::Object(map) => map.is_empty(),
            Value::Null => true,
            _ => false,
        }
    }
}

fn reject_secrets_and_paths(value: &Value) -> ProtocolResult<()> {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let key = k.to_ascii_lowercase();
                if matches!(
                    key.as_str(),
                    "api_key"
                        | "apikey"
                        | "authorization"
                        | "invite_token"
                        | "token"
                        | "passphrase"
                        | "password"
                        | "secret"
                ) {
                    return Err(ProtocolError::InvalidVideoPayload(format!(
                        "video payload must not contain {k}"
                    )));
                }
                reject_secrets_and_paths(v)?;
            }
        }
        Value::Array(items) => {
            for item in items {
                reject_secrets_and_paths(item)?;
            }
        }
        Value::String(s) => {
            if looks_like_absolute_path(s) {
                return Err(ProtocolError::InvalidVideoPayload(
                    "video payload must not contain submitter filesystem paths".into(),
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

fn looks_like_absolute_path(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 3 {
        return false;
    }
    let bytes = t.as_bytes();
    // Windows drive path or UNC.
    if bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    t.starts_with("\\\\") || t.starts_with("/home/") || t.starts_with("/Users/")
}

impl VideoArtifactMeta {
    pub fn parse_from_output(output: &str) -> Option<Self> {
        serde_json::from_str(output).ok().filter(|m: &Self| {
            m.schema == "horde.comfy.video.artifact.v1" && !m.artifact_id.is_empty()
        })
    }
}

pub fn artifact_content_type(container: &str) -> &'static str {
    match container {
        "webm" => "video/webm",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "video/mp4",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_payload() {
        let raw = r#"{"schema":"horde.comfy.video.v1","workflow":{"1":{"class_type":"X"}},"inputs":{"prompt":"hi","seed":1},"output":{"container":"mp4"}}"#;
        let p = VideoPayload::parse(raw).unwrap();
        assert!(!p.workflow_is_empty());
    }

    #[test]
    fn rejects_api_key_in_payload() {
        let raw = r#"{"schema":"horde.comfy.video.v1","workflow":{"api_key":"nope"},"inputs":{},"output":{"container":"mp4"}}"#;
        assert!(VideoPayload::parse(raw).is_err());
    }

    #[test]
    fn rejects_windows_path() {
        let raw = r#"{"schema":"horde.comfy.video.v1","workflow":{"path":"C:\\models\\x.safetensors"},"inputs":{},"output":{"container":"mp4"}}"#;
        assert!(VideoPayload::parse(raw).is_err());
    }
}
