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

#[tokio::test]
async fn mesh_video_without_mesh_fails_closed() {
    let data_dir = std::env::temp_dir().join(format!("horde-video-nomatch-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("mkdir");
    let (app, _state, api_key) = build_app(test_config(data_dir))
        .await
        .expect("build_app");

    let payload = serde_json::json!({
        "schema": "horde.comfy.video.v1",
        "workflow": {"1": {"class_type": "Stub"}},
        "inputs": {"prompt": "x", "seed": 1},
        "output": {"container": "mp4"}
    })
    .to_string();
    let body = serde_json::json!({
        "fingerprint": {
            "model_id": "comfy/checkpoints/demo.safetensors",
            "revision_hash": "abcd1234ffff",
            "precision": "fp16"
        },
        "kind": "video_generate",
        "payload": payload,
        "requested_vram_mb": 12288,
        "routing": "mesh"
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/jobs")
                .header("Authorization", format!("Bearer {api_key}"))
                .header("Content-Type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["code"], "mesh_not_enabled");
}
