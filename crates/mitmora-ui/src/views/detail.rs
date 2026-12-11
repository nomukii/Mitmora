//! Flow detail inspector: summary card, action bar, underline tabs and the per-tab views
//! (overview, headers + syntax-highlighted body, cookies, query, timeline, TLS, WebSocket,
//! diff). Every block fills the panel width; long values wrap and wide bodies scroll
//! horizontally inside their own frame instead of stretching the panel.

use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Stroke, Ui};
use egui_phosphor::regular as icons;
use mitmora_model::{Flow, HttpFlow};
use mitmora_runtime::{ExportFormat, FlowService};

use crate::extensions::{DetailTabId, UiActionId};
use crate::model::{AppViewModel, format_duration, format_size};
use crate::theme::DesignTokens;
use crate::views::widgets::{
    banner, pill_badge, primary_button, split_row, subtle_button, underline_tab,
};

/// Panel width from which request and response are shown side by side.
pub(crate) const SIDE_BY_SIDE_WIDTH: f32 = 760.0;

/// Renders the detail inspector for the currently selected flow.
pub(crate) fn show_detail(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let Some(flow) = vm.selected_flow_data() else {
        show_empty(ui, vm, tokens);
        return;
    };

    show_header(ui, vm, flow.as_ref(), tokens);
    ui.add_space(8.0);
    if let Flow::Http(http) = flow.as_ref()
        && http.intercepted
    {
        show_intercept_banner(ui, vm, tokens);
        ui.add_space(8.0);
    }
    show_action_bar(ui, vm, flow.id(), tokens);
    ui.add_space(6.0);
    let side_by_side = ui.available_width() >= SIDE_BY_SIDE_WIDTH;
    if let Flow::Http(http) = flow.as_ref() {
        if side_by_side && vm.detail_tab == DetailTabId::Response {
            vm.detail_tab = DetailTabId::Request;
        }
        show_tabs(ui, vm, http, side_by_side, tokens);
        ui.add_space(10.0);
        if side_by_side && vm.detail_tab == DetailTabId::Request {
            show_exchange(ui, vm, http, tokens);
            return;
        }
    } else {
        ui.add_space(10.0);
    }

    ScrollArea::vertical()
        .id_salt("detail_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| match flow.as_ref() {
            Flow::Http(http) => crate::views::detail_tabs::show_http_detail(ui, vm, http, tokens),
            Flow::Tcp(tcp) | Flow::Udp(tcp) | Flow::Dns(tcp) => {
                let title = match flow.as_ref() {
                    Flow::Udp(_) => vm.i18n.t("udp-flow-title"),
                    Flow::Dns(_) => vm.i18n.t("dns-flow-title"),
                    _ => vm.i18n.t("tcp-flow-title"),
                };
                card(ui, &title, tokens, |ui| {
                    if let Some((host, port)) = &tcp.server_conn.address {
                        kv_row(
                            ui,
                            &vm.i18n.t("tls-address"),
                            &format!("{host}:{port}"),
                            tokens,
                        );
                    }
                    for msg in tcp.messages.iter() {
                        let dir = if msg.from_client { "→" } else { "←" };
                        let preview = if matches!(flow.as_ref(), Flow::Dns(_)) {
                            mitmora_runtime::decode_dns(&msg.content).map(|packet| {
                                let answers = packet.answers.iter().map(|answer| {
                                    format!("\n    {} {}", answer.record_type, answer.data)
                                });
                                packet.summary() + &answers.collect::<String>()
                            })
                        } else {
                            None
                        };
                        let preview = preview.as_deref().map_or_else(
                            || String::from_utf8_lossy(&msg.content[..msg.content.len().min(256)]),
                            std::borrow::Cow::Borrowed,
                        );
                        mono_wrapped(
                            ui,
                            &format!(
                                "{dir} [{}] {preview}",
                                format_size(msg.content.len() as u64)
                            ),
                            tokens.text_primary,
                        );
                    }
                });
            }
            _ => {}
        });
}

/// Request and response in two independently scrolling columns.
fn show_exchange(ui: &mut Ui, vm: &mut AppViewModel, http: &HttpFlow, tokens: &DesignTokens) {
    ui.columns(2, |columns| {
        for (is_response, column) in [false, true].into_iter().zip(columns.iter_mut()) {
            let key = if is_response {
                "detail-tab-response"
            } else {
                "detail-tab-request"
            };
            column.label(
                RichText::new(vm.i18n.t(key))
                    .strong()
                    .size(12.5)
                    .color(tokens.text_muted),
            );
            column.add_space(6.0);
            ScrollArea::vertical()
                .id_salt(("detail_exchange", is_response))
                .auto_shrink([false, false])
                .show(column, |ui| {
                    crate::views::detail_tabs::show_message(ui, vm, http, is_response, tokens)
                });
        }
    });
}

