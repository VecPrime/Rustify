//! Tray icon. Events act directly, so they work while the window is hidden.
use crate::player::{Cmd, CmdTx};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub fn icon(accent: [u8; 3], light: bool) -> anyhow::Result<Icon> {
    Ok(Icon::from_rgba(
        super::icon_rgba(32, accent, light),
        32,
        32,
    )?)
}

pub fn create(
    ctx: eframe::egui::Context,
    hwnd: isize,
    cmds: CmdTx,
    quitting: Arc<AtomicBool>,
) -> anyhow::Result<TrayIcon> {
    let menu = Menu::new();
    let play = MenuItem::new("Play / Pause", true, None);
    let next = MenuItem::new("Next", true, None);
    let show = MenuItem::new("Show / Hide", true, None);
    let quit = MenuItem::new("Quit", true, None);
    menu.append_items(&[&play, &next, &PredefinedMenuItem::separator(), &show, &quit])?;

    let (play, next, show, quit) = (
        play.id().clone(),
        next.id().clone(),
        show.id().clone(),
        quit.id().clone(),
    );
    let menu_ctx = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        if e.id == play {
            let _ = cmds.try_send(Cmd::Toggle);
        } else if e.id == next {
            let _ = cmds.try_send(Cmd::Next);
        } else if e.id == show {
            if super::is_visible(hwnd) {
                super::hide(hwnd);
                // one more pass, so the app can let go of its pictures
                menu_ctx.request_repaint();
            } else {
                super::show(hwnd);
                menu_ctx.request_repaint();
            }
        } else if e.id == quit {
            quitting.store(true, Relaxed);
            super::show(hwnd);
            menu_ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            menu_ctx.request_repaint();
        }
    })));
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = e
        {
            super::show(hwnd);
            ctx.request_repaint();
        }
    }));

    Ok(TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(crate::config::APP_NAME)
        .with_icon(icon(crate::config::DEFAULT_ACCENT, false)?)
        .build()?)
}
