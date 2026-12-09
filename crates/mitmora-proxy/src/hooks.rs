//! Addon hooks: the engine's extension interface.
//!
//! Hook names follow mitmproxy events (`requestheaders` → [`Addon::request_headers`] …).
//! Hooks run sequentially in registration order and may modify the flow; setting
//! `flow.response` in [`Addon::request`] answers the request without contacting the upstream
//! server (how map-local and blocking work, as in mitmproxy).

use std::sync::Arc;

use async_trait::async_trait;
use mitmora_model::{ClientConn, HttpFlow};

/// An engine extension. Every hook has an empty default implementation.
#[async_trait]
pub trait Addon: Send + Sync + 'static {
    /// Short name used in logs.
    fn name(&self) -> &str;

    /// A client connected to the proxy.
    async fn client_connected(&self, _client: &ClientConn) {}

    /// A client connection was closed.
    async fn client_disconnected(&self, _client: &ClientConn) {}

    /// The request head was read; the body has not been read yet.
    async fn request_headers(&self, _flow: &mut HttpFlow) {}

    /// The full request was read.
    async fn request(&self, _flow: &mut HttpFlow) {}

    /// The response head was read; the body has not been read yet.
    async fn response_headers(&self, _flow: &mut HttpFlow) {}

    /// The full response is available and about to be sent to the client.
    /// `flow.live` is already `false`.
    async fn response(&self, _flow: &mut HttpFlow) {}

    /// The flow failed; `flow.error` is set and `flow.live` is `false`.
    async fn error(&self, _flow: &mut HttpFlow) {}
}

/// The ordered list of addons the engine calls.
#[derive(Clone, Default)]
pub struct AddonChain {
    addons: Arc<[Arc<dyn Addon>]>,
}

impl std::fmt::Debug for AddonChain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.addons.iter().map(|addon| addon.name()))
            .finish()
    }
}

impl AddonChain {
    /// Creates a chain calling `addons` in the given order.
    pub fn new(addons: Vec<Arc<dyn Addon>>) -> Self {
        Self {
            addons: addons.into(),
        }
    }

    /// Number of addons in the chain.
    pub fn len(&self) -> usize {
        self.addons.len()
    }

    /// Whether the chain has no addons.
    pub fn is_empty(&self) -> bool {
        self.addons.is_empty()
    }

    pub(crate) async fn client_connected(&self, client: &ClientConn) {
        for addon in self.addons.iter() {
            addon.client_connected(client).await;
        }
    }

    pub(crate) async fn client_disconnected(&self, client: &ClientConn) {
        for addon in self.addons.iter() {
            addon.client_disconnected(client).await;
        }
    }

    pub(crate) async fn request_headers(&self, flow: &mut HttpFlow) {
        for addon in self.addons.iter() {
            addon.request_headers(flow).await;
        }
    }

    pub(crate) async fn request(&self, flow: &mut HttpFlow) {
        for addon in self.addons.iter() {
            addon.request(flow).await;
        }
    }

    pub(crate) async fn response_headers(&self, flow: &mut HttpFlow) {
        for addon in self.addons.iter() {
            addon.response_headers(flow).await;
        }
    }

    pub(crate) async fn response(&self, flow: &mut HttpFlow) {
        for addon in self.addons.iter() {
            addon.response(flow).await;
        }
    }

    pub(crate) async fn error(&self, flow: &mut HttpFlow) {
        for addon in self.addons.iter() {
            addon.error(flow).await;
        }
    }
}
