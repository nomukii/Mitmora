//! The in-memory flow store.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use mitmora_model::{Flow, FlowId};
use tokio::sync::broadcast;

/// Capacity of the event channel; slower subscribers receive `Lagged` and reload.
const EVENT_CAPACITY: usize = 4096;

/// When the store starts evicting the oldest flows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreLimits {
    /// Maximum number of flows kept.
    pub max_flows: usize,
    /// Maximum total size of all message bodies, in bytes.
    pub max_body_bytes: usize,
}

impl Default for StoreLimits {
    /// 50 000 flows or 1 GiB of bodies (NFR-PERF-006).
    fn default() -> Self {
        Self {
            max_flows: 50_000,
            max_body_bytes: 1 << 30,
        }
    }
}

/// A change to the store.
#[derive(Debug, Clone)]
pub enum StoreEvent {
    /// A new flow was added.
    Added(Arc<Flow>),
    /// An existing flow was replaced by a newer snapshot.
    Updated(Arc<Flow>),
    /// A flow was removed (explicitly or by eviction).
    Removed(FlowId),
    /// All flows were removed.
    Cleared,
}

#[derive(Debug, Default)]
struct Inner {
    /// Creation order: sequence number → id.
    order: BTreeMap<u64, FlowId>,
    /// id → (sequence number, snapshot).
    flows: HashMap<FlowId, (u64, Arc<Flow>)>,
    next_seq: u64,
    body_bytes: usize,
}

/// Thread-safe flow store. Share it with `Arc`.
#[derive(Debug)]
pub struct FlowStore {
    limits: StoreLimits,
    inner: Mutex<Inner>,
    events: broadcast::Sender<StoreEvent>,
}

impl Default for FlowStore {
    fn default() -> Self {
        Self::new(StoreLimits::default())
    }
}

impl FlowStore {
    /// Creates an empty store.
    pub fn new(limits: StoreLimits) -> Self {
        let (events, _) = broadcast::channel(EVENT_CAPACITY);
        Self {
            limits,
            inner: Mutex::new(Inner::default()),
            events,
        }
    }

    /// Subscribes to change events. A receiver that falls behind gets
    /// `RecvError::Lagged` and should reload with [`FlowStore::list`].
    pub fn subscribe(&self) -> broadcast::Receiver<StoreEvent> {
        self.events.subscribe()
    }

    /// Adds a flow, or replaces the stored snapshot with the same id, then evicts the oldest
    /// flows while the limits are exceeded.
    pub fn upsert(&self, flow: Flow) {
        let flow = Arc::new(flow);
        let id = flow.id();
        let mut events = Vec::new();
        {
            let mut inner = self.lock();
            inner.body_bytes += flow.body_size();
            if let Some((seq, old)) = inner.flows.get(&id).cloned() {
                inner.body_bytes -= old.body_size();
                inner.flows.insert(id, (seq, Arc::clone(&flow)));
                events.push(StoreEvent::Updated(flow));
            } else {
                let seq = inner.next_seq;
                inner.next_seq += 1;
                inner.order.insert(seq, id);
                inner.flows.insert(id, (seq, Arc::clone(&flow)));
                events.push(StoreEvent::Added(flow));
            }
            self.evict(&mut inner, &mut events);
        }
        self.publish(events);
    }

    /// The flow with the given id.
    pub fn get(&self, id: FlowId) -> Option<Arc<Flow>> {
        self.lock().flows.get(&id).map(|(_, flow)| Arc::clone(flow))
    }

    /// Up to `limit` flows in creation order, skipping the first `offset`.
    pub fn list(&self, offset: usize, limit: usize) -> Vec<Arc<Flow>> {
        let inner = self.lock();
        inner
            .order
            .values()
            .skip(offset)
            .take(limit)
            .filter_map(|id| inner.flows.get(id).map(|(_, flow)| Arc::clone(flow)))
            .collect()
    }

    /// Number of stored flows.
    pub fn len(&self) -> usize {
        self.lock().flows.len()
    }

    /// Whether the store is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Total size of stored bodies in bytes.
    pub fn body_bytes(&self) -> usize {
        self.lock().body_bytes
    }

    /// Removes one flow; returns whether it existed.
    pub fn remove(&self, id: FlowId) -> bool {
        let removed = {
            let mut inner = self.lock();
            Self::remove_locked(&mut inner, id)
        };
        if removed {
            self.publish(vec![StoreEvent::Removed(id)]);
        }
        removed
    }

    /// Removes all flows.
    pub fn clear(&self) {
        *self.lock() = Inner::default();
        self.publish(vec![StoreEvent::Cleared]);
    }

