//! End-to-end: a real HTTP client (reqwest) talks to a real HTTP server (hyper) through the
//! Mitmora runtime, and the flows end up in the store.
#![allow(clippy::unwrap_used, reason = "integration tests fail by panicking")]

use mitmora_model::Flow;
use mitmora_tests::{spawn_echo_upstream, start_runtime};

fn client_via(proxy: std::net::SocketAddr) -> reqwest::Client {
    reqwest::Client::builder()
        .proxy(reqwest::Proxy::http(format!("http://{proxy}")).unwrap())
        .build()
        .unwrap()
}

#[tokio::test]
async fn requests_pass_through_and_are_recorded() {
    let upstream = spawn_echo_upstream().await.unwrap();
    let (runtime, proxy) = start_runtime().await.unwrap();
    let client = client_via(proxy.local_addr());

    let get = client
        .get(format!("http://{upstream}/hello?x=1"))
        .send()
        .await
        .unwrap();
    assert_eq!(get.headers()["x-upstream"], "hyper");
    assert_eq!(get.text().await.unwrap(), "GET /hello?x=1 ");
    let post = client
        .post(format!("http://{upstream}/submit"))
        .body("payload")
        .send()
        .await
        .unwrap();
    assert_eq!(post.text().await.unwrap(), "POST /submit payload");

    let flows = runtime.store().list(0, 10);
    assert_eq!(flows.len(), 2);
    let Flow::Http(flow) = flows[1].as_ref() else {
        unreachable!()
    };
    assert_eq!(flow.request.url(), format!("http://{upstream}/submit"));
    assert_eq!(flow.request.body.as_bytes(), b"payload");
    assert_eq!(flow.response.as_ref().unwrap().status_code, 200);
    proxy.shutdown().await;
}

#[tokio::test]
async fn large_bodies_round_trip_intact() {
    let upstream = spawn_echo_upstream().await.unwrap();
    let (_runtime, proxy) = start_runtime().await.unwrap();
    let body: String = (0..1_000_000)
        .map(|i| char::from(b'a' + (i % 26) as u8))
        .collect();

    let response = client_via(proxy.local_addr())
        .put(format!("http://{upstream}/big"))
        .body(body.clone())
        .send()
        .await
        .unwrap();

    assert_eq!(response.text().await.unwrap(), format!("PUT /big {body}"));
    proxy.shutdown().await;
}
