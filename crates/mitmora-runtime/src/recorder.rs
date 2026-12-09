//! The addon that records flow snapshots into the store (ADR-0006).

use std::sync::Arc;

use async_trait::async_trait;
use mitmora_model::{Flow, HttpFlow};
use mitmora_proxy::Addon;
use mitmora_store::FlowStore;

/// Writes a snapshot of the flow into the store at every stage that changes what users see.
/// Must be the last addon in the chain so it records the result of all other addons.
#[derive(Debug)]
pub(crate) struct StoreRecorder {
    store: Arc<FlowStore>,
}

impl StoreRecorder {
    pub(crate) fn new(store: Arc<FlowStore>) -> Self {
        Self { store }
    }

    fn record(&self, flow: &HttpFlow) {
        self.store.upsert(Flow::Http(flow.clone()));
    }
}

#[async_trait]
impl Addon for StoreRecorder {
    fn name(&self) -> &str {
        "store_recorder"
    }

    async fn request_headers(&self, flow: &mut HttpFlow) {
        self.record(flow);
    }

    async fn request(&self, flow: &mut HttpFlow) {
        self.record(flow);
    }

    async fn response(&self, flow: &mut HttpFlow) {
        self.record(flow);
    }

    async fn error(&self, flow: &mut HttpFlow) {
        self.record(flow);
    }

    async fn websocket_message(&self, flow: &mut HttpFlow) {
        self.record(flow);
    }

    async fn websocket_end(&self, flow: &mut HttpFlow) {
        self.record(flow);
    }
}
