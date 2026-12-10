//! Settings → Capture modes: WireGuard (bind address, port, start/stop, client QR) and
//! Windows local process capture (process picker, start/stop) — FR-MODE-007/008/009.
//!
//! Drawing only records a [`CaptureAction`]; [`apply_action`] runs it once drawing is done.
//! The client configuration (with its private key) is shown as a QR code and offered for
//! copying, never rendered as text.

use egui::{
    Color32, Margin, Popup, PopupCloseBehavior, Rect, RichText, ScrollArea, Sense, TextEdit,
    TextWrapMode, Ui, WidgetInfo, WidgetText, WidgetType, vec2,
};
use egui_phosphor::regular as icons;
use mitmora_runtime::{ModeState, ModeStatus};

use crate::model::{AppViewModel, CaptureKind, QrMatrix, WireGuardBind};
use crate::theme::DesignTokens;
use crate::views::system::badge;
use crate::views::widgets::{
    banner, card_header, primary_button, row_divider, section_card, status_dot, subtle_button,
    title_block, two_col_row,
};

/// Localization keys whose text makes the capture cards match a settings search query.
const SEARCH_KEYS: [&str; 5] = [
    "settings-capture",
    "settings-capture-desc",
    "capture-wg-title",
    "capture-local-title",
    "capture-wg-bind",
];

/// Side length of the drawn QR code, quiet zone included.
const QR_SIDE: f32 = 196.0;
/// Quiet-zone width in modules required around a QR code for reliable scanning.
const QR_QUIET_MODULES: usize = 4;
// Scanners need dark-on-light modules regardless of the active theme, so the QR code is
// always drawn black on white instead of with theme tokens.
const QR_LIGHT: Color32 = Color32::WHITE;
const QR_DARK: Color32 = Color32::BLACK;

/// A user intent recorded while drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CaptureAction {
    /// Start or stop a capture mode.
    Toggle(CaptureKind),
    /// Choose the WireGuard listen address.
    Bind(WireGuardBind),
    /// Copy the WireGuard client configuration.
    CopyConfig,
    /// Re-list capturable processes.
    RefreshProcesses,
    /// Use this process name or PID as the local capture target.
    PickProcess(String),
}

/// Runs a recorded [`CaptureAction`].
pub(crate) fn apply_action(ctx: &egui::Context, vm: &mut AppViewModel, action: CaptureAction) {
    match action {
        CaptureAction::Toggle(kind) => vm.toggle_capture(kind),
        CaptureAction::Bind(bind) => vm.capture.wg_bind = Some(bind),
        CaptureAction::CopyConfig => {
            if let Some(config) = vm.capture.client_config() {
                ctx.copy_text(config.to_owned());
                vm.status_toast = Some(vm.i18n.t("mcp-copied"));
            }
        }
        CaptureAction::RefreshProcesses => vm.refresh_capture_processes(),
        CaptureAction::PickProcess(target) => vm.capture.local_target = target,
    }
}

/// Whether the capture cards match the (lowercased, trimmed) settings search `query`.
pub(crate) fn matches_search(vm: &AppViewModel, query: &str) -> bool {
    query.is_empty()
        || "wireguard local process capture qr vpn".contains(query)
        || SEARCH_KEYS
            .iter()
            .any(|key| vm.i18n.t(key).to_lowercase().contains(query))
}

/// Renders the WireGuard and local capture cards into the settings column.
pub(crate) fn show_capture_cards(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let wireguard = section_card(ui, tokens, |ui| wireguard_card(ui, vm, tokens));
    ui.add_space(tokens.spacing_md);
    let local = section_card(ui, tokens, |ui| local_card(ui, vm, tokens));
    ui.add_space(tokens.spacing_md);
    if let Some(action) = wireguard.or(local) {
        apply_action(&ui.ctx().clone(), vm, action);
    }
}

