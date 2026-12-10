//! Lightweight HTTP/HTTPS client for permission-checked `mitmora.fetch` and explicit manual
//! plugin repository index checks (ADR-0010 §4, FR-PLUG-008, FR-PLUG-014).
//!
//! Uses only `tokio`, `tokio-rustls`, `rustls` and `http` (already in the runtime stack) so no
//! extra HTTP client dependency is pulled into release binaries.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use mitmora_plugins::{PluginFetchRequest, PluginFetchResponse, PluginFetcher};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

/// Hard cap on response bytes read from a single plugin fetch or repository index (2 MiB).
const MAX_FETCH_BYTES: usize = 2 << 20;
/// Hard timeout for a single plugin fetch or repository check (8 seconds).
const FETCH_TIMEOUT: Duration = Duration::from_secs(8);

/// Sync [`PluginFetcher`] implementation backed by an internal single-purpose Tokio runtime
/// handle (safe to call from dedicated QuickJS threads).
pub(crate) struct RuntimePluginFetcher {
    tls_config: Arc<rustls::ClientConfig>,
}

impl std::fmt::Debug for RuntimePluginFetcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimePluginFetcher").finish()
    }
}

impl RuntimePluginFetcher {
    /// Creates a fetcher trusting the operating system / Mozilla root certificates.
    pub(crate) fn new() -> Self {
        let roots = mitmora_tls::trusted_roots();
        let tls_config = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        Self {
            tls_config: Arc::new(tls_config),
        }
    }

    /// Performs a synchronous GET of `url` (used for manual repository index checks).
    pub(crate) fn get_text(&self, url: &str) -> Result<String, String> {
        let resp = self.fetch(PluginFetchRequest {
            url: url.to_owned(),
            method: "GET".to_owned(),
            headers: BTreeMap::new(),
            body: None,
        })?;
        if !(200..300).contains(&resp.status) {
            return Err(format!("HTTP {}", resp.status));
        }
        Ok(resp.body)
    }
}

impl PluginFetcher for RuntimePluginFetcher {
    fn fetch(&self, req: PluginFetchRequest) -> Result<PluginFetchResponse, String> {
        let tls = Arc::clone(&self.tls_config);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("cannot start fetch runtime: {e}"))?;
        let run = move || {
            rt.block_on(async move {
                tokio::time::timeout(FETCH_TIMEOUT, perform_fetch(req, tls))
                    .await
                    .map_err(|_| "fetch timed out".to_owned())?
            })
        };
        // A runtime cannot block inside another one, so a caller on a Tokio worker gets a
        // short-lived thread instead of a panic.
        if tokio::runtime::Handle::try_current().is_err() {
            return run();
        }
        std::thread::scope(|scope| {
            scope
                .spawn(run)
                .join()
                .unwrap_or_else(|_| Err("fetch thread failed".to_owned()))
        })
    }
}

async fn perform_fetch(
    req: PluginFetchRequest,
    tls_config: Arc<rustls::ClientConfig>,
) -> Result<PluginFetchResponse, String> {
    let uri: http::Uri = req
        .url
        .parse()
        .map_err(|e| format!("invalid URL `{}`: {e}", req.url))?;
    let scheme = uri.scheme_str().unwrap_or("http");
    let use_tls = match scheme {
        "http" => false,
        "https" => true,
        other => return Err(format!("unsupported fetch scheme `{other}`")),
    };
    let host = uri
        .host()
        .ok_or_else(|| format!("URL `{}` has no host", req.url))?
        .to_owned();
    let port = uri.port_u16().unwrap_or(if use_tls { 443 } else { 80 });
    let path_and_query = uri
        .path_and_query()
        .map(|pq| pq.as_str().to_owned())
        .unwrap_or_else(|| "/".to_owned());

    let raw_req = build_http1_request(&req, &host, port, use_tls, &path_and_query);
    let tcp = TcpStream::connect((host.as_str(), port))
        .await
        .map_err(|e| format!("connect {host}:{port} failed: {e}"))?;

    let raw_resp = if use_tls {
        let server_name = ServerName::try_from(host.clone())
            .map_err(|_| format!("invalid TLS server name `{host}`"))?;
        let connector = TlsConnector::from(tls_config);
        let mut tls_stream = connector
            .connect(server_name, tcp)
            .await
            .map_err(|e| format!("TLS handshake with {host}:{port} failed: {e}"))?;
        send_and_read(&mut tls_stream, &raw_req).await?
    } else {
        let mut tcp = tcp;
        send_and_read(&mut tcp, &raw_req).await?
    };

    parse_http1_response(&raw_resp)
}

fn build_http1_request(
    req: &PluginFetchRequest,
    host: &str,
    port: u16,
    use_tls: bool,
    path_and_query: &str,
) -> Vec<u8> {
    let default_port = if use_tls { 443 } else { 80 };
    let host_hdr = if port == default_port {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    };
    let body_bytes = req.body.as_deref().unwrap_or("").as_bytes();
    let mut out = format!(
        "{} {} HTTP/1.1\r\nHost: {host_hdr}\r\nConnection: close\r\nUser-Agent: Mitmora/1.0\r\n",
        req.method, path_and_query
    );
    for (k, v) in &req.headers {
        let lower = k.to_ascii_lowercase();
        if matches!(lower.as_str(), "host" | "connection" | "content-length") {
            continue;
        }
        out.push_str(k);
        out.push_str(": ");
        out.push_str(v);
        out.push_str("\r\n");
    }
    if !body_bytes.is_empty() {
        out.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
    }
    out.push_str("\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(body_bytes);
    bytes
}

async fn send_and_read<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    request: &[u8],
) -> Result<Vec<u8>, String> {
    stream
        .write_all(request)
        .await
        .map_err(|e| format!("write request failed: {e}"))?;
    stream
        .flush()
        .await
        .map_err(|e| format!("flush request failed: {e}"))?;

    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = stream
            .read(&mut chunk)
            .await
            .map_err(|e| format!("read response failed: {e}"))?;
        if n == 0 {
            break;
        }
        if buf.len().saturating_add(n) > MAX_FETCH_BYTES {
            return Err(format!("response exceeded {MAX_FETCH_BYTES} byte limit"));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(buf)
}

fn parse_http1_response(raw: &[u8]) -> Result<PluginFetchResponse, String> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response (missing header terminator)".to_owned())?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let mut lines = head.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| "empty HTTP response".to_owned())?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("invalid HTTP status line `{status_line}`"))?;

    let mut headers = BTreeMap::new();
    let mut is_chunked = false;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_owned();
            if key == "transfer-encoding" && val.to_ascii_lowercase().contains("chunked") {
                is_chunked = true;
            }
            headers.insert(key, val);
        }
    }

    let body_slice = &raw[split + 4..];
    let body_bytes = if is_chunked {
        decode_chunked(body_slice)
    } else {
        body_slice.to_vec()
    };

    Ok(PluginFetchResponse {
        status,
        headers,
        body: String::from_utf8_lossy(&body_bytes).into_owned(),
    })
}

fn decode_chunked(mut input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(crlf) = input.windows(2).position(|w| w == b"\r\n") {
        let size_line = String::from_utf8_lossy(&input[..crlf]);
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let Ok(size) = usize::from_str_radix(size_hex, 16) else {
            break;
        };
        input = &input[crlf + 2..];
        if size == 0 || input.len() < size {
            break;
        }
        out.extend_from_slice(&input[..size]);
        input = &input[size..];
        if input.starts_with(b"\r\n") {
            input = &input[2..];
        }
    }
    out
}
