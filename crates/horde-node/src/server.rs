use std::path::PathBuf;
use std::sync::Arc;

use chrono::{Local, Timelike};
use horde_protocol::{
    CapabilityAdvert, JobRecord, JobResult, JobStatus, ProtocolError, ProtocolResult, ServerLimits,
    WorkKind,
};
use serde::Serialize;
use tokio::sync::RwLock;
use tracing::{info, warn};

use crate::adapters::{
    apply_node_config, comfy_status, load_comfy_settings, normalize_update, save_comfy_settings,
    ComfyUiAdapterSettings, ComfyUiAdapterStatus, ComfyUiAdapterUpdate,
};
use crate::comfy_executor::{read_artifact_file, ComfyUiExecutor};
use crate::executor::{GpuExecutor, StubExecutor};
use crate::keystore::IdentityKeys;
use crate::probe::build_capability;

/// Snapshot returned to the collective admin API.
#[derive(Clone, Debug, Serialize)]
pub struct ServerSnapshot {
    pub server_id: String,
    pub hostname: String,
    pub limits: ServerLimits,
    pub capability: CapabilityAdvert,
    pub node_id: String,
}

/// One physical OS host under a collective.
pub struct PhysicalServer {
    pub server_id: String,
    pub hostname: String,
    identity: IdentityKeys,
    limits: RwLock<ServerLimits>,
    capability: RwLock<CapabilityAdvert>,
    executor: StubExecutor,
    data_dir: Option<PathBuf>,
    adapter: Option<RwLock<ComfyUiAdapterSettings>>,
    adapter_source: RwLock<&'static str>,
    busy: RwLock<bool>,
    draining: RwLock<bool>,
}

impl PhysicalServer {
    /// CI / test constructor: stub capability, stub executor.
    pub fn new(server_id: impl Into<String>, hostname: impl Into<String>, identity: IdentityKeys) -> Self {
        let server_id = server_id.into();
        let hostname = hostname.into();
        let capability = CapabilityAdvert::stub_local(&server_id, &hostname);
        Self {
            server_id,
            hostname,
            identity,
            limits: RwLock::new(ServerLimits::default()),
            capability: RwLock::new(capability),
            executor: StubExecutor,
            data_dir: None,
            adapter: None,
            adapter_source: RwLock::new("environment"),
            busy: RwLock::new(false),
            draining: RwLock::new(false),
        }
    }

    /// Runtime constructor: live GPU / ComfyUI probe when hardware is present.
    pub fn with_runtime(
        server_id: impl Into<String>,
        hostname: impl Into<String>,
        identity: IdentityKeys,
        data_dir: PathBuf,
    ) -> Self {
        let mut server = Self::new(server_id, hostname, identity);
        let (settings, source) = load_comfy_settings(&data_dir);
        server.adapter = Some(RwLock::new(settings));
        server.adapter_source = RwLock::new(source);
        server.data_dir = Some(data_dir);
        server
    }

    pub fn node_fingerprint(&self) -> String {
        self.identity.node_id.fingerprint()
    }

    pub fn data_dir(&self) -> Option<&PathBuf> {
        self.data_dir.as_ref()
    }

    pub async fn set_draining(&self, draining: bool) {
        *self.draining.write().await = draining;
    }

    pub async fn refresh_capability(&self) -> CapabilityAdvert {
        let Some(adapter) = &self.adapter else {
            return self.capability.read().await.clone();
        };
        let Some(data_dir) = &self.data_dir else {
            return self.capability.read().await.clone();
        };
        let settings = adapter.read().await.clone();
        let cfg = settings.probe_config(data_dir);
        let limits = self.limits.read().await.clone();
        let busy = *self.busy.read().await;
        let draining = *self.draining.read().await;
        let cap = build_capability(
            &self.server_id,
            &self.hostname,
            limits.accept_network_jobs && limits.enabled,
            draining,
            busy,
            &cfg,
        )
        .await;
        *self.capability.write().await = cap.clone();
        cap
    }

