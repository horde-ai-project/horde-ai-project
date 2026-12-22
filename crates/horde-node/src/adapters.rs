//! Operator adapter settings. Secrets stay out of this file.
//!
//! ComfyUI settings live in `{data_dir}/adapters.json`. The studio API key is
//! never stored there. A write-only key may be copied into the ComfyUI node's
//! gitignored local config when the operator names that install directory.

use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use horde_protocol::ModelFingerprint;
use serde::{Deserialize, Serialize};

use crate::loopback_http::LoopbackEndpoint;
use crate::probe::{probe_comfy, scan_model_fingerprints, ProbeConfig};

const ADAPTERS_FILE: &str = "adapters.json";
const NODE_CONFIG_NAME: &str = "horde_mesh_video.local.json";
const DEFAULT_COMFY_URL: &str = "http://127.0.0.1:8188";
const DEFAULT_HORDE_URL: &str = "http://127.0.0.1:8787";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ComfyUiAdapterSettings {
    pub enabled: bool,
    pub comfyui_url: String,
    #[serde(default)]
    pub models_dir: String,
    #[serde(default)]
    pub custom_nodes_dir: String,
    pub horde_base_url: String,
    #[serde(default)]
    pub output_dir: String,
    #[serde(default)]
    pub node_install_dir: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct AdapterFile {
    #[serde(default)]
    comfyui: Option<ComfyUiAdapterSettings>,
}

/// Write-only update. `api_key` is accepted once and never returned.
#[derive(Clone, Debug, Deserialize)]
pub struct ComfyUiAdapterUpdate {
    pub enabled: bool,
    pub comfyui_url: String,
    #[serde(default)]
    pub models_dir: String,
    #[serde(default)]
    pub custom_nodes_dir: String,
    pub horde_base_url: String,
    #[serde(default)]
    pub output_dir: String,
    #[serde(default)]
    pub node_install_dir: String,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub clear_api_key: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ComfyUiAdapterStatus {
    pub id: &'static str,
    pub name: &'static str,
    pub settings: ComfyUiAdapterSettings,
    pub api_key_configured: bool,
    pub comfyui_reachable: bool,
    pub comfyui_version: Option<String>,
    pub models: Vec<ModelFingerprint>,
    pub settings_source: &'static str,
}

impl ComfyUiAdapterSettings {
    pub fn from_env() -> Self {
        let comfyui_url = std::env::var("HORDE_COMFYUI_URL")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_COMFY_URL.into());
        let models_dir = std::env::var("HORDE_COMFYUI_MODELS")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_default();
        let custom_nodes_dir = std::env::var("HORDE_COMFYUI_CUSTOM_NODES")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_default();
        let horde_base_url = std::env::var("HORDE_BASE_URL")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_HORDE_URL.into());
        let output_dir = std::env::var("HORDE_COMFY_OUTPUT")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_default();
        Self {
            enabled: true,
            comfyui_url,
            models_dir,
            custom_nodes_dir,
            horde_base_url,
            output_dir,
            node_install_dir: String::new(),
        }
    }

    pub fn probe_config(&self, data_dir: &Path) -> ProbeConfig {
        let custom = nonempty(&self.custom_nodes_dir).map(PathBuf::from);
        ProbeConfig {
            enabled: self.enabled,
            comfy_url: self.comfyui_url.clone(),
            models_dir: nonempty(&self.models_dir).map(PathBuf::from),
            custom_nodes_dir: custom.or_else(crate::probe::default_custom_nodes_dir),
            hash_cache_path: Some(data_dir.join("capability-hash-cache.json")),
        }
    }
}

pub fn adapters_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ADAPTERS_FILE)
}

pub fn load_comfy_settings(data_dir: &Path) -> (ComfyUiAdapterSettings, &'static str) {
    let path = adapters_path(data_dir);
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(file) = serde_json::from_str::<AdapterFile>(&text) {
            if let Some(settings) = file.comfyui {
                return (sanitize_loaded_settings(data_dir, settings), "saved");
            }
        }
    }
    (
        sanitize_loaded_settings(data_dir, ComfyUiAdapterSettings::from_env()),
        "environment",
    )
}

pub fn save_comfy_settings(data_dir: &Path, settings: &ComfyUiAdapterSettings) -> Result<()> {
    fs::create_dir_all(data_dir)?;
    let file = AdapterFile {
        comfyui: Some(settings.clone()),
    };
    let json = serde_json::to_string_pretty(&file)?;
    fs::write(adapters_path(data_dir), json).context("write adapters.json")?;
    Ok(())
}

