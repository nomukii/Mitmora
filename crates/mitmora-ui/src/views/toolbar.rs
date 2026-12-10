//! Top toolbar for the Flows workspace.
//!
//! Row 1: capture pill, interception controls, clear; right-aligned system proxy pill and
//! proxy address.
//! Row 2: flexible filter expression field, search field and segmented quick filters.
//! Every control shares [`CONTROL_HEIGHT`] so baselines align at any window width.

use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, Stroke, TextEdit, Ui, vec2};
use egui_phosphor::regular as icons;
use mitmora_runtime::FlowService;

use crate::extensions::UiActionId;
use crate::model::{AppViewModel, HarScope, QuickFilter};
use crate::theme::DesignTokens;
use crate::views::system;
use crate::views::widgets::{CONTROL_HEIGHT, capture_pill_button, subtle_button};

/// Renders the two-row toolbar above the traffic split view.
pub(crate) fn show_toolbar(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let row = vec2(ui.available_width(), CONTROL_HEIGHT);
    ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        show_capture_controls(ui, vm, tokens);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            show_proxy_address(ui, vm, tokens);
            system::show_proxy_pill(ui, vm, tokens);
        });
    });
    ui.add_space(8.0);
    let row = vec2(ui.available_width(), CONTROL_HEIGHT);
    ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        show_quick_filters(ui, vm, tokens);
        show_search_field(ui, vm, tokens);
        show_filter_field(ui, vm, tokens);
    });
    if let Some(err) = &vm.filter_error {
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "{} {} ({}) · {err}",
                icons::WARNING_CIRCLE,
                vm.i18n.t("filter-error"),
                err.column
            ))
            .color(tokens.error_fg)
            .size(12.0),
        );
    }
}

fn show_capture_controls(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let capturing = !vm.capture_paused;
    let cap_label = vm.i18n.t(if capturing {
        "toolbar-capturing"
    } else {
        "toolbar-paused"
    });
    if capture_pill_button(ui, capturing, &cap_label, tokens)
        .on_hover_text(vm.i18n.t("toolbar-capture-tip"))
        .clicked()
    {
        vm.dispatch_action(UiActionId::TogglePauseCapture);
    }

    let intercept_on = vm.runtime().is_intercept_active();
    let label = format!("{} {}", icons::HAND_PALM, vm.i18n.t("toolbar-intercept"));
    let (fill, fg, stroke) = if intercept_on {
        (
            tokens.warning_bg,
            tokens.warning_fg,
            Stroke::new(1.0_f32, tokens.warning_fg.gamma_multiply(0.35)),
        )
    } else {
        (
            tokens.bg_surface,
            tokens.text_primary,
            Stroke::new(1.0_f32, tokens.border),
        )
    };
    let button = egui::Button::new(RichText::new(label).color(fg))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(tokens.radius_sm as u8))
        .min_size(vec2(0.0, CONTROL_HEIGHT));
    if ui.add(button).clicked() {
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
                .desired_width(180.0)
                .min_size(vec2(0.0, CONTROL_HEIGHT))
                .margin(Margin::symmetric(8, 5))
                .hint_text(vm.i18n.t("intercept-filter")),
        );
        if resp.lost_focus() || resp.changed() {
            vm.apply_intercept_filter();
        }
        if let Some(err) = &vm.intercept_error {
            ui.label(RichText::new(err).color(tokens.error_fg).size(12.0));
        }
    }

    let clear = format!("{} {}", icons::TRASH, vm.i18n.t("toolbar-clear"));
    if subtle_button(ui, &clear, false, tokens).clicked() {
        vm.dispatch_action(UiActionId::ClearFlows);
    }
    show_har_menu(ui, vm, tokens);
}

