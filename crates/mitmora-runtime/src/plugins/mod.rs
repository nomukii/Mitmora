//! The bundled plugins and the plugin host that runs them (ADR-0010).

use std::sync::Arc;

use mitmora_addons::Rules;
use mitmora_plugins::{AddonHandler, BuiltinPlugin, FlowHookHandler, PluginHost, PluginStatus};

/// The rule engine (`mitmora.rules`, FR-RULE-001~006) as a bundled plugin.
struct RulesPlugin {
    handler: Arc<AddonHandler<Rules>>,
}

impl BuiltinPlugin for RulesPlugin {
    fn descriptor(&self) -> &str {
        include_str!("rules.json")
    }

    fn flow_hook(&self, id: &str) -> Option<Arc<dyn FlowHookHandler>> {
        (id == "rules").then(|| Arc::clone(&self.handler) as Arc<dyn FlowHookHandler>)
    }
}

/// Loads the bundled plugins. Bundled descriptors are part of the build, so one that does not
/// load is a bug; it is logged rather than stopping the proxy.
pub(crate) fn host(rules: Rules) -> PluginHost {
    let host = PluginHost::builder()
        .bundled(Arc::new(RulesPlugin {
            handler: Arc::new(AddonHandler(rules)),
        }))
        .build();
    for rejected in host.rejected() {
        tracing::error!(source = %rejected.source, error = %rejected.error, "bundled plugin rejected");
    }
    for plugin in host.plugins() {
        let id = plugin.descriptor().id();
        if let PluginStatus::Failed(failure) = plugin.status() {
            tracing::error!(plugin = %id, ?failure, "bundled plugin failed to load");
        }
        for warning in plugin.warnings() {
            tracing::warn!(plugin = %id, "{warning}");
        }
    }
    host
}
