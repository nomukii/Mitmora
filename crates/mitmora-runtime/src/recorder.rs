//! The addon that records flow snapshots into the store (ADR-0006).

use std::sync::Arc;

use async_trait::async_trait;
use mitmora_model::{Flow, HttpFlow, TcpFlow};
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

    async fn tcp_start(&self, flow: &mut TcpFlow) {
        self.store.upsert(Flow::Tcp(flow.clone()));
    }

    async fn tcp_message(&self, flow: &mut TcpFlow) {
        self.store.upsert(Flow::Tcp(flow.clone()));
    }

    async fn tcp_end(&self, flow: &mut TcpFlow) {
        self.store.upsert(Flow::Tcp(flow.clone()));
    }

    async fn tcp_error(&self, flow: &mut TcpFlow) {
        self.store.upsert(Flow::Tcp(flow.clone()));
    }
}

#[cfg(test)]
mod tests {
    use mitmora_model::{ClientConn, ServerConn, TcpMessage};
    use mitmora_store::StoreLimits;

    use super::*;

    #[tokio::test]
    async fn tcp_flows_are_stored_as_they_progress() {
        let store = Arc::new(FlowStore::new(StoreLimits::default()));
        let recorder = StoreRecorder::new(Arc::clone(&store));
        let address = "127.0.0.1:1".parse().unwrap();
        let client = ClientConn::new(address, address, 0.0);
        let mut flow = TcpFlow::new(client, ServerConn::new(None), 0.0);

        recorder.tcp_start(&mut flow).await;
        flow.messages.push(TcpMessage {
            from_client: true,
            content: "hi".into(),
            timestamp: 0.0,
        });
        recorder.tcp_message(&mut flow).await;

        assert_eq!(store.len(), 1);
        let stored = store.get(flow.id).unwrap();
        assert!(matches!(&*stored, Flow::Tcp(tcp) if tcp.messages.len() == 1));
    }
}
