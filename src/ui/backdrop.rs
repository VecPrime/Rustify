//! The user's own picture or GIF behind the glass, plus a blurred copy for the panels.
use super::theme;
use crate::cache::dominant_color;
use eframe::egui::{self, pos2, Color32, ColorImage, Rect, TextureHandle, TextureOptions, Ui};
use image::{AnimationDecoder, DynamicImage, ImageReader};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

/// Memory allowed for the frames of one animated background.
const GIF_BUDGET: usize = 24 * 1024 * 1024;

struct Frame {
    sharp: ColorImage,
    frosted: ColorImage,
    delay: f32,
}

struct Picture {
    frames: Vec<Frame>,
    accent: Color32,
}

fn color_image(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

fn prepare(img: DynamicImage, side: u32, blur: u8, delay: f32) -> Frame {
    let mut sharp = if img.width() > side || img.height() > side {
        img.thumbnail(side, side)
    } else {
        img
    };
    if blur > 0 {
        // blurring a smaller copy looks the same and is far quicker
        sharp = sharp.thumbnail(640, 640).blur(f32::from(blur) * 0.45);
    }
    let frosted = sharp.thumbnail(144, 144).blur(3.0).to_rgba8();
    Frame {
        sharp: color_image(&sharp.to_rgba8()),
        frosted: color_image(&frosted),
        delay,
    }
}

fn read(path: &Path, blur: u8) -> anyhow::Result<Picture> {
    anyhow::ensure!(
        std::fs::metadata(path)?.len() < 80 * 1024 * 1024,
        "that file is over 80 MB"
    );
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    let format = reader.format();
    let (w, h) = reader.into_dimensions()?;
    anyhow::ensure!(
        u64::from(w) * u64::from(h) < 40_000_000,
        "that picture is too large"
    );
    let mut frames = Vec::new();
    let accent;
    if format == Some(image::ImageFormat::Gif) {
        let open = || -> anyhow::Result<_> {
            Ok(image::codecs::gif::GifDecoder::new(BufReader::new(
                std::fs::File::open(path)?,
            ))?)
        };
        // Count first, so a long GIF keeps its whole loop by dropping frames evenly.
        let count = open()?.into_frames().take_while(Result::is_ok).count().max(1);
        let side = 720u32;
        let scale = (f64::from(side) / f64::from(w.max(h))).min(1.0);
        let bytes = (f64::from(w) * scale * f64::from(h) * scale) as usize * 4;
        let keep = (GIF_BUDGET / bytes.max(1)).clamp(2, 240);
        let step = count.div_ceil(keep).max(1);
        let mut delay = 0.0;
        let mut pending = None;
        for (i, frame) in open()?.into_frames().enumerate() {
            let Ok(frame) = frame else { break };
            let (n, d) = frame.delay().numer_denom_ms();
            let ms = n as f32 / d.max(1) as f32;
            if i % step == 0 {
                if let Some(img) = pending.take() {
                    frames.push(prepare(img, side, blur, delay));
                    delay = 0.0;
                }
                pending = Some(DynamicImage::ImageRgba8(frame.into_buffer()));
            }
            delay += ms.max(20.0) / 1000.0;
        }
        if let Some(img) = pending {
            frames.push(prepare(img, side, blur, delay));
        }
        anyhow::ensure!(!frames.is_empty(), "that GIF has no frames");
        let first = ImageReader::open(path)?.with_guessed_format()?.decode()?;
        accent = dominant_color(first.thumbnail(200, 200).to_rgba8().as_raw());
    } else {
        let img = ImageReader::open(path)?.with_guessed_format()?.decode()?;
        accent = dominant_color(img.thumbnail(200, 200).to_rgba8().as_raw());
        frames.push(prepare(img, 1920, blur, 0.0));
    }
    Ok(Picture {
        frames,
        accent: Color32::from_rgb(accent[0], accent[1], accent[2]),
    })
}

#[derive(Default)]
pub struct Backdrop {
    wanted: Option<(PathBuf, u8)>,
    loading: Option<mpsc::Receiver<Result<Picture, String>>>,
    picture: Option<Picture>,
    textures: Option<(TextureHandle, TextureHandle)>,
    frame: usize,
    next_at: f64,
    fade_from: f64,
    /// Kept while the picture itself is let go.
    accent: Option<Color32>,
}

impl Backdrop {
    pub fn accent(&self) -> Option<Color32> {
        self.accent
    }

    /// Lets go of the decoded picture; `set` brings it back.
    pub fn release(&mut self) {
        self.wanted = None;
        self.loading = None;
        self.picture = None;
        self.textures = None;
    }

    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }

    /// Memory held by the decoded picture or GIF.
    pub fn bytes(&self) -> usize {
        let size = |i: &ColorImage| i.pixels().len() * 4;
        self.picture.as_ref().map_or(0, |p| {
            p.frames
                .iter()
                .map(|f| size(&f.sharp) + size(&f.frosted))
                .sum()
        })
    }

    pub fn frames(&self) -> usize {
        self.picture.as_ref().map_or(0, |p| p.frames.len())
    }

    /// Starts (or drops) the background; decoding happens off the UI thread.
    pub fn set(&mut self, ctx: &egui::Context, path: Option<&Path>, blur: u8) {
        let wanted = path.map(|p| (p.to_path_buf(), blur));
        if wanted == self.wanted {
            return;
        }
        if self.wanted.as_ref().map(|w| &w.0) != wanted.as_ref().map(|w| &w.0) {
            self.picture = None;
            self.textures = None;
        }
        if wanted.is_none() {
            self.accent = None;
        }
        self.wanted = wanted.clone();
        self.loading = wanted.map(|(path, blur)| {
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(read(&path, blur).map_err(|e| format!("{e:#}")));
                ctx.request_repaint();
            });
            rx
        });
    }

    fn upload(&mut self, ctx: &egui::Context) {
        let Some(frame) = self
            .picture
            .as_ref()
            .and_then(|p| p.frames.get(self.frame))
        else {
            return;
        };
        match &mut self.textures {
            Some((sharp, frosted)) => {
                sharp.set(frame.sharp.clone(), TextureOptions::LINEAR);
                frosted.set(frame.frosted.clone(), TextureOptions::LINEAR);
            }
            None => {
                self.textures = Some((
                    ctx.load_texture("backdrop", frame.sharp.clone(), TextureOptions::LINEAR),
                    ctx.load_texture("frost", frame.frosted.clone(), TextureOptions::LINEAR),
                ));
            }
        }
    }

    /// Paints the picture (cover-fitted) and publishes the frosted copy. Returns an error
    /// message once if the file couldn't be read.
    pub fn paint(&mut self, ui: &Ui, rect: Rect, dim: u8) -> Option<String> {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let mut error = None;
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(Ok(picture)) => {
                    self.loading = None;
                    self.accent = Some(picture.accent);
                    self.picture = Some(picture);
                    self.frame = 0;
                    if self.textures.is_none() {
                        self.fade_from = now;
                    }
                    self.upload(&ctx);
                    self.next_at = now;
                    // a still picture now lives in the texture; no need for a second copy
                    if let Some(p) = &mut self.picture {
                        if p.frames.len() == 1 {
                            p.frames = Vec::new();
                        }
                    }
                }
                Ok(Err(e)) => {
                    self.loading = None;
                    error = Some(format!("Couldn't use that background: {e}"));
                }
                Err(mpsc::TryRecvError::Disconnected) => self.loading = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        // animate only while someone is looking at the window
        let watching = ctx.input(|i| {
            i.viewport().focused.unwrap_or(true) && !i.viewport().minimized.unwrap_or(false)
        });
        if watching && self.frames() > 1 {
            if now >= self.next_at {
                self.frame = (self.frame + 1) % self.frames();
                self.upload(&ctx);
                let delay = self
                    .picture
                    .as_ref()
                    .map_or(0.1, |p| p.frames[self.frame].delay);
                self.next_at = now + f64::from(delay);
            }
            ctx.request_repaint_after(Duration::from_secs_f64((self.next_at - now).max(0.02)));
        }
        let Some((sharp, frosted)) = &self.textures else {
            ctx.data_mut(|d| d.remove::<theme::Frost>(egui::Id::unique("frost")));
            return error;
        };
        let size = sharp.resolution_vec2();
        let scale = (rect.width() / size.x).max(rect.height() / size.y);
        let visible = rect.size() / (size * scale);
        let uv = Rect::from_center_size(pos2(0.5, 0.5), visible);
        let fade = super::motion::progress((now - self.fade_from) as f32, 0.7);
        if fade < 1.0 {
            ctx.request_repaint();
        }
        egui::Image::new(sharp)
            .uv(uv)
            .tint(Color32::WHITE.gamma_multiply(fade))
            .paint_at(ui, rect);
        ui.painter().rect_filled(
            rect,
            0.0,
            theme::alpha(theme::base(), f32::from(dim.min(80)) / 100.0),
        );
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("frost"),
                theme::Frost {
                    texture: frosted.id(),
                    screen: rect,
                    uv,
                },
            )
        });
        error
    }
}