/// HAR export (selected / filtered / all) and import menu.
fn show_har_menu(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let busy = vm.files.busy();
    let icon = if busy {
        icons::HOURGLASS_MEDIUM
    } else {
        icons::FILE_ARROW_DOWN
    };
    let label =
        RichText::new(format!("{icon} {}", vm.i18n.t("har-menu"))).color(tokens.text_primary);
    let button = egui::Button::new(label)
        .fill(tokens.bg_surface)
        .stroke(Stroke::new(1.0_f32, tokens.border))
        .corner_radius(CornerRadius::same(tokens.radius_sm as u8))
        .min_size(vec2(0.0, CONTROL_HEIGHT));
    let enabled = vm.files.dialogs_available && !busy;
    egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
        for scope in HarScope::ALL {
            let count = vm.har_scope_count(scope);
            let text = vm
                .i18n
                .t_with(scope.label_key(), &[("count", count as i64)]);
            if ui
                .add_enabled(enabled && count > 0, egui::Button::new(text))
                .clicked()
            {
                vm.request_har_export(scope);
                ui.close();
            }
        }
        ui.separator();
        let import = format!("{} {}", icons::FILE_ARROW_UP, vm.i18n.t("har-import"));
        if ui.add_enabled(enabled, egui::Button::new(import)).clicked() {
            vm.request_har_import();
            ui.close();
        }
        ui.label(
            RichText::new(vm.i18n.t("har-drop-hint"))
                .size(11.5)
                .color(tokens.text_muted),
        );
    });
}

fn show_proxy_address(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let addr = vm.primary_proxy_addr();
    let resp = ui.add(
        egui::Button::new(
            RichText::new(format!("{}  {addr}", icons::GLOBE_SIMPLE))
                .color(tokens.text_muted)
                .monospace()
                .size(12.0),
        )
        .fill(tokens.bg_elevated)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(tokens.radius_sm as u8))
        .min_size(vec2(0.0, CONTROL_HEIGHT)),
    );
    if resp
        .on_hover_text(vm.i18n.t("toolbar-copy-proxy"))
        .clicked()
    {
        ui.ctx().copy_text(format!("http://{addr}"));
        vm.status_toast = Some(vm.i18n.t("mcp-copied"));
    }
}

/// Filter expression field; fills whatever width the search box and quick filters leave.
fn show_filter_field(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let mut buf = vm.filter_text.clone();
    let width = ui.available_width().max(140.0);
    let invalid = vm.filter_error.is_some();
    let mut edit = TextEdit::singleline(&mut buf)
        .desired_width(width)
        .min_size(vec2(0.0, CONTROL_HEIGHT))
        .margin(Margin::symmetric(8, 5))
        .font(egui::TextStyle::Monospace)
        .hint_text(format!(
            "{} {}",
            icons::FUNNEL_SIMPLE,
            vm.i18n.t("toolbar-filter-placeholder")
        ));
    if invalid {
        edit = edit.text_color(tokens.error_fg);
    }
    let resp = ui.add(edit);
    if vm.focus_search_requested {
        resp.request_focus();
        vm.focus_search_requested = false;
    }
    if resp.changed() {
        vm.set_filter_text(buf);
    }
}

fn show_search_field(ui: &mut Ui, vm: &mut AppViewModel, _tokens: &DesignTokens) {
    let mut buf = vm.search_text.clone();
    let width = (ui.available_width() * 0.38).clamp(140.0, 220.0);
    let resp = ui.add(
        TextEdit::singleline(&mut buf)
            .desired_width(width)
            .min_size(vec2(0.0, CONTROL_HEIGHT))
            .margin(Margin::symmetric(8, 5))
            .hint_text(format!(
                "{} {}",
                icons::MAGNIFYING_GLASS,
                vm.i18n.t("toolbar-search-placeholder")
            )),
    );
    if resp.changed() {
        vm.set_search_text(buf);
    }
}

/// Segmented capsule of quick filters. The parent row is right-to-left, so the capsule
/// inherits that direction and the filters are iterated in reverse to read left-to-right.
fn show_quick_filters(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    Frame::new()
        .fill(tokens.bg_elevated)
        .corner_radius(CornerRadius::same(tokens.radius_sm as u8 + 1))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for &quick in QuickFilter::ALL.iter().rev() {
                let selected = vm.quick_filter == quick;
                let text = RichText::new(vm.i18n.t(quick.label_key()))
                    .size(12.5)
                    .color(if selected {
                        tokens.text_primary
                    } else {
                        tokens.text_muted
                    });
                let btn = egui::Button::new(if selected { text.strong() } else { text })
                    .fill(if selected {
                        tokens.bg_surface
                    } else {
                        egui::Color32::TRANSPARENT
                    })
                    .stroke(if selected {
                        Stroke::new(1.0_f32, tokens.border)
                    } else {
                        Stroke::NONE
                    })
                    .corner_radius(CornerRadius::same(tokens.radius_sm as u8))
                    .min_size(vec2(0.0, CONTROL_HEIGHT - 4.0));
                if ui.add(btn).clicked() {
                    vm.set_quick_filter(quick);
                }
            }
        });
}
