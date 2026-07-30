use anyhow::Context;
use muda::{ContextMenu, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};
use winit::{event_loop::EventLoopProxy, window::Window};

use crate::{app::UserEvent, assets};

pub const CALL_ID: &str = "call";
pub const TOGGLE_ID: &str = "toggle";
pub const SETTINGS_ID: &str = "settings";
pub const QUIT_ID: &str = "quit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Call,
    Toggle,
    Settings,
    Quit,
}

impl MenuAction {
    pub fn from_event(event: &MenuEvent) -> Option<Self> {
        match event.id.0.as_str() {
            CALL_ID => Some(Self::Call),
            TOGGLE_ID => Some(Self::Toggle),
            SETTINGS_ID => Some(Self::Settings),
            QUIT_ID => Some(Self::Quit),
            _ => None,
        }
    }
}

struct BuiltMenu {
    menu: Menu,
    call: MenuItem,
    toggle: MenuItem,
}

fn visibility_presentation(visible: bool) -> (&'static str, bool) {
    if visible {
        ("隐藏", true)
    } else {
        ("显示", false)
    }
}

fn build_menu() -> anyhow::Result<BuiltMenu> {
    let menu = Menu::new();
    let call = MenuItem::with_id(CALL_ID, "叫", true, None);
    let toggle = MenuItem::with_id(TOGGLE_ID, "隐藏", true, None);
    let settings = MenuItem::with_id(SETTINGS_ID, "设置", true, None);
    let quit = MenuItem::with_id(QUIT_ID, "退出", true, None);
    let separator = PredefinedMenuItem::separator();
    menu.append_items(&[&call, &toggle, &settings, &separator, &quit])?;
    Ok(BuiltMenu { menu, call, toggle })
}

pub struct MenuSystem {
    _tray: TrayIcon,
    popup_menu: Menu,
    tray_call: MenuItem,
    popup_call: MenuItem,
    tray_toggle: MenuItem,
    popup_toggle: MenuItem,
}

impl MenuSystem {
    pub fn new(proxy: EventLoopProxy<UserEvent>) -> anyhow::Result<Self> {
        let tray_menu = build_menu()?;
        let popup_menu = build_menu()?;

        let icon_image = image::load_from_memory(assets::TRAY_ICON)
            .context("无法读取托盘图标")?
            .into_rgba8();
        let (width, height) = icon_image.dimensions();
        let icon =
            Icon::from_rgba(icon_image.into_raw(), width, height).context("无法创建托盘图标")?;

        let tray = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip("角落宠物")
            .with_menu(Box::new(tray_menu.menu))
            .with_menu_on_left_click(true)
            .with_menu_on_right_click(true)
            .build()
            .context("无法创建系统托盘")?;

        let menu_proxy = proxy.clone();
        MenuEvent::set_event_handler(Some(move |event| {
            let _ = menu_proxy.send_event(UserEvent::Menu(event));
        }));

        TrayIconEvent::set_event_handler(Some(move |event| {
            let _ = proxy.send_event(UserEvent::Tray(event));
        }));

        Ok(Self {
            _tray: tray,
            popup_menu: popup_menu.menu,
            tray_call: tray_menu.call,
            popup_call: popup_menu.call,
            tray_toggle: tray_menu.toggle,
            popup_toggle: popup_menu.toggle,
        })
    }

    pub fn set_visible(&self, visible: bool) {
        let (text, call_enabled) = visibility_presentation(visible);
        self.tray_toggle.set_text(text);
        self.popup_toggle.set_text(text);
        self.tray_call.set_enabled(call_enabled);
        self.popup_call.set_enabled(call_enabled);
    }

    pub fn show_for_window(&self, window: &Window) -> anyhow::Result<()> {
        let raw = window
            .window_handle()
            .context("无法获取宠物窗口句柄")?
            .as_raw();

        match raw {
            #[cfg(target_os = "windows")]
            RawWindowHandle::Win32(handle) => {
                unsafe {
                    self.popup_menu
                        .show_context_menu_for_hwnd(handle.hwnd.get(), None);
                }
                Ok(())
            }
            #[cfg(target_os = "macos")]
            RawWindowHandle::AppKit(handle) => {
                unsafe {
                    self.popup_menu
                        .show_context_menu_for_nsview(handle.ns_view.as_ptr(), None);
                }
                Ok(())
            }
            _ => anyhow::bail!("当前平台不支持原生宠物右键菜单"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_menu_ids_map_to_actions() {
        let event = MenuEvent { id: CALL_ID.into() };
        assert_eq!(MenuAction::from_event(&event), Some(MenuAction::Call));
    }

    #[test]
    fn hidden_menu_shows_restore_and_disables_call() {
        assert_eq!(visibility_presentation(true), ("隐藏", true));
        assert_eq!(visibility_presentation(false), ("显示", false));
    }
}