fn show_empty(ui: &mut Ui, vm: &AppViewModel, tokens: &DesignTokens) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.32).max(40.0));
        ui.label(
            RichText::new(icons::CURSOR_CLICK)
                .color(tokens.text_muted)
                .size(28.0),
        );
        ui.add_space(10.0);
        ui.label(
            RichText::new(vm.i18n.t("detail-empty-title"))
                .color(tokens.text_primary)
                .strong()
                .size(15.0),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(vm.i18n.t("detail-empty"))
                .color(tokens.text_muted)
                .size(12.5),
        );
    });
}

/// Interception action banner when the selected flow is paused (FR-ACT-001).
fn show_intercept_banner(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    banner(ui, tokens.warning_bg, tokens, |ui| {
        ui.label(
            RichText::new(format!(
                "{} {}",
                icons::HAND_PALM,
                vm.i18n.t("intercept-banner")
            ))
            .color(tokens.warning_fg)
            .strong(),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let resume = format!("{} {}", icons::PLAY, vm.i18n.t("intercept-resume"));
            if primary_button(ui, &resume, tokens).clicked() {
                vm.resume_selected(vm.editing_selected);
            }
            let kill = format!("{} {}", icons::X_CIRCLE, vm.i18n.t("intercept-kill"));
            if subtle_button(ui, &kill, false, tokens).clicked() {
                vm.kill_selected();
            }
        });
    });
}

/// One-line summary (method, status, URL, timing) with maximize and close buttons.
fn show_header(ui: &mut Ui, vm: &mut AppViewModel, flow: &Flow, tokens: &DesignTokens) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            show_window_buttons(ui, vm, tokens);
            if let Flow::Http(http) = flow {
                ui.label(
                    RichText::new(format!(
                        "{} · {}",
                        format_duration(total_millis(http)),
                        format_size(http.response.as_ref().map_or(0, |r| r.body.size()))
                    ))
                    .color(tokens.text_muted)
                    .monospace()
                    .size(11.5),
                );
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| match flow {
                Flow::Http(http) => show_http_summary(ui, http, tokens),
                other => {
                    let key = match other {
                        Flow::Udp(_) => "udp-flow-title",
                        Flow::Dns(_) => "dns-flow-title",
                        _ => "tcp-flow-title",
                    };
                    ui.label(RichText::new(vm.i18n.t(key)).strong());
                }
            });
        });
    });
}

fn show_http_summary(ui: &mut Ui, http: &HttpFlow, tokens: &DesignTokens) {
    let method = http.request.method_str();
    let (fg, bg) = tokens.method_pill_colors(&method);
    pill_badge(ui, &method, fg, bg);
    if let Some(resp) = &http.response {
        let color = tokens.status_color(Some(resp.status_code));
        let text = format!("{} {}", resp.status_code, resp.reason_str());
        pill_badge(ui, text.trim(), color, tokens.soft_tint(color));
    }
    let url = http.request.pretty_url();
    ui.add(
        egui::Label::new(
            RichText::new(url.as_str())
                .monospace()
                .size(12.0)
                .color(tokens.text_primary),
        )
        .truncate(),
    )
    .on_hover_text(url.as_str());
}

/// Maximize/restore and close buttons of the detail panel.
fn show_window_buttons(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let icon_button = |ui: &mut Ui, icon: &str, tip: String| {
        ui.add(
            egui::Button::new(RichText::new(icon).size(14.0).color(tokens.text_muted)).frame(false),
        )
        .on_hover_text(tip)
    };
    if icon_button(ui, icons::X, vm.i18n.t("detail-close")).clicked() {
        vm.detail_maximized = false;
        vm.select_flow(None);
    }
    let (icon, key) = if vm.detail_maximized {
        (icons::ARROWS_IN, "detail-restore")
    } else {
        (icons::ARROWS_OUT, "detail-maximize")
    };
    if icon_button(ui, icon, vm.i18n.t(key)).clicked() {
        vm.detail_maximized = !vm.detail_maximized;
    }
}

fn total_millis(http: &HttpFlow) -> Option<u64> {
    match (
        http.request.timestamp_start,
        http.response.as_ref().and_then(|r| r.timestamp_end),
    ) {
        (Some(start), Some(end)) if end >= start => Some(((end - start) * 1000.0) as u64),
        _ => None,
    }
}

