#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod auth;
mod backend;
mod cache;
mod config;
mod lyrics;
mod platform;
mod player;
mod ui;
mod update;

use eframe::egui;

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    if !platform::claim_single_instance() {
        return Ok(());
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(config::APP_NAME)
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([900.0, 560.0])
            .with_icon(egui::IconData {
                rgba: platform::icon_rgba(256, config::DEFAULT_ACCENT, false),
                width: 256,
                height: 256,
            }),
        depth_buffer: 0,
        stencil_buffer: 0,
        multisampling: 0,
        ..Default::default()
    };
    let handle = runtime.handle().clone();
    eframe::run_native(
        config::APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, handle)))),
    )
    .map_err(|e| anyhow::anyhow!("could not open the window: {e}"))
}
