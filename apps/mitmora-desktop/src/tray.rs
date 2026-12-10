//! Native Windows system tray icon and menu (FR-SYS-003, ADR-0009).
//!
//! Non-Windows platforms compile a no-op tray stub so Linux CI builds cleanly without GTK.

/// Action triggered from the system tray menu or a second-instance activation signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TrayCommand {
    ShowWindow,
    ToggleSystemProxy,
    Quit,
}

#[cfg(windows)]
mod imp {
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    use super::TrayCommand;

    pub(crate) struct SystemTray {
        _tray: TrayIcon,
        show_id: MenuId,
        proxy_id: MenuId,
        quit_id: MenuId,
    }

    impl SystemTray {
        pub(crate) fn create() -> anyhow::Result<Self> {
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

            let icon = build_tray_icon()?;
            let tray = TrayIconBuilder::new()
                .with_tooltip("Mitmora")
                .with_menu(Box::new(menu))
                .with_icon(icon)
                .build()?;

            Ok(Self {
                _tray: tray,
                show_id,
                proxy_id,
                quit_id,
            })
        }

        pub(crate) fn poll(&self) -> Vec<TrayCommand> {
            let mut out = Vec::new();
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                if ev.id == self.show_id {
                    out.push(TrayCommand::ShowWindow);
                } else if ev.id == self.proxy_id {
                    out.push(TrayCommand::ToggleSystemProxy);
                } else if ev.id == self.quit_id {
                    out.push(TrayCommand::Quit);
                }
            }
            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = ev
                {
                    out.push(TrayCommand::ShowWindow);
                }
            }
            out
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
                // Rounded-square alpha mask.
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
    use super::TrayCommand;

    pub(crate) struct SystemTray;

    impl SystemTray {
        pub(crate) fn create() -> anyhow::Result<Self> {
            Ok(Self)
        }

        pub(crate) fn poll(&self) -> Vec<TrayCommand> {
            Vec::new()
        }
    }
}

pub(crate) use imp::SystemTray;