    fn evict(&self, inner: &mut Inner, events: &mut Vec<StoreEvent>) {
        while inner.flows.len() > self.limits.max_flows
            || (inner.body_bytes > self.limits.max_body_bytes && inner.flows.len() > 1)
        {
            let Some((_, id)) = inner.order.first_key_value().map(|(seq, id)| (*seq, *id)) else {
                break;
            };
            Self::remove_locked(inner, id);
            events.push(StoreEvent::Removed(id));
        }
    }

    fn remove_locked(inner: &mut Inner, id: FlowId) -> bool {
        let Some((seq, flow)) = inner.flows.remove(&id) else {
            return false;
        };
        inner.order.remove(&seq);
        inner.body_bytes -= flow.body_size();
        true
    }

    fn publish(&self, events: Vec<StoreEvent>) {
        for event in events {
            // An error only means there are no subscribers right now.
            let _ = self.events.send(event);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // The data stays consistent even if a holder panicked: every mutation completes
        // before the guard is released, so recovering from poisoning is safe.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use mitmora_model::{ClientConn, HttpFlow, ServerConn};

    use super::*;

    fn flow(body: &'static str) -> Flow {
        let addr: SocketAddr = "127.0.0.1:1".parse().unwrap();
        let request = mitmora_model::Request {
            host: "a".into(),
            port: 80,
            method: "GET".into(),
            scheme: "http".into(),
            authority: "".into(),
            path: "/".into(),
            http_version: "HTTP/1.1".into(),
            headers: Default::default(),
            body: body.into(),
            trailers: None,
            stream: false,
            timestamp_start: None,
            timestamp_end: None,
        };
        Flow::Http(HttpFlow::new(
            ClientConn::new(addr, addr, 0.0),
            ServerConn::new(None),
            request,
            0.0,
        ))
    }

    #[test]
    fn upsert_adds_then_updates_in_place() {
        let store = FlowStore::default();
        let mut events = store.subscribe();
        let first = flow("ab");
        let id = first.id();
        store.upsert(first.clone());
        store.upsert(flow("c"));
        let Flow::Http(mut changed) = first else {
            unreachable!()
        };
        changed.comment = "edited".into();
        store.upsert(Flow::Http(changed));

        assert_eq!(store.len(), 2);
        assert_eq!(store.body_bytes(), 3);
        let listed: Vec<FlowId> = store.list(0, 10).iter().map(|f| f.id()).collect();
        assert_eq!(listed[0], id);
        assert!(matches!(events.try_recv(), Ok(StoreEvent::Added(_))));
        assert!(matches!(events.try_recv(), Ok(StoreEvent::Added(_))));
        assert!(matches!(events.try_recv(), Ok(StoreEvent::Updated(f)) if f.id() == id));
    }

    #[test]
    fn oldest_flows_are_evicted_by_count_and_body_size() {
        let store = FlowStore::new(StoreLimits {
            max_flows: 2,
            max_body_bytes: 5,
        });
        let ids: Vec<FlowId> = ["a", "b", "c"]
            .into_iter()
            .map(|body| {
                let flow = flow(body);
                let id = flow.id();
                store.upsert(flow);
                id
            })
            .collect();
        assert!(store.get(ids[0]).is_none());
        assert_eq!(store.len(), 2);

        store.upsert(flow("xxxxx"));
        assert_eq!(store.len(), 1, "body limit evicts until it fits");
        assert_eq!(store.body_bytes(), 5);
    }

    #[test]
    fn single_oversized_flow_is_kept() {
        let store = FlowStore::new(StoreLimits {
            max_flows: 10,
            max_body_bytes: 1,
        });
        store.upsert(flow("too big"));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn remove_and_clear_emit_events() {
        let store = FlowStore::default();
        let item = flow("");
        let id = item.id();
        store.upsert(item);
        let mut events = store.subscribe();
        assert!(store.remove(id));
        assert!(!store.remove(id));
        store.clear();
        assert!(matches!(events.try_recv(), Ok(StoreEvent::Removed(removed)) if removed == id));
        assert!(matches!(events.try_recv(), Ok(StoreEvent::Cleared)));
        assert!(store.is_empty());
    }

    #[test]
    fn list_pages_in_creation_order() {
        let store = FlowStore::default();
        let ids: Vec<FlowId> = (0..5)
            .map(|_| {
                let item = flow("");
                let id = item.id();
                store.upsert(item);
                id
            })
            .collect();
        let page: Vec<FlowId> = store.list(1, 2).iter().map(|f| f.id()).collect();
        assert_eq!(page, ids[1..3]);
    }
}
