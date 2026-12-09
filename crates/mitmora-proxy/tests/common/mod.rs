//! Test support: a scripted local upstream server, a raw HTTP/1 client and a recording addon.

#![allow(
    dead_code,
    reason = "each test binary uses a different subset of the helpers"
)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bytes::BytesMut;
use mitmora_model::{HttpFlow, Request, Response};
use mitmora_proto::http1::{
    BodyDecoder, BodyEvent, HeadScan, expected_body_size, parse_request_head, parse_response_head,
    scan_head,
};
use mitmora_proxy::{Addon, AddonChain, Options, Proxy, RunningProxy};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// What the upstream does with a request.
pub(crate) type Handler = Arc<dyn Fn(&Request) -> Vec<u8> + Send + Sync>;

/// Raw head and parsed request of everything the upstream received.
pub(crate) type RequestLog = Arc<Mutex<Vec<(Vec<u8>, Request)>>>;

/// A local upstream server answering every request with `handler`.
pub(crate) struct Upstream {
    pub(crate) port: u16,
    pub(crate) connections: Arc<AtomicUsize>,
    pub(crate) requests: RequestLog,
}

impl Upstream {
    pub(crate) async fn start(handler: Handler) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let connections = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (count, log) = (Arc::clone(&connections), Arc::clone(&requests));
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                count.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(serve(stream, Arc::clone(&handler), Arc::clone(&log)));
            }
        });
        Self {
            port,
            connections,
            requests,
        }
    }

    /// Raw request heads received so far, as text.
    pub(crate) fn request_heads(&self) -> Vec<String> {
        let requests = self.requests.lock().unwrap();
        requests
            .iter()
            .map(|(head, _)| String::from_utf8_lossy(head).into_owned())
            .collect()
    }
}

async fn serve(mut stream: TcpStream, handler: Handler, log: RequestLog) {
    let mut buf = BytesMut::new();
    loop {
        let Some(head) = read_head(&mut stream, &mut buf).await else {
            return;
        };
        let mut request = parse_request_head(&head).unwrap();
        let size = expected_body_size(&request, None).unwrap();
        let (body, _) = read_body(&mut stream, &mut buf, BodyDecoder::new(size)).await;
        request.body = body.into();
        let reply = handler(&request);
        log.lock().unwrap().push((head, request));
        if reply.is_empty() || stream.write_all(&reply).await.is_err() {
            return;
        }
        if reply.starts_with(b"HTTP/1.1 101") {
            // Echo everything after the upgrade.
            let (mut read, mut write) = stream.split();
            write.write_all(&buf).await.unwrap();
            let _ = tokio::io::copy(&mut read, &mut write).await;
            return;
        }
    }
}

/// Reads a message head; `None` on a clean close.
pub(crate) async fn read_head(stream: &mut TcpStream, buf: &mut BytesMut) -> Option<Vec<u8>> {
    loop {
        if let HeadScan::Complete { start, end } = scan_head(buf, 64 * 1024).unwrap() {
            let head = buf.split_to(end);
            return Some(head[start..].to_vec());
        }
        if stream.read_buf(buf).await.unwrap_or(0) == 0 {
            return None;
        }
    }
}

/// Reads a body with the given decoder.
pub(crate) async fn read_body(
    stream: &mut TcpStream,
    buf: &mut BytesMut,
    mut decoder: BodyDecoder,
) -> (Vec<u8>, Option<mitmora_model::Headers>) {
    let mut body = Vec::new();
    loop {
        while let Some(event) = decoder.decode(buf).unwrap() {
            match event {
                BodyEvent::Data(data) => body.extend_from_slice(&data),
                BodyEvent::End { trailers } => return (body, trailers),
            }
        }
        if stream.read_buf(buf).await.unwrap() == 0 {
            if let Some(BodyEvent::End { trailers }) = decoder.finish_eof().unwrap() {
                return (body, trailers);
            }
            panic!("connection closed inside a body");
        }
    }
}

/// A raw HTTP/1 client connection to the proxy.
pub(crate) struct Client {
    pub(crate) stream: TcpStream,
    pub(crate) buf: BytesMut,
}

impl Client {
    pub(crate) async fn connect(proxy: &RunningProxy) -> Self {
        let stream = TcpStream::connect(proxy.local_addr()).await.unwrap();
        Self {
            stream,
            buf: BytesMut::new(),
        }
    }

    pub(crate) async fn send(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).await.unwrap();
    }

    /// Reads one response to a request with the given method.
    pub(crate) async fn response(&mut self, method: &str) -> Response {
        let head = read_head(&mut self.stream, &mut self.buf)
            .await
            .expect("response head");
        let mut response = parse_response_head(&head).unwrap();
        let request =
            parse_request_head(format!("{method} / HTTP/1.1\r\n\r\n").as_bytes()).unwrap();
        let size = expected_body_size(&request, Some(&response)).unwrap();
        let (body, trailers) =
            read_body(&mut self.stream, &mut self.buf, BodyDecoder::new(size)).await;
        response.body = body.into();
        response.trailers = trailers;
        response
    }

    /// Whether the proxy closed the connection.
    pub(crate) async fn is_closed(&mut self) -> bool {
        matches!(self.stream.read_buf(&mut self.buf).await, Ok(0) | Err(_))
    }
}

/// Which hooks ran, in order, plus the final flows.
#[derive(Default)]
pub(crate) struct Recorder {
    pub(crate) events: Mutex<Vec<String>>,
    pub(crate) flows: Mutex<Vec<HttpFlow>>,
}

#[async_trait]
impl Addon for Recorder {
    fn name(&self) -> &str {
        "recorder"
    }
    async fn request_headers(&self, _flow: &mut HttpFlow) {
        self.events.lock().unwrap().push("request_headers".into());
    }
    async fn request(&self, _flow: &mut HttpFlow) {
        self.events.lock().unwrap().push("request".into());
    }
    async fn response_headers(&self, _flow: &mut HttpFlow) {
        self.events.lock().unwrap().push("response_headers".into());
    }
    async fn response(&self, flow: &mut HttpFlow) {
        self.events.lock().unwrap().push("response".into());
        self.flows.lock().unwrap().push(flow.clone());
    }
    async fn error(&self, flow: &mut HttpFlow) {
        self.events.lock().unwrap().push("error".into());
        self.flows.lock().unwrap().push(flow.clone());
    }
}

/// Starts a proxy on an ephemeral loopback port with the given addons.
pub(crate) async fn start_proxy(options: Options, addons: Vec<Arc<dyn Addon>>) -> RunningProxy {
    let options = Options {
        listen_host: "127.0.0.1".into(),
        listen_port: 0,
        ..options
    };
    Proxy::new(options, AddonChain::new(addons))
        .unwrap()
        .start()
        .await
        .unwrap()
}

/// A `200 OK` response with the given body.
pub(crate) fn ok(body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}
