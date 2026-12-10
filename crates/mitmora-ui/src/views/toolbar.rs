//! Top toolbar for the Flows workspace: live capture toggle, interception controls, filter
//! bar with positioned syntax feedback, search box and segmented quick filters.

use egui::{CornerRadius, Frame, Margin, RichText, Stroke, TextEdit, Ui};
use egui_phosphor::regular as icons;
use mitmora_runtime::FlowService;

use crate::extensions::UiActionId;
use crate::model::{AppViewModel, QuickFilter};
use crate::theme::DesignTokens;
use crate::views::widgets::{status_dot, subtle_button};

/// Renders the clean two-row toolbar above the traffic split view.
pub(crate) fn show_toolbar(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    // Row 1: capture pill, interception toggle, clear and live proxy address badge.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;

        // Capture status / pause toggle pill.
        let capturing = !vm.capture_paused;
        let dot_color = if capturing {
            tokens.status_2xx
        } else {
            tokens.text_muted
        };
        let cap_label = if capturing {
            vm.i18n.t("toolbar-capturing")
        } else {
            vm.i18n.t("toolbar-paused")
        };
        Frame::new()
            .fill(if capturing {
                tokens.soft_tint(tokens.status_2xx)
            } else {
                tokens.bg_elevated
            })
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    status_dot(ui, dot_color);
                    let resp = ui.add(
                        egui::Button::new(
                            RichText::new(cap_label)
                                .color(if capturing {
                                    tokens.status_2xx
                                } else {
                                    tokens.text_muted
                                })
                                .strong(),
                        )
                        .frame(false),
                    );
                    if resp.clicked() {
                        vm.dispatch_action(UiActionId::TogglePauseCapture);
                    }
                });
            });

        // Interception breakpoint toggle.
        let intercept_on = vm.runtime().is_intercept_active();
        let intercept_label = format!("{} {}", icons::HAND_PALM, vm.i18n.t("toolbar-intercept"));
        let intercept_btn = egui::Button::new(
            RichText::new(intercept_label)
                .color(if intercept_on {
                    tokens.warning_fg
                } else {
                    tokens.text_primary
                })
                .strong(),
        )
        .fill(if intercept_on {
            tokens.warning_bg
        } else {
            tokens.bg_elevated
        })
        .stroke(if intercept_on {
            Stroke::new(1.0_f32, tokens.warning_fg.gamma_multiply(0.4))
        } else {
            Stroke::NONE
        })
        .corner_radius(CornerRadius::same(tokens.radius_sm as u8))
        .min_size(egui::vec2(0.0, 28.0));
        if ui.add(intercept_btn).clicked() {
            vm.dispatch_action(UiActionId::ToggleIntercept);
        }

        let held = vm.intercepted_count();
        if held > 0 {
            let label = format!(
                "{} {} ({held})",
                icons::FAST_FORWARD,
                vm.i18n.t("toolbar-resume-all")
            );
            if subtle_button(ui, &label, true, tokens).clicked() {
                vm.dispatch_action(UiActionId::ResumeAll);
            }
        }

        if intercept_on || !vm.intercept_filter_text.is_empty() {
            let resp = ui.add(
                TextEdit::singleline(&mut vm.intercept_filter_text)
                    .desired_width(165.0)
                    .hint_text(vm.i18n.t("intercept-filter")),
            );
            if resp.lost_focus() || resp.changed() {
                vm.apply_intercept_filter();
            }
            if let Some(err) = &vm.intercept_error {
                ui.colored_label(tokens.error_fg, err);
            }
        }

        if subtle_button(
            ui,
            &format!("{} {}", icons::TRASH, vm.i18n.t("toolbar-clear")),
            false,
            tokens,
        )
        .clicked()
        {
            vm.dispatch_action(UiActionId::ClearFlows);
        }

        // Right-aligned live proxy listen address pill (click to copy).
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let addr = vm.primary_proxy_addr();
            let resp = ui.add(
                egui::Button::new(
                    RichText::new(format!("{} {addr}", icons::GLOBE))
                        .color(tokens.text_muted)
                        .monospace()
                        .size(12.0),
                )
                .fill(tokens.bg_elevated)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(6))
                .min_size(egui::vec2(0.0, 26.0)),
            );
            if resp.clicked() {
                ui.ctx().copy_text(format!("http://{addr}"));
                vm.status_toast = Some(vm.i18n.t("mcp-copied"));
            }
        });
    });

    ui.add_space(6.0);

    // Row 2: filter expression, full-text search, and segmented quick filters.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;

        let mut filter_buf = vm.filter_text.clone();
        let filter_resp = ui.add(
            TextEdit::singleline(&mut filter_buf)
                .desired_width(270.0)
                .margin(Margin::symmetric(8, 5))
                .hint_text(format!(
                    "{} {}",
                    icons::FUNNEL,
                    vm.i18n.t("toolbar-filter-placeholder")
                )),
        );
        if vm.focus_search_requested {
            filter_resp.request_focus();
            vm.focus_search_requested = false;
        }
        if filter_resp.changed() {
            vm.set_filter_text(filter_buf);
        }
        if let Some(err) = &vm.filter_error {
            ui.label(
                RichText::new(format!("col {}: {}", err.column, err))
                    .color(tokens.error_fg)
                    .small(),
            );
        }

        let mut search_buf = vm.search_text.clone();
        let search_resp = ui.add(
            TextEdit::singleline(&mut search_buf)
                .desired_width(190.0)
                .margin(Margin::symmetric(8, 5))
                .hint_text(format!(
                    "{} {}",
                    icons::MAGNIFYING_GLASS,
                    vm.i18n.t("toolbar-search-placeholder")
                )),
        );
        if search_resp.changed() {
            vm.set_search_text(search_buf);
        }

        // Segmented quick-filter capsule container.
        Frame::new()
            .fill(tokens.bg_elevated)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for &quick in QuickFilter::ALL {
                        let selected = vm.quick_filter == quick;
                        let text = vm.i18n.t(quick.label_key());
                        let btn = egui::Button::new(
                            RichText::new(text)
                                .color(if selected {
                                    tokens.accent
                                } else {
                                    tokens.text_muted
                                })
                                .size(12.5),
                        )
                        .fill(if selected {
                            tokens.bg_surface
                        } else {
                            egui::Color32::TRANSPARENT
                        })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(egui::vec2(0.0, 22.0));
                        if ui.add(btn).clicked() {
                            vm.set_quick_filter(quick);
                        }
                    }
                });
            });
    });
}
