//! Calls the flow hooks of loaded plugins from the engine, as one addon (FR-PLUG-003).
//!
//! Hooks are sorted by stage when the host is built, so a stage only walks the hooks that
//! asked for it, and each hook's `match` filter runs before the plugin is called. Filters
//! evaluate in-process in microseconds; this is what keeps many installed plugins cheap
//! (ADR-0010 "后果").

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use mitmora_filter::Filter;
use mitmora_model::{HttpFlow, TcpFlow};
use mitmora_plugin_api::{HookName, LocalId, PluginId};
use mitmora_proxy::{Addon, ClientHelloData};

use crate::builtin::{EncodingDecoder, FlowHookHandler};

/// Largest body a `match` filter decodes; larger ones are searched as transferred.
const MATCH_DECODE_LIMIT: usize = 16 << 20;

/// One flow hook of a loaded plugin.
pub(crate) struct Hook {
    pub(crate) plugin: PluginId,
    pub(crate) id: LocalId,
    pub(crate) filter: Filter,
    pub(crate) handler: Arc<dyn FlowHookHandler>,
}

/// The addon that runs plugin flow hooks.
pub struct FlowHookAddon {
    stages: BTreeMap<HookName, Vec<Arc<Hook>>>,
    decoder: EncodingDecoder,
}

impl std::fmt::Debug for FlowHookAddon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let hooks: Vec<String> = self
            .stages
            .iter()
            .flat_map(|(stage, hooks)| {
                hooks
                    .iter()
                    .map(move |hook| format!("{stage:?}: {}/{}", hook.plugin, hook.id))
            })
            .collect();
        f.debug_struct("FlowHookAddon")
            .field("hooks", &hooks)
            .finish()
    }
}

impl FlowHookAddon {
    /// Hooks in load order, each registered for the stages it lists.
    pub(crate) fn new(hooks: Vec<(Vec<HookName>, Hook)>) -> Self {
        let mut stages: BTreeMap<HookName, Vec<Arc<Hook>>> = BTreeMap::new();
        for (names, hook) in hooks {
            let hook = Arc::new(hook);
            for name in names {
                stages.entry(name).or_default().push(Arc::clone(&hook));
            }
        }
        Self {
            stages,
            decoder: EncodingDecoder::new(MATCH_DECODE_LIMIT),
        }
    }

    /// Whether no plugin hooks into flows.
    pub fn is_empty(&self) -> bool {
        self.stages.is_empty()
    }

    fn hooks(&self, stage: HookName) -> &[Arc<Hook>] {
        self.stages.get(&stage).map_or(&[], Vec::as_slice)
    }

    async fn http(&self, stage: HookName, flow: &mut HttpFlow) {
        for hook in self.hooks(stage) {
            if hook.filter.matches_with(&*flow, &self.decoder) {
                hook.handler.http(stage, flow).await;
            }
        }
    }

    async fn tcp(&self, stage: HookName, flow: &mut TcpFlow) {
        for hook in self.hooks(stage) {
            if hook.filter.matches_with(&*flow, &self.decoder) {
                hook.handler.tcp(stage, flow).await;
            }
        }
    }
}

#[async_trait]
impl Addon for FlowHookAddon {
    fn name(&self) -> &str {
        "plugins"
    }

    async fn http_connect(&self, flow: &mut HttpFlow) {
        self.http(HookName::HttpConnect, flow).await;
    }

    async fn tls_clienthello(&self, data: &mut ClientHelloData) {
        let hooks = self.hooks(HookName::TlsClienthello);
        if hooks.is_empty() {
            return;
        }
        // Filters see the connection as a TCP flow: addresses, but no messages yet.
        let connection = TcpFlow::new(data.client.clone(), data.server.clone(), 0.0);
        for hook in hooks {
            if hook.filter.matches(&connection) {
                hook.handler.tls_clienthello(data).await;
            }
        }
    }

    async fn request_headers(&self, flow: &mut HttpFlow) {
        self.http(HookName::RequestHeaders, flow).await;
    }

    async fn request(&self, flow: &mut HttpFlow) {
        self.http(HookName::Request, flow).await;
    }

    async fn response_headers(&self, flow: &mut HttpFlow) {
        self.http(HookName::ResponseHeaders, flow).await;
    }

    async fn response(&self, flow: &mut HttpFlow) {
        self.http(HookName::Response, flow).await;
    }

    async fn error(&self, flow: &mut HttpFlow) {
        self.http(HookName::Error, flow).await;
    }

    async fn websocket_start(&self, flow: &mut HttpFlow) {
        self.http(HookName::WebsocketStart, flow).await;
    }

    async fn websocket_message(&self, flow: &mut HttpFlow) {
        self.http(HookName::WebsocketMessage, flow).await;
    }

    async fn websocket_end(&self, flow: &mut HttpFlow) {
        self.http(HookName::WebsocketEnd, flow).await;
    }

    async fn tcp_start(&self, flow: &mut TcpFlow) {
        self.tcp(HookName::TcpStart, flow).await;
    }

    async fn tcp_message(&self, flow: &mut TcpFlow) {
        self.tcp(HookName::TcpMessage, flow).await;
    }

    async fn tcp_end(&self, flow: &mut TcpFlow) {
        self.tcp(HookName::TcpEnd, flow).await;
    }

    async fn tcp_error(&self, flow: &mut TcpFlow) {
        self.tcp(HookName::TcpError, flow).await;
    }
}
