//! Software frame for UpdateLayeredWindow. Swap red and blue at paint
//! creation so tiny-skia writes premultiplied BGRA directly into the DIB.
use super::*;
use crate::HALF;
use tiny_skia::{PathBuilder, PixmapMut};
use whip_the_clanker::{Canvas, Whip};

fn paint(r: u8, g: u8, b: u8, a: u8) -> Paint<'static> {
    let mut ink = Paint::default();
    ink.set_color_rgba8(b, g, r, a);
    ink
}

struct Frame<'a, 'b> {
    pixels: &'a mut PixmapMut<'b>,
    transform: Transform,
}
impl Frame<'_, '_> {
    fn line(&mut self, path: &Path, width: f32, ink: Paint<'_>) {
        self.pixels.stroke_path(
            path,
            &ink,
            &Stroke {
                width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            },
            self.transform,
            None,
        );
    }
}
impl Canvas for Frame<'_, '_> {
    fn segment(&mut self, a: Point, b: Point, width: f32, handle: bool) {
        let mut path = PathBuilder::new();
        path.move_to(a.0, a.1);
        path.line_to(b.0, b.1);
        let Some(path) = path.finish() else { return };
        self.line(&path, width + 2., paint(42, 21, 29, 255));
        self.line(
            &path,
            width,
            if handle {
                paint(163, 69, 33, 255)
            } else {
                paint(241, 154, 76, 255)
            },
        );
        if handle {
            let mut bands = PathBuilder::new();
            let dx = b.0 - a.0;
            let dy = b.1 - a.1;
            for t in [0.1, 0.3, 0.5, 0.7, 0.9] {
                let Point(x, y) = a.offset(t * dx, t * dy);
                bands.move_to(x - dy / 11., y + dx / 11.);
                bands.line_to(x + dy / 11., y - dx / 11.);
            }
            if let Some(path) = bands.finish() {
                self.line(&path, 2., paint(255, 215, 0, 255));
            }
        }
    }
}

pub fn draw(
    pixels: &mut PixmapMut<'_>,
    whip: &Whip,
    effects: &mut Effects,
    pointer: Point,
    now: Instant,
) {
    let dpi = pixels.width() as f32 / (2. * HALF);
    let origin = pointer.offset(-HALF, -HALF);
    pixels.fill(tiny_skia::Color::TRANSPARENT);
    let mut frame = Frame {
        pixels,
        transform: Transform::from_scale(dpi, dpi).pre_translate(-origin.0, -origin.1),
    };
    whip.draw(&mut frame);
    let Some(hit) = &effects.current else { return };
    let age = (now - hit.born).as_secs_f32();
    if age >= WORD_LIFE {
        effects.current = None;
        return;
    }
    let Point(x, y) = hit.position;
    if age < CRACK_LIFE {
        let t = age / CRACK_LIFE;
        let fade = 1. - t;
        if let Some(ring) = PathBuilder::from_circle(x, y, 6. + 46. * (1. - fade.powi(3))) {
            frame.line(
                &ring,
                2.5 * fade + 0.5,
                paint(255, 255, 255, (200. * fade) as u8),
            );
        }
        let mut rays = PathBuilder::new();
        for i in 0..10 {
            let (v, u) = (i as f32 * std::f32::consts::TAU / 10.).sin_cos();
            let outer = (12. + 30. * t) * if i % 2 == 1 { 1. } else { 0.6 };
            let inner = 4. + 14. * t;
            rays.move_to(x + u * inner, y + v * inner);
            rays.line_to(x + u * outer, y + v * outer);
        }
        if let Some(path) = rays.finish() {
            frame.line(&path, 2.2, paint(255, 236, 120, (255. * fade) as u8));
        }
    }
    let word = &effects.words[hit.index].word;
    let (scale, fade, rise) = animation(age);
    let (w, h) = word.half;
    let fit = (HALF / w.max(h)).min(1.);
    let limit = |v: f32, center: f32, extent: f32| {
        let radius = (HALF - extent * fit).max(0.);
        v.clamp(center - radius, center + radius)
    };
    let scale = scale * fit;
    frame.transform = frame
        .transform
        .pre_translate(limit(x, pointer.0, w), limit(y - rise, pointer.1, h))
        .pre_rotate(hit.angle.to_degrees())
        .pre_scale(scale, scale);
    frame.line(&word.path, 4. / scale, paint(0, 0, 0, (230. * fade) as u8));
    frame.pixels.fill_path(
        &word.path,
        &paint(255, 214, 40, (255. * fade) as u8),
        FillRule::Winding,
        frame.transform,
        None,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_frame_and_impact_are_visible_in_bgra() {
        let hand = Point(-1520., 420.);
        let whip = Whip::new(hand);
        let mut effects = Effects::new(crate::FONT).unwrap();
        let now = Instant::now();
        for side in [808, 1212] {
            let mut pix = Pixmap::new(side, side).unwrap();
            draw(&mut pix.as_mut(), &whip, &mut effects, hand, now);
            assert!(
                pix.data()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[3] > 200)
                    .count()
                    > 500
            );
            assert_eq!(&pix.data()[..4], &[0; 4]);
            effects.trigger(hand.offset(-300., -62.), now);
            draw(
                &mut pix.as_mut(),
                &whip,
                &mut effects,
                hand,
                now + std::time::Duration::from_millis(90),
            );
            assert!(pix.data().as_chunks::<4>().0.contains(&[40, 214, 255, 255]));
            effects.current = None;
        }
    }
}
