//! "Liquid Glass": soft accent-tinted light behind translucent, rim-lit panels.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use eframe::egui::{
    self, epaint, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Margin, Mesh, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, Ui,
};

static LIGHT: AtomicU32 = AtomicU32::new(0);
static GLASS: AtomicU32 = AtomicU32::new(66);
static BASE: AtomicU32 = AtomicU32::new(0);
static ACCENT: AtomicU32 = AtomicU32::new(0);

/// How far between dark (0) and light (1) we are; animated while switching.
fn light() -> f32 {
    f32::from_bits(LIGHT.load(Relaxed))
}

pub fn set_palette(light: f32, base: Color32, glass: u8) {
    LIGHT.store(light.to_bits(), Relaxed);
    BASE.store(u32::from_le_bytes(base.to_array()), Relaxed);
    GLASS.store(u32::from(glass), Relaxed);
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

pub const DARK_BASE: Color32 = Color32::from_rgb(11, 13, 20);
pub const LIGHT_BASE: Color32 = Color32::from_rgb(232, 236, 246);

pub fn text() -> Color32 {
    lerp(
        Color32::from_rgb(238, 240, 248),
        Color32::from_rgb(22, 25, 38),
        light(),
    )
}

pub fn dim() -> Color32 {
    lerp(
        Color32::from_rgb(166, 173, 194),
        Color32::from_rgb(80, 88, 112),
        light(),
    )
}

pub fn base() -> Color32 {
    Color32::from(u32_color(BASE.load(Relaxed)))
}

/// Keeps a highlight colour visible on the window: a black or very dark album cover
/// (or choice) is lifted toward white, or darkened on a light window.
pub fn readable(colour: Color32, base: Color32) -> Color32 {
    fn luminance(c: Color32) -> f32 {
        let channel = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }
    let ground = luminance(base);
    let toward = if ground < 0.18 {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    let mut out = colour;
    for _ in 0..20 {
        let l = luminance(out);
        if (l.max(ground) + 0.05) / (l.min(ground) + 0.05) >= 4.5 {
            break;
        }
        out = lerp(out, toward, 0.1);
    }
    out
}

/// The colour of the glass itself: the window colour, lifted a little and tinted with the accent.
pub fn panel() -> Color32 {
    let accent = u32_color(ACCENT.load(Relaxed));
    let dark = lerp(lerp(base(), Color32::WHITE, 0.055), accent, 0.13);
    let pale = lerp(lerp(base(), Color32::WHITE, 0.75), accent, 0.09);
    lerp(dark, pale, light())
}

fn u32_color(v: u32) -> Color32 {
    let [r, g, b, _] = v.to_le_bytes();
    Color32::from_rgb(r, g, b)
}

/// A see-through highlight: white on dark, ink on light.
pub fn white(alpha: u8) -> Color32 {
    let l = light();
    let channel = (255.0 * (1.0 - l)) as u8;
    let alpha = f32::from(alpha) * (1.0 - l * 0.25);
    Color32::from_rgba_unmultiplied(channel, channel, channel, alpha as u8)
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0) as u8)
}

/// Black or white, whichever reads on `c`.
pub fn on(c: Color32) -> Color32 {
    let y = 0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b());
    if y > 140.0 {
        Color32::from_rgb(12, 14, 20)
    } else {
        Color32::WHITE
    }
}

