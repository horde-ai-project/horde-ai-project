use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use horde_protocol::ProtocolError;
use serde_json::json;

pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
    pub code: Option<String>,
}

impl ApiError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            code: None,
        }
    }
}

impl From<ProtocolError> for ApiError {
    fn from(err: ProtocolError) -> Self {
        let status = match &err {
            ProtocolError::AuthFailed => StatusCode::UNAUTHORIZED,
            ProtocolError::JobNotFound
            | ProtocolError::ServerNotFound
            | ProtocolError::PeerNotFound
            | ProtocolError::ArtifactNotFound => StatusCode::NOT_FOUND,
            ProtocolError::InviteInvalid
            | ProtocolError::MeshInviteRequired
            | ProtocolError::PeerBlocked
            | ProtocolError::NoMeshPeer
            | ProtocolError::NoMeshMatch { .. }
            | ProtocolError::AttestationInvalid(_) => StatusCode::BAD_REQUEST,
            ProtocolError::JobNotCancellable(_)
            | ProtocolError::InvalidFingerprint(_)
            | ProtocolError::InvalidTokenize(_)
            | ProtocolError::InvalidVideoPayload(_)
            | ProtocolError::LimitRejected(_)
            | ProtocolError::CapabilityMismatch(_)
            | ProtocolError::ResourceGate(_)
            | ProtocolError::DhtDisabled
            | ProtocolError::ResourceProofInvalid(_) => StatusCode::BAD_REQUEST,
            ProtocolError::RateLimited(_) => StatusCode::TOO_MANY_REQUESTS,
            ProtocolError::Keystore(_) | ProtocolError::Other(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let code = match &err {
            ProtocolError::NoMeshMatch { code, .. } => Some(code.clone()),
            ProtocolError::NoMeshPeer => Some("no_fingerprint_match".into()),
            ProtocolError::InvalidVideoPayload(_) => Some("invalid_video_payload".into()),
            ProtocolError::ArtifactNotFound => Some("artifact_not_found".into()),
            _ => None,
        };
        let mut api = Self::new(status, err.to_string());
        api.code = code;
        api
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut body = json!({ "error": self.message });
        if let Some(code) = self.code {
            body["code"] = json!(code);
        }
        (self.status, Json(body)).into_response()
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
