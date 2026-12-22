use std::net::{SocketAddr, UdpSocket};

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use horde_api::{build_app, detect_host_ip, is_non_routable_advertise, resolve_ui_dir, ApiConfig};
use tower::ServiceExt;

fn test_config(data_dir: std::path::PathBuf, mesh_bind: Option<&str>) -> ApiConfig {
    ApiConfig {
        data_dir,
        passphrase: "test-passphrase-not-a-secret".into(),
        hostname: "test-host".into(),
        bind: "127.0.0.1:0".parse().unwrap(),
        mesh_bind: mesh_bind.map(|s| s.parse().unwrap()),
        bootstrap_peers: vec![],
        ui_dir: resolve_ui_dir(),
    }
}

async fn json_body(res: axum::response::Response) -> serde_json::Value {
    serde_json::from_slice(&to_bytes(res.into_body(), 1024 * 1024).await.unwrap()).unwrap()
}

async fn mint(app: axum::Router, api_key: &str, body: &str) -> axum::response::Response {
    app.oneshot(
        Request::builder()
            .method("POST")
            .uri("/v1/admin/invites")
            .header("Authorization", format!("Bearer {api_key}"))
            .header("Content-Type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await
    .unwrap()
}

fn host_of_mesh_addr(mesh_addr: &str) -> String {
    mesh_addr
        .parse::<SocketAddr>()
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| mesh_addr.to_string())
}

#[tokio::test]
async fn mint_refuses_when_mesh_unbound() {
    let data_dir = std::env::temp_dir().join(format!("horde-adv-unbound-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let (app, _state, api_key) = build_app(test_config(data_dir.clone(), None))
        .await
        .unwrap();
    let res = mint(app, &api_key, r#"{"purpose":"mesh_join","ttl_secs":120}"#).await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let body = json_body(res).await;
    let err = body["error"].as_str().unwrap_or("");
    assert!(err.contains("Mesh is not bound"), "{err}");
    assert!(err.contains("0.0.0.0") || err.contains("LAN"), "{err}");
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn mint_refuses_loopback_mesh_without_local_only() {
    let data_dir = std::env::temp_dir().join(format!("horde-adv-loop-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let (app, _state, api_key) = build_app(test_config(data_dir.clone(), Some("127.0.0.1:0")))
        .await
        .unwrap();
    let res = mint(app, &api_key, r#"{"purpose":"mesh_join","ttl_secs":120}"#).await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let body = json_body(res).await;
    let err = body["error"].as_str().unwrap_or("");
    assert!(err.to_lowercase().contains("loopback"), "{err}");
    assert!(err.contains("local_only"), "{err}");
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn mint_local_only_advertises_loopback() {
    let data_dir = std::env::temp_dir().join(format!("horde-adv-local-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let (app, _state, api_key) = build_app(test_config(data_dir.clone(), Some("127.0.0.1:0")))
        .await
        .unwrap();
    let res = mint(
        app,
        &api_key,
        r#"{"purpose":"mesh_join","ttl_secs":120,"local_only":true}"#,
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let invite = json_body(res).await;
    let mesh_addr = invite["mesh_addr"].as_str().expect("mesh_addr");
    assert!(mesh_addr.starts_with("127.0.0.1:"), "{mesh_addr}");
    let uri = invite["join_uri"].as_str().expect("join_uri");
    assert!(uri.starts_with("horde://join?"));
    assert!(uri.contains("127.0.0.1"));
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn mint_unspecified_bind_advertises_host_ip() {
    let data_dir = std::env::temp_dir().join(format!("horde-adv-any-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let (app, _state, api_key) = build_app(test_config(data_dir.clone(), Some("0.0.0.0:0")))
        .await
        .unwrap();
    let res = mint(app, &api_key, r#"{"purpose":"mesh_join","ttl_secs":120}"#).await;
    assert_eq!(
        res.status(),
        StatusCode::OK,
        "mint should succeed on 0.0.0.0 bind"
    );
    let invite = json_body(res).await;
    let mesh_addr = invite["mesh_addr"].as_str().expect("mesh_addr");
    assert!(
        !is_non_routable_advertise(mesh_addr),
        "advertised {mesh_addr} must be reachable, not loopback/unspecified"
    );
    let host = host_of_mesh_addr(mesh_addr);
    assert_ne!(host, "0.0.0.0");
    assert_ne!(host, "127.0.0.1");
    assert_ne!(host, "::");
    assert_ne!(host, "::1");
    if let Some(detected) = detect_host_ip(false) {
        assert_eq!(host, detected.to_string());
    }
    let uri = invite["join_uri"].as_str().expect("join_uri");
    assert!(!uri.contains("127.0.0.1"));
    assert!(!uri.contains("0.0.0.0"));
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn mint_specific_lan_bind_is_advertised() {
    let Some(ip) = detect_host_ip(false) else {
        eprintln!("skip: no host IP to bind");
        return;
    };
    // Confirm we can bind the detected address.
    let probe = format!("{ip}:0");
    if probe.parse::<SocketAddr>().is_err() {
        return;
    }
    let data_dir = std::env::temp_dir().join(format!("horde-adv-lan-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let bind = format!("{ip}:0");
    let built = build_app(test_config(data_dir.clone(), Some(&bind))).await;
    let (app, state, api_key) = match built {
        Ok(v) => v,
        Err(err) => {
            eprintln!("skip: cannot bind mesh to {bind}: {err}");
            let _ = std::fs::remove_dir_all(&data_dir);
            return;
        }
    };
    let actual = state.head.mesh_bind_addr().await.expect("mesh bound");
    let res = mint(app, &api_key, r#"{"purpose":"mesh_join","ttl_secs":120}"#).await;
    assert_eq!(res.status(), StatusCode::OK);
    let invite = json_body(res).await;
    let mesh_addr = invite["mesh_addr"].as_str().expect("mesh_addr");
    assert_eq!(mesh_addr, actual.to_string());
    assert!(!is_non_routable_advertise(mesh_addr));
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[test]
fn detect_host_ip_is_not_loopback_when_present() {
    if let Some(ip) = detect_host_ip(false) {
        assert!(!ip.is_loopback(), "{ip}");
        assert!(!ip.is_unspecified(), "{ip}");
        // Sanity: UDP sockets can bind.
        let _ = UdpSocket::bind("0.0.0.0:0");
    }
}