pub fn apply(ctx: &egui::Context, accent: Color32, animation_time: f32) {
    ACCENT.store(u32::from_le_bytes(accent.to_array()), Relaxed);
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        let v = &mut style.visuals;
        v.dark_mode = light() < 0.5;
        v.override_text_color = Some(text());
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = panel();
        v.window_stroke = Stroke::new(1.0, white(30));
        v.extreme_bg_color = white(14);
        v.text_edit_bg_color = Some(white(14));
        v.selection.bg_fill = alpha(accent, 0.45);
        v.selection.stroke = Stroke::new(1.0, text());
        v.hyperlink_color = accent;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(10);
            w.fg_stroke.color = text();
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, white(24));
        v.widgets.inactive.weak_bg_fill = alpha(accent, 0.14);
        v.widgets.inactive.bg_fill = white(30);
        v.widgets.hovered.weak_bg_fill = alpha(accent, 0.30);
        v.widgets.hovered.bg_fill = white(44);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, alpha(accent, 0.7));
        v.widgets.hovered.expansion = 2.0;
        v.widgets.active.weak_bg_fill = alpha(accent, 0.55);
        v.widgets.active.expansion = 0.0;
        v.widgets.open.weak_bg_fill = alpha(accent, 0.30);
        style.animation_time = animation_time;
        style.spacing.item_spacing = vec2(10.0, 8.0);
        style.spacing.button_padding = vec2(14.0, 7.0);
        style.interaction.selectable_labels = false;
    });
}

fn blob(mesh: &mut Mesh, center: Pos2, radius: f32, color: Color32) {
    const N: u32 = 40;
    let start = mesh.vertices.len() as u32;
    mesh.colored_vertex(center, color);
    // two rings give a soft, blurred-looking falloff
    let mid = color.gamma_multiply(0.45);
    for (r, c) in [(radius * 0.55, mid), (radius, Color32::TRANSPARENT)] {
        for i in 0..N {
            let a = i as f32 / N as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(center + vec2(a.cos(), a.sin()) * r, c);
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        let (a, b) = (start + 1 + i, start + 1 + j);
        let (c, d) = (a + N, b + N);
        mesh.add_triangle(start, a, b);
        mesh.add_triangle(a, c, b);
        mesh.add_triangle(b, c, d);
    }
}

pub fn background(ui: &Ui, rect: Rect, accent: Color32) {
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, base());
    let mut mesh = Mesh::default();
    let w = rect.width();
    blob(
        &mut mesh,
        rect.left_top() + vec2(w * 0.18, 40.0),
        w * 0.55,
        alpha(accent, 0.34),
    );
    blob(
        &mut mesh,
        rect.right_top() + vec2(-w * 0.1, rect.height() * 0.45),
        w * 0.42,
        // a neighbouring hue, so the wash still has some depth
        alpha(Color32::from_rgb(accent.b(), accent.r(), accent.g()), 0.14),
    );
    blob(
        &mut mesh,
        rect.left_bottom() + vec2(w * 0.45, 0.0),
        w * 0.45,
        alpha(accent, 0.18),
    );
    painter.add(Shape::mesh(mesh));
}

#[derive(Clone, Copy)]
pub struct Frost {
    pub texture: egui::TextureId,
    pub screen: Rect,
    pub uv: Rect,
}

/// A glass slab: faint fill, shadow, and a bright top rim.
pub fn glass_shape(painter: &egui::Painter, rect: Rect, radius: u8) {
    let r = CornerRadius::same(radius);
    painter.add(
        epaint::Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(if light() > 0.5 { 34 } else { 70 }),
        }
        .as_shape(rect, r),
    );
    // With a picture behind, each panel shows a blurred copy of exactly what it covers.
    if let Some(frost) = painter
        .ctx()
        .data(|d| d.get_temp::<Frost>(Id::unique("frost")))
    {
        let map = |p: Pos2| {
            pos2(
                egui::remap(p.x, frost.screen.x_range(), frost.uv.x_range()),
                egui::remap(p.y, frost.screen.y_range(), frost.uv.y_range()),
            )
        };
        painter.add(
            epaint::RectShape::filled(rect, r, Color32::WHITE)
                .with_texture(frost.texture, Rect::from_min_max(map(rect.min), map(rect.max))),
        );
    }
    painter.rect_filled(rect, r, alpha(panel(), GLASS.load(Relaxed) as f32 / 100.0));
    painter.rect_filled(rect, r, white(6));
    painter.rect_stroke(rect, r, Stroke::new(1.0, white(22)), StrokeKind::Inside);
    let shine = Rect::from_min_max(
        rect.min + vec2(radius as f32, 1.0),
        pos2(rect.max.x - radius as f32, rect.min.y + 2.0),
    );
    painter.rect_filled(shine, 0.0, white(34));
}

