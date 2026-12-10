//! Fluent internationalization and built-in locale plugins (FR-UI-002, FR-PLUG-011).

use std::collections::HashMap;

use fluent_bundle::{FluentBundle, FluentResource};
use mitmora_runtime::BuiltinPlugin;
use unic_langid::LanguageIdentifier;

/// Built-in Simplified Chinese language pack plugin (`mitmora.locale.zh-cn`).
#[derive(Debug, Default, Clone, Copy)]
pub struct ZhCnLocalePlugin;

impl BuiltinPlugin for ZhCnLocalePlugin {
    fn descriptor(&self) -> &str {
        include_str!("../assets/locales/zh-cn.plugin.json")
    }
}

/// Built-in English language pack plugin (`mitmora.locale.en`).
#[derive(Debug, Default, Clone, Copy)]
pub struct EnLocalePlugin;

impl BuiltinPlugin for EnLocalePlugin {
    fn descriptor(&self) -> &str {
        include_str!("../assets/locales/en.plugin.json")
    }
}

/// Supported built-in locale codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Locale {
    /// Simplified Chinese (`zh-CN`, default).
    #[default]
    ZhCn,
    /// English (`en`).
    En,
}

impl Locale {
    /// BCP 47 tag.
    pub fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::En => "en",
        }
    }

    /// Native display name.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::ZhCn => "简体中文",
            Self::En => "English",
        }
    }

    /// Toggles between Simplified Chinese and English.
    pub fn toggle(self) -> Self {
        match self {
            Self::ZhCn => Self::En,
            Self::En => Self::ZhCn,
        }
    }
}

/// Fluent-backed localization catalogue with runtime locale switching and plugin overrides.
pub struct I18n {
    current: Locale,
    bundles: HashMap<Locale, FluentBundle<FluentResource>>,
}

impl std::fmt::Debug for I18n {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("I18n")
            .field("current", &self.current)
            .finish()
    }
}

impl Default for I18n {
    fn default() -> Self {
        Self::new(Locale::ZhCn)
    }
}

impl I18n {
    /// Loads the built-in `zh-CN` and `en` Fluent language packs.
    pub fn new(initial: Locale) -> Self {
        let mut bundles = HashMap::new();
        bundles.insert(
            Locale::ZhCn,
            build_bundle("zh-CN", include_str!("../assets/locales/zh-CN.ftl")),
        );
        bundles.insert(
            Locale::En,
            build_bundle("en", include_str!("../assets/locales/en.ftl")),
        );
        Self {
            current: initial,
            bundles,
        }
    }

    /// Active locale.
    pub fn locale(&self) -> Locale {
        self.current
    }

    /// Switches active locale at runtime.
    pub fn set_locale(&mut self, locale: Locale) {
        self.current = locale;
    }

    /// Allows a language-pack plugin to override messages for `locale` (FR-PLUG-011).
    pub fn add_override(&mut self, locale: Locale, ftl: &str) {
        if let Ok(resource) = FluentResource::try_new(ftl.to_owned())
            && let Some(bundle) = self.bundles.get_mut(&locale)
        {
            bundle.add_resource_overriding(resource);
        }
    }

    /// Looks up the localized string for `key`, falling back to English, then `key` itself.
    pub fn t(&self, key: &str) -> String {
        if let Some(value) = self.lookup(self.current, key) {
            return value;
        }
        if self.current != Locale::En
            && let Some(value) = self.lookup(Locale::En, key)
        {
            return value;
        }
        key.to_owned()
    }

    fn lookup(&self, locale: Locale, key: &str) -> Option<String> {
        let bundle = self.bundles.get(&locale)?;
        let message = bundle.get_message(key)?;
        let pattern = message.value()?;
        let mut errors = Vec::new();
        let value = bundle.format_pattern(pattern, None, &mut errors);
        Some(value.into_owned())
    }
}

fn build_bundle(code: &str, ftl: &str) -> FluentBundle<FluentResource> {
    let lang_id: LanguageIdentifier = code
        .parse()
        .unwrap_or_else(|_| LanguageIdentifier::default());
    let mut bundle = FluentBundle::new(vec![lang_id]);
    bundle.set_use_isolating(false);
    let resource = match FluentResource::try_new(ftl.to_owned()) {
        Ok(res) => res,
        Err((res, _)) => res,
    };
    let _ = bundle.add_resource(resource);
    bundle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_zh_cn_and_en_and_supports_plugin_overrides() {
        let mut i18n = I18n::new(Locale::ZhCn);
        assert_eq!(i18n.t("toolbar-clear"), "清空");
        i18n.set_locale(Locale::En);
        assert_eq!(i18n.t("toolbar-clear"), "Clear");
        i18n.add_override(Locale::En, "toolbar-clear = Wipe All\n");
        assert_eq!(i18n.t("toolbar-clear"), "Wipe All");
    }
}
