#[cfg(test)]
mod common;

use std::io::Write as _;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use bytes::Bytes;
use mitmora_model::{
    Body, ClientConn, Flow, FlowId, Headers, HttpFlow, Request, Response, ServerConn,
};
use std::sync::{Mutex, PoisonError};

use mitmora_runtime::{
    BusEvent, CertTrustStatus, EventService, ExportFormat, FlowService, OptionService, Runtime,
    RuntimeConfig, SystemProxySnapshot, SystemService,
};
use mitmora_ui::{
    ActivePage, AppViewModel, DesktopHost, FlowColumnId, FlowRow, HostCommand, Locale, MitmoraApp,
    NoopMcpController, QuickFilter, SettingsCategory, ThemePreference, UiActionId, builtin_plugins,
};

fn make_http_flow(
    host: &str,
    path: &str,
    status: u16,
    content_type: &'static str,
    body: &'static str,
) -> Flow {
    let addr = SocketAddr::from(([127, 0, 0, 1], 42000));
    let mut headers = Headers::new();
    headers.append("Host", host.to_owned());
    headers.append("Cookie", "sid=abc; theme=dark");
    let request = Request {
        host: host.to_owned(),
        port: 443,
        method: Bytes::from_static(b"GET"),
        scheme: Bytes::from_static(b"https"),
        authority: Bytes::new(),
        path: Bytes::copy_from_slice(path.as_bytes()),
        http_version: Bytes::from_static(b"HTTP/1.1"),
        headers,
        body: Body::Empty,
        trailers: None,
        stream: false,
        timestamp_start: Some(10.0),
        timestamp_end: Some(10.01),
    };
    let mut flow = HttpFlow::new(
        ClientConn::new(addr, addr, 10.0),
        ServerConn::new(Some((host.to_owned(), 443))),
        request,
        10.0,
    );
    flow.live = false;
    let mut resp_headers = Headers::new();
    resp_headers.append("Content-Type", content_type);
    resp_headers.append("Set-Cookie", "token=xyz; Path=/");
    let mut resp = Response::new(status, resp_headers, body);
    resp.timestamp_start = Some(10.05);
    resp.timestamp_end = Some(10.12);
    flow.response = Some(resp);
    Flow::Http(flow)
}

