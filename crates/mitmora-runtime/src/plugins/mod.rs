//! The bundled plugins and the plugin host that runs them (ADR-0010).
//!
//! The rule engine (`mitmora.rules`) also applies the `mitmora.rule` extensions of every loaded
//! plugin (rule packs, FR-PLUG-012). Those are only known once the host has loaded, so its flow
//! hook starts empty and receives the rules right after.

use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use mitmora_addons::rules::{Replacement, Rule, RuleKind};
use mitmora_addons::{Intercept, Onboarding, Rules};
use mitmora_model::{HttpFlow, TcpFlow};
use mitmora_plugin_api::{HookName, RuleAction};
use mitmora_plugins::{
    AddonHandler, BuiltinPlugin, FlowHookHandler, LoadedRule, PluginHost, PluginStatus,
};
use mitmora_proxy::ClientHelloData;

/// The rule engine's flow hook; does nothing until the rules are set.
#[derive(Default)]
struct RulesHook {
    rules: OnceLock<AddonHandler<Rules>>,
}

#[async_trait]
impl FlowHookHandler for RulesHook {
    async fn http(&self, stage: HookName, flow: &mut HttpFlow) {
        if let Some(rules) = self.rules.get() {
            rules.http(stage, flow).await;
        }
    }

    async fn tcp(&self, stage: HookName, flow: &mut TcpFlow) {
        if let Some(rules) = self.rules.get() {
            rules.tcp(stage, flow).await;
        }
    }

    async fn tls_clienthello(&self, data: &mut ClientHelloData) {
        if let Some(rules) = self.rules.get() {
            rules.tls_clienthello(data).await;
        }
    }
}

/// The rule engine (`mitmora.rules`, FR-RULE-001~006) as a bundled plugin.
struct RulesPlugin {
    hook: Arc<RulesHook>,
}

impl BuiltinPlugin for RulesPlugin {
    fn descriptor(&self) -> &str {
        include_str!("rules.json")
    }

    fn flow_hook(&self, id: &str) -> Option<Arc<dyn FlowHookHandler>> {
        (id == "rules").then(|| Arc::clone(&self.hook) as Arc<dyn FlowHookHandler>)
    }
}

/// Interception (`mitmora.intercept`, FR-ACT-001) as a bundled plugin.
struct InterceptPlugin {
    handler: Arc<AddonHandler<Arc<Intercept>>>,
}

impl BuiltinPlugin for InterceptPlugin {
    fn descriptor(&self) -> &str {
        include_str!("intercept.json")
    }

    fn flow_hook(&self, id: &str) -> Option<Arc<dyn FlowHookHandler>> {
        (id == "intercept").then(|| Arc::clone(&self.handler) as Arc<dyn FlowHookHandler>)
    }
}

/// Certificate onboarding page (`mitmora.onboarding`, FR-TLS-010) as a bundled plugin.
struct OnboardingPlugin {
    handler: Arc<AddonHandler<Onboarding>>,
}

impl BuiltinPlugin for OnboardingPlugin {
    fn descriptor(&self) -> &str {
        include_str!("onboarding.json")
    }

    fn flow_hook(&self, id: &str) -> Option<Arc<dyn FlowHookHandler>> {
        (id == "onboarding").then(|| Arc::clone(&self.handler) as Arc<dyn FlowHookHandler>)
    }
}

/// Loads the bundled plugins (onboarding, rule engine, interception, then `extra`) and gives the
/// rule engine `rules` plus the rules of the loaded plugins. Bundled descriptors are part of the
/// build, so one that does not load is a bug; it is logged rather than stopping the proxy. So is
/// a plugin rule that cannot be used.
pub(crate) fn host(
    onboarding: Onboarding,
    mut rules: Rules,
    intercept: Arc<Intercept>,
    extra: Vec<Arc<dyn BuiltinPlugin>>,
) -> PluginHost {
    let hook = Arc::new(RulesHook::default());
    let builder = PluginHost::builder()
        .bundled(Arc::new(OnboardingPlugin {
            handler: Arc::new(AddonHandler(onboarding)),
        }))
        .bundled(Arc::new(RulesPlugin {
            hook: Arc::clone(&hook),
        }))
        .bundled(Arc::new(InterceptPlugin {
            handler: Arc::new(AddonHandler(intercept)),
        }));
    let host = extra
        .into_iter()
        .fold(builder, |builder, plugin| builder.bundled(plugin))
        .build();
    report(&host);
    for loaded in host.rules() {
        let added =
            plugin_rule(loaded).and_then(|rule| rules.add_rule(rule).map_err(|e| e.to_string()));
        if let Err(error) = added {
            tracing::warn!(plugin = %loaded.plugin, rule = %loaded.rule.id, %error, "rule skipped");
        }
    }
    if hook.rules.set(AddonHandler(rules)).is_err() {
        // The hook was created above and is set only here.
        tracing::error!("rules were already set");
    }
    host
}

fn report(host: &PluginHost) {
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
}

/// The engine form of a plugin's rule. Plugin files need a plugin directory, which only
/// installed (external) plugins have; they arrive with M6.
fn plugin_rule(loaded: &LoadedRule) -> Result<Rule, String> {
    let no_files = |file: &mitmora_plugin_api::ResourcePath| {
        format!("`{file}`: only installed plugins can provide files")
    };
    let kind = match &loaded.rule.action {
        RuleAction::MapLocal { file, .. } => return Err(no_files(file)),
        RuleAction::MapRemote { url, replacement } => RuleKind::MapRemote {
            url: url.clone(),
            replacement: replacement.clone(),
        },
        RuleAction::ModifyHeaders {
            file: Some(file), ..
        }
        | RuleAction::ModifyBody {
            file: Some(file), ..
        } => return Err(no_files(file)),
        RuleAction::ModifyHeaders { name, value, .. } => RuleKind::ModifyHeaders {
            name: name.clone(),
            value: value.as_ref().map(|value| literal(value)),
        },
        RuleAction::ModifyBody {
            pattern,
            replacement,
            ..
        } => RuleKind::ModifyBody {
            pattern: pattern.clone(),
            replacement: literal(replacement.as_deref().unwrap_or_default()),
        },
        RuleAction::Block { status } => RuleKind::Block { status: *status },
        other => return Err(format!("unsupported rule {other:?}")),
    };
    Ok(Rule {
        name: format!("{}/{}", loaded.plugin, loaded.rule.id),
        filter: loaded.filter.clone(),
        kind,
    })
}

fn literal(text: &str) -> Replacement {
    Replacement::Literal(text.as_bytes().to_vec().into())
}
