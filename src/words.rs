//! Comic captions adapted from the original Windows renderer.
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::time::Instant;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};
use whip_the_clanker::Point;
pub const CRACK_LIFE: f32 = 0.45; // shock ring + starburst, seconds
/// The comic word: pops in, stays fully readable, then fades over the last part.
pub const WORD_LIFE: f32 = 0.75;
const WORD_FADE: f32 = 0.3; // seconds of fade at the end of WORD_LIFE
const WORD_POP: f32 = 0.075; // seconds to pop to full size
use crate::labels::CRACK_WORDS;
const WORD_PX: f32 = 46.0;
const WORD_MAX_SCALE: f32 = 1.2;
struct Word {
    path: Path,
    half: (f32, f32), // half-extents at the biggest pop size, tilt and outline included
}

/// Glyph outlines -> one tiny-skia path, centred on its bounding box, slanted
/// like a synthetic italic.
fn word_path(font: &[u8], text: &str) -> Option<Word> {
    struct Sink<'a> {
        pb: &'a mut PathBuilder,
        x: f32,
        k: f32,
    }
    impl Sink<'_> {
        fn pt(&self, x: f32, y: f32) -> (f32, f32) {
            let (x, y) = (self.x + x * self.k, -y * self.k);
            (x - 0.2 * y, y) // oblique
        }
    }
    impl ttf_parser::OutlineBuilder for Sink<'_> {
        fn move_to(&mut self, x: f32, y: f32) {
            let p = self.pt(x, y);
            self.pb.move_to(p.0, p.1);
        }
        fn line_to(&mut self, x: f32, y: f32) {
            let p = self.pt(x, y);
            self.pb.line_to(p.0, p.1);
        }
        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
            let (a, b) = (self.pt(x1, y1), self.pt(x, y));
            self.pb.quad_to(a.0, a.1, b.0, b.1);
        }
        fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
            let (a, b, c) = (self.pt(x1, y1), self.pt(x2, y2), self.pt(x, y));
            self.pb.cubic_to(a.0, a.1, b.0, b.1, c.0, c.1);
        }
        fn close(&mut self) {
            self.pb.close();
        }
    }

    let face = ttf_parser::Face::parse(font, 0).ok()?;
    let k = WORD_PX / face.units_per_em() as f32;
    let mut pb = PathBuilder::new();
    let mut x = 0.0;
    for ch in text.chars() {
        let g = face.glyph_index(ch)?;
        face.outline_glyph(g, &mut Sink { pb: &mut pb, x, k });
        x += face.glyph_hor_advance(g).unwrap_or(0) as f32 * k;
    }
    let path = pb.finish()?;
    let b = path.bounds();
    let path = path.transform(Transform::from_translate(
        -(b.left() + b.right()) / 2.0,
        -(b.top() + b.bottom()) / 2.0,
    ))?;
    let tilt = 12f32.to_radians().sin();
    let (w2, h2) = (b.width() / 2.0, b.height() / 2.0);
    let half = (
        (w2 + h2 * tilt) * WORD_MAX_SCALE + 4.0,
        (h2 + w2 * tilt) * WORD_MAX_SCALE + 4.0,
    );
    Some(Word { path, half })
}

const RES: f32 = 2.;
impl Word {
    fn rasterize(&self) -> Pixmap {
        let bounds = self.path.bounds();
        let mut pix = Pixmap::new(
            ((bounds.width() + 8.) * RES).ceil() as u32,
            ((bounds.height() + 8.) * RES).ceil() as u32,
        )
        .unwrap();
        let transform = Transform::from_row(
            RES,
            0.,
            0.,
            RES,
            pix.width() as f32 * 0.5,
            pix.height() as f32 * 0.5,
        );
        let mut paint = Paint::default();
        paint.set_color_rgba8(0, 0, 0, 230);
        let stroke = Stroke {
            width: 4. / WORD_MAX_SCALE,
            line_join: LineJoin::Round,
            line_cap: LineCap::Round,
            ..Default::default()
        };
        pix.stroke_path(&self.path, &paint, &stroke, transform, None);
        paint.set_color_rgba8(255, 214, 40, 255);
        pix.fill_path(&self.path, &paint, FillRule::Winding, transform, None);
        pix
    }
}

struct Caption {
    word: Word,
    texture: Option<egui::TextureHandle>,
}
struct Hit {
    position: Point,
    born: Instant,
    index: usize,
    angle: f32,
}
pub struct Effects {
    words: Vec<Caption>,
    current: Option<Hit>,
}

fn animation(age: f32) -> (f32, f32, f32) {
    let t = (age / WORD_LIFE).min(1.);
    let fade = ((WORD_LIFE - age) / WORD_FADE).clamp(0., 1.);
    let scale = 0.6 + (WORD_MAX_SCALE - 0.6) * (age / WORD_POP).min(1.) - 0.15 * (t - 0.3).max(0.);
    (scale, fade, WORD_PX * 0.95 + 20. * t)
}

