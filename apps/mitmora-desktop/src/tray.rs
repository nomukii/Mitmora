//! Native Windows system tray icon and menu (FR-SYS-003, ADR-0009).
//!
//! Non-Windows platforms compile a no-op tray stub so Linux CI builds cleanly without GTK.

use std::sync::Arc;

use mitmora_ui::HostCommand;

/// Thread-safe callback invoked whenever the user interacts with the tray icon or menu.
pub(crate) type TrayCallback = Arc<dyn Fn(HostCommand) + Send + Sync>;

#[cfg(windows)]
mod imp {
    use std::sync::Arc;

    use mitmora_ui::HostCommand;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    use super::TrayCallback;

    pub(crate) struct SystemTray {
        _tray: TrayIcon,
    }

    impl SystemTray {
        pub(crate) fn create(on_command: TrayCallback) -> anyhow::Result<Self> {
            let menu = Menu::new();
            let show_item = MenuItem::new("显示 Mitmora / Show", true, None);
            let proxy_item = MenuItem::new("切换系统代理 / Toggle System Proxy", true, None);
            let quit_item = MenuItem::new("退出 / Quit", true, None);

            let show_id = show_item.id().clone();
            let proxy_id = proxy_item.id().clone();
            let quit_id = quit_item.id().clone();

            menu.append(&show_item)?;
            menu.append(&proxy_item)?;
            menu.append(&PredefinedMenuItem::separator())?;
            menu.append(&quit_item)?;

            let on_menu = Arc::clone(&on_command);
            MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
                if ev.id == show_id {
                    on_menu(HostCommand::ShowWindow);
                } else if ev.id == proxy_id {
                    on_menu(HostCommand::ToggleSystemProxy);
                } else if ev.id == quit_id {
                    on_menu(HostCommand::Quit);
                }
            }));

            let on_click = Arc::clone(&on_command);
            TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = ev
                {
                    on_click(HostCommand::ShowWindow);
                }
            }));

            let icon = build_tray_icon()?;
            let tray = TrayIconBuilder::new()
                .with_tooltip("Mitmora")
                .with_menu(Box::new(menu))
                .with_icon(icon)
                .build()?;

            Ok(Self { _tray: tray })
        }
    }

    impl Drop for SystemTray {
        fn drop(&mut self) {
            MenuEvent::set_event_handler(None::<fn(MenuEvent)>);
            TrayIconEvent::set_event_handler(None::<fn(TrayIconEvent)>);
        }
    }

    /// Generates a crisp 32×32 indigo-gradient RGBA icon for the Windows notification area.
    fn build_tray_icon() -> anyhow::Result<Icon> {
        const SIZE: u32 = 32;
        let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
        for y in 0..SIZE {
            for x in 0..SIZE {
                let fx = x as f32 / (SIZE - 1) as f32;
                let fy = y as f32 / (SIZE - 1) as f32;
                let dx = (x as f32 - 15.5).abs() - 10.5;
                let dy = (y as f32 - 15.5).abs() - 10.5;
                let dist = dx.max(0.0).hypot(dy.max(0.0));
                if dist <= 5.0 {
                    let t = (fx * 0.55 + fy * 0.45).clamp(0.0, 1.0);
                    let r = (79.0 + (14.0 - 79.0) * t) as u8;
                    let g = (70.0 + (165.0 - 70.0) * t) as u8;
                    let b = (229.0 + (233.0 - 229.0) * t) as u8;
                    let idx = ((y * SIZE + x) * 4) as usize;
                    rgba[idx] = r;
                    rgba[idx + 1] = g;
                    rgba[idx + 2] = b;
                    rgba[idx + 3] = 255;
                }
            }
        }
        Ok(Icon::from_rgba(rgba, SIZE, SIZE)?)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::TrayCallback;

    pub(crate) struct SystemTray;

    impl SystemTray {
        pub(crate) fn create(_on_command: TrayCallback) -> anyhow::Result<Self> {
            Ok(Self)
        }
    }
}

pub(crate) use imp::SystemTray;
