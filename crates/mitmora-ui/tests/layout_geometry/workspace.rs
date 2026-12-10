//! The About page in every update-check state, and the official plugin repository row.

use egui_kittest::Harness;
use mitmora_runtime::{ApplicationUpdate, PROJECT_URL, PluginService};
use mitmora_ui::{APP_VERSION, Locale, UpdateState};

use super::*;

const OFFICIAL: &str = "https://plugins.kittest.invalid/index.json";

fn about_app(state: UpdateState, locale: Locale) -> MitmoraApp {
    let mut app = MitmoraApp::new(build_runtime(), Arc::new(NoopMcpController));
    app.vm.i18n.set_locale(locale);
    app.vm.set_active_page(ActivePage::About);
    app.vm.about.state = state;
    app
}

fn available() -> UpdateState {
    UpdateState::Finished(ApplicationUpdate::Available {
        version: "9.9.0".into(),
        url: format!("{PROJECT_URL}/releases/tag/v9.9.0"),
    })
}

#[test]
fn about_page_shows_the_version_and_each_update_state_inside_the_window() {
    let cases = [
        (UpdateState::Idle, None, "update-check"),
        (
            UpdateState::Checking,
            Some("update-checking"),
            "update-check",
        ),
        (
            UpdateState::Finished(ApplicationUpdate::NoRelease),
            Some("update-no-release"),
            "update-check",
        ),
        (
            UpdateState::Failed("update-error-rate"),
            Some("update-error-rate"),
            "update-retry",
        ),
        (available(), None, "update-open-release"),
    ];
    let sizes = SIZES.into_iter().chain([(800.0, 600.0)]);
    for size in sizes {
        for locale in [Locale::ZhCn, Locale::En] {
            for (state, status, button) in cases.clone() {
                let app = about_app(state.clone(), locale);
                let t = |key: &str| app.vm.i18n.t(key);
                let version = app
                    .vm
                    .i18n
                    .t_text("about-version", &[("version", APP_VERSION)]);
                let title = t("about-updates");
                let status = status.map(t);
                let button = t(button);
                let items = render_items(app, size);

                assert_no_test_content(&items);
                assert_inside_window(&items, size);
                assert_stacked_column(&items, &[version, title.clone()]);
                let button = find(&items, &button).rect;
                assert!(
                    button.top() >= find(&items, &title).rect.bottom(),
                    "{state:?}"
                );
                if let Some(status) = status {
                    let found = items.iter().find(|item| item.text.contains(&status));
                    let status = found.unwrap_or_else(|| panic!("{state:?}: no status")).rect;
                    assert!(status.right() <= button.left(), "{size:?} {state:?}");
                }
            }
        }
    }
}

#[test]
fn opening_the_release_page_hands_the_project_url_to_the_platform() {
    let app = about_app(available(), Locale::En);
    let label = app.vm.i18n.t("update-open-release");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_state(|ctx, app: &mut MitmoraApp| app.render(ctx), app);
    harness.run_steps(2);
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, &label)
        .click();
    harness.step();
    let opened: Vec<String> = harness
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(opened, [format!("{PROJECT_URL}/releases/tag/v9.9.0")]);
}

fn runtime_with_official() -> Arc<Runtime> {
    Arc::new(
        Runtime::build(RuntimeConfig {
            plugins: builtin_plugins(),
            official_plugin_repository: Some(OFFICIAL.into()),
            ..RuntimeConfig::default()
        })
        .unwrap(),
    )
}

#[test]
fn the_official_repository_leads_the_list_and_cannot_be_removed_or_added_twice() {
    let mut app = MitmoraApp::new(runtime_with_official(), Arc::new(NoopMcpController));
    app.vm.set_active_page(ActivePage::Plugins);
    // The sources live on the repository tab; skip reading the (unreachable) index.
    app.vm.plugin_page.catalog = Some(mitmora_runtime::PluginCatalog::default());
    app.vm.set_plugin_tab(mitmora_ui::PluginTab::Repository);
    assert!(!app.vm.plugin_page.is_busy());
    assert!(app.vm.plugin_page.repositories.is_empty());
    assert!(app.vm.plugin_page.has_repositories());
    app.vm.plugin_page.repository_input = OFFICIAL.to_uppercase();
    app.vm.add_plugin_repository();
    assert_eq!(
        app.vm.plugin_page.repository_error,
        Some("plugin-repo-duplicate")
    );
    assert!(app.vm.runtime().plugin_repositories().is_empty());

    let t = |key: &str| app.vm.i18n.t(key);
    let (badge, remove, empty) = (
        t("plugin-repo-official"),
        t("plugin-repo-remove"),
        t("plugin-repo-empty"),
    );
    let items = render_items(app, (1280.0, 800.0));
    let url = find(&items, OFFICIAL).rect;
    assert!(find(&items, &badge).rect.right() <= url.left());
    assert!(find_all(&items, &remove).is_empty());
    // The official source is always there; the hint is about the user's own sources.
    assert!(find(&items, &empty).rect.top() >= url.bottom());
}
