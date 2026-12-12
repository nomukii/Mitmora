//! Per-tab bodies of the flow detail inspector: overview, request/response (headers +
//! syntax-highlighted body or edit form), cookies, query, timeline, TLS, WebSocket and diff.

use egui::text::LayoutJob;
use egui::{
    Align, CornerRadius, FontId, Frame, Layout, Margin, RichText, ScrollArea, Stroke, TextEdit,
    TextFormat, Ui,
};
use mitmora_model::HttpFlow;
use mitmora_runtime::ContentViewOutput;

use crate::extensions::DetailTabId;
use crate::model::{AppViewModel, PLUGIN_VIEW_PREFIX, format_duration, format_size};
use crate::theme::DesignTokens;
use crate::views::detail::{card, kv_row, kv_row_colored, mono_wrapped, muted, surface_frame};
use crate::views::widgets::split_row;

pub(crate) fn show_http_detail(
    ui: &mut Ui,
    vm: &mut AppViewModel,
    http: &HttpFlow,
    tokens: &DesignTokens,
) {
    match vm.detail_tab {
        DetailTabId::Overview => show_overview(ui, vm, http, tokens),
        DetailTabId::Request => show_message(ui, vm, http, false, tokens),
        DetailTabId::Response => show_message(ui, vm, http, true, tokens),
        DetailTabId::Cookies => show_cookies(ui, vm, http, tokens),
        DetailTabId::Query => show_query(ui, vm, http, tokens),
        DetailTabId::Timeline => show_timeline(ui, vm, http, tokens),
        DetailTabId::Tls => show_tls(ui, vm, http, tokens),
        DetailTabId::WebSocket => show_websocket(ui, vm, http, tokens),
        DetailTabId::Diff => show_diff(ui, vm, tokens),
        DetailTabId::Plugin(tab) => {
            crate::views::plugin_detail::show_plugin_tab(ui, vm, usize::from(tab), tokens);
        }
    }
}

fn show_overview(ui: &mut Ui, vm: &mut AppViewModel, http: &HttpFlow, tokens: &DesignTokens) {
    let title = vm.i18n.t("detail-tab-overview");
    card(ui, &title, tokens, |ui| {
        kv_row(ui, &vm.i18n.t("ov-url"), &http.request.pretty_url(), tokens);
        let protocol = format!(
            "{} {}",
            http.request.method_str(),
            String::from_utf8_lossy(&http.request.http_version)
        );
        kv_row(ui, &vm.i18n.t("ov-protocol"), &protocol, tokens);
        let status = if let Some(resp) = &http.response {
            format!("{} {}", resp.status_code, resp.reason_str())
        } else if let Some(err) = &http.error {
            err.msg.clone()
        } else {
            vm.i18n.t("detail-pending")
        };
        kv_row(ui, &vm.i18n.t("ov-status"), status.trim(), tokens);
        let resp_size = http.response.as_ref().map_or(0, |r| r.body.size());
        let size = format!(
            "{} {} · {} {}",
            vm.i18n.t("detail-req-short"),
            format_size(http.request.body.size()),
            vm.i18n.t("detail-resp-short"),
            format_size(resp_size)
        );
        kv_row(ui, &vm.i18n.t("ov-size"), &size, tokens);
    });
    ui.add_space(10.0);

    let notes = vm.i18n.t("detail-notes");
    let mark_label = vm.i18n.t("detail-mark");
    let comment_label = vm.i18n.t("detail-comment");
    let mut changed = false;
    card(ui, &notes, tokens, |ui| {
        ui.label(
            RichText::new(mark_label)
                .color(tokens.text_muted)
                .size(12.0),
        );
        changed |= ui
            .add(TextEdit::singleline(&mut vm.draft.mark).desired_width(f32::INFINITY))
            .lost_focus();
        ui.add_space(6.0);
        ui.label(
            RichText::new(comment_label)
                .color(tokens.text_muted)
                .size(12.0),
        );
        changed |= ui
            .add(
                TextEdit::multiline(&mut vm.draft.comment)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            )
            .lost_focus();
    });
    if changed {
        vm.save_mark_and_comment();
    }
}

