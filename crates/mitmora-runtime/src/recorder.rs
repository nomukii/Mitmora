//! The addon that records flow snapshots into the store and forwards events to the bus
//! (ADR-0006, FR-TLS-006).

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use mitmora_model::{Flow, HttpFlow, TcpFlow};
use mitmora_plugins::{BusEvent, MessageBus};
use mitmora_proxy::{Addon, TlsFailedData};
use mitmora_store::{FlowStore, StoreEvent};

use crate::service::TlsFailureRecord;

/// Maximum number of recent TLS client handshake failures kept in memory.
const MAX_TLS_FAILURES: usize = 64;

/// Shared bounded list of recent client TLS handshake failures (FR-TLS-006).
#[derive(Debug, Default)]
pub(crate) struct TlsFailureLog {
    records: Mutex<Vec<TlsFailureRecord>>,
}

impl TlsFailureLog {
    pub(crate) fn push(&self, record: TlsFailureRecord) {
        let mut guard = self.records.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = guard
            .iter_mut()
            .find(|item| item.host == record.host && item.port == record.port)
        {
            existing.error = record.error;
            existing.timestamp = record.timestamp;
            existing.sni = record.sni;
            existing.ignored = false;
            return;
        }
        guard.push(record);
        if guard.len() > MAX_TLS_FAILURES {
            guard.remove(0);
        }
    }

    pub(crate) fn list(&self) -> Vec<TlsFailureRecord> {
        self.records
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn mark_ignored(&self, host: &str, port: u16) {
        let mut guard = self.records.lock().unwrap_or_else(PoisonError::into_inner);
        for item in guard.iter_mut() {
            if item.host.eq_ignore_ascii_case(host) && item.port == port {
                item.ignored = true;
            }
        }
    }
}

/// Bridges [`StoreEvent`]s onto the [`MessageBus`].
pub(crate) fn publish_store_events(bus: &MessageBus, events: Vec<StoreEvent>) {
    for event in events {
        let bus_event = match event {
            StoreEvent::Added(flow) => BusEvent::FlowAdded(flow),
            StoreEvent::Updated(flow) => BusEvent::FlowUpdated(flow),
            StoreEvent::Removed(id) => BusEvent::FlowRemoved(id),
            StoreEvent::Cleared => BusEvent::FlowsCleared,
        };
        bus.publish(bus_event);
    }
}

/// Writes a snapshot of the flow into the store at every stage that changes what users see.
/// Must be the last addon in the chain so it records the result of all other addons.
#[derive(Debug)]
pub(crate) struct StoreRecorder {
    store: Arc<FlowStore>,
    bus: MessageBus,
    tls_failures: Arc<TlsFailureLog>,
}

impl StoreRecorder {
    pub(crate) fn new(
        store: Arc<FlowStore>,
        bus: MessageBus,
        tls_failures: Arc<TlsFailureLog>,
    ) -> Self {
        Self {
            store,
            bus,
            tls_failures,
        }
    }

    fn record_http(&self, flow: &HttpFlow) {
        let events = self.store.upsert_with_events(Flow::Http(flow.clone()));
        publish_store_events(&self.bus, events);
    }

    fn record_tcp(&self, flow: &TcpFlow) {
        let events = self.store.upsert_with_events(Flow::Tcp(flow.clone()));
        publish_store_events(&self.bus, events);
    }
}

#[async_trait]
impl Addon for StoreRecorder {
    fn name(&self) -> &str {
        "store_recorder"
    }

    async fn tls_failed_client(&self, data: &TlsFailedData) {
        let host = data.sni.clone().unwrap_or_else(|| data.host.clone());
        self.tls_failures.push(TlsFailureRecord {
            host: host.clone(),
            port: data.port,
            sni: data.sni.clone(),
            error: data.error.clone(),
            timestamp: data.timestamp,
            ignored: false,
        });
        self.bus.publish(BusEvent::TlsHandshakeFailed {
            host,
            port: data.port,
            sni: data.sni.clone(),
            error: data.error.clone(),
            timestamp: data.timestamp,
        });
    }

    async fn request_headers(&self, flow: &mut HttpFlow) {
        self.record_http(flow);
    }

    async fn request(&self, flow: &mut HttpFlow) {
        self.record_http(flow);
    }

    async fn response(&self, flow: &mut HttpFlow) {
        self.record_http(flow);
    }

    async fn error(&self, flow: &mut HttpFlow) {
        self.record_http(flow);
    }

    async fn websocket_message(&self, flow: &mut HttpFlow) {
        self.record_http(flow);
    }

    async fn websocket_end(&self, flow: &mut HttpFlow) {
        self.record_http(flow);
    }

    async fn tcp_start(&self, flow: &mut TcpFlow) {
        self.record_tcp(flow);
    }

    async fn tcp_message(&self, flow: &mut TcpFlow) {
        self.record_tcp(flow);
    }

    async fn tcp_end(&self, flow: &mut TcpFlow) {
        self.record_tcp(flow);
    }

    async fn tcp_error(&self, flow: &mut TcpFlow) {
        self.record_tcp(flow);
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use mitmora_model::{ClientConn, ServerConn, TcpMessage};
    use mitmora_store::StoreLimits;

    use super::*;

    #[tokio::test]
    async fn tcp_flows_are_stored_as_they_progress() {
        let store = Arc::new(FlowStore::new(StoreLimits::default()));
        let bus = MessageBus::new();
        let failures = Arc::new(TlsFailureLog::default());
        let recorder = StoreRecorder::new(Arc::clone(&store), bus, failures);
        let address = SocketAddr::from(([127, 0, 0, 1], 1));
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
