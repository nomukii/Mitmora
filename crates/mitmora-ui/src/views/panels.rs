//! Shell chrome: left activity bar, TLS handshake failure banner and bottom status bar.

use egui::{CornerRadius, Rect, RichText, Sense, Ui, WidgetInfo, WidgetType, pos2, vec2};
use egui_phosphor::regular as icons;

use crate::extensions::UiActionId;
use crate::icon::paint_brand_mark;
use crate::model::{ActivePage, AppViewModel};
use crate::theme::{DesignTokens, ThemePreference};
use crate::views::widgets::{banner, status_dot, subtle_button};

/// Size of one square activity bar button.
const NAV_BUTTON: f32 = 38.0;

/// Left icon activity bar for switching top-level pages, theme and language.
pub(crate) fn show_activity_bar(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let rail_left = ui.clip_rect().left();
    ui.vertical_centered(|ui| {
        ui.add_space(12.0);
        paint_brand_mark(ui, 28.0, tokens.accent);
        ui.add_space(18.0);

        let pages = [
            (ActivePage::Flows, icons::ARROWS_LEFT_RIGHT, "nav-flows"),
            (ActivePage::Capture, icons::BROADCAST, "nav-capture"),
            (ActivePage::Plugins, icons::PUZZLE_PIECE, "nav-plugins"),
        ];
        for (page, icon, key) in pages {
            page_button(ui, vm, tokens, rail_left, page, icon, key);
            ui.add_space(4.0);
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            ui.add_space(10.0);
            page_button(
                ui,
                vm,
                tokens,
                rail_left,
                ActivePage::Settings,
                icons::GEAR_SIX,
                "nav-settings",
            );
            ui.add_space(4.0);
            page_button(
                ui,
                vm,
                tokens,
                rail_left,
                ActivePage::About,
                icons::INFO,
                "nav-about",
            );
            ui.add_space(3.0);
            let (divider, _) = ui.allocate_exact_size(vec2(26.0, 1.0), Sense::hover());
            ui.painter().hline(
                divider.x_range(),
                divider.center().y,
                egui::Stroke::new(1.0_f32, tokens.border),
            );
            ui.add_space(3.0);
            let (theme_icon, tip) = match (vm.active_plugin_theme(), vm.theme_pref) {
                (Some(theme), _) => (
                    icons::PALETTE,
                    format!("{} ({})", vm.i18n.t("appearance-theme"), theme.name),
                ),
                (None, ThemePreference::Dark) => (icons::MOON, vm.i18n.t("toolbar-theme-dark")),
                (None, ThemePreference::Light) => (icons::SUN, vm.i18n.t("toolbar-theme-light")),
                (None, ThemePreference::System) => {
                    (icons::CIRCLE_HALF, vm.i18n.t("toolbar-theme-system"))
                }
            };
            if NavButton::plain(theme_icon, &tip, rail_left)
                .show(ui, tokens)
                .clicked()
            {
                vm.dispatch_action(UiActionId::CycleTheme);
            }
            ui.add_space(4.0);
            let lang_tip = format!(
                "{} ({})",
                vm.i18n.t("toolbar-lang"),
                vm.i18n.language_name()
            );
            if NavButton::plain(icons::TRANSLATE, &lang_tip, rail_left)
                .show(ui, tokens)
                .clicked()
            {
                vm.dispatch_action(UiActionId::ToggleLocale);
            }
        });
    });
}

fn page_button(
    ui: &mut Ui,
    vm: &mut AppViewModel,
    tokens: &DesignTokens,
    rail_left: f32,
    page: ActivePage,
    icon: &str,
    key: &str,
) {
    let label = vm.i18n.t(key);
    let nav = NavButton {
        icon,
        label: &label,
        active: vm.active_page == page,
        rail_left,
    };
    if nav.show(ui, tokens).clicked() {
        vm.set_active_page(page);
    }
}

/// One square icon button in the activity bar.
struct NavButton<'a> {
    icon: &'a str,
    label: &'a str,
    active: bool,
    /// Left edge of the rail; the selection indicator sits flush against it.
    rail_left: f32,
}

impl<'a> NavButton<'a> {
    fn plain(icon: &'a str, label: &'a str, rail_left: f32) -> Self {
        Self {
            icon,
            label,
            active: false,
            rail_left,
        }
    }