fn wireguard_card(
    ui: &mut Ui,
    vm: &mut AppViewModel,
    tokens: &DesignTokens,
) -> Option<CaptureAction> {
    let mut action = None;
    card_header(
        ui,
        &vm.i18n.t("capture-wg-title"),
        Some(&vm.i18n.t("capture-wg-desc")),
        tokens,
    );
    ui.add_space(4.0);
    let editable = !vm.capture_running(CaptureKind::WireGuard) && vm.capture.busy().is_none();
    let bind = vm.wireguard_bind();
    ui.add_enabled_ui(editable, |ui| {
        action = bind_row(ui, vm, bind, tokens);
        row_divider(ui, tokens);
        two_col_row(
            ui,
            120.0,
            |ui| title_block(ui, &vm.i18n.t("capture-wg-port"), None, "", tokens),
            |ui| {
                ui.add(
                    TextEdit::singleline(&mut vm.capture.wg_port)
                        .margin(Margin::symmetric(8, 5))
                        .desired_width(90.0),
                );
            },
        );
    });
    if bind == Some(WireGuardBind::AllInterfaces) {
        ui.add_space(tokens.spacing_sm);
        banner(ui, tokens.warning_bg, tokens, |ui| {
            let text = format!("{} {}", icons::WARNING, vm.i18n.t("capture-wg-all-warning"));
            ui.label(RichText::new(text).color(tokens.warning_fg).size(12.5));
        });
    }
    row_divider(ui, tokens);
    action = status_row(ui, vm, CaptureKind::WireGuard, tokens).or(action);
    if vm.capture_running(CaptureKind::WireGuard) {
        row_divider(ui, tokens);
        action = client_config_row(ui, vm, tokens).or(action);
    }
    notice(ui, vm, CaptureKind::WireGuard, tokens);
    action
}

fn bind_row(
    ui: &mut Ui,
    vm: &AppViewModel,
    bind: Option<WireGuardBind>,
    tokens: &DesignTokens,
) -> Option<CaptureAction> {
    let all = vm.i18n.t("capture-wg-all");
    let label = |choice: WireGuardBind| match choice {
        WireGuardBind::Lan(ip) => ip.to_string(),
        WireGuardBind::AllInterfaces => all.clone(),
    };
    let mut chosen = bind;
    two_col_row(
        ui,
        200.0,
        |ui| title_block(ui, &vm.i18n.t("capture-wg-bind"), None, "", tokens),
        |ui| {
            let selected = bind.map_or_else(|| vm.i18n.t("capture-wg-no-bind"), label);
            let max_height = ui.spacing().combo_height;
            drop_down(
                ui,
                "capture_wg_bind",
                selected,
                170.0,
                max_height,
                |_| {},
                |ui| {
                    let choices = vm
                        .system
                        .lan_addresses
                        .iter()
                        .map(|ip| WireGuardBind::Lan(*ip));
                    for choice in choices.chain([WireGuardBind::AllInterfaces]) {
                        if ui
                            .selectable_value(&mut chosen, Some(choice), label(choice))
                            .clicked()
                        {
                            ui.close();
                        }
                    }
                },
            );
        },
    );
    chosen
        .filter(|choice| Some(*choice) != bind)
        .map(CaptureAction::Bind)
}

/// "● address · [state] [Start/Stop]" row shared by both cards.
fn status_row(
    ui: &mut Ui,
    vm: &AppViewModel,
    kind: CaptureKind,
    tokens: &DesignTokens,
) -> Option<CaptureAction> {
    let mode = vm.capture_mode(kind);
    let busy = vm.capture.busy();
    let (state, color) = state_badge(vm, mode, busy.filter(|(k, _)| *k == kind), tokens);
    let running = mode.is_some_and(|m| m.state == ModeState::Running);
    let address = mode.filter(|_| running).map(|m| endpoint_text(vm, m));
    let clicked = two_col_row(
        ui,
        220.0,
        |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                status_dot(ui, color);
                let text = address.unwrap_or_else(|| vm.i18n.t("mode-stopped"));
                ui.label(RichText::new(text).monospace().color(tokens.text_primary));
            });
        },
        |ui| {
            let clicked = ui
                .add_enabled_ui(busy.is_none(), |ui| {
                    if running {
                        subtle_button(ui, &vm.i18n.t("capture-stop"), false, tokens)
                    } else {
                        let label = format!("{} {}", icons::PLAY, vm.i18n.t("capture-start"));
                        primary_button(ui, &label, tokens)
                    }
                })
                .inner
                .clicked();
            badge(ui, &(state, color), tokens);
            clicked
        },
    );
    clicked.then_some(CaptureAction::Toggle(kind))
}

fn state_badge(
    vm: &AppViewModel,
    mode: Option<&ModeStatus>,
    busy: Option<(CaptureKind, bool)>,
    tokens: &DesignTokens,
) -> (String, Color32) {
    let (key, color) = match (busy, mode.map(|m| &m.state)) {
        (Some((_, false)), _) => ("capture-starting", tokens.accent),
        (Some((_, true)), _) => ("capture-stopping", tokens.accent),
        (None, Some(ModeState::Running)) => ("mode-running", tokens.status_2xx),
        (None, Some(ModeState::Failed { .. })) => ("mode-failed", tokens.status_5xx),
        (None, _) => ("mode-stopped", tokens.text_muted),
    };
    (vm.i18n.t(key), color)
}

