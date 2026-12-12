//! Typed publish/subscribe message bus for plugins, UI and runtime events (ADR-0010).

use std::sync::Arc;

use mitmora_model::{Flow, FlowId};
use mitmora_plugin_api::PluginId;
use tokio::sync::broadcast;

/// Default capacity of the message bus broadcast channel.
const BUS_CAPACITY: usize = 4096;

/// A topic event published on the [`MessageBus`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum BusEvent {
    /// A new flow was recorded.
    FlowAdded(Arc<Flow>),
    /// An existing flow snapshot was updated.
    FlowUpdated(Arc<Flow>),
    /// A flow was removed or evicted.
    FlowRemoved(FlowId),
    /// All flows were cleared.
    FlowsCleared,
    /// One or more runtime options changed.
    OptionChanged {
        /// Option name.
        name: String,
    },
    /// A proxy mode started, stopped or failed.
    ModeChanged {
        /// Mode specification string.
        spec: String,
    },
    /// A plugin was enabled, disabled, installed or removed.
    PluginChanged {
        /// Plugin identifier.
        id: PluginId,
    },
    /// A client TLS handshake failed (e.g. certificate pinning or untrusted CA, FR-TLS-006).
    TlsHandshakeFailed {
        /// Target destination host.
        host: String,
        /// Target destination port.
        port: u16,
        /// Client SNI, if present.
        sni: Option<String>,
        /// Error message.
        error: String,
        /// Unix timestamp in seconds.
        timestamp: f64,
    },
    /// A plugin asked to show a notification (`mitmora.notify`).
    PluginNotification {
        /// The plugin.
        plugin: PluginId,
        /// Short title.
        title: String,
        /// Message text.
        body: String,
    },
    /// A plugin asked to put text on the clipboard (`mitmora.clipboard.write`).
    ClipboardWrite {
        /// The plugin.
        plugin: PluginId,
        /// The text.
        text: String,
    },
    /// An application log entry (WARN and above for the UI log panel).
    Log {
        /// Severity label (`WARN`, `ERROR`, `INFO`).
        level: String,
        /// Tracing target.
        target: String,
        /// Formatted log message.
        message: String,
    },
}

/// Broadcast message bus connecting proxy/runtime producers with UI, MCP and plugin listeners.
#[derive(Debug, Clone)]
pub struct MessageBus {
    sender: broadcast::Sender<BusEvent>,
}

impl Default for MessageBus {
    fn default() -> Self {
        Self::new()
    }
}

impl MessageBus {
    /// Creates a new message bus with the default buffer capacity.
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(BUS_CAPACITY);
        Self { sender }
    }

    /// Publishes an event to all current subscribers.
    pub fn publish(&self, event: BusEvent) {
        let _ = self.sender.send(event);
    }

    /// Subscribes to all future events published on this bus.
    pub fn subscribe(&self) -> broadcast::Receiver<BusEvent> {
        self.sender.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscribers_receive_published_events() {
        let bus = MessageBus::new();
        let mut rx1 = bus.subscribe();
        let mut rx2 = bus.subscribe();

        bus.publish(BusEvent::OptionChanged {
            name: "ignore_hosts".into(),
        });
        bus.publish(BusEvent::TlsHandshakeFailed {
            host: "pinned.mitmora.com".into(),
            port: 443,
            sni: Some("pinned.mitmora.com".into()),
            error: "certificate unknown".into(),
            timestamp: 1.0,
        });

        assert!(matches!(
            rx1.try_recv(),
            Ok(BusEvent::OptionChanged { name }) if name == "ignore_hosts"
        ));
        assert!(matches!(
            rx2.try_recv(),
            Ok(BusEvent::OptionChanged { name }) if name == "ignore_hosts"
        ));
        assert!(matches!(
            rx1.try_recv(),
            Ok(BusEvent::TlsHandshakeFailed { host, port: 443, .. }) if host == "pinned.mitmora.com"
        ));
    }
}