    fn show(self, ui: &mut Ui, tokens: &DesignTokens) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(vec2(NAV_BUTTON, NAV_BUTTON), Sense::click());
        resp.widget_info(|| {
            WidgetInfo::selected(WidgetType::Button, true, self.active, self.label)
        });
        let painter = ui.painter();
        let fill = if self.active {
            tokens.bg_selected
        } else if resp.hovered() {
            tokens.bg_hover
        } else {
            egui::Color32::TRANSPARENT
        };
        painter.rect_filled(rect, CornerRadius::same(tokens.radius_md as u8), fill);
        let fg = if self.active || resp.hovered() {
            if self.active {
                tokens.accent
            } else {
                tokens.text_primary
            }
        } else {
            tokens.text_muted
        };
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            self.icon,
            egui::FontId::proportional(19.0),
            fg,
        );
        if self.active {
            let indicator = Rect::from_min_max(
                pos2(self.rail_left, rect.top() + 10.0),
                pos2(self.rail_left + 3.0, rect.bottom() - 10.0),
            );
            let radius = CornerRadius {
                nw: 0,
                sw: 0,
                ne: 2,
                se: 2,
            };
            painter.rect_filled(indicator, radius, tokens.accent);
        }
        resp.on_hover_text(self.label)
    }
}

/// Shows unignored client TLS handshake failures with a one-click ignore button (FR-TLS-006).
pub(crate) fn show_tls_failure_banner(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let active: Vec<_> = vm
        .tls_failures
        .iter()
        .filter(|item| !item.ignored)
        .take(3)
        .cloned()
        .collect();
    if active.is_empty() {
        return;
    }

    ui.add_space(8.0);
    banner(ui, tokens.error_bg, tokens, |ui| {
        for record in &active {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(icons::WARNING_CIRCLE).color(tokens.error_fg));
                ui.label(
                    RichText::new(format!(
                        "{}: {}:{}",
                        vm.i18n.t("tls-fail-banner"),
                        record.host,
                        record.port,
                    ))
                    .color(tokens.error_fg)
                    .strong(),
                );
                ui.label(
                    RichText::new(&record.error)
                        .color(tokens.error_fg)
                        .size(12.0),
                );
                if subtle_button(ui, &vm.i18n.t("tls-fail-ignore"), true, tokens).clicked() {
                    vm.ignore_tls_failure(&record.host, record.port);
                }
                if subtle_button(ui, &vm.i18n.t("tls-fail-dismiss"), false, tokens).clicked() {
                    vm.dismiss_tls_failure(&record.host, record.port);
                }
            });
        }
    });
}

/// Renders the bottom status bar.
pub(crate) fn show_status_bar(ui: &mut Ui, vm: &mut AppViewModel, tokens: &DesignTokens) {
    let small = |text: String| RichText::new(text).color(tokens.text_muted).size(11.5);
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        status_dot(ui, tokens.status_2xx);
        ui.label(small(format!(
            "{} {}",
            vm.i18n.t("status-proxy"),
            vm.primary_proxy_addr()
        )));
        status_separator(ui, tokens);
        ui.label(small(format!(
            "{} {} / {}",
            vm.i18n.t("status-flows"),
            vm.visible.len(),
            vm.rows.len()
        )));

        let held = vm.intercepted_count();
        if held > 0 {
            status_separator(ui, tokens);
            ui.label(
                RichText::new(format!("{} {held}", vm.i18n.t("status-intercepted")))
                    .color(tokens.warning_fg)
                    .strong()
                    .size(11.5),
            );
        }
        if let Some(toast) = &vm.status_toast {
            status_separator(ui, tokens);
            ui.label(RichText::new(toast).color(tokens.accent).size(11.5));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if mcp_status_link(ui, vm, tokens).clicked() {
                vm.open_mcp_settings();
            }
        });
    });
}

/// Clickable MCP status indicator (dot + text) that opens Settings → MCP server.
fn mcp_status_link(ui: &mut Ui, vm: &AppViewModel, tokens: &DesignTokens) -> egui::Response {
    let running = vm.mcp_status.running;
    let color = if running {
        tokens.status_2xx
    } else {
        tokens.text_muted
    };
    let text = if running {
        format!(
            "{} · {}",
            vm.i18n.t("status-mcp-on"),
            vm.mcp_status.endpoint_url
        )
    } else {
        vm.i18n.t("status-mcp-off")
    };
    let inner = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        // The parent layout is right-to-left, so the label is added first to keep the dot
        // on its left.
        ui.label(RichText::new(&text).color(color).size(11.5));
        status_dot(ui, color);
    });
    let resp = ui
        .interact(
            inner.response.rect,
            ui.id().with("mcp_status_link"),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(vm.i18n.t("status-mcp-open"));
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &text));
    resp
}

fn status_separator(ui: &mut Ui, tokens: &DesignTokens) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, 12.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        egui::Stroke::new(1.0_f32, tokens.border),
    );
    ui.add_space(4.0);
}
