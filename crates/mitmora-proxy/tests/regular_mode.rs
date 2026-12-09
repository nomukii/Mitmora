//! Regular-mode plain HTTP proxying against a local upstream server.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests and their helpers fail by panicking"
)]

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use async_trait::async_trait;
use common::{Client, Recorder, Upstream, ok, start_proxy};
use mitmora_model::{Headers, HttpFlow, Response};
use mitmora_proxy::{Addon, Options};

fn get(port: u16, path: &str) -> Vec<u8> {
    format!("GET http://127.0.0.1:{port}{path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n")
        .into_bytes()
}

#[tokio::test]
async fn absolute_form_request_is_forwarded_in_origin_form_and_hooks_run_in_order() {
    let upstream = Upstream::start(Arc::new(|_| ok("hello"))).await;
    let recorder = Arc::new(Recorder::default());
    let proxy = start_proxy(Options::default(), vec![recorder.clone()]).await;
    let mut client = Client::connect(&proxy).await;

    client.send(&get(upstream.port, "/greet?x=1")).await;
    let response = client.response("GET").await;

    assert_eq!(response.status_code, 200);
    assert_eq!(response.body.as_bytes(), b"hello");
    assert!(upstream.request_heads()[0].starts_with("GET /greet?x=1 HTTP/1.1\r\n"));
    let events = recorder.events.lock().unwrap().clone();
    assert_eq!(
        events,
        ["request_headers", "request", "response_headers", "response"]
    );
    let flow = recorder.flows.lock().unwrap()[0].clone();
    assert_eq!(
        flow.request.url(),
        format!("http://127.0.0.1:{}/greet?x=1", upstream.port)
    );
    assert!(!flow.live);
    assert!(flow.server_conn.peername.is_some());
    assert!(flow.request.timestamp_end.is_some() && flow.response.unwrap().timestamp_end.is_some());
    proxy.shutdown().await;
}

#[tokio::test]
async fn keep_alive_reuses_client_and_server_connections() {
    let upstream = Upstream::start(Arc::new(|request| {
        ok(&String::from_utf8_lossy(&request.path))
    }))
    .await;
    let proxy = start_proxy(Options::default(), vec![]).await;
    let mut client = Client::connect(&proxy).await;

    for path in ["/one", "/two", "/three"] {
        client.send(&get(upstream.port, path)).await;
        assert_eq!(
            client.response("GET").await.body.as_bytes(),
            path.as_bytes()
        );
    }
    assert_eq!(upstream.connections.load(Ordering::SeqCst), 1);
    proxy.shutdown().await;
}

#[tokio::test]
async fn chunked_bodies_and_trailers_pass_through() {
    let upstream = Upstream::start(Arc::new(|request| {
        let echoed = request.body.as_bytes().to_vec();
        let mut reply = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        reply.extend_from_slice(format!("{:x}\r\n", echoed.len()).as_bytes());
        reply.extend_from_slice(&echoed);
        reply.extend_from_slice(b"\r\n0\r\nX-Checksum: 42\r\n\r\n");
        reply
    }))
    .await;
    let proxy = start_proxy(Options::default(), vec![]).await;
    let mut client = Client::connect(&proxy).await;

    let port = upstream.port;
    client
        .send(
            format!(
                "POST http://127.0.0.1:{port}/ HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
                 Transfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n4\r\ndefg\r\n0\r\n\r\n"
            )
            .as_bytes(),
        )
        .await;
    let response = client.response("POST").await;

    assert_eq!(response.body.as_bytes(), b"abcdefg");
    let trailer = response
        .trailers
        .as_ref()
        .and_then(|t| t.get_str("x-checksum").map(str::to_owned));
    assert_eq!(trailer.as_deref(), Some("42"));
    proxy.shutdown().await;
}

#[tokio::test]
async fn expect_continue_is_answered_by_the_proxy() {
    let upstream = Upstream::start(Arc::new(|request| {
        assert!(request.headers.get("expect").is_none());
        ok(&String::from_utf8_lossy(request.body.as_bytes()))
    }))
    .await;
    let proxy = start_proxy(Options::default(), vec![]).await;
    let mut client = Client::connect(&proxy).await;

    let port = upstream.port;
    client
        .send(
            format!(
                "PUT http://127.0.0.1:{port}/ HTTP/1.1\r\nHost: x\r\nExpect: 100-continue\r\n\
                 Content-Length: 4\r\n\r\n"
            )
            .as_bytes(),
        )
        .await;
    assert_eq!(client.response("PUT").await.status_code, 100);
    client.send(b"data").await;
    assert_eq!(client.response("PUT").await.body.as_bytes(), b"data");
    proxy.shutdown().await;
}

