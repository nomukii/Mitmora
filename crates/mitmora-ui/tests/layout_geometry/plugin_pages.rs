//! Layout geometry of Settings → Plugins / Appearance with external example plugins loaded,
//! and of the declarative plugin UI renderer.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use egui_kittest::kittest::Queryable;
use egui_phosphor::regular as icons;
use mitmora_runtime::{PluginId, PluginService, PluginUpdate, TextTone, UiNode};
use mitmora_ui::{I18n, Locale, ThemeChoice, render_ui_node};

use super::*;

/// The SDK example plugins shipped in the repository (`plugins/examples`).
const EXAMPLES: [&str; 3] = ["theme-sunset", "locale-ja", "api-rewrite"];
const SUNSET: &str = "com.example.theme.sunset";
const REWRITER: &str = "com.example.api-rewrite";
const REPOSITORY: &str = "https://plugins.mitmora.dev/index.json";

fn runtime_with_examples() -> Arc<Runtime> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/examples");
    Arc::new(
        Runtime::build(RuntimeConfig {
            plugins: builtin_plugins(),
            dev_plugin_dirs: EXAMPLES.iter().map(|dir| root.join(dir)).collect(),
            ..RuntimeConfig::default()
        })
        .unwrap(),
    )
}

fn id(text: &str) -> PluginId {
    text.parse().unwrap()
}

fn plugins_app() -> MitmoraApp {
    let mut app = MitmoraApp::new(runtime_with_examples(), Arc::new(NoopMcpController));
    app.vm.set_active_page(ActivePage::Plugins);
    app.vm
        .runtime()
        .set_plugin_repositories(vec![REPOSITORY.to_owned()]);
    app.vm.refresh_plugins();
    app.vm.toggle_plugin_details(&id(REWRITER));
    app.vm.plugin_page.updates = Some(vec![PluginUpdate {
        id: id(SUNSET),
        installed: "1.0.0".parse().unwrap(),
        available: "1.2.0".parse().unwrap(),
        download_url: "https://plugins.mitmora.dev/sunset-1.2.0.mitmora-plugin".into(),
        repository_url: REPOSITORY.into(),
    }]);
    app
}

#[test]
fn plugins_page_stacks_install_list_and_repository_cards() {
    for size in SIZES {
        let app = plugins_app();
        let t = |key: &str| app.vm.i18n.t(key);
        let list_title = format!("{} · {}", t("plugin-list-title"), app.vm.plugins.len());
        let cards = [
            t("plugin-install-title"),
            list_title,
            t("plugin-repo-title"),
        ];
        let nav_proxy = t("settings-group-proxy");
        let reload = format!("{} {}", icons::ARROWS_CLOCKWISE, t("plugin-reload-all"));
        let install_dir = format!("{} {}", icons::DOWNLOAD_SIMPLE, t("plugin-install-dir"));
        let sunset = app.vm.plugin(&id(SUNSET)).unwrap().name.clone();
        let sunset_toggle = format!("{} {sunset}", t("plugin-enable"));
        let sunset_tag = format!("{SUNSET} · v1.0.0");
        let resource_badge = t("plugin-kind-resource");
        let script_badge = t("plugin-kind-script");
        let items = render_items(app, size);

        assert_no_test_content(&items);
        assert_inside_window(&items, size);
        assert_stacked_column(&items, &cards);
        assert!(
            find_all(&items, &nav_proxy).is_empty(),
            "no settings navigation"
        );
        for card in &cards {
            assert!(
                find(&items, card).rect.left() >= ACTIVITY_BAR_WIDTH,
                "{card:?}"
            );
        }
        // Install actions stay on one line, the reload button right of them.
        assert!(find(&items, &reload).rect.left() >= find(&items, &install_dir).rect.right());

        // Plugin row: name above its tag line, switch right of the name, kind badges shown.
        let name = find(&items, &sunset);
        let toggle = find(&items, &sunset_toggle);
        assert!(
            toggle.rect.left() >= name.rect.right(),
            "{toggle:?} vs {name:?}"
        );
        assert!(find(&items, &sunset_tag).rect.top() >= name.rect.bottom() - 0.5);
        assert!(!find_all(&items, &resource_badge).is_empty());
        assert!(!find_all(&items, &script_badge).is_empty());
    }
}