#[test]
fn view_model_filters_edits_diffs_exports_and_handles_tls_failures() {
    let runtime = Arc::new(
        Runtime::build(RuntimeConfig {
            plugins: builtin_plugins(),
            ..RuntimeConfig::default()
        })
        .unwrap(),
    );
    let mut vm = AppViewModel::new(Arc::clone(&runtime), Arc::new(NoopMcpController));

    let f1 = make_http_flow(
        "api.mitmora.com",
        "/v1/users?page=2&limit=10",
        200,
        "application/json",
        r#"{"ok":true}"#,
    );
    let f2 = make_http_flow(
        "cdn.mitmora.com",
        "/app.js",
        500,
        "application/javascript",
        "console.log(1);",
    );
    let id1 = f1.id();
    let id2 = f2.id();
    runtime.store().upsert(f1.clone());
    runtime.publish(BusEvent::FlowAdded(Arc::new(f1)));
    runtime.store().upsert(f2.clone());
    runtime.publish(BusEvent::FlowAdded(Arc::new(f2)));

    assert!(vm.poll_events());
    assert_eq!(vm.rows.len(), 2);
    assert_eq!(vm.visible.len(), 2);

    // Quick filters (FR-VIEW-006).
    vm.set_quick_filter(QuickFilter::Xhr);
    assert_eq!(vm.visible.len(), 1);
    assert_eq!(vm.rows[vm.visible[0]].id, id1);

    vm.set_quick_filter(QuickFilter::Errors);
    assert_eq!(vm.visible.len(), 1);
    assert_eq!(vm.rows[vm.visible[0]].id, id2);
    vm.set_quick_filter(QuickFilter::All);

    // Filter expression + error column reporting (FR-VIEW-005).
    vm.set_filter_text("~c 200".into());
    assert!(vm.filter_error.is_none());
    assert_eq!(vm.visible.len(), 1);

    vm.set_filter_text("~badop".into());
    assert!(vm.filter_error.is_some());
    vm.set_filter_text(String::new());

    // One search box: `~…` is a filter expression, anything else a plain search.
    vm.set_query(" ~c 200".into());
    assert!(vm.query_is_expression() && vm.search_text.is_empty());
    assert_eq!(vm.filter_text, " ~c 200");
    assert_eq!(vm.visible.len(), 1);
    vm.set_query("!~c 200".into());
    assert!(vm.query_is_expression() && vm.filter_error.is_none());
    vm.set_query("~badop".into());
    assert!(vm.filter_error.is_some());
    vm.set_query("~c 2".into());
    vm.set_query("zzz-no-such-flow".into());
    assert!(!vm.query_is_expression() && vm.filter_text.is_empty());
    assert!(vm.filter_error.is_none() && vm.visible.is_empty());
    vm.set_query(String::new());
    assert_eq!(vm.visible.len(), vm.rows.len());

    // Selection, ContentView rendering, mark/comment, diff and cURL export.
    vm.select_flow(Some(id1));
    assert!(vm.detail_cache.resp_rendered.is_some());
    vm.draft.mark = ":star:".into();
    vm.draft.comment = "checked".into();
    vm.save_mark_and_comment();

    // Shared service layer sees the update immediately (FR-MCP-006).
    let stored = runtime.get(id1).unwrap();
    let Flow::Http(http) = stored.as_ref() else {
        unreachable!()
    };
    assert_eq!(http.marked, ":star:");
    assert_eq!(http.comment, "checked");

    // Cookies (FR-VIEW-003); query parsing is covered in `mitmora-model`.
    assert_eq!(http.request.cookies().len(), 2);

    // Diff between id1 and id2 (FR-VIEW-009).
    vm.dispatch_action(UiActionId::PinForDiff);
    vm.select_flow(Some(id2));
    assert!(vm.diff_result.is_some());

    // Copy as cURL (FR-VIEW-010).
    vm.dispatch_action(UiActionId::CopyAs(ExportFormat::Curl));
    assert!(
        vm.last_exported
            .as_deref()
            .unwrap()
            .contains("https://cdn.mitmora.com/app.js")
    );

    // One-click ignore on TLS failure (FR-TLS-006).
    vm.ignore_tls_failure("pinned.mitmora.com", 443);
    let ignore_opt = runtime.get_option("ignore_hosts").unwrap();
    assert!(ignore_opt.value.display_text().contains("pinned"));

    // Locale and theme switching (FR-UI-002/003).
    assert_eq!(vm.i18n.locale(), Locale::ZhCn);
    vm.dispatch_action(UiActionId::ToggleLocale);
    assert_eq!(vm.i18n.locale(), Locale::En);
    vm.dispatch_action(UiActionId::CycleTheme);
    assert_eq!(vm.theme_pref, ThemePreference::Light);

    // MCP toggle via injected controller.
    assert!(!vm.mcp_status.running);
    vm.toggle_mcp();
    assert!(vm.mcp_status.running);
    vm.toggle_mcp();
    assert!(!vm.mcp_status.running);

    // MCP lives inside Settings: the toggle action opens Settings → MCP and back.
    vm.dispatch_action(UiActionId::ToggleMcpPanel);
    assert_eq!(vm.active_page, ActivePage::Settings);
    assert_eq!(vm.settings_category, SettingsCategory::Mcp);
    vm.dispatch_action(UiActionId::ToggleMcpPanel);
    assert_eq!(vm.active_page, ActivePage::Flows);
    vm.settings_search = "proxy".into();
    vm.open_mcp_settings();
    assert!(
        vm.settings_search.is_empty(),
        "jumping to MCP clears the search"
    );
    assert_eq!(vm.settings_category, SettingsCategory::Mcp);

    // Sorting and clear.
    vm.toggle_sort(FlowColumnId::Status);
    vm.dispatch_action(UiActionId::ClearFlows);
    assert!(vm.rows.is_empty());
}

