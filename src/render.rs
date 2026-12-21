use eframe::egui::{self, Color32 as Color, Pos2, Stroke, Vec2};
use whip_the_clanker::{Canvas, Point};

pub struct Ink(pub egui::Painter, pub Vec2);
impl Ink {
    fn pos(&self, p: Point) -> Pos2 {
        egui::pos2(p.0, p.1) + self.1
    }
}
impl Canvas for Ink {
    fn segment(&mut self, a: Point, b: Point, width: f32, handle: bool) {
        let line = [self.pos(a), self.pos(b)];
        let leather = if handle {
            Color::from_rgb(163, 69, 33)
        } else {
            Color::from_rgb(241, 154, 76)
        };
        self.0
            .line_segment(line, Stroke::new(width + 2., Color::from_rgb(42, 21, 29)));
        self.0.line_segment(line, Stroke::new(width, leather));
        if handle {
            for t in [0.1, 0.3, 0.5, 0.7, 0.9] {
                let center = line[0].lerp(line[1], t);
                let cross = (line[1] - line[0]).normalized().rot90() * 4.;
                self.0.line_segment(
                    [center - cross, center + cross],
                    Stroke::new(2_f32, Color::GOLD),
                );
            }
        }
    }
}
