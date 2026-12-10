//! Layout geometry of the Capture modes page (WireGuard and local process capture).

use std::net::{Ipv4Addr, SocketAddr};

use egui_kittest::Harness;
use mitmora_runtime::{CaptureProcess, ModeState, ModeStatus, SystemProxySnapshot};
use mitmora_ui::WireGuardBind;

use super::*;
use crate::common::system_fixture;

fn capture_app() -> (MitmoraApp, crate::common::SystemFixture) {
    let fx = system_fixture(SystemProxySnapshot::default(), false);
    let mut app = MitmoraApp::new(Arc::clone(&fx.runtime), Arc::new(NoopMcpController));
    app.vm.set_active_page(ActivePage::Capture);
    (app, fx)
}

#[test]
fn capture_page_cards_stack_top_down_without_settings_nav() {
    for size in SIZES {
        let (app, _fx) = capture_app();
        let t = |key: &str| app.vm.i18n.t(key);
        let labels = [
            t("settings-capture-desc"),
            t("capture-wg-title"),
            t("capture-wg-bind"),
            t("capture-wg-port"),
            t("capture-local-title"),
            t("capture-local-target"),
        ];
        let nav = t("settings-group-proxy");
        let warning = t("capture-wg-all-warning");
        let items = render_items(app, size);

        assert_no_test_content(&items);
        assert_inside_window(&items, size);
        assert_stacked_column(&items, &labels);
        assert!(find_all(&items, &nav).is_empty(), "no settings navigation");
        for label in &labels {
            assert!(
                find(&items, label).rect.left() >= ACTIVITY_BAR_WIDTH,
                "{label:?}"
            );
        }
        // The fixture has a LAN address, so the default bind needs no VPN warning.
        assert!(find_all(&items, &warning).is_empty());
    }
}

#[test]
fn all_interfaces_bind_shows_vpn_warning_inside_window() {
    for size in SIZES {
        let (mut app, _fx) = capture_app();
        app.vm.capture.wg_bind = Some(WireGuardBind::AllInterfaces);
        let warning_text = app.vm.i18n.t("capture-wg-all-warning");
        let port = app.vm.i18n.t("capture-wg-port");
        let items = render_items(app, size);
        assert_inside_window(&items, size);
        let warning = items
            .iter()
            .find(|item| item.text.contains(&warning_text))
            .expect("warning shown");
        assert!(warning.rect.top() > find(&items, &port).rect.bottom());
    }
}

#[test]
fn running_wireguard_never_renders_client_config_as_text() {
    for size in SIZES {
        let (mut app, _fx) = capture_app();
        app.vm.modes.push(ModeStatus {
            spec: "wireguard@192.168.1.20:51820".into(),
            state: ModeState::Running,
            listen_addr: Some(SocketAddr::from(([192, 168, 1, 20], 51820))),
        });
        let stop = app.vm.i18n.t("capture-stop");
        let items = render_items(app, size);
        assert_inside_window(&items, size);
        assert!(!find_all(&items, &stop).is_empty());
        assert!(!find_all(&items, "192.168.1.20:51820").is_empty());
        for item in &items {
            assert!(!item.text.contains("PrivateKey"), "{:?}", item.text);
            assert!(!item.text.contains("[Interface]"), "{:?}", item.text);
        }
    }
}

/// Simulated process list: common long Windows image names with realistic PIDs, sorted the way
/// the runtime sorts them (name, then PID).
fn simulated_processes(count: usize) -> Vec<CaptureProcess> {
    const NAMES: [&str; 8] = [
        "Microsoft.Photos.BackgroundTaskHost.exe",
        "MicrosoftEdgeUpdateCore.exe",
        "msedgewebview2.exe",
        "SearchProtocolHost.exe",
        "chrome.exe",
        "svchost.exe",
        "Code.exe",
        "WindowsTerminal.exe",
    ];
    let mut processes: Vec<_> = (0..count)
        .map(|i| CaptureProcess {
            pid: 1000 + (i as u32) * 3779 % 60000,
            name: NAMES[i % NAMES.len()].to_owned(),
        })
        .collect();
    processes.sort_unstable_by(|a, b| (&a.name, a.pid).cmp(&(&b.name, b.pid)));
    processes
}

fn process_row_text(process: &CaptureProcess) -> String {
    format!("{}  ·  {}", process.name, process.pid)
}

/// Settings → Capture with local capture available, rendered in a harness the test can drive.
/// The fixture is returned so its fakes and scratch directory outlive the harness.
fn picker_harness(
    size: (f32, f32),
) -> (Harness<'static, MitmoraApp>, crate::common::SystemFixture) {
    let (mut app, fx) = capture_app();
    app.vm.capture.local_available = true;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .build_state(|ctx, app: &mut MitmoraApp| app.render(ctx), app);
    harness.run_steps(3);
    (harness, fx)
}

