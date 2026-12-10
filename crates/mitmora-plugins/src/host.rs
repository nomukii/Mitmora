//! The plugin registry: loads plugins, records why some did not load, and answers which
//! extensions are active.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use mitmora_filter::Filter;
use mitmora_plugin_api::{
    API_VERSION, Descriptor, Error as DescriptorError, ExtensionPointName, Origin, PluginId,
    RawExtension, RuleDecl, Version,
};

use crate::builtin::BuiltinPlugin;
use crate::dispatch::{FlowHookAddon, Hook};
use crate::resolve::{LoadFailure, PluginStatus, resolve};

/// A plugin whose descriptor could not even be read.
#[derive(Debug)]
pub struct Rejected {
    /// Where it came from (`bundled plugin 3`, later a file path).
    pub source: String,
    /// What is wrong with its descriptor.
    pub error: DescriptorError,
}

/// A `mitmora.rule` of a loaded plugin, with its filter compiled.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct LoadedRule {
    /// The plugin providing the rule.
    pub plugin: PluginId,
    /// The rule as declared.
    pub rule: RuleDecl,
    /// Its `match`; `None` selects every flow.
    pub filter: Option<Filter>,
}

/// A plugin known to the host, loaded or not.
pub struct Plugin {
    descriptor: Descriptor,
    implementation: Arc<dyn BuiltinPlugin>,
    status: PluginStatus,
    warnings: Vec<String>,
}

impl std::fmt::Debug for Plugin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plugin")
            .field("id", self.descriptor.id())
            .field("status", &self.status)
            .field("warnings", &self.warnings)
            .finish_non_exhaustive()
    }
}

impl Plugin {
    /// Its descriptor.
    pub fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    /// Whether it runs.
    pub fn status(&self) -> &PluginStatus {
        &self.status
    }

    /// Problems that did not stop it from loading, such as an extension whose point is
    /// unavailable.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }
}

/// Collects plugins, then loads them with [`PluginHostBuilder::build`].
#[derive(Default)]
pub struct PluginHostBuilder {
    bundled: Vec<Arc<dyn BuiltinPlugin>>,
    disabled: BTreeSet<PluginId>,
}

impl PluginHostBuilder {
    /// Adds a bundled plugin. Plugins are considered in the order they are added.
    pub fn bundled(mut self, plugin: Arc<dyn BuiltinPlugin>) -> Self {
        self.bundled.push(plugin);
        self
    }

    /// Keeps the plugin with this id from loading, as the user chose.
    pub fn disable(mut self, id: PluginId) -> Self {
        self.disabled.insert(id);
        self
    }

    /// Loads every plugin that can load, against this build's [`API_VERSION`].
    pub fn build(self) -> PluginHost {
        self.build_for(&API_VERSION)
    }

    fn build_for(self, api: &Version) -> PluginHost {
        let mut rejected = Vec::new();
        let mut candidates = Vec::new();
        for (index, implementation) in self.bundled.into_iter().enumerate() {
            match Descriptor::parse(implementation.descriptor(), Origin::Bundled) {
                Ok(descriptor) => candidates.push((descriptor, implementation)),
                Err(error) => rejected.push(Rejected {
                    source: format!("bundled plugin {index}"),
                    error,
                }),
            }
        }
        let mut seen = HashSet::new();
        let mut filters = Vec::new();
        let mut preset = Vec::new();
        for (descriptor, _) in &candidates {
            let compiled = compile_filters(descriptor);
            let status = if !seen.insert(descriptor.id().clone()) {
                Some(PluginStatus::Failed(LoadFailure::DuplicateId))
            } else if descriptor.check_compatibility(api).is_err() {
                Some(PluginStatus::Failed(LoadFailure::Incompatible {
                    required: descriptor.compatibility().api_version.clone(),
                    provided: api.clone(),
                }))
            } else if let Err(failure) = &compiled {
                Some(PluginStatus::Failed(failure.clone()))
            } else if self.disabled.contains(descriptor.id()) {
                Some(PluginStatus::Disabled)
            } else {
                None
            };
            filters.push(compiled.unwrap_or_default());
            preset.push(status);
        }
        let descriptors: Vec<&Descriptor> = candidates.iter().map(|(d, _)| d).collect();
        let resolution = resolve(&descriptors, preset);
        let plugins = candidates
            .into_iter()
            .zip(resolution.statuses)
            .map(|((descriptor, implementation), status)| Plugin {
                descriptor,
                implementation,
                status,
                warnings: Vec::new(),
            })
            .collect();
        PluginHost::assemble(plugins, resolution.order, filters, rejected)
    }
}

/// The compiled `match` filters of a plugin.
#[derive(Debug, Default)]
struct Compiled {
    /// One per flow hook, in order.
    hooks: Vec<Filter>,
    /// One per rule, in order.
    rules: Vec<Option<Filter>>,
}

