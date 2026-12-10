//! Top toolbar: interception controls, filter bar with syntax error hints, quick filter
//! pills, search box, MCP/Settings/Theme/Locale actions.

use egui::{RichText, TextEdit, Ui};
use egui_phosphor::regular as icons;
use mitmora_runtime::FlowService;

use crate::extensions::UiActionId;
use crate::model::{AppViewModel, QuickFilter};
use crate::theme::{DesignTokens, ThemePreference};

/// Renders the primary toolbar and secondary filter/quick-filter strip.
pub(crate) fn show_toolbar(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tokens.spacing_sm;

        // Interception toggle + Resume All.
        let intercept_on = vm.runtime().is_intercept_active();
        let intercept_label = format!("{} {}", icons::HAND_PALM, vm.i18n.t("toolbar-intercept"));
        let intercept_btn =
            egui::Button::new(RichText::new(intercept_label).color(if intercept_on {
                tokens.warning_fg
            } else {
                tokens.text_primary
            }))
            .fill(if intercept_on {
                tokens.warning_bg
            } else {
                tokens.bg_elevated
            });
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
            if ui.button(label).clicked() {
                vm.dispatch_action(UiActionId::ResumeAll);
            }
        }

        // Intercept filter input when active or non-empty.
        if intercept_on || !vm.intercept_filter_text.is_empty() {
            let resp = ui.add(
                TextEdit::singleline(&mut vm.intercept_filter_text)
                    .desired_width(150.0)
                    .hint_text(vm.i18n.t("intercept-filter")),
            );
            if resp.lost_focus() || resp.changed() {
                vm.apply_intercept_filter();
            }
            if let Some(err) = &vm.intercept_error {
                ui.colored_label(tokens.error_fg, err);
            }
        }

        ui.separator();

        // Pause / Resume recording.
        let pause_label = if vm.capture_paused {
            format!("{} {}", icons::PLAY, vm.i18n.t("toolbar-resume-capture"))
        } else {
            format!("{} {}", icons::PAUSE, vm.i18n.t("toolbar-pause"))
        };
        if ui.button(pause_label).clicked() {
            vm.dispatch_action(UiActionId::TogglePauseCapture);
        }

        // Clear flows.
        let clear_label = format!("{} {}", icons::TRASH, vm.i18n.t("toolbar-clear"));
        if ui.button(clear_label).clicked() {
            vm.dispatch_action(UiActionId::ClearFlows);
        }

        ui.separator();

        // MCP panel button.
        let mcp_label = format!(
            "{} {}",
            icons::PLUGS_CONNECTED,
            if vm.mcp_status.running {
                vm.i18n.t("status-mcp-on")
            } else {
                vm.i18n.t("toolbar-mcp")
            }
        );
        let mcp_btn = egui::Button::new(RichText::new(mcp_label).color(if vm.mcp_status.running {
            tokens.status_2xx
        } else {
            tokens.text_primary
        }));
        if ui.add(mcp_btn).clicked() {
            vm.dispatch_action(UiActionId::ToggleMcpPanel);
        }

        // Settings button.
        if ui
            .button(format!("{} {}", icons::GEAR, vm.i18n.t("toolbar-settings")))
            .clicked()
        {
            vm.dispatch_action(UiActionId::ToggleSettingsPanel);
        }

        // Theme cycle button.
        let theme_key = match vm.theme_pref {
            ThemePreference::System => "toolbar-theme-system",
            ThemePreference::Light => "toolbar-theme-light",
            ThemePreference::Dark => "toolbar-theme-dark",
        };
        let theme_icon = match vm.theme_pref {
            ThemePreference::Dark => icons::MOON,
            ThemePreference::Light => icons::SUN,
            ThemePreference::System => icons::DESKTOP,
        };
        if ui
            .button(format!("{theme_icon} {}", vm.i18n.t(theme_key)))
            .clicked()
        {
            vm.dispatch_action(UiActionId::CycleTheme);
        }

        // Language switch button.
        if ui
            .button(format!(
                "{} {}",
                icons::TRANSLATE,
                vm.i18n.locale().display_name()
            ))
            .clicked()
        {
            vm.dispatch_action(UiActionId::ToggleLocale);
        }
    });

    ui.add_space(4.0);

    // Filter expression + full-text search + quick filter pills.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tokens.spacing_sm;

        let mut filter_buf = vm.filter_text.clone();
        let filter_resp = ui.add(
            TextEdit::singleline(&mut filter_buf)
                .desired_width(280.0)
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
            ui.colored_label(tokens.error_fg, format!("col {}: {}", err.column, err));
        }

        let mut search_buf = vm.search_text.clone();
        let search_resp = ui.add(
            TextEdit::singleline(&mut search_buf)
                .desired_width(190.0)
                .hint_text(format!(
                    "{} {}",
                    icons::MAGNIFYING_GLASS,
                    vm.i18n.t("toolbar-search-placeholder")
                )),
        );
        if search_resp.changed() {
            vm.set_search_text(search_buf);
        }

        ui.separator();

        for &quick in QuickFilter::ALL {
            let selected = vm.quick_filter == quick;
            let text = vm.i18n.t(quick.label_key());
            if ui.selectable_label(selected, text).clicked() {
                vm.set_quick_filter(quick);
            }
        }
    });
}
