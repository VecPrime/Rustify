//! In-memory texture LRU with a byte budget, so long sessions stay flat.
use crate::backend::Backend;
use crate::cache::Art;
use eframe::egui::{self, pos2, Color32, CornerRadius, Rect, TextureHandle, Ui};
use std::collections::HashMap;

const BUDGET: usize = 12 * 1024 * 1024;

struct Slot {
    texture: Option<TextureHandle>,
    accent: Option<Color32>,
    bytes: usize,
    used: u64,
    pending: bool,
}

#[derive(Default)]
pub struct Textures {
    slots: HashMap<String, Slot>,
    bytes: usize,
    clock: u64,
}

fn key(url: &str, side: u32) -> String {
    format!("{side}:{url}")
}

impl Textures {
    /// Lets go of every picture; they reload as they come back into view.
    pub fn clear(&mut self) {
        self.slots.clear();
        self.bytes = 0;
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn insert(&mut self, ctx: &egui::Context, key: String, art: Option<Art>) {
        let Some(slot) = self.slots.get_mut(&key) else {
            return;
        };
        slot.pending = false;
        let Some(art) = art else { return };
        let image = egui::ColorImage::from_rgba_unmultiplied(art.size, &art.rgba);
        slot.texture = Some(ctx.load_texture(&key, image, egui::TextureOptions::LINEAR));
        slot.accent = Some(Color32::from_rgb(
            art.accent[0],
            art.accent[1],
            art.accent[2],
        ));
        slot.bytes = art.rgba.len();
        self.bytes += slot.bytes;
        while self.bytes > BUDGET {
            let Some(oldest) = self
                .slots
                .iter()
                .filter(|(k, s)| !s.pending && **k != key)
                .min_by_key(|(_, s)| s.used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(s) = self.slots.remove(&oldest) {
                self.bytes -= s.bytes;
            }
        }
    }

    fn get(&mut self, backend: &Backend, url: &str, side: u32) -> &Slot {
        self.clock += 1;
        let k = key(url, side);
        let clock = self.clock;
        let slot = self.slots.entry(k.clone()).or_insert_with(|| {
            backend.art(k.clone(), url.to_owned(), side);
            Slot {
                texture: None,
                accent: None,
                bytes: 0,
                used: clock,
                pending: true,
            }
        });
        slot.used = clock;
        slot
    }

    pub fn accent(&mut self, backend: &Backend, url: &str, side: u32) -> Option<Color32> {
        self.get(backend, url, side).accent
    }

    /// Paints cover art (or a soft placeholder); loads it only once visible.
    pub fn paint(
        &mut self,
        ui: &Ui,
        backend: &Backend,
        rect: Rect,
        url: Option<&str>,
        side: u32,
        radius: f32,
    ) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let r = CornerRadius::same(radius.min(127.0) as u8);
        ui.painter()
            .rect_filled(rect, r, Color32::from_white_alpha(16));
        let Some(url) = url else { return };
        let texture = self.get(backend, url, side).texture.clone();
        if let Some(t) = texture {
            let fade =
                ui.ctx()
                    .animate_bool_with_time(ui.scope_id().with(("art", t.id())), true, 0.3);
            egui::Image::new(&t)
                .corner_radius(r)
                .uv(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)))
                .tint(Color32::WHITE.gamma_multiply(fade))
                .paint_at(ui, rect);
        }
    }
}
