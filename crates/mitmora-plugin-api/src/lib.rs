//! Plugin API data types for Mitmora (layer L1).
//!
//! The `plugin.json` descriptor, extension points and extensions, actions and action groups,
//! permissions, compatibility ranges, declarative UI component schema, theme tokens and keymaps,
//! plus descriptor parsing and validation. Pure data, no IO (ADR-0010).
//!
//! The model follows the IntelliJ Platform plugin system: the core defines extension points and
//! nearly every feature, built-in or third-party, is an extension.
//!
//! See `docs/ARCHITECTURE.md` for the layering rules this crate follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod action;
mod descriptor;
mod error;
mod extension;
mod id;
mod permissions;
mod repository;
mod resources;
mod rule;
mod ui_schema;
mod validate;

pub use action::{Action, ActionGroup, CORE_ACTION_GROUPS, NAMED_KEYS, Shortcut, Text};
pub use descriptor::{
    API_VERSION, Author, Compatibility, Dependency, Descriptor, Origin, PluginKind,
};
pub use error::{Error, Issue};
pub use extension::{
    CORE_EXTENSION_POINTS, CorePoint, ExtensionPointDecl, FlowHook, HookName, RawExtension,
    core_point,
};
pub use id::{
    CORE_NAMESPACE, ExtensionPointName, LocalId, OFFICIAL_NAMESPACE, PluginId, ResourcePath,
};
pub use permissions::{FlowAccess, HostPattern, Permissions};
pub use repository::{PluginUpdate, RepositoryIndex, RepositoryPlugin};
pub use resources::{KeymapDecl, KeymapFile, LocaleDecl, ThemeDecl};
pub use rule::{RuleAction, RuleDecl};
pub use semver::{Version, VersionReq};
pub use ui_schema::{TextTone, UiNode};