/// Bound address of a running mode; a wildcard bind names all interfaces plus the LAN address.
fn endpoint_text(vm: &AppViewModel, mode: &ModeStatus) -> String {
    let Some(addr) = mode.listen_addr else {
        return mode.spec.clone();
    };
    if !addr.ip().is_unspecified() {
        return addr.to_string();
    }
    let all = vm.i18n.t("capture-wg-all");
    match vm.system.lan_addresses.first() {
        Some(ip) => format!("{all} · {ip}:{}", addr.port()),
        None => format!("{all} · :{}", addr.port()),
    }
}

fn client_config_row(
    ui: &mut Ui,
    vm: &AppViewModel,
    tokens: &DesignTokens,
) -> Option<CaptureAction> {
    let Some(qr) = vm.capture.client_qr() else {
        ui.label(RichText::new(vm.i18n.t("capture-wg-no-config")).color(tokens.text_muted));
        return None;
    };
    ui.add_space(tokens.spacing_sm);
    let mut action = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = tokens.spacing_lg;
        paint_qr(ui, qr);
        ui.vertical(|ui| {
            ui.add_space(tokens.spacing_md);
            title_block(
                ui,
                &vm.i18n.t("capture-wg-scan"),
                None,
                &vm.i18n.t("capture-wg-secret"),
                tokens,
            );
            ui.add_space(tokens.spacing_md);
            let label = format!("{} {}", icons::COPY, vm.i18n.t("capture-wg-copy"));
            if subtle_button(ui, &label, false, tokens).clicked() {
                action = Some(CaptureAction::CopyConfig);
            }
        });
    });
    action
}

/// Paints `qr` as a fixed-size square with a white quiet zone.
fn paint_qr(ui: &mut Ui, qr: &QrMatrix) {
    let (rect, _) = ui.allocate_exact_size(vec2(QR_SIDE, QR_SIDE), Sense::hover());
    if !ui.is_rect_visible(rect) || qr.width == 0 {
        return;
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, QR_LIGHT);
    let modules = qr.width + 2 * QR_QUIET_MODULES;
    let cell = rect.width() / modules as f32;
    let origin = rect.min + vec2(cell, cell) * QR_QUIET_MODULES as f32;
    for (index, dark) in qr.dark.iter().enumerate() {
        if *dark {
            let (row, col) = (index / qr.width, index % qr.width);
            let min = origin + vec2(col as f32 * cell, row as f32 * cell);
            // Slight overlap avoids hairline seams between adjacent modules.
            let module = egui::Rect::from_min_size(min, vec2(cell + 0.5, cell + 0.5));
            painter.rect_filled(module, 0.0, QR_DARK);
        }
    }
}

fn local_card(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) -> Option<CaptureAction> {
    card_header(
        ui,
        &vm.i18n.t("capture-local-title"),
        Some(&vm.i18n.t("capture-local-desc")),
        tokens,
    );
    ui.add_space(4.0);
    if !vm.capture.local_available {
        let state = (vm.i18n.t("capture-local-unavailable"), tokens.text_muted);
        two_col_row(
            ui,
            160.0,
            |ui| title_block(ui, &vm.i18n.t("capture-local-target"), None, "", tokens),
            |ui| badge(ui, &state, tokens),
        );
        return None;
    }
    let editable = !vm.capture_running(CaptureKind::Local) && vm.capture.busy().is_none();
    let mut action = None;
    let target_title = vm.i18n.t("capture-local-target");
    let elevation = vm.i18n.t("capture-local-elevation");
    let hint = vm.i18n.t("capture-local-hint");
    two_col_row(
        ui,
        330.0,
        |ui| title_block(ui, &target_title, None, &elevation, tokens),
        |ui| {
            ui.add_enabled_ui(editable, |ui| {
                action = process_picker(ui, vm, tokens);
                ui.add(
                    TextEdit::singleline(&mut vm.capture.local_target)
                        .margin(Margin::symmetric(8, 5))
                        .hint_text(hint)
                        .desired_width(170.0),
                );
            });
        },
    );
    row_divider(ui, tokens);
    action = status_row(ui, vm, CaptureKind::Local, tokens).or(action);
    notice(ui, vm, CaptureKind::Local, tokens);
    action
}