pub(crate) fn show_message(
    ui: &mut Ui,
    vm: &mut AppViewModel,
    http: &HttpFlow,
    is_response: bool,
    tokens: &DesignTokens,
) {
    if vm.editing_selected || http.intercepted {
        show_message_editor(ui, vm, is_response, tokens);
        return;
    }
    let headers = if is_response {
        match &http.response {
            Some(resp) => &resp.headers,
            None => {
                muted(ui, &vm.i18n.t("detail-no-response"), tokens);
                return;
            }
        }
    } else {
        &http.request.headers
    };

    let title = format!("{} ({})", vm.i18n.t("detail-headers"), headers.len());
    card(ui, &title, tokens, |ui| {
        for (key, value) in headers.iter() {
            kv_row_colored(
                ui,
                &String::from_utf8_lossy(key),
                &String::from_utf8_lossy(value),
                tokens.tok_key,
                tokens,
            );
        }
    });
    ui.add_space(10.0);
    show_body_card(ui, vm, is_response, tokens);
}

/// Body card with ContentView selector (FR-VIEW-004) and a horizontally scrolling code area.
fn show_body_card(ui: &mut Ui, vm: &mut AppViewModel, is_response: bool, tokens: &DesignTokens) {
    let current_id = if is_response {
        vm.detail_cache.resp_view_id.clone()
    } else {
        vm.detail_cache.req_view_id.clone()
    };
    let mut chosen = current_id.clone();
    surface_frame(tokens).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(vm.i18n.t("detail-body")).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let auto = vm.i18n.t("detail-view-auto");
                let selected_text = if chosen == "auto" {
                    auto.clone()
                } else {
                    vm.plugin_contributions
                        .content_view(&chosen)
                        .map_or_else(|| chosen.clone(), |view| view.name.clone())
                };
                egui::ComboBox::from_id_salt(if is_response {
                    "resp_view_combo"
                } else {
                    "req_view_combo"
                })
                .selected_text(selected_text)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, "auto".into(), auto);
                    for info in &vm.content_views {
                        ui.selectable_value(&mut chosen, info.id.clone(), &info.name);
                    }
                    for view in &vm.plugin_contributions.content_views {
                        let name =
                            format!("{} {}", egui_phosphor::regular::PUZZLE_PIECE, view.name);
                        ui.selectable_value(&mut chosen, view.key.clone(), name);
                    }
                });
            });
        });
        let rendered = if is_response {
            vm.detail_cache.resp_rendered.as_ref()
        } else {
            vm.detail_cache.req_rendered.as_ref()
        };
        let loading = rendered.is_none()
            && vm.selected_flow.is_some_and(|flow| {
                vm.plugin_tasks.rendering_any(is_response, flow) || vm.detail_jobs.rendering(flow)
            });
        match rendered {
            _ if loading => {
                ui.add_space(4.0);
                muted(ui, &vm.i18n.t("plugin-tab-loading"), tokens);
            }
            Some((used_id, view))
                if view.lines.is_empty() && used_id.starts_with(PLUGIN_VIEW_PREFIX) =>
            {
                // A plugin view that failed reports why in its description.
                ui.add_space(4.0);
                muted(ui, &view.description, tokens);
            }
            Some((used_id, view)) if !view.lines.is_empty() => {
                let used = vm
                    .plugin_contributions
                    .content_view(used_id)
                    .map_or(used_id.as_str(), |view| view.name.as_str());
                ui.label(
                    RichText::new(format!("{} · {used}", view.description))
                        .size(11.5)
                        .color(tokens.text_muted),
                );
                ui.add_space(6.0);
                code_frame(ui, is_response, view, tokens);
            }
            _ => {
                ui.add_space(4.0);
                muted(ui, &vm.i18n.t("detail-body-empty"), tokens);
            }
        }
    });
    if chosen != current_id {
        vm.set_content_view(is_response, chosen);
    }
}