pub fn normalize_update(
    data_dir: &Path,
    update: &ComfyUiAdapterUpdate,
) -> Result<ComfyUiAdapterSettings> {
    let comfyui_url = normalize_loopback_url(&update.comfyui_url, "ComfyUI URL")?;
    let horde_base_url = normalize_loopback_url(&update.horde_base_url, "Horde base URL")?;
    let roots = allowed_roots(data_dir);
    let models_dir = confine_existing_dir(&update.models_dir, &roots, "models directory")?;
    let custom_nodes_dir =
        confine_existing_dir(&update.custom_nodes_dir, &roots, "custom nodes directory")?;
    let node_install_dir =
        confine_existing_dir(&update.node_install_dir, &roots, "node install directory")?;
    if !node_install_dir.is_empty() {
        resolve_node_dir(&node_install_dir)?;
    }
    let output_dir = confine_output_dir(&update.output_dir, &roots)?;
    Ok(ComfyUiAdapterSettings {
        enabled: update.enabled,
        comfyui_url,
        models_dir,
        custom_nodes_dir,
        horde_base_url,
        output_dir,
        node_install_dir,
    })
}

pub fn apply_node_config(settings: &ComfyUiAdapterSettings, update: &ComfyUiAdapterUpdate) -> Result<()> {
    let key = update
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if key.is_none() && !update.clear_api_key && settings.node_install_dir.is_empty() {
        return Ok(());
    }
    if settings.node_install_dir.is_empty() {
        if key.is_some() || update.clear_api_key {
            bail!("set the ComfyUI node install directory before changing the studio API key");
        }
        return Ok(());
    }
    let node_dir = resolve_node_dir(&settings.node_install_dir)?;
    write_node_local_config(&node_dir, settings, key, update.clear_api_key)
}

pub fn api_key_configured(settings: &ComfyUiAdapterSettings) -> bool {
    let Ok(node_dir) = resolve_node_dir(&settings.node_install_dir) else {
        return false;
    };
    let path = node_dir.join(NODE_CONFIG_NAME);
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    value
        .get("api_key")
        .and_then(|v| v.as_str())
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
}

pub async fn comfy_status(
    data_dir: &Path,
    settings: &ComfyUiAdapterSettings,
    source: &'static str,
) -> ComfyUiAdapterStatus {
    let comfy = probe_comfy(&settings.comfyui_url).await;
    let roots = allowed_roots(data_dir);
    let models = confine_existing_dir(&settings.models_dir, &roots, "models directory")
        .ok()
        .filter(|dir| !dir.is_empty())
        .map(|dir| {
            scan_model_fingerprints(
                Path::new(&dir),
                Some(&data_dir.join("capability-hash-cache.json")),
            )
        })
        .unwrap_or_default();
    ComfyUiAdapterStatus {
        id: "comfyui",
        name: "ComfyUI",
        settings: settings.clone(),
        api_key_configured: api_key_configured(settings),
        comfyui_reachable: comfy.reachable,
        comfyui_version: comfy.version,
        models,
        settings_source: source,
    }
}

fn write_node_local_config(
    node_dir: &Path,
    settings: &ComfyUiAdapterSettings,
    api_key: Option<&str>,
    clear_api_key: bool,
) -> Result<()> {
    let path = node_dir.join(NODE_CONFIG_NAME);
    let mut value = if path.is_file() {
        let text = fs::read_to_string(&path).unwrap_or_else(|_| "{}".into());
        serde_json::from_str::<serde_json::Value>(&text).unwrap_or_else(|_| serde_json::json!({}))
    } else {
        serde_json::json!({})
    };
    let obj = value
        .as_object_mut()
        .ok_or_else(|| anyhow!("node local config must be a JSON object"))?;
    obj.insert(
        "base_url".into(),
        serde_json::Value::String(settings.horde_base_url.clone()),
    );
    if settings.output_dir.is_empty() {
        obj.remove("output_dir");
    } else {
        obj.insert(
            "output_dir".into(),
            serde_json::Value::String(settings.output_dir.clone()),
        );
    }
    if clear_api_key {
        obj.remove("api_key");
    } else if let Some(key) = api_key {
        obj.insert("api_key".into(), serde_json::Value::String(key.to_string()));
    }
    let json = serde_json::to_string_pretty(&value)?;
    fs::write(&path, json).context("write ComfyUI node local config")?;
    Ok(())
}