/// Clicks the "Pick process" trigger, exactly like a user opening the drop-down.
fn click_picker(harness: &mut Harness<'static, MitmoraApp>) {
    let pick = harness.state().vm.i18n.t("capture-local-pick");
    let node = harness
        .root()
        .children_recursive()
        .find(|node| {
            let ak = node.accesskit_node();
            [ak.label(), ak.value()]
                .into_iter()
                .flatten()
                .any(|t| t.contains(&pick))
        })
        .expect("process picker trigger");
    node.click();
    harness.run_steps(2);
}

/// Rect of the open foreground popup that holds the process rows.
fn picker_popup_rect(harness: &Harness<'static, MitmoraApp>, probe: egui::Rect) -> egui::Rect {
    harness.ctx.memory(|mem| {
        mem.layer_ids()
            .filter(|layer| layer.order == egui::Order::Foreground)
            .filter_map(|layer| mem.area_rect(layer.id))
            .find(|rect| rect.x_range().contains(probe.center().x))
            .expect("open process popup")
    })
}

/// Process rows fully visible inside the popup (rows scrolled out of view are clipped).
fn visible_process_rows(
    harness: &Harness<'static, MitmoraApp>,
    processes: &[CaptureProcess],
) -> (egui::Rect, Vec<Item>) {
    let items = collect_items(harness);
    let rows: Vec<Item> = processes
        .iter()
        .filter_map(|p| {
            items
                .iter()
                .find(|i| i.text == process_row_text(p))
                .cloned()
        })
        .collect();
    assert_eq!(rows.len(), processes.len(), "every process has a row");
    let popup = picker_popup_rect(harness, rows[0].rect);
    let visible = rows
        .into_iter()
        .filter(|row| {
            row.rect.top() >= popup.top() - 0.5 && row.rect.bottom() <= popup.bottom() + 0.5
        })
        .collect();
    (popup, visible)
}

/// Window sizes the picker must work in: standard, narrow, and short enough that the picker
/// sits near the bottom edge of the visible window.
const PICKER_SIZES: [(f32, f32); 3] = [(1280.0, 800.0), (960.0, 640.0), (960.0, 480.0)];

/// Rows of `processes` that have been laid out, whether scrolled into view or not.
fn process_rows_exist(
    harness: &Harness<'static, MitmoraApp>,
    processes: &[CaptureProcess],
) -> bool {
    let items = collect_items(harness);
    processes
        .iter()
        .any(|p| items.iter().any(|i| i.text == process_row_text(p)))
}

/// A primary click at `pos`, where only what is actually drawn there can receive it.
fn click_at(harness: &mut Harness<'static, MitmoraApp>, pos: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
}

/// Scrolls the content under the popup's centre by `delta_y` points, like a mouse wheel.
fn wheel_over(harness: &mut Harness<'static, MitmoraApp>, popup: egui::Rect, delta_y: f32) {
    harness.event(egui::Event::PointerMoved(popup.center()));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, delta_y),
        modifiers: egui::Modifiers::default(),
    });
    harness.run_steps(20);
}

#[test]
fn process_picker_opened_while_empty_grows_to_many_rows_when_the_list_arrives() {
    for size in PICKER_SIZES {
        let (mut harness, _fx) = picker_harness(size);
        // Opening lays the popup out while the list is still empty (loading / nothing yet).
        harness.state_mut().vm.capture.processes.clear();
        click_picker(&mut harness);
        let processes = simulated_processes(80);
        harness.state_mut().vm.capture.processes = processes.clone();
        harness.run_steps(3);

        let (popup, visible) = visible_process_rows(&harness, &processes);
        assert!(
            visible.len() >= 6,
            "{size:?}: only {} rows visible",
            visible.len()
        );
        assert!(
            popup.top() >= -0.5 && popup.bottom() <= size.1 + 0.5,
            "{size:?}: popup {popup:?} leaves the window"
        );
        assert_inside_window(&visible, size);
    }
}