fn code_frame(ui: &mut Ui, is_response: bool, view: &ContentViewOutput, tokens: &DesignTokens) {
    let width = ui.available_width();
    Frame::new()
        .fill(tokens.bg_canvas)
        .stroke(Stroke::new(1.0_f32, tokens.border))
        .corner_radius(CornerRadius::same(tokens.radius_sm as u8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(width - 22.0);
            ScrollArea::horizontal()
                .id_salt(if is_response {
                    "resp_body_code"
                } else {
                    "req_body_code"
                })
                .auto_shrink([false, true])
                .show(ui, |ui| show_highlighted_view(ui, view, tokens));
        });
}

fn show_message_editor(
    ui: &mut Ui,
    vm: &mut AppViewModel,
    is_response: bool,
    tokens: &DesignTokens,
) {
    let title = vm.i18n.t("edit-title");
    let i18n = &vm.i18n;
    let draft = &mut vm.draft;
    card(ui, &title, tokens, |ui| {
        let field = |ui: &mut Ui, key: &str| {
            ui.label(
                RichText::new(i18n.t(key))
                    .color(tokens.text_muted)
                    .size(12.0),
            );
        };
        if is_response {
            field(ui, "edit-status");
            ui.add(TextEdit::singleline(&mut draft.status_code).desired_width(90.0));
            ui.add_space(6.0);
            field(ui, "edit-resp-headers");
            ui.add(code_editor(&mut draft.resp_headers, 5));
            ui.add_space(6.0);
            field(ui, "edit-resp-body");
            ui.add(code_editor(&mut draft.resp_body, 10));
        } else {
            field(ui, "edit-method");
            ui.add(TextEdit::singleline(&mut draft.method).desired_width(90.0));
            ui.add_space(6.0);
            field(ui, "edit-url");
            ui.add(TextEdit::singleline(&mut draft.url).desired_width(f32::INFINITY));
            ui.add_space(6.0);
            field(ui, "edit-req-headers");
            ui.add(code_editor(&mut draft.req_headers, 5));
            ui.add_space(6.0);
            field(ui, "edit-req-body");
            ui.add(code_editor(&mut draft.req_body, 10));
        }
    });
}

fn code_editor(text: &mut String, rows: usize) -> TextEdit<'_> {
    TextEdit::multiline(text)
        .code_editor()
        .desired_rows(rows)
        .desired_width(f32::INFINITY)
}

fn show_highlighted_view(ui: &mut Ui, view: &ContentViewOutput, tokens: &DesignTokens) {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(tokens.font_mono);
    for (idx, line) in view.lines.iter().take(2000).enumerate() {
        if idx > 0 {
            job.append(
                "\n",
                0.0,
                TextFormat::simple(font.clone(), tokens.text_primary),
            );
        }
        for span in &line.spans {
            job.append(
                &span.text,
                0.0,
                TextFormat::simple(font.clone(), tokens.token_color(span.kind)),
            );
        }
    }
    job.wrap.max_width = f32::INFINITY;
    ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
}

fn show_cookies(ui: &mut Ui, vm: &AppViewModel, http: &HttpFlow, tokens: &DesignTokens) {
    let req_cookies = http.request.cookies();
    kv_card(ui, vm, &vm.i18n.t("cookies-request"), &req_cookies, tokens);
    if let Some(resp) = &http.response {
        ui.add_space(10.0);
        let resp_cookies: Vec<_> = resp
            .set_cookies()
            .into_iter()
            .map(|cookie| (cookie.name, cookie.value))
            .collect();
        kv_card(
            ui,
            vm,
            &vm.i18n.t("cookies-response"),
            &resp_cookies,
            tokens,
        );
    }
}

fn show_query(ui: &mut Ui, vm: &AppViewModel, http: &HttpFlow, tokens: &DesignTokens) {
    let params = http.request.query();
    kv_card(ui, vm, &vm.i18n.t("detail-tab-query"), &params, tokens);
}

