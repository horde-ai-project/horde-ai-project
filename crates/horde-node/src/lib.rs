//! Physical-server agent: passphrase keystore, resource caps, stub GPU executor.
//!
//! CI stays on `StubExecutor`. When a CUDA/ROCm GPU and loopback ComfyUI are
//! present, video jobs run through the local ComfyUI HTTP API.

mod adapters;
mod comfy_executor;
mod executor;
mod keystore;
mod loopback_http;
mod probe;
mod server;

pub use adapters::{
    apply_node_config, comfy_status, load_comfy_settings, normalize_update, save_comfy_settings,
    ComfyUiAdapterSettings, ComfyUiAdapterStatus, ComfyUiAdapterUpdate,
};
pub use comfy_executor::{read_artifact_file, write_artifact_file, ComfyUiExecutor};
pub use executor::{GpuExecutor, StubExecutor};
pub use keystore::{EncryptedKeystore, IdentityKeys, KeystoreError};
pub use probe::{build_capability, probe_comfy, probe_gpu, ProbeConfig};
pub use server::{PhysicalServer, ServerSnapshot};