fn show_action_bar(
    ui: &mut Ui,
    vm: &mut AppViewModel,
    flow_id: mitmora_model::FlowId,
    tokens: &DesignTokens,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        let replay = format!("{} {}", icons::ARROW_CLOCKWISE, vm.i18n.t("detail-replay"));
        if subtle_button(ui, &replay, false, tokens).clicked() {
            vm.dispatch_action(UiActionId::ReplayFlow);
        }
        let edit = format!(
            "{} {}",
            icons::PENCIL_SIMPLE,
            vm.i18n.t("detail-edit-replay")
        );
        if subtle_button(ui, &edit, vm.editing_selected, tokens).clicked() {
            vm.editing_selected = !vm.editing_selected;
        }
        let duplicate = format!("{} {}", icons::COPY_SIMPLE, vm.i18n.t("detail-duplicate"));
        if subtle_button(ui, &duplicate, false, tokens).clicked() {
            vm.dispatch_action(UiActionId::DuplicateFlow);
        }
        if vm.runtime().is_modified(flow_id) {
            let revert = format!(
                "{} {}",
                icons::ARROW_COUNTER_CLOCKWISE,
                vm.i18n.t("detail-revert")
            );
            if subtle_button(ui, &revert, false, tokens).clicked() {
                vm.dispatch_action(UiActionId::RevertFlow);
            }
        }
        let compare = format!("{} {}", icons::GIT_DIFF, vm.i18n.t("detail-compare"));
        if subtle_button(ui, &compare, vm.diff_left == Some(flow_id), tokens).clicked() {
            vm.dispatch_action(UiActionId::PinForDiff);
        }
        ui.menu_button(
            format!("{} {}", icons::EXPORT, vm.i18n.t("detail-copy-as")),
            |ui| {
                for &fmt in ExportFormat::ALL {
                    if ui.button(fmt.id()).clicked() {
                        vm.dispatch_action(UiActionId::CopyAs(fmt));
                        if let Some(text) = &vm.last_exported {
                            ui.ctx().copy_text(text.clone());
                        }
                        ui.close();
                    }
                }
            },
        );
    });
}

/// Underline tabs; WebSocket and Diff only appear when they have something to show.
/// With `side_by_side`, the Request tab shows request and response together and the
/// Response tab is folded into it.
fn show_tabs(
    ui: &mut Ui,
    vm: &mut AppViewModel,
    http: &HttpFlow,
    side_by_side: bool,
    tokens: &DesignTokens,
) {
    // Reserve the baseline shape first so the selected tab's indicator paints above it.
    let baseline = ui.painter().add(egui::Shape::Noop);
    let row = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(16.0, 0.0);
        for &tab in DetailTabId::ALL {
            let relevant = match tab {
                DetailTabId::WebSocket => http.websocket.is_some(),
                DetailTabId::Diff => vm.diff_left.is_some(),
                DetailTabId::Response => !side_by_side,
                _ => true,
            };
            if !relevant && vm.detail_tab != tab {
                continue;
            }
            let selected = vm.detail_tab == tab;
            let key = if side_by_side && tab == DetailTabId::Request {
                "detail-tab-exchange"
            } else {
                tab.label_key()
            };
            if underline_tab(ui, selected, &vm.i18n.t(key), tokens).clicked() {
                vm.detail_tab = tab;
                if tab == DetailTabId::Diff {
                    vm.refresh_diff();
                }
            }
        }
    });
    let y = row.response.rect.bottom() - 1.0;
    ui.painter().set(
        baseline,
        egui::Shape::hline(
            ui.max_rect().x_range(),
            y,
            Stroke::new(1.0_f32, tokens.border),
        ),
    );
}

// ----- small layout helpers -------------------------------------------------------------

pub(crate) fn surface_frame(tokens: &DesignTokens) -> Frame {
    Frame::new()
        .fill(tokens.bg_surface)
        .stroke(Stroke::new(1.0_f32, tokens.border))
        .corner_radius(CornerRadius::same(tokens.radius_md as u8))
        .inner_margin(Margin::symmetric(12, 10))
}

/// Titled full-width card inside the inspector.
pub(crate) fn card(
    ui: &mut Ui,
    title: &str,
    tokens: &DesignTokens,
    add_contents: impl FnOnce(&mut Ui),
) {
    surface_frame(tokens).show(ui, |ui| {
        let width = ui.available_width();
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            ui.label(RichText::new(title).strong().size(12.5));
            ui.add_space(8.0);
            add_contents(ui);
        });
    });
}

pub(crate) fn muted(ui: &mut Ui, text: &str, tokens: &DesignTokens) {
    ui.label(RichText::new(text).color(tokens.text_muted).size(12.5));
}

pub(crate) fn mono_wrapped(ui: &mut Ui, text: &str, color: egui::Color32) {
    let label = egui::Label::new(RichText::new(text).monospace().size(12.0).color(color));
    ui.add(label.wrap().selectable(true));
}

pub(crate) fn kv_row(ui: &mut Ui, key: &str, value: &str, tokens: &DesignTokens) {
    kv_row_colored(ui, key, value, tokens.text_muted, tokens);
}

/// Key/value row: fixed-width key column, wrapping value column; never overflows.
pub(crate) fn kv_row_colored(
    ui: &mut Ui,
    key: &str,
    value: &str,
    key_color: egui::Color32,
    tokens: &DesignTokens,
) {
    let key_width = (ui.available_width() * 0.36).clamp(72.0, 170.0);
    split_row(
        ui,
        key_width,
        10.0,
        18.0,
        Layout::top_down(Align::Min),
        |ui| {
            ui.add(
                egui::Label::new(RichText::new(key).monospace().size(12.0).color(key_color))
                    .wrap()
                    .selectable(true),
            );
        },
        |ui| mono_wrapped(ui, value, tokens.text_primary),
    );
    ui.add_space(3.0);
}