fn sanitize_loaded_settings(
    data_dir: &Path,
    mut settings: ComfyUiAdapterSettings,
) -> ComfyUiAdapterSettings {
    let roots = allowed_roots(data_dir);
    settings.models_dir = confine_existing_dir(&settings.models_dir, &roots, "models directory")
        .unwrap_or_default();
    settings.custom_nodes_dir =
        confine_existing_dir(&settings.custom_nodes_dir, &roots, "custom nodes directory")
            .unwrap_or_default();
    settings.node_install_dir =
        confine_existing_dir(&settings.node_install_dir, &roots, "node install directory")
            .unwrap_or_default();
    settings.output_dir = confine_existing_dir(&settings.output_dir, &roots, "output directory")
        .unwrap_or_default();
    settings
}

fn allowed_roots(data_dir: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    push_root(&mut roots, data_dir);
    if let Ok(cwd) = std::env::current_dir() {
        push_root(&mut roots, &cwd);
    }
    for key in ["USERPROFILE", "HOME", "LOCALAPPDATA"] {
        if let Ok(value) = std::env::var(key) {
            if !value.trim().is_empty() {
                push_root(&mut roots, Path::new(value.trim()));
            }
        }
    }
    if let Ok(extra) = std::env::var("HORDE_ADAPTER_PATH_ROOTS") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        for part in extra.split(sep) {
            let part = part.trim();
            if !part.is_empty() {
                push_root(&mut roots, Path::new(part));
            }
        }
    }
    roots
}

fn push_root(roots: &mut Vec<PathBuf>, path: &Path) {
    if let Ok(canonical) = path.canonicalize() {
        if canonical.is_dir() && !roots.iter().any(|root| root == &canonical) {
            roots.push(canonical);
        }
    }
}

fn confine_existing_dir(raw: &str, roots: &[PathBuf], label: &str) -> Result<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(String::new());
    }
    reject_traversal(raw, label)?;
    let requested = PathBuf::from(raw);
    if !requested.is_absolute() {
        bail!("{label} must be an absolute path");
    }
    let canonical = requested
        .canonicalize()
        .with_context(|| format!("{label} does not exist"))?;
    if !canonical.is_dir() {
        bail!("{label} is not a directory");
    }
    if !roots.iter().any(|root| path_is_within(&canonical, root)) {
        bail!("{label} is outside the allowed roots");
    }
    Ok(display_path(&canonical))
}

fn confine_output_dir(raw: &str, roots: &[PathBuf]) -> Result<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(String::new());
    }
    reject_traversal(raw, "output directory")?;
    let requested = PathBuf::from(raw);
    if !requested.is_absolute() {
        bail!("output directory must be an absolute path");
    }
    let confined = if requested.exists() {
        let canonical = requested
            .canonicalize()
            .context("output directory could not be resolved")?;
        if !canonical.is_dir() {
            bail!("output directory is not a directory");
        }
        canonical
    } else {
        confine_new_dir(&requested, roots)?
    };
    if !roots.iter().any(|root| path_is_within(&confined, root)) {
        bail!("output directory is outside the allowed roots");
    }
    // Create only the already confined path.
    fs::create_dir_all(&confined).context("create output directory")?;
    let canonical = confined
        .canonicalize()
        .context("output directory could not be resolved")?;
    if !roots.iter().any(|root| path_is_within(&canonical, root)) {
        bail!("output directory is outside the allowed roots");
    }
    Ok(display_path(&canonical))
}

fn confine_new_dir(requested: &Path, roots: &[PathBuf]) -> Result<PathBuf> {
    let mut missing = Vec::new();
    let mut cursor = requested.to_path_buf();
    while !cursor.exists() {
        let name = cursor
            .file_name()
            .ok_or_else(|| anyhow!("output directory is outside the allowed roots"))?
            .to_os_string();
        missing.push(name);
        cursor = cursor
            .parent()
            .ok_or_else(|| anyhow!("output directory is outside the allowed roots"))?
            .to_path_buf();
    }
    let mut confined = cursor
        .canonicalize()
        .context("output directory parent could not be resolved")?;
    if !roots.iter().any(|root| path_is_within(&confined, root)) {
        bail!("output directory is outside the allowed roots");
    }
    for name in missing.into_iter().rev() {
        confined.push(name);
    }
    Ok(confined)
}

