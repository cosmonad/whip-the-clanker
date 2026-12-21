//! Platform-independent simulation. Distances are logical points.
use std::time::Duration;

pub const STEP: Duration = Duration::from_nanos(8_333_333);
const LINKS: usize = 24;
const SNAP: u32 = 30;
const LINK: f32 = 240. / LINKS as f32;
const REST: f32 = 0.45 - std::f32::consts::FRAC_PI_2;
fn ease(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}
// In screen space positive y points down. Measure angles from the left.
fn extend(p: Point, angle: f32, length: f32) -> Point {
    p.offset(-length * angle.cos(), length * angle.sin())
}
fn grip(t: f32, start: (Point, f32)) -> (Point, f32) {
    let (Point(x0, y0), a0) = start;
    let keys = [
        (0., x0, y0, a0),
        (0.11, 20., -26., -2.35),
        (0.21, -22., -4., -0.25),
        (0.32, -26., 8., 0.35),
        (0.55, 0., 0., REST),
    ];
    for pair in keys.windows(2) {
        let [(start, x, y, a), (end, u, v, b)] = [pair[0], pair[1]];
        if t <= end {
            let f = ease((t - start) / (end - start));
            return (Point(x + (u - x) * f, y + (v - y) * f), a + (b - a) * f);
        }
    }
    (Point::default(), REST)
}
const END: u32 = 66;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point(pub f32, pub f32);

impl Point {
    pub fn offset(self, x: f32, y: f32) -> Self {
        Self(self.0 + x, self.1 + y)
    }
}

#[derive(Default)]
pub struct Config {
    pub windowed: bool,
    pub muted: bool,
    pub keep_cursor: bool,
}

#[derive(Default, Clone)]
pub struct Input {
    pub position: Point,
    pub down: bool,
    pub pressed: bool,
}

pub trait Canvas {
    fn segment(&mut self, a: Point, b: Point, width: f32, handle: bool);
}

pub struct Whip {
    nodes: [Point; LINKS + 1],
    previous: [Point; LINKS + 1],
    hand: Point,
    base: Point,
    initial: [f32; LINKS],
    age: u32,
    held: bool,
    pending: bool,
    start_grip: (Point, f32),
    remainder: Duration,
    quiet: u32,
    impact: Point,
}

impl Whip {
    pub fn new(hand: Point) -> Self {
        let nodes = std::array::from_fn(|i| extend(hand, REST, 44.).offset(0., i as f32 * LINK));
        Self {
            nodes,
            previous: nodes,
            hand,
            base: hand,
            initial: [0.; LINKS],
            age: END,
            held: false,
            pending: false,
            start_grip: (Point::default(), REST),
            remainder: Duration::ZERO,
            quiet: 0,
            impact: hand,
        }
    }
    /// Ignore a button already held when desktop tracking starts or resumes.
    pub fn sync_button(&mut self, down: bool) {
        self.held = down;
    }
    pub fn awake(&self) -> bool {
        self.quiet < 180 || self.age < END
    }