#[test]
fn process_picker_scrolls_to_and_picks_the_last_process_near_the_window_edge() {
    for size in PICKER_SIZES {
        let (mut harness, _fx) = picker_harness(size);
        click_picker(&mut harness);
        let processes = simulated_processes(80);
        harness.state_mut().vm.capture.processes = processes.clone();
        harness.run_steps(3);
        let last = processes.last().expect("non-empty list");

        let (popup, visible) = visible_process_rows(&harness, &processes);
        assert!(!visible.iter().any(|row| row.text == process_row_text(last)));
        wheel_over(&mut harness, popup, -10_000.0);
        let (_, visible) = visible_process_rows(&harness, &processes);
        let row = visible
            .iter()
            .find(|row| row.text == process_row_text(last))
            .unwrap_or_else(|| panic!("{size:?}: last process not reachable by scrolling"));

        click_at(&mut harness, row.rect.center());
        harness.run_steps(3);
        assert_eq!(
            harness.state().vm.capture.local_target,
            last.name,
            "{size:?}"
        );
        assert!(
            !process_rows_exist(&harness, &processes),
            "{size:?}: picking closes it"
        );
    }
}

#[test]
fn process_picker_grows_from_a_short_list_after_refresh_and_reopen() {
    for size in PICKER_SIZES {
        let (mut harness, _fx) = picker_harness(size);
        click_picker(&mut harness);
        let short = simulated_processes(2);
        harness.state_mut().vm.capture.processes = short.clone();
        harness.run_steps(3);
        let (compact, visible) = visible_process_rows(&harness, &short);
        assert_eq!(visible.len(), 2, "{size:?}");

        // Refreshing keeps the popup open; the refreshed (longer) list must fill it.
        let refresh = harness.state().vm.i18n.t("capture-local-refresh");
        harness
            .get_by_role_and_label(
                egui::accesskit::Role::Button,
                &format!("{} {refresh}", egui_phosphor::regular::ARROWS_CLOCKWISE),
            )
            .click();
        harness.run_steps(2);
        let long = simulated_processes(80);
        harness.state_mut().vm.capture.processes = long.clone();
        harness.run_steps(3);
        let (popup, visible) = visible_process_rows(&harness, &long);
        assert!(
            visible.len() >= 6,
            "{size:?}: only {} rows after refresh",
            visible.len()
        );
        assert!(
            popup.height() > compact.height(),
            "{size:?}: short list stays compact"
        );

        // Close, shrink to the short list, reopen, then grow again while open.
        click_picker(&mut harness);
        assert!(
            !process_rows_exist(&harness, &long),
            "{size:?}: trigger toggles closed"
        );
        harness.state_mut().vm.capture.processes = short.clone();
        click_picker(&mut harness);
        harness.state_mut().vm.capture.processes = long.clone();
        harness.run_steps(3);
        let (_, visible) = visible_process_rows(&harness, &long);
        assert!(
            visible.len() >= 6,
            "{size:?}: only {} rows after reopen",
            visible.len()
        );
    }
}

#[test]
fn wireguard_bind_reopened_after_addresses_grow_lists_every_address() {
    for size in PICKER_SIZES {
        let (mut harness, _fx) = picker_harness(size);
        let ips: Vec<Ipv4Addr> = (1..=4).map(|i| Ipv4Addr::new(10, 0, 0, i)).collect();
        harness.state_mut().vm.system.lan_addresses = ips[..1].to_vec();
        harness.state_mut().vm.capture.wg_bind = Some(WireGuardBind::Lan(ips[0]));
        harness.run_steps(2);
        let toggle = |harness: &mut Harness<'static, MitmoraApp>| {
            harness
                .root()
                .children_recursive()
                .find(|node| {
                    let ak = node.accesskit_node();
                    ak.role() == egui::accesskit::Role::ComboBox
                        && [ak.label(), ak.value()]
                            .iter()
                            .flatten()
                            .any(|t| t == "10.0.0.1")
                })
                .expect("bind drop-down")
                .click();
            harness.run_steps(3);
        };
        toggle(&mut harness);
        toggle(&mut harness);
        // A new network adapter appears; the reopened list must show all of it.
        harness.state_mut().vm.system.lan_addresses = ips.clone();
        harness.run_steps(2);
        toggle(&mut harness);

        let all = harness.state().vm.i18n.t("capture-wg-all");
        let items = collect_items(&harness);
        let last = find(&items, &all).rect;
        let popup = picker_popup_rect(&harness, last);
        let mut labels: Vec<String> = ips.iter().map(ToString::to_string).collect();
        labels.push(all);
        for label in &labels {
            let row = items
                .iter()
                .filter(|item| item.text == *label)
                .find(|item| popup.contains_rect(item.rect))
                .unwrap_or_else(|| panic!("{size:?}: {label} not visible in {popup:?}"));
            assert!(row.rect.bottom() <= size.1 + 0.5);
        }

        click_at(&mut harness, last.center());
        harness.run_steps(3);
        assert_eq!(
            harness.state().vm.capture.wg_bind,
            Some(WireGuardBind::AllInterfaces)
        );
    }
}