impl Effects {
    pub fn new(font: &[u8]) -> Result<Self, String> {
        let words = CRACK_WORDS
            .iter()
            .map(|text| {
                let word =
                    word_path(font, text).ok_or_else(|| format!("cannot render {text:?}"))?;
                Ok(Caption {
                    word,
                    texture: None,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self {
            words,
            current: None,
        })
    }
    #[cfg(not(windows))]
    pub fn clear(&mut self) {
        self.current = None;
    }
    pub fn trigger(&mut self, position: Point, now: Instant) {
        self.current = Some(Hit {
            position,
            born: now,
            index: fastrand::usize(..self.words.len()),
            angle: (24. * fastrand::f32() - 12.).to_radians(),
        });
    }
    pub fn draw(&mut self, p: &egui::Painter, offset: Vec2, now: Instant) {
        let Some(hit) = &self.current else { return };
        let age = (now - hit.born).as_secs_f32();
        if age >= WORD_LIFE {
            self.current = None;
            return;
        }
        let center = egui::pos2(hit.position.0, hit.position.1) + offset;
        if age < CRACK_LIFE {
            burst(p, center, age / CRACK_LIFE);
        }
        let caption = &mut self.words[hit.index];
        let texture = caption.texture.get_or_insert_with(|| {
            let pix = caption.word.rasterize();
            let image = egui::ColorImage::from_rgba_premultiplied(
                [pix.width() as usize, pix.height() as usize],
                pix.data(),
            );
            p.ctx()
                .load_texture(CRACK_WORDS[hit.index], image, egui::TextureOptions::LINEAR)
        });
        let (scale, fade, rise) = animation(age);
        let clip = p.clip_rect();
        let (w, h) = caption.word.half;
        let fit = (clip.width() / (2. * w))
            .min(clip.height() / (2. * h))
            .min(1.);
        let margin = (Vec2::new(w, h) * fit).min(clip.size() * 0.5);
        let anchor = clip.center()
            + (center - Vec2::new(0., rise) - clip.center())
                .clamp(margin - clip.size() * 0.5, clip.size() * 0.5 - margin);
        let rect = Rect::from_center_size(anchor, texture.size_vec2() * (scale * fit / RES));
        let mut mesh = egui::Mesh::with_texture(texture.id());
        mesh.add_rect_with_uv(
            rect,
            Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
            Color32::WHITE.gamma_multiply(fade),
        );
        mesh.rotate(egui::emath::Rot2::from_angle(hit.angle), anchor);
        p.add(mesh);
    }
}

fn burst(p: &egui::Painter, center: Pos2, t: f32) {
    let fade = 1. - t;
    p.circle_stroke(
        center,
        6. + 46. * (1. - fade.powi(3)),
        egui::Stroke::new(
            2.5 * fade + 0.5,
            Color32::from_white_alpha((200. * fade) as u8),
        ),
    );
    for i in 0..10 {
        let dir = Vec2::angled(i as f32 * std::f32::consts::TAU / 10.);
        let outer = (12. + 30. * t) * if i % 2 == 1 { 1. } else { 0.6 };
        p.line_segment(
            [center + dir * (4. + 14. * t), center + dir * outer],
            egui::Stroke::new(
                2.2_f32,
                Color32::from_rgb(255, 236, 120).gamma_multiply(fade),
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pop_hold_and_fade() {
        assert_eq!(animation(0.), (0.6, 1., 43.7));
        assert_eq!(animation(0.075).0, 1.2);
        assert_eq!(animation(0.45).1, 1.);
        assert!((animation(0.60).1 - 0.5).abs() < 0.001);
        assert_eq!(animation(0.75).1, 0.);
        assert_eq!(animation(0.75).2, 63.7);
    }

    #[test]
    fn every_caption_has_ink_and_clear_edges() {
        assert_eq!(CRACK_WORDS.len(), 30);
        for text in CRACK_WORDS {
            let word = word_path(crate::FONT, text).unwrap();
            let image = word.rasterize();
            assert!(
                image
                    .pixels()
                    .iter()
                    .any(|p| p.red() == 255 && p.green() == 214)
            );
            assert!(
                image
                    .pixels()
                    .iter()
                    .any(|p| p.red() == 0 && p.alpha() > 200)
            );
            for row in image.pixels().chunks_exact(image.width() as usize) {
                assert_eq!(row[0].alpha(), 0);
                assert_eq!(row.last().unwrap().alpha(), 0);
            }
        }
    }
}

#[cfg(any(windows, test))]
pub mod dib;