    /// Returns true once at impact. Discard long stalls after suspend.
    pub fn advance(&mut self, input: Input, elapsed: Duration) -> bool {
        // One early click survives the wind-up, even across a multi-step frame.
        self.pending |= input.pressed || input.down && !self.held;
        self.held = input.down;
        if self.pending || input.position != self.hand || self.age < END {
            self.quiet = 0;
        }
        if !self.awake() {
            return false;
        }
        self.remainder += elapsed.min(STEP * 8);
        let mut crack = false;
        while self.remainder >= STEP {
            self.remainder -= STEP;
            self.hand = input.position;
            self.step();
            if self.age == SNAP {
                self.impact = self.nodes[LINKS];
                crack = true;
            }
        }
        crack
    }
    fn step(&mut self) {
        if self.pending && self.age >= SNAP {
            self.pending = false;
            // Resume from the actual follow-through pose to avoid a handle jump.
            self.start_grip = grip(self.age as f32 / 120., self.start_grip);
            for (angle, line) in self.initial.iter_mut().zip(self.nodes.windows(2)) {
                let a = (line[1].1 - line[0].1).atan2(line[0].0 - line[1].0);
                *angle = REST + 0.15 + (a - REST - 0.15).rem_euclid(std::f32::consts::TAU);
            }
            self.age = 0;
        }
        self.age = (self.age + 1).min(END);
        self.quiet += 1;
        let t = self.age as f32 / 120.;
        let (offset, angle) = grip(t, self.start_grip);
        self.base = self.hand.offset(offset.0, offset.1);
        self.nodes[0] = extend(self.base, angle, 44.);
        if self.age <= SNAP {
            use std::f32::consts::{PI, TAU};
            let back = PI + 0.6;
            let u = ((t - 0.11) / 0.14).clamp(0., 1.);
            let overhead = back + (1.5 * PI - 0.15 - back) * ease(u * 1.4);
            let width = 0.75 - 0.55 * u;
            let front = u.powf(1.7) * (1. + width);
            for (i, &start) in self.initial.iter().enumerate() {
                let fraction = (i as f32 + 0.5) / LINKS as f32;
                let direction = if t < 0.11 {
                    start + (back - start) * ease(t / 0.11 * 1.8 - 0.8 * fraction)
                } else {
                    overhead + (TAU - 0.25 - overhead) * ease((front - fraction) / width)
                };
                let next = extend(self.nodes[i], direction, LINK);
                let old = self.nodes[i + 1];
                self.previous[i + 1] = next.offset((old.0 - next.0) * 0.3, (old.1 - next.1) * 0.3);
                self.nodes[i + 1] = next;
            }
            return;
        }
        for i in 1..=LINKS {
            let p = self.nodes[i];
            let old = self.previous[i];
            self.previous[i] = p;
            self.nodes[i] = p.offset((p.0 - old.0) * 0.966, (p.1 - old.1) * 0.966 + 0.14);
        }
        for _ in 0..6 {
            for i in 1..=LINKS {
                let Point(x, y) = self.nodes[i - 1];
                let Point(a, b) = self.nodes[i];
                let (dx, dy) = (a - x, b - y);
                let len = (dx * dx + dy * dy).sqrt().max(0.001);
                let fix = (len - LINK) / len * if i == 1 { 1. } else { 0.5 };
                if i > 1 {
                    self.nodes[i - 1] = Point(x + fix * dx, y + fix * dy);
                }
                self.nodes[i] = Point(a - fix * dx, b - fix * dy);
            }
        }
        // Bound stretch even after a teleport between monitors.
        for i in 1..=LINKS {
            let p = self.nodes[i - 1];
            let q = self.nodes[i];
            let (x, y) = (q.0 - p.0, q.1 - p.1);
            let scale = (LINK + 0.2) / (x * x + y * y).sqrt().max(LINK + 0.2);
            self.nodes[i] = p.offset(x * scale, y * scale);
        }
    }
    pub fn draw(&self, c: &mut impl Canvas) {
        for (i, p) in self.nodes.windows(2).enumerate() {
            c.segment(p[0], p[1], 5. - i as f32 * 0.16, false);
        }
        c.segment(self.base, self.nodes[0], 9., true);
    }
    pub fn impact(&self) -> Point {
        self.impact
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resuming_with_button_held_waits_for_a_new_press() {
        let mut whip = Whip::new(Point::default());
        whip.sync_button(true);
        for _ in 0..SNAP {
            assert!(!whip.advance(
                Input {
                    down: true,
                    ..Default::default()
                },
                STEP
            ));
        }
        whip.advance(Input::default(), STEP);
        whip.advance(
            Input {
                down: true,
                ..Default::default()
            },
            STEP,
        );
        assert_eq!(whip.age, 1);
    }

    #[test]
    fn hold_only_cracks_once_and_sleeps() {
        let mut w = Whip::new(Point::default());
        let hits = (0..400)
            .filter(|_| {
                w.advance(
                    Input {
                        down: true,
                        ..Default::default()
                    },
                    STEP,
                )
            })
            .count();
        assert_eq!(hits, 1);
        assert!(!w.awake());
        w.advance(Input::default(), STEP);
        w.advance(
            Input {
                pressed: true,
                ..Default::default()
            },
            STEP,
        );
        assert!(w.awake());
    }
    #[test]
    fn rapid_clicks_chain_at_impact_and_buffer_only_one() {
        let mut whip = Whip::new(Point::default());
        let mut hits = Vec::new();
        for frame in 1..=150 {
            let pressed = matches!(frame, 1 | 8 | 12 | 61);
            if whip.advance(
                Input {
                    pressed,
                    ..Default::default()
                },
                STEP,
            ) {
                hits.push(frame);
                assert!(whip.impact().0 < -298.);
            }
        }
        assert_eq!(hits, [30, 60, 90]);
    }

    #[test]
    fn early_click_survives_a_frame_that_crosses_impact() {
        let mut whip = Whip::new(Point::default());
        for frame in 0..28 {
            whip.advance(
                Input {
                    pressed: frame == 0,
                    ..Default::default()
                },
                STEP,
            );
        }
        assert!(whip.advance(
            Input {
                pressed: true,
                ..Default::default()
            },
            STEP * 5
        ));
        assert_eq!(whip.age, 3);
        assert!(whip.impact().0 < -298.);
    }

    #[test]
    fn loop_crosses_overhead_and_strikes_left_of_moving_cursor() {
        let mut whip = Whip::new(Point::default());
        assert!(whip.nodes[0].0 < 0. && whip.nodes[0].1 < 0.);
        let mut peak = 0_f32;
        for frame in 1..=SNAP {
            let position = Point(frame as f32 * 3., 400.);
            let hit = whip.advance(
                Input {
                    position,
                    pressed: frame == 1,
                    down: false,
                },
                STEP,
            );
            assert_eq!(hit, frame == SNAP);
            let tip = whip.nodes[LINKS];
            peak = peak.max(position.1 - tip.1);
            if frame == SNAP {
                assert!((tip.0 - position.0 + 300.).abs() < 2.);
                assert!((tip.1 - position.1 + 62.).abs() < 3.);
            }
        }
        assert!(peak > 200.);
    }
    #[test]
    fn fixed_steps_and_bounded_catchup() {
        let mut a = Whip::new(Point::default());
        let mut b = Whip::new(Point::default());
        let sample = || Input {
            position: Point(-4000., 800.),
            down: true,
            pressed: false,
        };
        a.advance(sample(), Duration::from_secs(5));
        for _ in 0..8 {
            b.advance(sample(), STEP);
        }
        assert_eq!(a.nodes, b.nodes);
        for pair in a.nodes.windows(2) {
            assert!((pair[0].0 - pair[1].0).hypot(pair[0].1 - pair[1].1) < LINK + 0.21);
        }
    }
}

#[cfg(test)]
mod performance {
    use super::*;
    use std::{hint::black_box, time::Instant};

    #[test]
    #[ignore = "manual simulation timing, run with rustc --edition 2024 -O --test src/lib.rs"]
    fn moving_pointer() {
        let mut whip = Whip::new(Point::default());
        let start = Instant::now();
        for i in 0..120_000 {
            let x = (i % 600) as f32;
            let position = Point((300. - x).abs(), 90.);
            black_box(whip.advance(
                Input {
                    position,
                    down: i % 120 == 0,
                    pressed: false,
                },
                STEP,
            ));
            black_box(&whip);
        }
        println!("120000 moving steps: {:?}", start.elapsed());
    }
}