/// Drop-down listing processes; opening it the first time loads the list. Refreshing keeps it
/// open so the reloaded list replaces the old one in place.
fn process_picker(ui: &mut Ui, vm: &AppViewModel, tokens: &DesignTokens) -> Option<CaptureAction> {
    let mut action = None;
    let label = format!(
        "{} {}",
        icons::LIST_MAGNIFYING_GLASS,
        vm.i18n.t("capture-local-pick")
    );
    let listing = vm.capture.listing_processes();
    let header = |ui: &mut Ui| {
        let refresh = format!(
            "{} {}",
            icons::ARROWS_CLOCKWISE,
            vm.i18n.t("capture-local-refresh")
        );
        let refresh_clicked = ui
            .add_enabled_ui(!listing, |ui| subtle_button(ui, &refresh, false, tokens))
            .inner
            .clicked();
        if refresh_clicked || (!vm.capture.processes_listed() && !listing) {
            action = Some(CaptureAction::RefreshProcesses);
        }
        ui.separator();
        if vm.capture.processes.is_empty() && !listing {
            ui.label(RichText::new(vm.i18n.t("capture-local-none")).color(tokens.text_muted));
        }
    };
    let picked = drop_down(
        ui,
        "capture_local_process",
        label,
        130.0,
        300.0,
        header,
        |ui| {
            let mut picked = None;
            for process in &vm.capture.processes {
                let text = format!("{}  ·  {}", process.name, process.pid);
                if ui.selectable_label(false, text).clicked() {
                    picked = Some(CaptureAction::PickProcess(process.name.clone()));
                    ui.close();
                }
            }
            picked
        },
    );
    picked.flatten().or(action)
}

/// A combo-box-like drop-down: a fixed `header` above a scrolling list of `rows`.
///
/// `egui::ComboBox` is not used on purpose. Its popup is an `Area` whose content is laid out
/// inside the size the area had on the previous frame, and its built-in `ScrollArea` never
/// grows past that. A list that is empty (loading) or short when the popup first opens, or
/// when it is reopened, would stay that short and show a row or two of a longer list. Here
/// the list viewport is sized from `max_height` and the room beside `anchor` every frame, and
/// still shrinks to fit short lists.
fn drop_down<R>(
    ui: &mut Ui,
    id_salt: &str,
    selected_text: impl Into<WidgetText>,
    width: f32,
    max_height: f32,
    header: impl FnOnce(&mut Ui),
    rows: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let selected_text = selected_text.into();
    let info_text = selected_text.text().to_owned();
    let button = ui.add(
        egui::Button::new(selected_text)
            .right_text(icons::CARET_DOWN)
            .min_size(vec2(width, 0.0)),
    );
    button.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, ui.is_enabled(), &info_text));
    let anchor = button.rect;
    Popup::menu(&button)
        .id(ui.make_persistent_id(id_salt).with("popup"))
        .width(anchor.width())
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
            header(ui);
            let height = list_height(ui, anchor, max_height);
            ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, rows)
                .inner
        })
        .map(|shown| shown.inner)
}

/// Height of a drop-down's list viewport: `max_height`, limited so the whole popup fits on the
/// roomier side (below or above) of `anchor` within the visible window.
fn list_height(ui: &Ui, anchor: Rect, max_height: f32) -> f32 {
    let window = ui.ctx().content_rect();
    let room = (window.bottom() - anchor.bottom()).max(anchor.top() - window.top());
    let header = ui.cursor().top() - ui.min_rect().top();
    let chrome = ui.spacing().menu_margin.sum().y + 2.0 * ui.visuals().window_stroke.width;
    max_height.min(room - header - chrome).max(0.0)
}

fn notice(ui: &mut Ui, vm: &AppViewModel, kind: CaptureKind, tokens: &DesignTokens) {
    let notice = match kind {
        CaptureKind::WireGuard => &vm.capture.wg_notice,
        CaptureKind::Local => &vm.capture.local_notice,
    };
    // Success is already visible in the state badge; only failures get an inline banner.
    let Some(notice) = notice.as_ref().filter(|n| n.error) else {
        return;
    };
    ui.add_space(tokens.spacing_md);
    banner(ui, tokens.error_bg, tokens, |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(&notice.message)
                    .color(tokens.error_fg)
                    .size(12.5),
            )
            .wrap(),
        );
    });
}