#[test]
fn performance_filters_and_sorts_100k_flows() {
    let runtime = Arc::new(Runtime::build(RuntimeConfig::default()).unwrap());
    let mut vm = AppViewModel::new(runtime, Arc::new(NoopMcpController));

    let count = 100_000usize;
    let rows: Vec<FlowRow> = (0..count)
        .map(|i| {
            let is_err = i % 20 == 0;
            let host = format!("svc-{}.mitmora.com", i % 50);
            let path = format!("/api/v1/item/{i}");
            let search_haystack = format!("{host}{path}");
            FlowRow {
                index: i + 1,
                id: FlowId::new(),
                mark: String::new(),
                method: if i % 3 == 0 { "POST" } else { "GET" }.into(),
                host,
                path,
                status: Some(if is_err { 502 } else { 200 }),
                content_type: if i % 5 == 0 { "js" } else { "json" }.into(),
                size: (i % 8192) as u64,
                duration_ms: Some((i % 300) as u64),
                timestamp_created: 1_700_000_000.0 + i as f64 * 0.001,
                intercepted: false,
                has_error: is_err,
                is_websocket: false,
                search_haystack,
            }
        })
        .collect();

    vm.load_rows_for_benchmark(rows);
    assert_eq!(vm.visible.len(), count);

    let start = Instant::now();
    vm.set_quick_filter(QuickFilter::Errors);
    vm.set_search_text("svc-10".into());
    vm.toggle_sort(FlowColumnId::Size);
    let elapsed = start.elapsed();
    writeln!(
        std::io::stdout(),
        "100k list filter, search and sort ms={:.3}",
        elapsed.as_secs_f64() * 1_000.0
    )
    .unwrap();

    assert!(!vm.visible.is_empty());
    assert!(
        elapsed.as_millis() < 500,
        "100k flow filter+search+sort took {elapsed:?}, exceeding 500ms NFR-PERF-004 budget"
    );
}

#[test]
fn plugin_page_manages_repositories_catalog_order_and_install_errors() {
    use mitmora_runtime::{PluginId, PluginService};
    use mitmora_ui::{CatalogAction, PluginTab};

    let examples =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/examples");
    let runtime = Arc::new(
        Runtime::build(RuntimeConfig {
            plugins: builtin_plugins(),
            dev_plugin_dirs: vec![examples.join("theme-sunset")],
            ..RuntimeConfig::default()
        })
        .unwrap(),
    );
    let mut vm = AppViewModel::new(Arc::clone(&runtime), Arc::new(NoopMcpController));
    let sunset: PluginId = "com.mitmora.theme.sunset".parse().unwrap();

    // A custom repository listing a third-party theme and a plugin posing as official.
    let index = std::env::temp_dir().join(format!("mitmora-ui-repo-{}.json", std::process::id()));
    std::fs::write(
        &index,
        r#"{"plugins":[
            {"id":"io.github.tester.dusk","name":"Dusk","version":"1.4.0",
             "downloadUrl":"https://plugins.mitmora.com/dusk-1.4.0.mitmora-plugin"},
            {"id":"com.mitmora.theme.sunset","name":"Sunset","version":"9.0.0",
             "downloadUrl":"https://plugins.mitmora.com/fake.mitmora-plugin"}]}"#,
    )
    .unwrap();
    let url = format!("file://{}", index.display());
    vm.plugin_page.repository_input = "not a url".into();
    vm.add_plugin_repository();
    assert_eq!(vm.plugin_page.repository_error, Some("plugin-repo-invalid"));
    vm.plugin_page.repository_input = url.clone();
    vm.add_plugin_repository();
    assert_eq!(runtime.plugin_repositories(), vec![url.clone()]);
    assert!(
        vm.plugin_page.catalog.is_none(),
        "never reads repositories on its own"
    );
    vm.set_plugin_tab(PluginTab::Repository);
    while vm.plugin_page.is_busy() {
        vm.poll_plugin_tasks();
    }
    let catalog = vm.plugin_page.catalog.clone().unwrap();
    std::fs::remove_file(&index).ok();
    let listed: Vec<&str> = catalog
        .plugins
        .iter()
        .map(|p| p.plugin.id.as_str())
        .collect();
    assert_eq!(
        listed,
        ["io.github.tester.dusk"],
        "official ids only from the official index"
    );
    assert_eq!(
        vm.catalog_action(&catalog.plugins[0]),
        CatalogAction::Install
    );
    vm.remove_plugin_repository(0);
    assert!(runtime.plugin_repositories().is_empty());

    // Enable switch and priority order go straight to the runtime.
    vm.set_plugin_enabled_from_ui(&sunset, false);
    assert!(!vm.plugin(&sunset).unwrap().enabled);
    vm.set_plugin_enabled_from_ui(&sunset, true);
    assert!(vm.plugin(&sunset).unwrap().enabled);
    let before = vm.plugins.iter().position(|p| p.id == sunset).unwrap();
    vm.move_plugin(&sunset, -1);
    let after = vm.plugins.iter().position(|p| p.id == sunset).unwrap();
    assert!(after < before, "moved up from {before} to {after}");

    // A missing package fails the preview with a visible error instead of installing.
    vm.install_plugin_from_path("D:\\missing\\demo.mitmora-plugin", false);
    while vm.plugin_page.is_busy() {
        vm.poll_plugin_tasks();
    }
    let notice = vm.plugin_page.notice.clone().unwrap();
    assert!(notice.is_error && notice.detail.is_some());
    assert!(vm.plugin_page.pending_install.is_none());

    // Details expand with logs and collapse again.
    vm.toggle_plugin_details(&sunset);
    assert!(vm.plugin_page.logs.contains_key(&sunset));
    vm.toggle_plugin_details(&sunset);
    assert!(vm.plugin_page.expanded.is_empty());
}