fn compile_filters(descriptor: &Descriptor) -> Result<Compiled, LoadFailure> {
    let compile = |id: &str, filter: &str| {
        Filter::parse(filter).map_err(|error| LoadFailure::InvalidFilter {
            extension: id.to_owned(),
            error,
        })
    };
    let hooks = descriptor
        .flow_hooks()
        .iter()
        .map(|hook| compile(hook.id.as_str(), &hook.filter))
        .collect::<Result<_, _>>()?;
    let rules = descriptor
        .rules()
        .iter()
        .map(|rule| {
            let filter = rule.filter.as_deref();
            filter
                .map(|filter| compile(rule.id.as_str(), filter))
                .transpose()
        })
        .collect::<Result<_, _>>()?;
    Ok(Compiled { hooks, rules })
}

/// The loaded plugins and what they provide.
pub struct PluginHost {
    plugins: Vec<Plugin>,
    /// Indices of loaded plugins, dependencies first.
    order: Vec<usize>,
    /// Extension points of loaded plugins, plus the core ones.
    active_points: HashSet<ExtensionPointName>,
    flow_hooks: Arc<FlowHookAddon>,
    rules: Vec<LoadedRule>,
    rejected: Vec<Rejected>,
}

impl std::fmt::Debug for PluginHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginHost")
            .field("plugins", &self.plugins)
            .field("rejected", &self.rejected)
            .finish_non_exhaustive()
    }
}

impl PluginHost {
    /// Starts collecting plugins.
    pub fn builder() -> PluginHostBuilder {
        PluginHostBuilder::default()
    }

    fn assemble(
        mut plugins: Vec<Plugin>,
        order: Vec<usize>,
        mut filters: Vec<Compiled>,
        rejected: Vec<Rejected>,
    ) -> Self {
        let active_points: HashSet<ExtensionPointName> = order
            .iter()
            .flat_map(|&index| plugins[index].descriptor.extension_points())
            .map(|point| point.name.clone())
            .collect();
        let mut hooks = Vec::new();
        let mut rules = Vec::new();
        for &index in &order {
            let plugin = &mut plugins[index];
            plugin.warnings = inactive_extensions(&plugin.descriptor, &active_points);
            let compiled = std::mem::take(&mut filters[index]);
            let id = plugin.descriptor.id();
            rules.extend(plugin.descriptor.rules().iter().zip(compiled.rules).map(
                |(rule, filter)| LoadedRule {
                    plugin: id.clone(),
                    rule: rule.clone(),
                    filter,
                },
            ));
            for (hook, filter) in plugin.descriptor.flow_hooks().iter().zip(compiled.hooks) {
                let Some(handler) = plugin.implementation.flow_hook(hook.id.as_str()) else {
                    let warning = format!("flow hook `{}` has no implementation", hook.id);
                    tracing::warn!(plugin = %plugin.descriptor.id(), "{warning}");
                    plugin.warnings.push(warning);
                    continue;
                };
                let entry = Hook {
                    plugin: plugin.descriptor.id().clone(),
                    id: hook.id.clone(),
                    filter,
                    handler,
                };
                hooks.push((hook.hooks.clone(), entry));
            }
        }
        Self {
            plugins,
            order,
            active_points,
            flow_hooks: Arc::new(FlowHookAddon::new(hooks)),
            rules,
            rejected,
        }
    }

    /// Every plugin, in the order it was added, whatever its status.
    pub fn plugins(&self) -> &[Plugin] {
        &self.plugins
    }

    /// The plugin with this id.
    pub fn plugin(&self, id: &PluginId) -> Option<&Plugin> {
        self.plugins
            .iter()
            .find(|plugin| plugin.descriptor.id() == id)
    }

    /// Plugins whose descriptor could not be read.
    pub fn rejected(&self) -> &[Rejected] {
        &self.rejected
    }

    /// The loaded plugins, dependencies first.
    pub fn loaded(&self) -> impl Iterator<Item = &Plugin> {
        self.order.iter().map(|&index| &self.plugins[index])
    }

    /// The active extensions of `point`, in load order, with the plugin providing each.
    pub fn extensions<'a>(
        &'a self,
        point: &'a ExtensionPointName,
    ) -> impl Iterator<Item = (&'a PluginId, &'a RawExtension)> + 'a {
        let active = point.is_core() || self.active_points.contains(point);
        self.loaded()
            .filter(move |_| active)
            .flat_map(move |plugin| {
                let extensions = plugin.descriptor.extensions().get(point);
                let id = plugin.descriptor.id();
                extensions
                    .into_iter()
                    .flatten()
                    .map(move |extension| (id, extension))
            })
    }

    /// The rules of the loaded plugins, in load order.
    pub fn rules(&self) -> &[LoadedRule] {
        &self.rules
    }

    /// The addon that runs the flow hooks of the loaded plugins; register it with the engine.
    pub fn flow_hooks(&self) -> Arc<FlowHookAddon> {
        Arc::clone(&self.flow_hooks)
    }
}

/// Warnings for extensions to points that no loaded plugin provides, such as those of a
/// missing optional dependency.
fn inactive_extensions(
    descriptor: &Descriptor,
    active: &HashSet<ExtensionPointName>,
) -> Vec<String> {
    descriptor
        .extensions()
        .keys()
        .filter(|point| !point.is_core() && !active.contains(*point))
        .map(|point| format!("extensions to `{point}` are inactive: no loaded plugin provides it"))
        .collect()
}
