//! Test support for Mitmora's end-to-end tests: local upstream servers and proxy clients.
//!
//! Everything listens on `127.0.0.1:0`; nothing touches the network outside the machine or
//! the system proxy settings.
#![forbid(unsafe_code)]

use std::convert::Infallible;
use std::net::SocketAddr;

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use mitmora_runtime::{Options, RunningProxy, Runtime, RuntimeConfig};
use tokio::net::TcpListener;

/// Starts a hyper HTTP/1 server that answers every request with
/// `"<METHOD> <path> <body>"` and an `X-Upstream: hyper` header.
pub async fn spawn_echo_upstream() -> std::io::Result<SocketAddr> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let service = service_fn(echo);
                // Connection errors only mean the client went away.
                let _ = http1::Builder::new()
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            });
        }
    });
    Ok(address)
}

async fn echo(request: Request<Incoming>) -> Result<Response<Full<Bytes>>, Infallible> {
    let method = request.method().to_string();
    let path = request
        .uri()
        .path_and_query()
        .map(ToString::to_string)
        .unwrap_or_default();
    let body = match request.into_body().collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(_) => Bytes::new(),
    };
    let text = format!("{method} {path} {}", String::from_utf8_lossy(&body));
    let mut response = Response::new(Full::new(Bytes::from(text)));
    response.headers_mut().insert(
        "x-upstream",
        hyper::header::HeaderValue::from_static("hyper"),
    );
    Ok(response)
}

/// Builds a runtime listening on an ephemeral loopback port, without console output, and
/// starts its proxy.
pub async fn start_runtime() -> Result<(Runtime, RunningProxy), mitmora_runtime::Error> {
    let options = Options {
        listen_host: "127.0.0.1".into(),
        listen_port: 0,
        ..Options::default()
    };
    let runtime = Runtime::build(RuntimeConfig {
        options,
        ..RuntimeConfig::default()
    })?;
    let proxy = runtime.start().await?;
    Ok((runtime, proxy))
}
