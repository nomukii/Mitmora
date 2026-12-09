//! Flows: one recorded exchange (for HTTP: a request and its response).
//!
//! Behaviour ported from mitmproxy `flow.py` and `http.py` `HTTPFlow` (v12.2.3, MIT). UDP and
//! DNS flows are added with the milestones that capture them; TCP flows are in [`crate::tcp`].

use std::fmt;

use uuid::Uuid;

use crate::{ClientConn, Request, Response, ServerConn, TcpFlow, WebSocketData};

/// Unique identifier of a flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FlowId(Uuid);

impl FlowId {
    /// Creates a new random identifier.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for FlowId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for FlowId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// An error that ended a flow, e.g. a failed upstream connection.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowError {
    /// Human-readable message.
    pub msg: String,
    /// When the error happened (seconds since the Unix epoch).
    pub timestamp: f64,
}

/// An HTTP request/response exchange.
#[derive(Clone, Debug, PartialEq)]
pub struct HttpFlow {
    /// Identifier.
    pub id: FlowId,
    /// The client connection the request arrived on.
    pub client_conn: ClientConn,
    /// The upstream connection used (or to be used) for the request.
    pub server_conn: ServerConn,
    /// The request.
    pub request: Request,
    /// The response, once received or set by an addon.
    pub response: Option<Response>,
    /// The WebSocket connection that followed an upgrade, if any.
    ///
    /// Set before the `response` hook runs so addons know a WebSocket connection follows.
    pub websocket: Option<WebSocketData>,
    /// The error that ended the flow, if any.
    pub error: Option<FlowError>,
    /// Marker set by the user (empty when unmarked), as in mitmproxy.
    pub marked: String,
    /// Free-form user comment.
    pub comment: String,
    /// Whether the flow is still being processed by the proxy.
    pub live: bool,
    /// When the flow was created (seconds since the Unix epoch).
    pub timestamp_created: f64,
}

impl HttpFlow {
    /// Creates a live flow for a freshly received request.
    pub fn new(
        client_conn: ClientConn,
        server_conn: ServerConn,
        request: Request,
        timestamp_created: f64,
    ) -> Self {
        Self {
            id: FlowId::new(),
            client_conn,
            server_conn,
            request,
            response: None,
            websocket: None,
            error: None,
            marked: String::new(),
            comment: String::new(),
            live: true,
            timestamp_created,
        }
    }
}

/// Any kind of recorded flow.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
#[expect(
    clippy::large_enum_variant,
    reason = "flows are stored behind an Arc already; boxing a variant would add an allocation \
              to every snapshot"
)]
pub enum Flow {
    /// An HTTP exchange.
    Http(HttpFlow),
    /// A raw TCP connection.
    Tcp(TcpFlow),
}

impl Flow {
    /// The flow's identifier.
    pub fn id(&self) -> FlowId {
        match self {
            Flow::Http(flow) => flow.id,
            Flow::Tcp(flow) => flow.id,
        }
    }

    /// Approximate memory held by message bodies and contents, used for storage limits.
    pub fn body_size(&self) -> usize {
        match self {
            Flow::Http(flow) => {
                let messages = flow.websocket.as_ref();
                flow.request.body.len()
                    + flow.response.as_ref().map_or(0, |r| r.body.len())
                    + messages.map_or(0, |websocket| websocket.messages.content_len())
            }
            Flow::Tcp(flow) => flow.messages.content_len(),
        }
    }
}