fn host_frame(
    app: &mut MitmoraApp,
    ctx: &egui::Context,
    close: bool,
) -> Vec<egui::ViewportCommand> {
    let mut input = egui::RawInput::default();
    if close {
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
    }
    let output = ctx.run(input, |ctx| app.pump_host(ctx));
    output
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|vp| vp.commands.clone())
        .unwrap_or_default()
}

/// Desktop shell double that replays queued commands and records proxy reports.
#[derive(Default)]
struct FakeHost {
    queued: Mutex<Vec<HostCommand>>,
    reported: Mutex<Vec<bool>>,
}

impl DesktopHost for FakeHost {
    fn poll_commands(&self) -> Vec<HostCommand> {
        std::mem::take(&mut *self.queued.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn set_proxy_enabled(&self, enabled: bool) {
        self.reported
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(enabled);
    }
}

#[test]
fn system_proxy_toggle_detects_upstream_and_restores_prior_settings() {
    let fx = common::system_fixture(common::prior_upstream(), false);
    let mut vm = AppViewModel::new(Arc::clone(&fx.runtime), Arc::new(NoopMcpController));
    // The OS proxy is on, but it belongs to another client (e.g. a VPN), not Mitmora.
    assert!(vm.system.proxy.supported && vm.system.proxy.enabled);
    assert!(!vm.system.proxy_active());
    assert!(vm.close_to_tray, "close to tray defaults to on");

    assert!(vm.toggle_system_proxy());
    assert!(vm.system.proxy.owned_by_mitmora);
    assert_eq!(
        vm.system.proxy.server.as_deref(),
        Some(vm.primary_proxy_addr().as_str())
    );
    assert_eq!(vm.pending_upstream(), Some("http://10.0.0.5:7890"));
    assert!(!vm.system.notice.as_ref().unwrap().error);

    // Without an ambient Tokio runtime chaining reports an error instead of panicking.
    vm.chain_detected_upstream();
    assert!(vm.system.notice.as_ref().unwrap().error);
    // The failure is raised as a toast, visible whatever page is open.
    let toast = vm.toasts.items().last().unwrap();
    assert_eq!(toast.level, mitmora_ui::ToastLevel::Error);
    assert!(
        toast
            .message
            .starts_with(&vm.i18n.t("system-chain-no-runtime"))
    );
    assert!(!vm.system.task_pending());
    vm.dismiss_upstream_banner();
    assert_eq!(vm.pending_upstream(), None);

    assert!(!vm.toggle_system_proxy());
    assert_eq!(*fx.proxy.0.lock().unwrap(), common::prior_upstream());
    assert_eq!(vm.system.proxy.detected_upstream, None);
}

#[test]
fn unsupported_platform_reports_system_actions_without_changing_state() {
    let runtime = Arc::new(Runtime::build(RuntimeConfig::default()).unwrap());
    let mut vm = AppViewModel::new(runtime, Arc::new(NoopMcpController));
    assert!(
        !vm.show_onboarding,
        "test runtimes never show the first-run guide"
    );
    assert!(!vm.toggle_system_proxy());
    assert!(vm.system.notice.as_ref().unwrap().error);
    vm.install_ca_cert();
    assert_eq!(vm.system.cert_trust, CertTrustStatus::Unsupported);
    assert!(vm.system.notice.as_ref().unwrap().error);
}

#[test]
fn cert_install_and_uninstall_refresh_trust_status() {
    let fx = common::system_fixture(SystemProxySnapshot::default(), false);
    let mut vm = AppViewModel::new(Arc::clone(&fx.runtime), Arc::new(NoopMcpController));
    assert_eq!(vm.system.cert_trust, CertTrustStatus::NotTrusted);
    vm.install_ca_cert();
    assert_eq!(vm.system.cert_trust, CertTrustStatus::Trusted);
    vm.uninstall_ca_cert();
    assert_eq!(vm.system.cert_trust, CertTrustStatus::NotTrusted);
    let port = vm
        .primary_proxy_addr()
        .rsplit(':')
        .next()
        .unwrap()
        .to_owned();
    assert_eq!(
        vm.lan_proxy_addresses(),
        vec![format!("192.168.1.20:{port}")]
    );
    assert_eq!(vm.system.onboarding_url, "http://mitmora.local/");
}

#[test]
fn onboarding_opens_on_first_run_and_completes_once() {
    let fx = common::system_fixture(SystemProxySnapshot::default(), true);
    let mut vm = AppViewModel::new(Arc::clone(&fx.runtime), Arc::new(NoopMcpController));
    assert!(vm.show_onboarding);
    vm.complete_onboarding();
    assert!(!vm.show_onboarding);
    assert!(!fx.runtime.needs_onboarding());
    assert!(fx.scratch.path().join("onboarding-done").is_file());
    vm.open_onboarding();
    assert!(vm.show_onboarding);
}

#[test]
fn host_commands_toggle_proxy_show_window_and_quit_past_the_tray() {
    let fx = common::system_fixture(SystemProxySnapshot::default(), false);
    let host = Arc::new(FakeHost::default());
    let mut app = MitmoraApp::new_with_host(
        Arc::clone(&fx.runtime),
        Arc::new(NoopMcpController),
        Arc::clone(&host) as Arc<dyn DesktopHost>,
    );
    let ctx = egui::Context::default();

    host_frame(&mut app, &ctx, false);
    assert_eq!(*host.reported.lock().unwrap(), vec![false]);

    host.queued
        .lock()
        .unwrap()
        .push(HostCommand::ToggleSystemProxy);
    host_frame(&mut app, &ctx, false);
    assert!(app.vm.system.proxy_active());
    assert_eq!(*host.reported.lock().unwrap(), vec![false, true]);

    host.queued.lock().unwrap().push(HostCommand::ShowWindow);
    let commands = host_frame(&mut app, &ctx, false);
    assert!(commands.contains(&egui::ViewportCommand::Visible(true)));
    assert!(commands.contains(&egui::ViewportCommand::Focus));

    // Closing the window hides it to the tray...
    let commands = host_frame(&mut app, &ctx, true);
    assert!(commands.contains(&egui::ViewportCommand::CancelClose));
    assert!(commands.contains(&egui::ViewportCommand::Visible(false)));
    assert!(!app.is_quitting());

    // ...unless close-to-tray is off or the tray asked to quit.
    app.vm.close_to_tray = false;
    let commands = host_frame(&mut app, &ctx, true);
    assert!(!commands.contains(&egui::ViewportCommand::CancelClose));
    app.vm.close_to_tray = true;
    host.queued.lock().unwrap().push(HostCommand::Quit);
    let commands = host_frame(&mut app, &ctx, true);
    assert!(app.is_quitting());
    assert!(commands.contains(&egui::ViewportCommand::Close));
    assert!(!commands.contains(&egui::ViewportCommand::CancelClose));

    // Leave the fake OS proxy as we found it.
    app.vm.set_system_proxy_enabled(false);
    assert!(!fx.proxy.0.lock().unwrap().enabled);
}

mod capture_modes {
    use std::net::Ipv4Addr;

    use mitmora_runtime::SystemProxySnapshot;
    use mitmora_ui::{CaptureKind, NoopMcpController, ProcessTarget, WireGuardBind};

    use super::*;
    use crate::common::system_fixture;

    fn vm() -> (AppViewModel, crate::common::SystemFixture) {
        let fx = system_fixture(SystemProxySnapshot::default(), false);
        let vm = AppViewModel::new(Arc::clone(&fx.runtime), Arc::new(NoopMcpController));
        (vm, fx)
    }

    #[test]
    fn wireguard_spec_defaults_to_primary_lan_address() {
        let (vm, _fx) = vm();
        assert_eq!(
            vm.wireguard_bind(),
            Some(WireGuardBind::Lan(Ipv4Addr::new(192, 168, 1, 20)))
        );
        assert_eq!(vm.wireguard_spec().unwrap(), "wireguard@192.168.1.20:51820");
    }

    #[test]
    fn wireguard_spec_for_all_interfaces_uses_wildcard_host() {
        let (mut vm, _fx) = vm();
        vm.capture.wg_bind = Some(WireGuardBind::AllInterfaces);
        vm.capture.wg_port = " 51821 ".into();
        assert_eq!(vm.wireguard_spec().unwrap(), "wireguard@0.0.0.0:51821");
    }

    #[test]
    fn invalid_wireguard_port_reports_inline_error_without_starting() {
        let (mut vm, _fx) = vm();
        for port in ["0", "70000", "abc", ""] {
            vm.capture.wg_port = port.into();
            vm.toggle_capture(CaptureKind::WireGuard);
            let notice = vm.capture.wg_notice.clone().unwrap();
            assert!(notice.error);
            assert_eq!(notice.message, vm.i18n.t("capture-port-invalid"));
            assert!(vm.capture.busy().is_none());
        }
    }

    #[test]
    fn local_spec_requires_a_target_and_keeps_pid_or_name() {
        let (mut vm, _fx) = vm();
        assert_eq!(vm.local_spec(), Err("capture-local-empty-target"));
        vm.capture.picker.selected = vec![ProcessTarget::App("chrome.exe".into())];
        assert_eq!(vm.local_spec().unwrap(), "local:chrome.exe");
        vm.capture.picker.toggle_pid(1234);
        assert_eq!(vm.local_spec().unwrap(), "local:chrome.exe,1234");
    }

    #[test]
    fn starting_without_tokio_runtime_reports_error_instead_of_blocking() {
        let (mut vm, _fx) = vm();
        vm.capture.picker.toggle_pid(1234);
        vm.toggle_capture(CaptureKind::Local);
        let notice = vm.capture.local_notice.clone().unwrap();
        assert!(notice.error);
        assert!(!vm.capture.pending());
    }

    #[test]
    fn capture_state_debug_does_not_leak_client_config() {
        let (vm, _fx) = vm();
        let debug = format!("{:?}", vm.capture);
        assert!(!debug.contains("PrivateKey"));
    }
}

#[test]
fn preferences_survive_a_restart_and_are_written_only_when_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let vm_with_settings = |path: &std::path::Path| {
        let runtime = Runtime::build(RuntimeConfig {
            plugins: builtin_plugins(),
            settings_file: Some(path.to_path_buf()),
            ..RuntimeConfig::default()
        })
        .unwrap();
        AppViewModel::new(Arc::new(runtime), Arc::new(NoopMcpController))
    };
    let mut vm = vm_with_settings(&path);
    assert!(!vm.persist_preferences(), "nothing changed yet");
    assert!(!path.exists());

    vm.set_theme_choice(mitmora_ui::ThemeChoice::Builtin(ThemePreference::Dark));
    vm.i18n.set_locale(Locale::En);
    vm.hosts.toggle_pin("api.mitmora.com");
    vm.hosts.set_sort(mitmora_ui::HostSort::Name);
    vm.close_to_tray = false;
    vm.mcp_port_input = "8123".into();
    assert!(vm.persist_preferences());
    assert!(!vm.persist_preferences(), "saved once");
    drop(vm);

    let restored = vm_with_settings(&path);
    assert_eq!(restored.theme_pref, ThemePreference::Dark);
    assert_eq!(restored.i18n.language_code(), "en");
    assert!(restored.hosts.is_pinned("api.mitmora.com"));
    assert_eq!(restored.hosts.sort(), mitmora_ui::HostSort::Name);
    assert!(!restored.close_to_tray);
    assert_eq!(restored.mcp_port_input, "8123");
}

#[test]
fn plugins_install_from_the_file_dialog_or_a_drop_after_reviewing_permissions() {
    use mitmora_runtime::PluginId;
    use mitmora_ui::FileDialogRequest;

    let dir = tempfile::tempdir().unwrap();
    let examples =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/examples");
    // A third-party copy of the example theme (official ids need the official index).
    let source = dir.path().join("dusk");
    std::fs::create_dir_all(source.join("themes")).unwrap();
    std::fs::copy(
        examples.join("theme-sunset/themes/sunset.json"),
        source.join("themes/sunset.json"),
    )
    .unwrap();
    let descriptor = std::fs::read_to_string(examples.join("theme-sunset/plugin.json")).unwrap();
    std::fs::write(
        source.join("plugin.json"),
        descriptor.replace("com.mitmora.theme.sunset", "io.github.tester.dusk"),
    )
    .unwrap();
    let archive = dir.path().join("dusk.mitmora-plugin");
    mitmora_runtime::pack_plugin(&source, &archive).unwrap();

    let runtime = Runtime::build(RuntimeConfig {
        plugins: builtin_plugins(),
        plugins_dir: Some(dir.path().join("plugins")),
        ..RuntimeConfig::default()
    })
    .unwrap();
    let mut vm = AppViewModel::new(Arc::new(runtime), Arc::new(NoopMcpController));
    let dusk: PluginId = "io.github.tester.dusk".parse().unwrap();
    let settle = |vm: &mut AppViewModel| {
        vm.poll_file_tasks();
        while vm.plugin_page.is_busy() {
            vm.poll_plugin_tasks();
        }
    };

    vm.request_plugin_install(false, false);
    let (request, done) = vm.files.take_dialog().unwrap();
    assert_eq!(request, FileDialogRequest::OpenPluginArchive);
    done(vec![archive.clone()]);
    settle(&mut vm);
    let pending = vm.plugin_page.pending_install.clone().unwrap();
    assert_eq!(pending.preview.descriptor.id(), &dusk);
    assert!(
        vm.plugin(&dusk).is_none(),
        "nothing installs before confirming"
    );
    vm.plugin_page.pending_install = None;

    // Dropping the package anywhere opens the same review on the Plugins page.
    vm.set_active_page(ActivePage::Flows);
    vm.import_dropped_files(vec![archive]);
    settle(&mut vm);
    assert_eq!(vm.active_page, ActivePage::Plugins);
    assert!(vm.plugin_page.pending_install.is_some());
    vm.confirm_pending_install();
    settle(&mut vm);
    assert!(vm.plugin(&dusk).is_some());
    assert!(vm.plugin_page.pending_install.is_none());
}
