//! Shared timing, so everything eases the same way.
use eframe::egui::{self, emath::easing, Id, Ui};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

static SPEED: AtomicU32 = AtomicU32::new(0);
static PAGE_AT: AtomicU64 = AtomicU64::new(0);

/// 1.0 is the normal, unhurried pace; 0 turns movement off.
pub fn set_speed(speed: f32) {
    SPEED.store(speed.to_bits(), Relaxed);
}

pub fn speed() -> f32 {
    f32::from_bits(SPEED.load(Relaxed))
}

/// Call when a new page or tab appears so its contents cascade in.
pub fn page_changed(ctx: &egui::Context) {
    PAGE_AT.store(ctx.input(|i| i.time).to_bits(), Relaxed);
    ctx.request_repaint();
}

/// Eased 0..1 toggle, `seconds` long at normal speed.
pub fn toggle(ctx: &egui::Context, id: Id, on: bool, seconds: f32) -> f32 {
    ctx.animate_bool_with_time_and_easing(id, on, seconds * speed(), easing::cubic_out)
}

/// Progress of something that started `age` seconds ago.
pub fn progress(age: f32, seconds: f32) -> f32 {
    let length = seconds * speed();
    if length <= 0.0 {
        return 1.0;
    }
    easing::cubic_out((age / length).clamp(0.0, 1.0))
}

/// How visible item `index` of the current page is (they arrive one after another).
pub fn cascade(ui: &Ui, index: usize) -> f32 {
    let since = ui.input(|i| i.time) - f64::from_bits(PAGE_AT.load(Relaxed));
    let age = since as f32 - index.min(14) as f32 * 0.045 * speed();
    let t = progress(age, 0.55);
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    t
}
