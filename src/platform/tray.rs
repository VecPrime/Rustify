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
) -> anyhow::Result<(TrayIcon, MenuItem)> {
    let menu = Menu::new();
    // the current song, shown greyed at the top
    let song = MenuItem::new("Nothing playing", false, None);
    let previous = MenuItem::new("Previous", true, None);
    let play = MenuItem::new("Play / Pause", true, None);
    let next = MenuItem::new("Next", true, None);
    let show = MenuItem::new("Show / Hide", true, None);
    let quit = MenuItem::new("Quit", true, None);
    menu.append_items(&[
        &song,
        &PredefinedMenuItem::separator(),
        &previous,
        &play,
        &next,
        &PredefinedMenuItem::separator(),
        &show,
        &quit,
    ])?;

    let (previous, play, next, show, quit) = (
        previous.id().clone(),
        play.id().clone(),
        next.id().clone(),
        show.id().clone(),
        quit.id().clone(),
    );
    let menu_ctx = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        if e.id == previous {
            let _ = cmds.try_send(Cmd::Prev);
        } else if e.id == play {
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

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(crate::config::APP_NAME)
        .with_icon(icon(crate::config::DEFAULT_ACCENT, false)?)
        .build()?;
    Ok((tray, song))
}

/// "Title — Artist", cut to a width a menu can show; `&` would mark a shortcut letter.
pub fn song_label(title: &str, artists: &str) -> String {
    let mut text = format!("{title} — {artists}");
    if text.chars().count() > 48 {
        text = text.chars().take(47).collect::<String>() + "…";
    }
    text.replace('&', "&&")
}