    pub async fn comfy_adapter_status(&self) -> anyhow::Result<ComfyUiAdapterStatus> {
        let Some(adapter) = &self.adapter else {
            anyhow::bail!("adapter settings require a runtime server");
        };
        let Some(data_dir) = &self.data_dir else {
            anyhow::bail!("adapter settings require a data directory");
        };
        let settings = adapter.read().await.clone();
        let source = *self.adapter_source.read().await;
        Ok(comfy_status(data_dir, &settings, source).await)
    }

    pub async fn apply_comfy_adapter(
        &self,
        update: ComfyUiAdapterUpdate,
    ) -> anyhow::Result<ComfyUiAdapterStatus> {
        let Some(adapter) = &self.adapter else {
            anyhow::bail!("adapter settings require a runtime server");
        };
        let Some(data_dir) = &self.data_dir else {
            anyhow::bail!("adapter settings require a data directory");
        };
        let settings = normalize_update(data_dir, &update)?;
        apply_node_config(&settings, &update)?;
        save_comfy_settings(data_dir, &settings)?;
        *adapter.write().await = settings;
        *self.adapter_source.write().await = "saved";
        let _ = self.refresh_capability().await;
        self.comfy_adapter_status().await
    }

    pub async fn rescan_comfy_adapter(&self) -> anyhow::Result<ComfyUiAdapterStatus> {
        let _ = self.refresh_capability().await;
        self.comfy_adapter_status().await
    }

    pub async fn snapshot(&self) -> ServerSnapshot {
        ServerSnapshot {
            server_id: self.server_id.clone(),
            hostname: self.hostname.clone(),
            limits: self.limits.read().await.clone(),
            capability: self.capability.read().await.clone(),
            node_id: self.identity.node_id.fingerprint(),
        }
    }

    pub async fn set_limits(&self, limits: ServerLimits) -> ProtocolResult<()> {
        limits.validate()?;
        *self.limits.write().await = limits;
        info!(server_id = %self.server_id, "updated server limits");
        let _ = self.refresh_capability().await;
        Ok(())
    }

    pub async fn limits(&self) -> ServerLimits {
        self.limits.read().await.clone()
    }

    /// Whether this server may accept a job right now under hard caps + Phase C gates.
    pub async fn can_accept(&self, job: &JobRecord) -> ProtocolResult<()> {
        let adapter_enabled = match &self.adapter {
            Some(adapter) => adapter.read().await.enabled,
            None => false,
        };
        let limits = self.limits.read().await;
        if !limits.enabled {
            return Err(ProtocolError::LimitRejected("server disabled".into()));
        }
        let hour = Local::now().hour() as u8;
        if !limits.time_window.contains_hour(hour) {
            return Err(ProtocolError::LimitRejected(
                "outside configured time window".into(),
            ));
        }
        let cap = self.capability.read().await;
        if !cap.supports_fingerprint(&job.fingerprint) {
            return Err(ProtocolError::CapabilityMismatch(format!(
                "server lacks model {}",
                job.fingerprint.compact()
            )));
        }
        horde_protocol::check_resource_gate(
            &job.kind,
            &job.fingerprint,
            &cap,
            job.requested_vram_mb,
        )?;
        if let Some(need) = job.requested_vram_mb {
            if need > cap.vram_free_mb && cap.backend != horde_protocol::BackendKind::Stub {
                return Err(ProtocolError::CapabilityMismatch(format!(
                    "need {need} MiB VRAM, free {}",
                    cap.vram_free_mb
                )));
            }
        }
        if matches!(job.kind, WorkKind::VideoGenerate) {
            let runtime_ok = cap
                .runtime
                .as_ref()
                .map(|r| r.executor == "comfyui")
                .unwrap_or(false);
            if !adapter_enabled || !runtime_ok || self.data_dir.is_none() {
                return Err(ProtocolError::ResourceGate(
                    "video_generate requires an enabled loopback ComfyUI executor".into(),
                ));
            }
        }
        Ok(())
    }