pub fn glass<R>(ui: &mut Ui, rect: Rect, margin: i8, add: impl FnOnce(&mut Ui) -> R) -> R {
    glass_shape(ui.painter(), rect, 18);
    let inner = rect - Margin::same(margin);
    // Each panel needs its own ID, or their scroll areas share (and fight over) state.
    let builder = egui::UiBuilder::new()
        .id_salt(("glass", rect.min.x as i32, rect.min.y as i32))
        .max_rect(inner)
        .layout(egui::Layout::top_down(egui::Align::Min));
    let mut child = ui.new_child(builder);
    child.set_clip_rect(rect.shrink(1.0).intersect(ui.clip_rect()));
    add(&mut child)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Prev,
    Shuffle,
    Repeat,
    RepeatOne,
    Heart(bool),
    Queue,
    Lyrics,
    Volume,
    Mute,
    Home,
    Search,
    Album,
    Artist,
    Playlist,
    Gear,
    Up,
    Down,
    Close,
    Plus,
    Moon,
    Back,
    Forward,
    Mini,
    Expand,
}

pub fn paint_icon(painter: &egui::Painter, c: Pos2, s: f32, icon: Icon, color: Color32) {
    let p = |x: f32, y: f32| c + vec2(x, y) * s;
    let stroke = Stroke::new((s * 0.16).max(1.4), color);
    let line = |pts: &[(f32, f32)]| {
        painter.add(Shape::line(
            pts.iter().map(|&(x, y)| p(x, y)).collect(),
            stroke,
        ));
    };
    let fill = |pts: &[(f32, f32)]| {
        painter.add(Shape::convex_polygon(
            pts.iter().map(|&(x, y)| p(x, y)).collect(),
            color,
            Stroke::NONE,
        ));
    };
    let bar = |x0: f32, y0: f32, x1: f32, y1: f32| {
        painter.rect_filled(Rect::from_min_max(p(x0, y0), p(x1, y1)), s * 0.1, color);
    };
    match icon {
        Icon::Play => fill(&[(-0.35, -0.55), (0.55, 0.0), (-0.35, 0.55)]),
        Icon::Pause => {
            bar(-0.42, -0.5, -0.12, 0.5);
            bar(0.12, -0.5, 0.42, 0.5);
        }
        Icon::Next => {
            fill(&[(-0.5, -0.45), (0.25, 0.0), (-0.5, 0.45)]);
            bar(0.3, -0.45, 0.48, 0.45);
        }
        Icon::Prev => {
            fill(&[(0.5, -0.45), (0.5, 0.45), (-0.25, 0.0)]);
            bar(-0.48, -0.45, -0.3, 0.45);
        }
        Icon::Shuffle => {
            line(&[(-0.6, 0.35), (-0.3, 0.35), (0.2, -0.35), (0.55, -0.35)]);
            line(&[(-0.6, -0.35), (-0.3, -0.35), (0.2, 0.35), (0.55, 0.35)]);
            line(&[(0.38, -0.55), (0.6, -0.35), (0.38, -0.15)]);
            line(&[(0.38, 0.15), (0.6, 0.35), (0.38, 0.55)]);
        }
        Icon::Repeat | Icon::RepeatOne => {
            line(&[(-0.55, 0.1), (-0.55, -0.35), (0.5, -0.35)]);
            line(&[(0.55, -0.1), (0.55, 0.35), (-0.5, 0.35)]);
            line(&[(0.28, -0.58), (0.52, -0.35), (0.28, -0.12)]);
            line(&[(-0.28, 0.12), (-0.52, 0.35), (-0.28, 0.58)]);
            if icon == Icon::RepeatOne {
                line(&[(-0.1, -0.08), (0.04, -0.18), (0.04, 0.18)]);
            }
        }
        Icon::Heart(filled) => {
            let pts: Vec<(f32, f32)> = (0..=32)
                .map(|i| {
                    let t = i as f32 / 32.0 * std::f32::consts::TAU;
                    let x = 16.0 * t.sin().powi(3);
                    let y = 13.0 * t.cos()
                        - 5.0 * (2.0 * t).cos()
                        - 2.0 * (3.0 * t).cos()
                        - (4.0 * t).cos();
                    (x / 29.0, -y / 29.0)
                })
                .collect();
            if filled {
                let mut mesh = Mesh::default();
                mesh.colored_vertex(p(0.0, 0.0), color);
                for &(x, y) in &pts {
                    mesh.colored_vertex(p(x, y), color);
                }
                for i in 1..pts.len() as u32 {
                    mesh.add_triangle(0, i, i + 1);
                }
                painter.add(Shape::mesh(mesh));
            }
            line(&pts);
        }
        Icon::Queue => {
            for y in [-0.4, 0.0, 0.4] {
                line(&[(-0.55, y), (0.55, y)]);
            }
        }
        Icon::Lyrics => {
            // a microphone
            painter.rect_stroke(
                Rect::from_min_max(p(-0.2, -0.58), p(0.2, 0.08)),
                s * 0.2,
                stroke,
                StrokeKind::Middle,
            );
            line(&[
                (-0.42, -0.1),
                (-0.3, 0.22),
                (0.0, 0.34),
                (0.3, 0.22),
                (0.42, -0.1),
            ]);
            line(&[(0.0, 0.34), (0.0, 0.58)]);
        }
        Icon::Volume | Icon::Mute => {
            bar(-0.6, -0.2, -0.35, 0.2);
            fill(&[(-0.4, -0.2), (0.0, -0.5), (0.0, 0.5), (-0.4, 0.2)]);
            if icon == Icon::Mute {
                line(&[(0.2, -0.22), (0.6, 0.22)]);
                line(&[(0.6, -0.22), (0.2, 0.22)]);
            } else {
                line(&[(0.22, -0.22), (0.34, 0.0), (0.22, 0.22)]);
                line(&[(0.42, -0.42), (0.62, 0.0), (0.42, 0.42)]);
            }
        }
        Icon::Home => line(&[
            (-0.55, -0.05),
            (0.0, -0.55),
            (0.55, -0.05),
            (0.4, -0.05),
            (0.4, 0.5),
            (-0.4, 0.5),
            (-0.4, -0.05),
            (-0.55, -0.05),
        ]),
        Icon::Search => {
            painter.circle_stroke(p(-0.1, -0.1), s * 0.38, stroke);
            line(&[(0.18, 0.18), (0.55, 0.55)]);
        }
        Icon::Album => {
            painter.circle_stroke(c, s * 0.52, stroke);
            painter.circle_filled(c, s * 0.14, color);
        }
        Icon::Artist => {
            painter.circle_stroke(p(0.0, -0.22), s * 0.24, stroke);
            line(&[
                (-0.48, 0.52),
                (-0.32, 0.22),
                (0.0, 0.14),
                (0.32, 0.22),
                (0.48, 0.52),
            ]);
        }
        Icon::Playlist => {
            line(&[(-0.55, -0.4), (0.3, -0.4)]);
            line(&[(-0.55, 0.0), (0.0, 0.0)]);
            line(&[(-0.55, 0.4), (-0.1, 0.4)]);
            line(&[(0.3, 0.35), (0.3, -0.1), (0.58, -0.02)]);
            painter.circle_filled(p(0.18, 0.38), s * 0.16, color);
        }
        Icon::Gear => {
            painter.circle_stroke(c, s * 0.3, stroke);
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                line(&[
                    (a.cos() * 0.38, a.sin() * 0.38),
                    (a.cos() * 0.6, a.sin() * 0.6),
                ]);
            }
        }
        Icon::Up => line(&[(-0.4, 0.2), (0.0, -0.2), (0.4, 0.2)]),
        Icon::Down => line(&[(-0.4, -0.2), (0.0, 0.2), (0.4, -0.2)]),
        Icon::Close => {
            line(&[(-0.35, -0.35), (0.35, 0.35)]);
            line(&[(0.35, -0.35), (-0.35, 0.35)]);
        }
        Icon::Moon => {
            let pts: Vec<(f32, f32)> = (0..=20)
                .map(|i| {
                    let a = 0.6 + i as f32 / 20.0 * 4.3;
                    (a.cos() * 0.52, a.sin() * 0.52)
                })
                .collect();
            let (first, last) = (pts[0], pts[20]);
            line(&pts);
            line(&[last, (-0.02, -0.08), (0.06, 0.18), first]);
        }
        Icon::Back => line(&[(0.18, -0.42), (-0.24, 0.0), (0.18, 0.42)]),
        Icon::Forward => line(&[(-0.18, -0.42), (0.24, 0.0), (-0.18, 0.42)]),
        Icon::Mini => {
            line(&[(-0.5, -0.38), (0.5, -0.38), (0.5, 0.38), (-0.5, 0.38), (-0.5, -0.38)]);
            line(&[(0.02, 0.02), (0.34, 0.02), (0.34, 0.22), (0.02, 0.22), (0.02, 0.02)]);
        }
        Icon::Expand => {
            line(&[(0.05, -0.42), (0.42, -0.42), (0.42, -0.05)]);
            line(&[(0.42, -0.42), (0.04, -0.04)]);
            line(&[(-0.05, 0.42), (-0.42, 0.42), (-0.42, 0.05)]);
            line(&[(-0.42, 0.42), (-0.04, 0.04)]);
        }
        Icon::Plus => {
            line(&[(-0.45, 0.0), (0.45, 0.0)]);
            line(&[(0.0, -0.45), (0.0, 0.45)]);
        }
    }
}