fn reject_traversal(raw: &str, label: &str) -> Result<()> {
    if raw.contains('\0') {
        bail!("{label} is not a valid path");
    }
    let path = Path::new(raw);
    if path.components().any(|component| matches!(component, Component::ParentDir)) {
        bail!("{label} must not contain path traversal");
    }
    Ok(())
}

fn path_is_within(path: &Path, root: &Path) -> bool {
    let mut path_components = path.components();
    for root_component in root.components() {
        match path_components.next() {
            Some(component) if components_equal(component, root_component) => {}
            _ => return false,
        }
    }
    true
}

fn components_equal(left: Component<'_>, right: Component<'_>) -> bool {
    if cfg!(windows) {
        left.as_os_str().eq_ignore_ascii_case(right.as_os_str())
    } else {
        left == right
    }
}

fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\")
        .unwrap_or(text.as_ref())
        .to_string()
}

fn resolve_node_dir(raw: &str) -> Result<PathBuf> {
    let dir = PathBuf::from(raw.trim());
    if !dir.is_dir() {
        bail!("ComfyUI node install directory does not exist");
    }
    if dir.join("nodes.py").is_file() {
        return Ok(dir);
    }
    let nested = dir.join("horde_mesh_video");
    if nested.join("nodes.py").is_file() {
        return Ok(nested);
    }
    bail!("ComfyUI node install directory must contain horde_mesh_video");
}

fn normalize_loopback_url(raw: &str, label: &str) -> Result<String> {
    let trimmed = raw.trim().trim_end_matches('/').to_string();
    LoopbackEndpoint::parse(&trimmed).with_context(|| format!("{label} must be http loopback"))?;
    Ok(trimmed)
}

fn nonempty(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_settings_omit_api_key() {
        let dir = std::env::temp_dir().join(format!("horde-adapter-{}", uuid_like()));
        fs::create_dir_all(&dir).unwrap();
        let settings = ComfyUiAdapterSettings {
            enabled: true,
            comfyui_url: DEFAULT_COMFY_URL.into(),
            models_dir: String::new(),
            custom_nodes_dir: String::new(),
            horde_base_url: DEFAULT_HORDE_URL.into(),
            output_dir: String::new(),
            node_install_dir: String::new(),
        };
        save_comfy_settings(&dir, &settings).unwrap();
        let text = fs::read_to_string(adapters_path(&dir)).unwrap();
        assert!(!text.contains("api_key"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_non_loopback_comfy_url() {
        let update = ComfyUiAdapterUpdate {
            enabled: true,
            comfyui_url: "http://192.168.1.10:8188".into(),
            models_dir: String::new(),
            custom_nodes_dir: String::new(),
            horde_base_url: DEFAULT_HORDE_URL.into(),
            output_dir: String::new(),
            node_install_dir: String::new(),
            api_key: None,
            clear_api_key: false,
        };
        let dir = std::env::temp_dir().join(format!("horde-adapter-url-{}", uuid_like()));
        fs::create_dir_all(&dir).unwrap();
        assert!(normalize_update(&dir, &update).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_path_traversal_and_paths_outside_allowed_roots() {
        let dir = std::env::temp_dir().join(format!("horde-adapter-path-{}", uuid_like()));
        let models = dir.join("models");
        fs::create_dir_all(&models).unwrap();
        let mut update = ComfyUiAdapterUpdate {
            enabled: true,
            comfyui_url: DEFAULT_COMFY_URL.into(),
            models_dir: models.to_string_lossy().into_owned(),
            custom_nodes_dir: String::new(),
            horde_base_url: DEFAULT_HORDE_URL.into(),
            output_dir: String::new(),
            node_install_dir: String::new(),
            api_key: None,
            clear_api_key: false,
        };
        let saved = normalize_update(&dir, &update).unwrap();
        assert!(Path::new(&saved.models_dir).is_dir());

        update.models_dir = format!("{}\\..\\models", models.display());
        if !cfg!(windows) {
            update.models_dir = format!("{}/../models", models.display());
        }
        assert!(normalize_update(&dir, &update).is_err());

        let outside = if cfg!(windows) {
            PathBuf::from(r"C:\Windows")
        } else {
            PathBuf::from("/usr")
        };
        if outside.is_dir() {
            update.models_dir = outside.to_string_lossy().into_owned();
            assert!(normalize_update(&dir, &update).is_err());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    fn uuid_like() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }
}