#[test]
fn expanded_plugin_shows_permissions_logs_and_uninstall_without_overlap() {
    for size in SIZES {
        let app = plugins_app();
        let t = |key: &str| app.vm.i18n.t(key);
        let rewriter = app.vm.plugin(&id(REWRITER)).unwrap().name.clone();
        let permissions = t("plugin-permissions");
        let write_flows = format!("{}  {}", icons::PENCIL_SIMPLE, t("plugin-perm-flows-write"));
        let logs = t("plugin-logs");
        let clear = format!("{} {}", icons::BROOM, t("plugin-logs-clear"));
        let uninstall = format!("{} {}", icons::TRASH, t("plugin-uninstall"));
        let items = render_items(app, size);

        assert_inside_window(&items, size);
        let labels = [rewriter, permissions, write_flows, logs.clone(), uninstall];
        assert_stacked_column(&items, &labels);
        let header = find(&items, &logs);
        let clear = find(&items, &clear);
        assert_disjoint(header, clear);
        assert!(clear.rect.left() >= header.rect.right());
    }
}

#[test]
fn repository_card_lists_urls_and_available_updates() {
    for size in SIZES {
        let app = plugins_app();
        let t = |key: &str| app.vm.i18n.t(key);
        let remove = t("plugin-repo-remove");
        let sunset = app.vm.plugin(&id(SUNSET)).unwrap().name.clone();
        let update_title = format!("{sunset}1.0.0 → 1.2.0");
        let copy = format!("{} {}", icons::COPY, t("plugin-copy-download"));
        let check = format!("{} {}", icons::CLOUD_ARROW_DOWN, t("plugin-check-updates"));
        let items = render_items(app, size);

        assert_no_test_content(&items);
        assert_inside_window(&items, size);
        let url = find(&items, REPOSITORY);
        assert!(find(&items, &remove).rect.left() >= url.rect.right());
        let update = find(&items, &update_title);
        assert!(update.rect.top() >= find(&items, &check).rect.bottom() - 0.5);
        assert!(find(&items, &copy).rect.left() >= update.rect.right());
    }
}

#[test]
fn appearance_lists_plugin_theme_and_language_and_applies_them() {
    for size in SIZES {
        let mut app = MitmoraApp::new(runtime_with_examples(), Arc::new(NoopMcpController));
        app.vm.settings_category = SettingsCategory::Appearance;
        app.vm.set_active_page(ActivePage::Settings);
        let t = |key: &str| app.vm.i18n.t(key);
        let cards = [t("appearance-theme"), t("appearance-language")];
        let use_label = t("appearance-use");
        let in_use = t("appearance-current");
        let items = render_items(app, size);

        assert_no_test_content(&items);
        assert_inside_window(&items, size);
        assert_stacked_column(&items, &cards);
        let theme = find(&items, "Sunset Dark");
        let language = find(&items, "日本語");
        assert!(language.rect.top() > theme.rect.bottom());
        assert_eq!(
            find_all(&items, &in_use).len(),
            2,
            "one theme and one language in use"
        );
        for button in find_all(&items, &use_label) {
            assert!(button.rect.left() >= theme.rect.right());
        }
    }

    // Selecting the plugin theme and language takes effect on the next frame.
    let mut app = MitmoraApp::new(runtime_with_examples(), Arc::new(NoopMcpController));
    let key = format!("{SUNSET}/sunset");
    assert!(
        app.vm
            .theme_choices()
            .contains(&ThemeChoice::Plugin(key.clone()))
    );
    app.vm.set_theme_choice(ThemeChoice::Plugin(key));
    assert!(app.vm.i18n.set_language("ja"));
    let english = I18n::new(Locale::En);
    assert_eq!(app.vm.i18n.t("nav-flows"), "トラフィック");
    let untranslated = "toolbar-search-placeholder";
    assert_eq!(app.vm.i18n.t(untranslated), english.t(untranslated));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_state(|ctx, app: &mut MitmoraApp| app.render(ctx), app);
    harness.run_steps(2);
    let accent = harness.ctx.style().visuals.hyperlink_color;
    assert_eq!(accent, egui::Color32::from_rgb(0xF9, 0x73, 0x16));
}