#[tokio::test]
async fn unreachable_upstream_yields_502_and_error_hook() {
    let closed_port = {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    let recorder = Arc::new(Recorder::default());
    let proxy = start_proxy(Options::default(), vec![recorder.clone()]).await;
    let mut client = Client::connect(&proxy).await;

    client.send(&get(closed_port, "/")).await;
    let response = client.response("GET").await;

    assert_eq!(response.status_code, 502);
    assert_eq!(
        recorder.events.lock().unwrap().last().map(String::as_str),
        Some("error")
    );
    let flow = recorder.flows.lock().unwrap()[0].clone();
    assert!(
        flow.error
            .unwrap()
            .msg
            .starts_with("Server connection to 127.0.0.1:")
    );
    assert!(client.is_closed().await);
    proxy.shutdown().await;
}

/// Answers every request itself, like mitmproxy map-local.
struct MapLocal;

#[async_trait]
impl Addon for MapLocal {
    fn name(&self) -> &str {
        "map-local"
    }
    async fn request(&self, flow: &mut HttpFlow) {
        let mut response = Response::new(200, Headers::new(), "");
        response.set_body("local");
        flow.response = Some(response);
    }
}

#[tokio::test]
async fn addon_response_short_circuits_the_upstream() {
    let upstream = Upstream::start(Arc::new(|_| ok("upstream"))).await;
    let proxy = start_proxy(Options::default(), vec![Arc::new(MapLocal)]).await;
    let mut client = Client::connect(&proxy).await;

    client.send(&get(upstream.port, "/")).await;

    assert_eq!(client.response("GET").await.body.as_bytes(), b"local");
    assert_eq!(upstream.connections.load(Ordering::SeqCst), 0);
    proxy.shutdown().await;
}

#[tokio::test]
async fn malformed_and_smuggling_requests_get_400() {
    let proxy = start_proxy(Options::default(), vec![]).await;
    for request in [
        &b"NOT A REQUEST\r\n\r\n"[..],
        b"POST http://a/ HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n",
    ] {
        let mut client = Client::connect(&proxy).await;
        client.send(request).await;
        let response = client.response("GET").await;
        assert_eq!(response.status_code, 400);
        assert_eq!(response.headers.get_str("connection"), Some("close"));
    }
    proxy.shutdown().await;
}

#[tokio::test]
async fn body_size_limit_rejects_large_requests_with_413() {
    let upstream = Upstream::start(Arc::new(|_| ok(""))).await;
    let options = Options {
        body_size_limit: Some(4),
        ..Options::default()
    };
    let proxy = start_proxy(options, vec![]).await;
    let mut client = Client::connect(&proxy).await;

    let port = upstream.port;
    client
        .send(
            format!("POST http://127.0.0.1:{port}/ HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello")
                .as_bytes(),
        )
        .await;

    assert_eq!(client.response("POST").await.status_code, 413);
    assert_eq!(upstream.connections.load(Ordering::SeqCst), 0);
    proxy.shutdown().await;
}

#[tokio::test]
async fn upgrade_101_becomes_a_bidirectional_tunnel() {
    let upstream = Upstream::start(Arc::new(|_| {
        b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: echo\r\nConnection: Upgrade\r\n\r\n".to_vec()
    }))
    .await;
    let proxy = start_proxy(Options::default(), vec![]).await;
    let mut client = Client::connect(&proxy).await;

    let port = upstream.port;
    client
        .send(
            format!(
                "GET http://127.0.0.1:{port}/ HTTP/1.1\r\nHost: x\r\nUpgrade: echo\r\n\
                 Connection: Upgrade\r\n\r\n"
            )
            .as_bytes(),
        )
        .await;
    assert_eq!(client.response("GET").await.status_code, 101);
    client.send(b"ping").await;
    let mut echoed = [0u8; 4];
    tokio::io::AsyncReadExt::read_exact(&mut client.stream, &mut echoed)
        .await
        .unwrap();
    assert_eq!(&echoed, b"ping");
    proxy.shutdown().await;
}
