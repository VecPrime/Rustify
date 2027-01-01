//! Controls used by the settings tabs: switch, pill selector, labelled row, card.
use super::{motion, theme};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, FontId, Layout, Rect, RichText, Sense, Ui};

pub fn switch(ui: &mut Ui, on: &mut bool, accent: Color32) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = motion::toggle(ui.ctx(), response.id, *on, 0.16);
    let hover = motion::toggle(ui.ctx(), response.id.with("h"), response.hovered(), 0.08);
    let track = theme::lerp(theme::white(40), accent, t);
    ui.painter().rect_filled(rect, 12.0, track);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    let knob = theme::lerp(Color32::WHITE, theme::on(accent), t);
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), 8.0 + hover * 1.5, knob);
    response
}

/// A label (with optional explanation) on the left, its control on the right.
pub fn row(ui: &mut Ui, label: &str, about: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let text_width = (ui.available_width() * 0.55).max(180.0);
        ui.allocate_ui_with_layout(
            vec2(text_width, 24.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(text_width);
                ui.label(label);
                if !about.is_empty() {
                    ui.label(RichText::new(about).small().color(theme::dim()));
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
    ui.add_space(4.0);
}

pub fn switch_row(ui: &mut Ui, label: &str, about: &str, on: &mut bool, accent: Color32) -> bool {
    let mut changed = false;
    row(ui, label, about, |ui| {
        changed = switch(ui, on, accent).changed();
    });
    changed
}

/// A row of choices with a highlight that slides to the selected one.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    name: &str,
    options: &[(T, &str)],
    value: &mut T,
    accent: Color32,
) -> bool {
    let font = FontId::proportional(13.5);
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, l)| {
            ui.painter()
                .layout_no_wrap((*l).into(), font.clone(), theme::text())
                .size()
                .x
                + 24.0
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 32.0), Sense::hover());
    ui.painter().rect_filled(rect, 16.0, theme::white(16));
    let id = egui::Id::unique(("segmented", name));
    let mut x = rect.left() + 4.0;
    let mut cells = Vec::new();
    for w in &widths {
        cells.push(Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(*w, 26.0)));
        x += w;
    }
    if let Some(i) = options.iter().position(|(v, _)| v == value) {
        // slide relative to the control, so scrolling doesn't animate it
        let time = 0.3 * motion::speed();
        let left = ui
            .ctx()
            .animate_value_with_time(id.with("x"), cells[i].left() - rect.left(), time);
        let width = ui
            .ctx()
            .animate_value_with_time(id.with("w"), widths[i], time);
        ui.painter().rect_filled(
            Rect::from_min_size(pos2(rect.left() + left, cells[i].top()), vec2(width, 26.0)),
            13.0,
            accent,
        );
    }
    let mut changed = false;
    for ((v, label), cell) in options.iter().zip(cells) {
        let response = ui.interact(cell, id.with(*label), Sense::click());
        let color = if v == value {
            theme::on(accent)
        } else if response.hovered() {
            theme::text()
        } else {
            theme::dim()
        };
        ui.painter()
            .text(cell.center(), Align2::CENTER_CENTER, label, font.clone(), color);
        if response.clicked() && v != value {
            *value = *v;
            changed = true;
        }
    }
    changed
}

/// A colour dot that grows a ring when chosen.
pub fn swatch(ui: &mut Ui, color: Color32, chosen: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), 0.08);
    let ring = motion::toggle(ui.ctx(), response.id.with("on"), chosen, 0.16);
    ui.painter()
        .circle_filled(rect.center(), 10.0 + hover * 2.0, color);
    ui.painter().circle_stroke(
        rect.center(),
        10.0 + hover * 2.0,
        egui::Stroke::new(1.0, theme::white(70)),
    );
    if ring > 0.0 {
        ui.painter().circle_stroke(
            rect.center(),
            11.0 + 3.0 * ring,
            egui::Stroke::new(2.0, theme::text().gamma_multiply(ring)),
        );
    }
    response.clicked()
}

pub fn card(ui: &mut Ui, index: usize, title: &str, add: impl FnOnce(&mut Ui)) {
    let t = motion::cascade(ui, index * 2);
    ui.scope(|ui| {
        ui.multiply_opacity(t);
        ui.add_space((1.0 - t) * 22.0);
        egui::Frame::new()
            .fill(theme::white(10))
            .stroke(egui::Stroke::new(1.0, theme::white(18)))
            .corner_radius(14)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(title).size(16.0).strong());
                ui.add_space(8.0);
                add(ui);
            });
    });
    ui.add_space(10.0);
}