    pub async fn run_job(self: &Arc<Self>, mut job: JobRecord) -> JobRecord {
        job.push_timeline(
            horde_protocol::JobTimelineEvent::new(JobStatus::Running)
                .with_server(self.server_id.clone())
                .with_note("local execute"),
        );
        *self.busy.write().await = true;
        let _ = self.refresh_capability().await;

        let outcome = if matches!(job.kind, WorkKind::VideoGenerate) {
            self.execute_video(&job).await
        } else {
            self.executor
                .execute(&job, &self.identity)
                .await
                .map_err(|e| e.to_string())
        };

        *self.busy.write().await = false;
        let _ = self.refresh_capability().await;

        match outcome {
            Ok(result) => {
                job.result = Some(result);
                job.error = None;
                job.push_timeline(
                    horde_protocol::JobTimelineEvent::new(JobStatus::Succeeded)
                        .with_server(self.server_id.clone()),
                );
            }
            Err(err) => {
                warn!(job_id = %job.id, error = %err, "job failed");
                job.error = Some(err.clone());
                job.result = None::<JobResult>;
                job.push_timeline(
                    horde_protocol::JobTimelineEvent::new(JobStatus::Failed)
                        .with_server(self.server_id.clone())
                        .with_note(err),
                );
            }
        }
        job
    }

    async fn execute_video(&self, job: &JobRecord) -> Result<JobResult, String> {
        let Some(data_dir) = &self.data_dir else {
            return Err(
                "video_generate rejected by stub executor; requires CUDA/ROCm resource gate".into(),
            );
        };
        let (enabled, url) = match &self.adapter {
            Some(adapter) => {
                let settings = adapter.read().await;
                (settings.enabled, settings.comfyui_url.clone())
            }
            None => (false, "http://127.0.0.1:8188".into()),
        };
        if !enabled {
            return Err("ComfyUI adapter is disabled".into());
        }
        ComfyUiExecutor::new(data_dir.clone(), url)
            .execute(job, &self.identity)
            .await
            .map_err(|e| e.to_string())
    }

    pub fn read_artifact(&self, job_id: &str, artifact_id: &str) -> ProtocolResult<Vec<u8>> {
        let Some(data_dir) = &self.data_dir else {
            return Err(ProtocolError::ArtifactNotFound);
        };
        read_artifact_file(data_dir, job_id, artifact_id).map_err(|_| ProtocolError::ArtifactNotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horde_protocol::{JobCreateRequest, ModelFingerprint, WorkKind};

    #[tokio::test]
    async fn stub_runs_echo_job() {
        let keys = IdentityKeys::generate();
        let server = Arc::new(PhysicalServer::new("srv-1", "localhost", keys));
        let job = JobRecord::new(JobCreateRequest {
            fingerprint: ModelFingerprint {
                model_id: "stub/echo".into(),
                revision_hash: "deadbeefcafebabe".into(),
                tokenizer_revision: None,
                precision: "fp16".into(),
            },
            kind: WorkKind::StubEcho,
            payload: "hi".into(),
            requested_vram_mb: None,
            routing: Default::default(),
            priority_hint: None,
        })
        .unwrap();
        assert!(server.can_accept(&job).await.is_ok());
        let done = server.run_job(job).await;
        assert_eq!(done.status, JobStatus::Succeeded);
        assert!(done.result.unwrap().output.contains("echo=hi"));
    }

    #[tokio::test]
    async fn stub_rejects_video_job() {
        let keys = IdentityKeys::generate();
        let server = Arc::new(PhysicalServer::new("srv-1", "localhost", keys));
        let payload = serde_json::json!({
            "schema": "horde.comfy.video.v1",
            "workflow": {"1": {"class_type": "Stub"}},
            "inputs": {"prompt": "x", "seed": 1},
            "output": {"container": "mp4"}
        })
        .to_string();
        let job = JobRecord::new(JobCreateRequest {
            fingerprint: ModelFingerprint {
                model_id: "stub/echo".into(),
                revision_hash: "deadbeefcafebabe".into(),
                tokenizer_revision: None,
                precision: "fp16".into(),
            },
            kind: WorkKind::VideoGenerate,
            payload,
            requested_vram_mb: Some(16_000),
            routing: Default::default(),
            priority_hint: None,
        })
        .unwrap();
        assert!(server.can_accept(&job).await.is_err());
    }
}