fn kv_card(
    ui: &mut Ui,
    vm: &AppViewModel,
    title: &str,
    items: &[(String, String)],
    tokens: &DesignTokens,
) {
    card(ui, title, tokens, |ui| {
        if items.is_empty() {
            muted(ui, &vm.i18n.t("detail-none"), tokens);
        }
        for (key, value) in items {
            kv_row_colored(ui, key, value, tokens.tok_key, tokens);
        }
    });
}

fn show_timeline(ui: &mut Ui, vm: &AppViewModel, http: &HttpFlow, tokens: &DesignTokens) {
    let ms = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(s), Some(e)) if e >= s => Some(((e - s) * 1000.0) as u64),
        _ => None,
    };
    let server = &http.server_conn;
    let tls_done = server.tls.as_ref().and_then(|t| t.timestamp_tls_setup);
    let response = http.response.as_ref();
    let rows = [
        (
            "timeline-connect",
            ms(server.timestamp_start, server.timestamp_tcp_setup),
        ),
        ("timeline-tls", ms(server.timestamp_tcp_setup, tls_done)),
        (
            "timeline-wait",
            ms(
                http.request.timestamp_end,
                response.and_then(|r| r.timestamp_start),
            ),
        ),
        (
            "timeline-total",
            ms(
                http.request.timestamp_start,
                response.and_then(|r| r.timestamp_end),
            ),
        ),
    ];
    let total = rows[3].1.unwrap_or(0).max(1) as f32;
    let title = vm.i18n.t("detail-tab-timeline");
    card(ui, &title, tokens, |ui| {
        for (key, value) in rows {
            split_row(
                ui,
                (ui.available_width() * 0.4).min(150.0),
                12.0,
                22.0,
                Layout::left_to_right(Align::Center),
                |ui| muted(ui, &vm.i18n.t(key), tokens),
                |ui| {
                    let fraction = value.map_or(0.0, |v| (v as f32 / total).clamp(0.0, 1.0));
                    let bar_w = (ui.available_width() - 70.0).max(20.0);
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(bar_w, 6.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(3), tokens.bg_elevated);
                    let mut filled = rect;
                    filled.set_width((rect.width() * fraction).max(2.0));
                    ui.painter()
                        .rect_filled(filled, CornerRadius::same(3), tokens.accent);
                    ui.label(
                        RichText::new(format_duration(value))
                            .monospace()
                            .size(12.0)
                            .color(tokens.text_primary),
                    );
                },
            );
        }
    });
}