/// Round icon button with hover glow and a press "squish".
pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    active: Option<Color32>,
    label: &str,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.15);
    let press = ui.ctx().animate_bool_with_time(
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        0.08,
    );
    if hover > 0.0 {
        ui.painter()
            .circle_filled(rect.center(), size / 2.0, white((hover * 26.0) as u8));
    }
    let color = active.unwrap_or(if response.hovered() { text() } else { dim() });
    paint_icon(
        ui.painter(),
        rect.center(),
        size * 0.36 * (1.0 - press * 0.18),
        icon,
        color,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    response.on_hover_text(label)
}

/// Thin track with a knob that grows on hover. Returns the value while dragging / on release.
pub fn slider(ui: &mut Ui, id: Id, width: f32, value: f32, accent: Color32) -> (Option<f32>, bool) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click_and_drag());
    let hover = ui
        .ctx()
        .animate_bool_with_time(id, response.hovered() || response.dragged(), 0.15);
    let at = response
        .interact_pointer_pos()
        .map(|p| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
    let shown = at
        .filter(|_| response.dragged())
        .unwrap_or(value)
        .clamp(0.0, 1.0);
    let h = 4.0 + hover * 2.0;
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), h));
    ui.painter().rect_filled(track, h / 2.0, white(34));
    let mut done = track;
    done.set_width(track.width() * shown);
    ui.painter()
        .rect_filled(done, h / 2.0, if hover > 0.0 { accent } else { text() });
    ui.painter()
        .circle_filled(pos2(done.right(), rect.center().y), hover * 6.5, text());
    let committed = response.drag_stopped() || response.clicked();
    (
        if committed || response.dragged() {
            at
        } else {
            None
        },
        committed,
    )
}

pub fn text_at(ui: &Ui, rect: Rect, at: Align2, text: &str, size: f32, color: Color32) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        FontId::proportional(size),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width());
    let galley = painter.layout_job(job);
    let pos = at.align_size_within_rect(galley.size(), rect).min;
    painter.galley(pos, galley, color);
}

pub fn clock(ms: u32) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod readable_tests {
    use super::*;

    #[test]
    fn dark_highlights_are_lifted() {
        let base = Color32::from_rgb(10, 12, 20);
        assert!(readable(Color32::BLACK, base).r() > 100);
        let fine = Color32::from_rgb(255, 210, 140);
        assert_eq!(readable(fine, base), fine);
        assert!(readable(Color32::WHITE, Color32::from_rgb(232, 236, 246)).r() < 140);
    }
}
