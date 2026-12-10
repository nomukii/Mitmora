//! Several proxy modes running side by side, each started and stopped on its own.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests and their helpers fail by panicking"
)]

mod common;

use std::sync::Arc;

use common::{Upstream, authority, ok};
use mitmora_proxy::{AddonChain, ModeSpec, Options, Proxy, TlsSettings};
use mitmora_tls::CertStore;
use rustls::RootCertStore;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn proxy(modes: &[&str]) -> Proxy {
    let options = Options {
        mode: modes.iter().map(|&mode| mode.to_owned()).collect(),
        ..Options::default()
    };
    let tls = TlsSettings {
        certificates: Arc::new(CertStore::new(authority("proxy CA"))),
        trusted_roots: RootCertStore::empty(),
    };
    Proxy::new(options, AddonChain::new(Vec::new()), tls).unwrap()
}

async fn get(proxy: std::net::SocketAddr, port: u16) -> String {
    let mut stream = TcpStream::connect(proxy).await.unwrap();
    let request =
        format!("GET http://127.0.0.1:{port}/ HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    response
}

#[tokio::test]
async fn every_mode_gets_its_own_server() {
    let upstream = Upstream::start(Arc::new(|_| ok("hi"))).await;
    let proxy = proxy(&["regular@127.0.0.1:0", "regular@127.0.0.1:0"]);
    let running = proxy.start().await.unwrap();
    let [first, second] = running.servers() else {
        panic!("two servers expected");
    };
    assert_ne!(first.local_addr(), second.local_addr());
    assert_eq!(first.spec().to_string(), "regular@127.0.0.1:0");
    for server in running.servers() {
        assert!(
            get(server.local_addr(), upstream.port)
                .await
                .ends_with("hi")
        );
    }
    running.shutdown().await;
}

#[tokio::test]
async fn modes_start_and_stop_independently() {
    let upstream = Upstream::start(Arc::new(|_| ok("hi"))).await;
    let proxy = proxy(&["regular"]);
    let spec = ModeSpec::parse("regular@127.0.0.1:0").unwrap();
    let first = proxy.start_mode(spec.clone()).await.unwrap();
    let second = proxy.start_mode(spec).await.unwrap();
    let (stopped, kept) = (first.local_addr(), second.local_addr());

    first.shutdown().await;

    assert!(
        TcpStream::connect(stopped).await.is_err(),
        "the stopped server is gone"
    );
    assert!(get(kept, upstream.port).await.ends_with("hi"));
    second.shutdown().await;
}

#[tokio::test]
async fn a_server_that_cannot_start_stops_the_others() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let proxy = proxy(&["regular@127.0.0.1:0", &format!("regular@127.0.0.1:{port}")]);
    let error = proxy.start().await.unwrap_err();
    assert!(error.to_string().contains("cannot listen"), "{error}");
}
