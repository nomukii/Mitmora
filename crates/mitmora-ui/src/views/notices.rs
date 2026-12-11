//! Notices that must be seen: toasts floating over the window for the results of actions, and
//! the compact banner of client TLS handshake failures (FR-TLS-006).

use std::time::Instant;

use egui::{Align2, Frame, Margin, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icons;
use mitmora_runtime::TlsFailureRecord;

use crate::model::{AppViewModel, ToastLevel};
use crate::theme::DesignTokens;
use crate::views::widgets::{banner, subtle_button};

/// Width of a toast.
const TOAST_WIDTH: f32 = 360.0;
/// Gap between the toasts and the window's top-right corner (below the page toolbar).
const TOAST_OFFSET: egui::Vec2 = egui::vec2(-16.0, 64.0);
/// Height of the expanded TLS failure list before it scrolls.
const TLS_LIST_HEIGHT: f32 = 140.0;

/// Draws the toasts in the top-right corner, newest at the bottom, and schedules the repaint
/// that removes the next one to expire.
pub(crate) fn show_toasts(ctx: &egui::Context, vm: &mut AppViewModel, tokens: &DesignTokens) {
    if let Some(next) = vm.toasts.expire(Instant::now()) {
        ctx.request_repaint_after(next);
    }
    if vm.toasts.items().is_empty() {
        return;
    }
    let close_label = vm.i18n.t("toast-close");
    let mut closed = None;
    egui::Area::new(egui::Id::new("mitmora_toasts"))
        .anchor(Align2::RIGHT_TOP, TOAST_OFFSET)
        .order(egui::Order::Foreground)
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_width(TOAST_WIDTH);
            for toast in vm.toasts.items() {
                let (icon, fg, fill) = match toast.level {
                    ToastLevel::Info => (icons::CHECK_CIRCLE, tokens.status_2xx, tokens.bg_surface),
                    ToastLevel::Error => (icons::WARNING_CIRCLE, tokens.error_fg, tokens.error_bg),
                };
                Frame::new()
                    .fill(fill)
                    .stroke(egui::Stroke::new(1.0_f32, tokens.border))
                    .corner_radius(tokens.radius_md as u8)
                    .inner_margin(Margin::symmetric(12, 10))
                    .shadow(ui.visuals().popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(TOAST_WIDTH - 24.0);
                        ui.horizontal_top(|ui| {
                            ui.label(RichText::new(icon).color(fg).size(15.0));
                            let close =
                                egui::Button::new(RichText::new(icons::X).size(12.0)).frame(false);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                                if ui.add(close).on_hover_text(&close_label).clicked() {
                                    closed = Some(toast.id);
                                }
                                let text = RichText::new(&toast.message)
                                    .color(tokens.text_primary)
                                    .size(12.5);
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Min),
                                    |ui| {
                                        ui.add(egui::Label::new(text).wrap().selectable(true));
                                    },
                                );
                            });
                        });
                    });
                ui.add_space(6.0);
            }
        });
    if let Some(id) = closed {
        vm.toasts.close(id);
    }
}

/// What the TLS failure banner asked for this frame.
enum TlsAction {
    Toggle,
    DismissAll,
    Ignore(String, u16),
    Dismiss(String, u16),
}

/// One line summing up client TLS handshake failures, expandable to the list with per-host
/// "ignore host" and "dismiss" buttons, and a "dismiss all" button.
pub(crate) fn show_tls_failure_banner(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let active: Vec<TlsFailureRecord> = vm.active_tls_failures().into_iter().cloned().collect();
    let Some(latest) = active.first() else {
        return;
    };
    let expanded = vm.tls_banner_expanded;
    let t = |key: &str| vm.i18n.t(key);
    ui.add_space(8.0);
    let mut action = None;
    banner(ui, tokens.error_bg, tokens, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new(icons::WARNING_CIRCLE).color(tokens.error_fg));
            let summary = vm
                .i18n
                .t_with("tls-fail-summary", &[("count", active.len() as i64)]);
            ui.label(RichText::new(summary).color(tokens.error_fg).strong());
            if !expanded {
                let host = format!("{}:{}", latest.host, latest.port);
                let text = vm.i18n.t_text("tls-fail-latest", &[("host", &host)]);
                ui.label(RichText::new(text).color(tokens.error_fg).size(12.0));
            }
            let toggle = if expanded {
                t("tls-fail-collapse")
            } else {
                t("tls-fail-expand")
            };
            if subtle_button(ui, &toggle, false, tokens).clicked() {
                action = Some(TlsAction::Toggle);
            }
            if subtle_button(ui, &t("tls-fail-dismiss-all"), false, tokens).clicked() {
                action = Some(TlsAction::DismissAll);
            }
        });
        if expanded {
            ui.add_space(6.0);
            ScrollArea::vertical()
                .max_height(TLS_LIST_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for record in &active {
                        if let Some(next) = failure_row(ui, vm, record, tokens) {
                            action = Some(next);
                        }
                    }
                });
        }
    });
    match action {
        Some(TlsAction::Toggle) => vm.tls_banner_expanded = !expanded,
        Some(TlsAction::DismissAll) => vm.dismiss_all_tls_failures(),
        Some(TlsAction::Ignore(host, port)) => vm.ignore_tls_failure(&host, port),
        Some(TlsAction::Dismiss(host, port)) => vm.dismiss_tls_failure(&host, port),
        None => {}
    }
}

fn failure_row(
    ui: &mut Ui,
    vm: &AppViewModel,
    record: &TlsFailureRecord,
    tokens: &DesignTokens,
) -> Option<TlsAction> {
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let host = format!("{}:{}", record.host, record.port);
        ui.add(
            egui::Label::new(RichText::new(host).color(tokens.error_fg).strong()).selectable(true),
        );
        ui.add(
            egui::Label::new(
                RichText::new(&record.error)
                    .color(tokens.error_fg)
                    .size(12.0),
            )
            .selectable(true),
        );
        let (host, port) = (record.host.clone(), record.port);
        if subtle_button(ui, &vm.i18n.t("tls-fail-ignore"), true, tokens).clicked() {
            action = Some(TlsAction::Ignore(host.clone(), port));
        }
        if subtle_button(ui, &vm.i18n.t("tls-fail-dismiss"), false, tokens).clicked() {
            action = Some(TlsAction::Dismiss(host, port));
        }
    });
    action
}
