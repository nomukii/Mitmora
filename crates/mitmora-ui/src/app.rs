//! `eframe::App` shell, system CJK + Phosphor icon font setup, keyboard shortcuts and
//! event-driven repaint wiring (ADR-0009, FR-UI-004, FR-UI-006).

use std::path::PathBuf;
use std::sync::Arc;

use egui::{
    FontData, FontDefinitions, FontFamily, Frame, Key, KeyboardShortcut, Margin, Modifiers,
};
use mitmora_runtime::{EventService, Runtime, SystemService};

use crate::extensions::UiActionId;
use crate::icon::app_icon;
use crate::model::{ActivePage, AppViewModel, McpController};
use crate::theme::{DesignTokens, ThemePreference, apply_theme};
use crate::views;

/// Error returned when launching the native desktop window fails.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// `eframe` failed to initialize or run the native window.
    #[error("native UI error: {0}")]
    Eframe(String),
}

/// Top-level `egui` application wrapping [`AppViewModel`].
pub struct MitmoraApp {
    /// Publicly accessible view-model for testing and inspection.
    pub vm: AppViewModel,
    light_tokens: DesignTokens,
    dark_tokens: DesignTokens,
    /// Key of the theme last applied to the `egui` style (built-in light/dark or plugin key).
    last_applied: Option<String>,
}

impl MitmoraApp {
    /// Builds the application and prepares built-in theme palettes.
    pub fn new(runtime: Arc<Runtime>, mcp: Arc<dyn McpController>) -> Self {
        Self {
            vm: AppViewModel::new(runtime, mcp),
            light_tokens: DesignTokens::light(),
            dark_tokens: DesignTokens::dark(),
            last_applied: None,
        }
    }

    /// Configures Phosphor icon font and optional OS CJK font on `ctx`.
    ///
    /// Putting the system CJK UI font (e.g. Microsoft YaHei) first in `Proportional` gives
    /// unified Chinese + Latin metrics and crisp baseline alignment.
    pub fn install_fonts(ctx: &egui::Context, cjk_paths: &[PathBuf]) {
        let mut fonts = FontDefinitions::default();
        egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

        let mut loaded_cjk = false;
        for path in cjk_paths {
            if let Ok(bytes) = std::fs::read(path) {
                let name = "system_cjk".to_owned();
                fonts
                    .font_data
                    .insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
                fonts
                    .families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .insert(0, name.clone());
                fonts
                    .families
                    .entry(FontFamily::Monospace)
                    .or_default()
                    .push(name);
                tracing::info!(path = %path.display(), "loaded system CJK font");
                loaded_cjk = true;
                break;
            }
        }
        if !loaded_cjk {
            tracing::info!("no system CJK font found; falling back to built-in Latin fonts");
        }
        ctx.set_fonts(fonts);
    }

