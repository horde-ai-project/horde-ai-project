//! Minimal HTTP/1.1 client for loopback ComfyUI. Never dials a non-loopback host.

use anyhow::{anyhow, Context, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{timeout, Duration};

#[derive(Clone, Debug)]
pub struct LoopbackEndpoint {
    pub host: String,
    pub port: u16,
}

impl LoopbackEndpoint {
    pub fn parse(url: &str) -> Result<Self> {
        let trimmed = url.trim().trim_end_matches('/');
        let rest = trimmed
            .strip_prefix("http://")
            .ok_or_else(|| anyhow!("ComfyUI URL must be http loopback"))?;
        let (hostport, _) = rest.split_once('/').unwrap_or((rest, ""));
        let (host, port) = if let Some((h, p)) = hostport.split_once(':') {
            (h.to_string(), p.parse::<u16>().context("ComfyUI port")?)
        } else {
            (hostport.to_string(), 80)
        };
        if !is_loopback_host(&host) {
            return Err(anyhow!("ComfyUI host must be loopback"));
        }
        Ok(Self { host, port })
    }

}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

pub async fn http_get(ep: &LoopbackEndpoint, path: &str) -> Result<(u16, Vec<u8>)> {
    http_exchange(ep, "GET", path, None, &[]).await
}

pub async fn http_post_json(ep: &LoopbackEndpoint, path: &str, body: &[u8]) -> Result<(u16, Vec<u8>)> {
    http_exchange(
        ep,
        "POST",
        path,
        Some("application/json"),
        body,
    )
    .await
}

async fn http_exchange(
    ep: &LoopbackEndpoint,
    method: &str,
    path: &str,
    content_type: Option<&str>,
    body: &[u8],
) -> Result<(u16, Vec<u8>)> {
    let addr = format!("{}:{}", ep.host, ep.port);
    let mut stream = timeout(Duration::from_secs(3), TcpStream::connect(&addr))
        .await
        .map_err(|_| anyhow!("ComfyUI connect timed out"))?
        .with_context(|| format!("connect {addr}"))?;

    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\n",
        ep.host, ep.port
    );
    if let Some(ct) = content_type {
        req.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    if !body.is_empty() || method == "POST" {
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await?;
    if !body.is_empty() {
        stream.write_all(body).await?;
    }
    stream.flush().await?;

    let mut buf = Vec::new();
    timeout(Duration::from_secs(30), stream.read_to_end(&mut buf))
        .await
        .map_err(|_| anyhow!("ComfyUI read timed out"))??;

    let split = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| anyhow!("ComfyUI response missing headers"))?;
    let header = std::str::from_utf8(&buf[..split]).unwrap_or("");
    let status = header
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let mut body = buf[split + 4..].to_vec();
    if header.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        body = decode_chunked(&body)?;
    }
    Ok((status, body))
}

fn decode_chunked(input: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut rest = input;
    loop {
        let pos = rest
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| anyhow!("bad chunked body"))?;
        let size_str = std::str::from_utf8(&rest[..pos])?.trim();
        let size = usize::from_str_radix(size_str.split(';').next().unwrap_or("0"), 16)?;
        rest = &rest[pos + 2..];
        if size == 0 {
            break;
        }
        if rest.len() < size + 2 {
            return Err(anyhow!("truncated chunk"));
        }
        out.extend_from_slice(&rest[..size]);
        rest = &rest[size + 2..];
    }
    Ok(out)
}