fn show_tls(ui: &mut Ui, vm: &AppViewModel, http: &HttpFlow, tokens: &DesignTokens) {
    let t = |key: &str| vm.i18n.t(key);
    let opt = |v: Option<String>| v.unwrap_or_else(|| "—".to_owned());
    card(ui, &t("tls-client"), tokens, |ui| {
        kv_row(
            ui,
            &t("tls-peer"),
            &http.client_conn.peername.to_string(),
            tokens,
        );
        if let Some(tls) = &http.client_conn.tls {
            kv_row(ui, &t("tls-sni"), &opt(tls.sni.clone()), tokens);
            kv_row(ui, &t("tls-version"), &opt(tls.tls_version.clone()), tokens);
            kv_row(ui, &t("tls-cipher"), &opt(tls.cipher.clone()), tokens);
            let alpn = tls
                .alpn
                .as_deref()
                .map(|a| String::from_utf8_lossy(a).into_owned());
            kv_row(ui, &t("tls-alpn"), &opt(alpn), tokens);
            if !tls.cipher_list.is_empty() {
                let ciphers = format!(
                    "({}) {}",
                    tls.cipher_list.len(),
                    tls.cipher_list
                        .iter()
                        .take(6)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                kv_row(ui, &t("tls-client-ciphers"), &ciphers, tokens);
            }
        }
    });
    ui.add_space(10.0);
    card(ui, &t("tls-server"), tokens, |ui| {
        if let Some((host, port)) = &http.server_conn.address {
            kv_row(ui, &t("tls-address"), &format!("{host}:{port}"), tokens);
        }
        if let Some(peer) = http.server_conn.peername {
            kv_row(ui, &t("tls-resolved"), &peer.to_string(), tokens);
        }
        if let Some(tls) = &http.server_conn.tls {
            kv_row(ui, &t("tls-sni"), &opt(tls.sni.clone()), tokens);
            kv_row(ui, &t("tls-version"), &opt(tls.tls_version.clone()), tokens);
            kv_row(ui, &t("tls-cipher"), &opt(tls.cipher.clone()), tokens);
        } else {
            muted(ui, &t("tls-plaintext"), tokens);
        }
    });
}

fn show_websocket(ui: &mut Ui, vm: &AppViewModel, http: &HttpFlow, tokens: &DesignTokens) {
    let Some(ws) = &http.websocket else {
        muted(ui, &vm.i18n.t("ws-none"), tokens);
        return;
    };
    let title = format!(
        "{} {} · {} {}",
        vm.i18n.t("ws-messages"),
        ws.messages.len(),
        vm.i18n.t("ws-omitted"),
        ws.messages.omitted().messages
    );
    card(ui, &title, tokens, |ui| {
        let messages: Vec<_> = ws.messages.iter().collect();
        let (client, server) = (vm.i18n.t("ws-client"), vm.i18n.t("ws-server"));
        // Virtualized: only visible messages are laid out.
        crate::views::detail::virtual_lines(ui, "ws_messages", messages.len(), |idx| {
            let msg = messages[idx];
            let (dir, color) = if msg.from_client {
                (&client, tokens.accent)
            } else {
                (&server, tokens.status_2xx)
            };
            let preview = String::from_utf8_lossy(&msg.content[..msg.content.len().min(512)]);
            let text = format!(
                "#{idx} {dir} · {} · {}",
                format_size(msg.content.len() as u64),
                crate::views::detail::one_line(&preview)
            );
            (text, color)
        });
    });
}

fn show_diff(ui: &mut Ui, vm: &AppViewModel, tokens: &DesignTokens) {
    let Some(diff) = &vm.diff_result else {
        muted(ui, &vm.i18n.t("diff-hint"), tokens);
        return;
    };
    let title = vm.i18n.t("detail-tab-diff");
    card(ui, &title, tokens, |ui| {
        kv_row(
            ui,
            &vm.i18n.t("diff-left"),
            &diff.left_id.to_string(),
            tokens,
        );
        kv_row(
            ui,
            &vm.i18n.t("diff-right"),
            &diff.right_id.to_string(),
            tokens,
        );
        if let Some((left, right)) = &diff.url {
            mono_wrapped(ui, &format!("- {left}"), tokens.error_fg);
            mono_wrapped(ui, &format!("+ {right}"), tokens.status_2xx);
        }
        if let Some((left, right)) = diff.status_code {
            let none = vm.i18n.t("diff-none");
            let show = |code: Option<u16>| code.map_or_else(|| none.clone(), |c| c.to_string());
            let text = format!("{} → {}", show(left), show(right));
            kv_row(ui, &vm.i18n.t("ov-status"), &text, tokens);
        }
        if !diff.response_headers.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(vm.i18n.t("diff-resp-headers")).strong());
            for h in &diff.response_headers {
                let none = vm.i18n.t("diff-none");
                let show = |values: &Vec<String>| {
                    if values.is_empty() {
                        none.clone()
                    } else {
                        values.join(", ")
                    }
                };
                let text = format!("{}: {} → {}", h.name, show(&h.left), show(&h.right));
                mono_wrapped(ui, &text, tokens.text_primary);
            }
        }
        if !diff.response_body_diff.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(vm.i18n.t("diff-resp-body")).strong());
            let lines = &diff.response_body_diff;
            crate::views::detail::virtual_lines(ui, "diff_body", lines.len(), |index| {
                let line = &lines[index];
                let color = if line.starts_with('-') {
                    tokens.error_fg
                } else {
                    tokens.status_2xx
                };
                (line.clone(), color)
            });
        }
    });
}
