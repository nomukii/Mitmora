//! Layout geometry of the flow inspector's body view picker.

use egui_kittest::Harness;
use mitmora_ui::DetailTabId;

use super::*;

/// The flow inspector on the Response tab, rendered in a harness the test can drive.
fn response_harness(size: (f32, f32)) -> Harness<'static, MitmoraApp> {
    let runtime = build_runtime();
    let flow = sample_flow();
    let id = flow.id();
    runtime.store().upsert(flow);
    let mut app = MitmoraApp::new(runtime, Arc::new(NoopMcpController));
    app.vm.select_flow(Some(id));
    app.vm.detail_tab = DetailTabId::Response;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(size.0, size.1))
        .build_state(|ctx, app: &mut MitmoraApp| app.render(ctx), app);
    harness.run_steps(4);
    harness
}

/// Screen rect of the response body view picker button (the right-hand column).
fn view_picker_rect(harness: &Harness<'static, MitmoraApp>) -> egui::Rect {
    let auto = harness.state().vm.i18n.t("detail-view-auto");
    collect_items(harness)
        .into_iter()
        .filter(|item| item.text == auto)
        .max_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
        .expect("body view picker")
        .rect
}

/// Scrolls the inspector's tab content in small steps, as a user does in a short window, until
/// the body view picker is fully above the status bar. The pointer sits inside the scrolling
/// content, just above the status bar.
fn scroll_picker_into_view(harness: &mut Harness<'static, MitmoraApp>, size: (f32, f32)) {
    let limit = size.1 - 40.0;
    for _ in 0..40 {
        if view_picker_rect(harness).bottom() <= limit {
            return;
        }
        harness.event(egui::Event::PointerMoved(egui::pos2(
            size.0 - 120.0,
            size.1 - 60.0,
        )));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -20.0),
            modifiers: egui::Modifiers::default(),
        });
        harness.run_steps(5);
    }
    panic!("{size:?}: body view picker cannot be scrolled into view");
}

/// Opens the body view drop-down with a click on its button, like a user.
fn open_view_picker(harness: &mut Harness<'static, MitmoraApp>) {
    let pos = view_picker_rect(harness).center();
    click(harness, pos);
}

fn click(harness: &mut Harness<'static, MitmoraApp>, pos: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    harness.run_steps(3);
}

/// Rows of the open picker fully inside the visible window, by view name.
fn visible_view_rows(harness: &Harness<'static, MitmoraApp>, size: (f32, f32)) -> Vec<Item> {
    let names: Vec<String> = harness
        .state()
        .vm
        .content_views
        .iter()
        .map(|info| info.name.clone())
        .collect();
    let popup = harness.ctx.memory(|mem| {
        mem.layer_ids()
            .filter(|layer| layer.order == egui::Order::Foreground)
            .filter_map(|layer| mem.area_rect(layer.id))
            .max_by(|a, b| a.height().total_cmp(&b.height()))
            .expect("open view popup")
    });
    collect_items(harness)
        .into_iter()
        .filter(|item| names.contains(&item.text))
        .filter(|item| {
            popup.x_range().contains(item.rect.center().x)
                && item.rect.top() >= popup.top() - 0.5
                && item.rect.bottom() <= popup.bottom().min(size.1) + 0.5
        })
        .collect()
}

#[test]
fn body_view_picker_shows_many_views_and_reaches_the_last_one() {
    for size in [(1280.0, 800.0), (960.0, 480.0)] {
        let mut harness = response_harness(size);
        let views = harness.state().vm.content_views.clone();
        assert!(
            views.len() >= 6,
            "enough views to need a list: {}",
            views.len()
        );
        scroll_picker_into_view(&mut harness, size);
        open_view_picker(&mut harness);

        let visible = visible_view_rows(&harness, size);
        assert!(
            visible.len() >= 4,
            "{size:?}: only {} views visible",
            visible.len()
        );

        let last = views.last().expect("views").clone();
        let mut row = visible.iter().find(|item| item.text == last.name).cloned();
        for _ in 0..20 {
            if row.is_some() {
                break;
            }
            let anchor = visible.first().expect("visible row").rect.center();
            harness.event(egui::Event::PointerMoved(anchor));
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -120.0),
                modifiers: egui::Modifiers::default(),
            });
            harness.run_steps(10);
            row = visible_view_rows(&harness, size)
                .into_iter()
                .find(|item| item.text == last.name);
        }
        let row = row.unwrap_or_else(|| panic!("{size:?}: {:?} not reachable", last.name));
        click(&mut harness, row.rect.center());
        assert_eq!(
            harness.state().vm.detail_cache.resp_view_id,
            last.id,
            "{size:?}"
        );
    }
}

#[test]
fn a_dns_flow_lists_the_answers_of_its_response() {
    use mitmora_model::{ClientConn, ServerConn, TcpMessage, TransportFlow};

    let question = b"\x07mitmora\x03com\x00\x00\x01\x00\x01";
    let mut answer = b"\x00\x07\x81\x80\x00\x01\x00\x01\x00\x00\x00\x00".to_vec();
    answer.extend_from_slice(question);
    answer.extend_from_slice(b"\xc0\x0c\x00\x01\x00\x01\x00\x00\x01\x2c\x00\x04\xc0\x00\x02\x07");
    let address = std::net::SocketAddr::from(([10, 0, 0, 2], 5353));
    let server = ServerConn::new(Some(("10.0.0.53".into(), 53)));
    let mut flow = TransportFlow::new(ClientConn::new(address, address, 1.0), server, 1.0);
    flow.messages.push(TcpMessage {
        from_client: false,
        content: answer.into(),
        timestamp: 1.0,
    });
    flow.live = false;
    let id = flow.id;
    let runtime = build_runtime();
    runtime.store().upsert(Flow::Dns(flow));
    let mut app = MitmoraApp::new(runtime, Arc::new(NoopMcpController));
    app.vm.select_flow(Some(id));

    let items = render_items(app, (1280.0, 800.0));
    let found = items
        .iter()
        .find(|item| item.text.contains("mitmora.com. A"));
    let text = &found.expect("the DNS response line").text;
    assert!(text.contains("A 192.0.2.7"), "{text}");
}
