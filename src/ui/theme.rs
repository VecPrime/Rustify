//! "Liquid Glass": soft accent-tinted light behind translucent, rim-lit panels.
use eframe::egui::{
    self, epaint, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Margin, Mesh, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, Ui,
};

pub const TEXT: Color32 = Color32::from_rgb(238, 240, 248);
pub const DIM: Color32 = Color32::from_rgb(156, 163, 184);
pub const BASE: Color32 = Color32::from_rgb(11, 13, 20);

pub fn white(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0) as u8)
}

pub fn apply(ctx: &egui::Context, accent: Color32) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        let v = &mut style.visuals;
        v.override_text_color = Some(TEXT);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = Color32::from_rgb(22, 26, 38);
        v.extreme_bg_color = white(10);
        v.selection.bg_fill = alpha(accent, 0.45);
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.hyperlink_color = accent;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(10);
        }
        v.widgets.inactive.weak_bg_fill = white(14);
        v.widgets.inactive.bg_fill = white(22);
        v.widgets.hovered.weak_bg_fill = white(30);
        v.widgets.hovered.bg_fill = white(36);
        v.widgets.active.weak_bg_fill = alpha(accent, 0.45);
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
    painter.rect_filled(rect, 0.0, BASE);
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
        alpha(Color32::from_rgb(130, 80, 240), 0.20),
    );
    blob(
        &mut mesh,
        rect.left_bottom() + vec2(w * 0.45, 0.0),
        w * 0.45,
        alpha(accent, 0.18),
    );
    painter.add(Shape::mesh(mesh));
}

/// A glass slab: faint fill, shadow, and a bright top rim.
pub fn glass_shape(painter: &egui::Painter, rect: Rect, radius: u8) {
    let r = CornerRadius::same(radius);
    painter.add(
        epaint::Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(70),
        }
        .as_shape(rect, r),
    );
    painter.rect_filled(rect, r, Color32::from_rgba_unmultiplied(26, 30, 46, 168));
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
    let color = active.unwrap_or(if response.hovered() { TEXT } else { DIM });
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
        .rect_filled(done, h / 2.0, if hover > 0.0 { accent } else { TEXT });
    ui.painter()
        .circle_filled(pos2(done.right(), rect.center().y), hover * 6.5, TEXT);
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