fn declarative_tree() -> UiNode {
    UiNode::Column {
        children: vec![
            UiNode::Text {
                text: "JWT claims".into(),
                tone: TextTone::Strong,
            },
            UiNode::KeyValue {
                rows: vec![("subject".into(), "user-42".repeat(20))],
            },
            UiNode::Divider,
            UiNode::Table {
                columns: (0..12).map(|i| format!("column-{i}")).collect(),
                rows: vec![(0..12).map(|i| format!("cell-value-{i}")).collect()],
            },
            UiNode::Code {
                language: Some("json".into()),
                content: "{\"alg\": \"HS256\"}".into(),
            },
            UiNode::Row {
                children: vec![
                    UiNode::Badge {
                        label: "valid".into(),
                        tone: TextTone::Success,
                    },
                    UiNode::Button {
                        label: "Verify".into(),
                        action: "verifyJwt".into(),
                    },
                ],
            },
        ],
    }
}

#[test]
fn render_ui_node_keeps_declarative_tree_inside_its_width_and_reports_actions() {
    let width = 420.0;
    let actions = Rc::new(RefCell::new(Vec::<String>::new()));
    let sink = Rc::clone(&actions);
    let tokens = mitmora_ui::DesignTokens::dark();
    let tree = declarative_tree();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(width, 600.0))
        .build_ui(move |ui| {
            render_ui_node(ui, &tree, &tokens, |action| {
                sink.borrow_mut().push(action.to_owned());
            });
        });
    harness.run_steps(2);
    harness.get_by_label("Verify").click();
    harness.run_steps(2);
    assert_eq!(actions.borrow().as_slice(), ["verifyJwt".to_owned()]);

    let rect_of = |label: &str| {
        let node = harness.get_by_label(label);
        let b = node.accesskit_node().bounding_box().unwrap();
        egui::Rect::from_min_max(
            egui::pos2(b.x0 as f32, b.y0 as f32),
            egui::pos2(b.x1 as f32, b.y1 as f32),
        )
    };
    let title = rect_of("JWT claims");
    let key = rect_of("subject");
    let value = rect_of(&"user-42".repeat(20));
    let badge = rect_of("valid");
    let button = rect_of("Verify");
    assert!(key.top() >= title.bottom() - 0.5);
    assert!(value.left() >= key.right(), "value sits right of its key");
    assert!(
        value.right() <= width + 0.5,
        "long values wrap inside the width"
    );
    assert!(
        rect_of("column-11").right() <= width + 0.5,
        "wide tables never overflow"
    );
    assert!(
        button.left() >= badge.right(),
        "row children read left to right"
    );
    assert!((button.center().y - badge.center().y).abs() < 8.0);
}

#[test]
fn render_ui_node_survives_hostile_nesting() {
    let mut node = UiNode::Text {
        text: "deepest".into(),
        tone: TextTone::Error,
    };
    for _ in 0..200 {
        node = UiNode::Row {
            children: vec![UiNode::Column {
                children: vec![node],
            }],
        };
    }
    let tokens = mitmora_ui::DesignTokens::light();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(320.0, 240.0))
        .build_ui(move |ui| render_ui_node(ui, &node, &tokens, |_| {}));
    harness.run_steps(2);
    assert!(
        harness.query_by_label("deepest").is_none(),
        "nesting is cut off"
    );
}
