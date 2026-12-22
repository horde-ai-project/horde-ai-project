use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use horde_api::{build_app, resolve_ui_dir, ApiConfig};
use tower::ServiceExt;

fn test_config(data_dir: std::path::PathBuf) -> ApiConfig {
    ApiConfig {
        data_dir,
        passphrase: "test-passphrase-not-a-secret".into(),
        hostname: "test-host".into(),
        bind: "127.0.0.1:0".parse().unwrap(),
        mesh_bind: None,
        bootstrap_peers: vec![],
        ui_dir: resolve_ui_dir(),
    }
}

async fn json_body(res: axum::response::Response) -> serde_json::Value {
    let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    serde_json::from_slice(&bytes).unwrap_or(serde_json::json!({}))
}

#[tokio::test]
async fn adapter_settings_round_trip_without_returning_api_key() {
    let data_dir = std::env::temp_dir().join(format!("horde-adapter-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let node_dir = data_dir.join("horde_mesh_video");
    std::fs::create_dir_all(&node_dir).unwrap();
    std::fs::write(node_dir.join("nodes.py"), "# test node\n").unwrap();

    let (app, _state, api_key) = build_app(test_config(data_dir.clone()))
        .await
        .expect("build_app");

    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/admin/adapters")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    let listed = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/admin/adapters")
                .header("Authorization", format!("Bearer {api_key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(listed.status(), StatusCode::OK);
    let listed_json = json_body(listed).await;
    assert_eq!(listed_json["adapters"][0]["id"], "comfyui");
    assert!(listed_json["adapters"][0].get("api_key").is_none());

    let bad = serde_json::json!({
        "enabled": true,
        "comfyui_url": "http://192.168.1.10:8188",
        "models_dir": "",
        "custom_nodes_dir": "",
        "horde_base_url": "http://127.0.0.1:8787",
        "output_dir": "",
        "node_install_dir": ""
    });
    let rejected = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/admin/adapters/comfyui")
                .header("Authorization", format!("Bearer {api_key}"))
                .header("Content-Type", "application/json")
                .body(Body::from(bad.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);

    let secret = "local-test-key-not-a-real-secret";
    let save = serde_json::json!({
        "enabled": false,
        "comfyui_url": "http://127.0.0.1:8188",
        "models_dir": "",
        "custom_nodes_dir": "",
        "horde_base_url": "http://127.0.0.1:8787",
        "output_dir": "",
        "node_install_dir": node_dir,
        "api_key": secret
    });
    let saved = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/admin/adapters/comfyui")
                .header("Authorization", format!("Bearer {api_key}"))
                .header("Content-Type", "application/json")
                .body(Body::from(save.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::OK);
    let saved_text = String::from_utf8(
        to_bytes(saved.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(!saved_text.contains(secret));
    let saved_json: serde_json::Value = serde_json::from_str(&saved_text).unwrap();
    assert_eq!(saved_json["settings"]["enabled"], false);
    assert_eq!(saved_json["api_key_configured"], true);
    assert!(saved_json.get("api_key").is_none());

    let disk = std::fs::read_to_string(data_dir.join("adapters.json")).unwrap();
    assert!(!disk.contains(secret));
    assert!(!disk.contains("api_key"));

    let ui = app
        .oneshot(
            Request::builder()
                .uri("/ui/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ui.status(), StatusCode::OK);
    let html = String::from_utf8(
        to_bytes(ui.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains("data-panel=\"adapters\""));
    assert!(html.contains("adapter-comfy-form"));

    let _ = std::fs::remove_dir_all(&data_dir);
}