    /// Spawns a lightweight Tokio listener that wakes `egui` whenever a [`BusEvent`] arrives,
    /// keeping idle CPU usage near zero (NFR-PERF-005).
    pub fn spawn_repaint_bridge(runtime: &Arc<Runtime>, ctx: egui::Context) {
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let mut rx = runtime.subscribe();
        handle.spawn(async move {
            while let Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) =
                rx.recv().await
            {
                ctx.request_repaint();
            }
        });
    }

    /// Runs one full UI frame on `ctx` (also called directly by `egui_kittest` tests).
    pub fn render(&mut self, ctx: &egui::Context) {
        self.vm.poll_events();
        self.handle_shortcuts(ctx);

        let (theme_key, tokens) = self.resolve_tokens(ctx);
        if self.last_applied.as_deref() != Some(theme_key.as_str()) {
            apply_theme(&tokens, ctx);
            self.last_applied = Some(theme_key);
        }

        // Left activity bar navigation.
        egui::SidePanel::left("mitmora_activity_bar")
            .exact_width(56.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(tokens.bg_canvas)
                    .inner_margin(Margin::symmetric(0, 4)),
            )
            .show(ctx, |ui| {
                views::panels::show_activity_bar(ui, &mut self.vm, &tokens);
            });

        // Bottom status bar.
        egui::TopBottomPanel::bottom("mitmora_status_bar")
            .exact_height(26.0)
            .frame(
                Frame::new()
                    .fill(tokens.bg_canvas)
                    .inner_margin(Margin::symmetric(12, 0)),
            )
            .show(ctx, |ui| {
                views::panels::show_status_bar(ui, &mut self.vm, &tokens);
            });

        match self.vm.active_page {
            ActivePage::Flows => self.render_flows_page(ctx, &tokens),
            ActivePage::Settings => {
                egui::SidePanel::left("mitmora_settings_nav")
                    .exact_width(220.0)
                    .resizable(false)
                    .frame(
                        Frame::new()
                            .fill(tokens.bg_surface)
                            .inner_margin(Margin::symmetric(12, 16)),
                    )
                    .show(ctx, |ui| {
                        views::settings::show_settings_nav(ui, &mut self.vm, &tokens);
                    });
                egui::CentralPanel::default()
                    .frame(Frame::new().fill(tokens.bg_canvas))
                    .show(ctx, |ui| {
                        views::settings::show_settings_content(ui, &mut self.vm, &tokens);
                    });
            }
        }
    }

    /// The design tokens in effect: the selected plugin theme, else the built-in light or
    /// dark theme chosen by the preference (or the system setting).
    fn resolve_tokens(&self, ctx: &egui::Context) -> (String, DesignTokens) {
        if let Some(theme) = self.vm.active_plugin_theme() {
            return (format!("plugin:{}", theme.key), theme.tokens.clone());
        }
        let dark = match self.vm.theme_pref {
            ThemePreference::Light => false,
            ThemePreference::Dark => true,
            ThemePreference::System => ctx
                .system_theme()
                .map_or(ctx.style().visuals.dark_mode, |theme| {
                    theme == egui::Theme::Dark
                }),
        };
        if dark {
            ("builtin:dark".to_owned(), self.dark_tokens.clone())
        } else {
            ("builtin:light".to_owned(), self.light_tokens.clone())
        }
    }

    /// Flows workspace: toolbar on top, detail inspector on the right, table in the center.
    /// Panels touch edge to edge and are separated by single hairlines only.
    fn render_flows_page(&mut self, ctx: &egui::Context, tokens: &DesignTokens) {
        egui::TopBottomPanel::top("mitmora_toolbar")
            .frame(
                Frame::new()
                    .fill(tokens.bg_surface)
                    .inner_margin(Margin::symmetric(12, 10)),
            )
            .show(ctx, |ui| {
                views::toolbar::show_toolbar(ui, &mut self.vm, tokens);
                views::panels::show_tls_failure_banner(ui, &mut self.vm, tokens);
            });

        let window_width = ctx.content_rect().width();
        let max_detail = (window_width * 0.55).max(320.0);
        egui::SidePanel::right("mitmora_detail_panel")
            .resizable(true)
            .default_width((window_width * 0.36).clamp(340.0, 460.0))
            .min_width(320.0)
            .max_width(max_detail)
            .frame(
                Frame::new()
                    .fill(tokens.bg_canvas)
                    .inner_margin(Margin::symmetric(14, 12)),
            )
            .show(ctx, |ui| {
                views::detail::show_detail(ui, &mut self.vm, tokens);
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(tokens.bg_surface).inner_margin(Margin {
                left: 8,
                right: 8,
                top: 4,
                bottom: 0,
            }))
            .show(ctx, |ui| {
                views::flow_table::show_flow_table(ui, &mut self.vm, tokens);
            });
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let shortcuts = [
            (
                KeyboardShortcut::new(Modifiers::COMMAND, Key::K),
                UiActionId::ClearFlows,
            ),
            (
                KeyboardShortcut::new(Modifiers::COMMAND, Key::P),
                UiActionId::TogglePauseCapture,
            ),
            (
                KeyboardShortcut::new(Modifiers::COMMAND, Key::I),
                UiActionId::ToggleIntercept,
            ),
            (
                KeyboardShortcut::new(Modifiers::COMMAND, Key::F),
                UiActionId::FocusSearch,
            ),
            (
                KeyboardShortcut::new(Modifiers::COMMAND, Key::R),
                UiActionId::ReplayFlow,
            ),
        ];
        for (shortcut, action) in shortcuts {
            if ctx.input_mut(|i| i.consume_shortcut(&shortcut)) {
                self.vm.dispatch_action(action);
            }
        }
    }
}

impl eframe::App for MitmoraApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.render(ctx);
    }
}

/// Launches the native `eframe` desktop window (called by `apps/mitmora-desktop`).
pub fn run_desktop(runtime: Arc<Runtime>, mcp: Arc<dyn McpController>) -> Result<(), Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Mitmora")
            .with_icon(Arc::new(app_icon()))
            .with_inner_size([1320.0, 840.0])
            .with_min_inner_size([900.0, 580.0]),
        ..eframe::NativeOptions::default()
    };
    let cjk_fonts = runtime.cjk_font_paths();
    eframe::run_native(
        "Mitmora",
        options,
        Box::new(move |cc| {
            MitmoraApp::install_fonts(&cc.egui_ctx, &cjk_fonts);
            MitmoraApp::spawn_repaint_bridge(&runtime, cc.egui_ctx.clone());
            Ok(Box::new(MitmoraApp::new(runtime, mcp)))
        }),
    )
    .map_err(|err| Error::Eframe(err.to_string()))
}
