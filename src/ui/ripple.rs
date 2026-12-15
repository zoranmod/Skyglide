//! A stationary seam surface and a small moving cursor surface. All distances here are logical
//! pixels. Rendering never holds up the pointer or decides when to cross.
mod arrow;
#[cfg(test)]
mod artwork;
mod filament;
mod trail;
use crate::engine::{Cue, Engine, Side};
use std::time::Instant;
use trail::Trail;

// Both half-arrows can reach 280 points plus a halo. Leave room for the
// signed tangent, wings and the 24-point contact offset on steep approaches.
const DEPTH: i32 = 304;
const SPAN: i32 = 832;
const DURATION: f32 = 0.324;
const CLOSE: f32 = 0.130;

// Edge-relative axis, unit length on straight paths. Compress the normal component instead
// of clipping a slope at steep angles. The tangent stays signed.
#[derive(Clone, Copy, Debug)]
struct Axis {
    inward: f32,
    along: f32,
}
impl Default for Axis {
    fn default() -> Self {
        Self {
            inward: 1.,
            along: 0.,
        }
    }
}
impl Axis {
    fn new(normal: f32, tangent: f32) -> Self {
        let len = normal.hypot(tangent);
        if len < f32::EPSILON {
            return Self::default();
        }
        Self {
            inward: normal.abs() / len,
            along: tangent / len,
        }
    }
}

// Integrate only at paint time. The same displacement in one trackpad
// event or a batch of raw mouse samples produces the same impulse.
#[derive(Clone, Copy, Default)]
struct Motion {
    speed: f32,
    // A clock independent of the transfer threshold, also used at rest.
    contact_ms: Option<f32>,
    energy: f32,
    offset: f32,
    axis: Axis,
}
impl Motion {
    fn reach(self) -> f32 {
        105. + 175. * self.energy
    }

    fn step(&mut self, seconds: f32, distance: f32, dy: f32) {
        if seconds <= 0. {
            return;
        }
        let velocity = (distance / seconds).min(2400.);
        let previous = self.speed;
        self.speed += (velocity - previous) * (1. - (-seconds / 0.035).exp());
        let acceleration = ((self.speed - previous) / seconds / 12000.).clamp(0., 1.);
        let impact = ((self.speed - 100.) / 1400. + 0.14 * acceleration).clamp(0., 1.);
        let decay = if impact > self.energy { 0.023 } else { 0.095 };
        self.energy += (impact - self.energy) * (1. - (-seconds / decay).exp());
        self.offset += (dy.clamp(-24., 24.) - self.offset) * (1. - (-seconds / 0.028).exp());
    }
}

pub struct Animation {
    pub cue: Cue,
    pressure: Option<f32>,
    motion: Motion,
    trail: Trail,
    follow: Option<Box<filament::Filament>>,
    instant_exit: bool,
    travel: [u64; 2],
    approach: f32,
    start: Instant,
    clock: Instant,
}
impl Animation {
    pub fn next(engine: &mut Engine, current: Option<&Self>) -> Option<Self> {
        let (cue, pressure) = if let Some(cue) = engine.cue.take() {
            (cue, None)
        } else {
            let (cue, _) = engine.pressure()?;
            if current.is_some_and(|a| a.pressure.is_some() && a.cue == cue) {
                return None;
            }
            (cue, Some(0.12))
        };
        let mut motion = Motion::default();
        let push = current.filter(|a| a.pressure.is_some() && a.cue.side == cue.side);
        if pressure.is_none() && !cue.arriving {
            if let Some(a) = push {
                motion = a.motion;
                // The release is already centered on the final point of contact.
                motion.offset = 0.;
                motion.contact_ms = None;
            }
        }
        if !cue.arriving {
            let (n, tangent) = engine.wave_push(cue.side);
            motion.axis = Axis::new(n, tangent);
        }
        let now = Instant::now();
        Some(Self {
            cue,
            pressure,
            motion,
            trail: Trail::default(),
            follow: None,
            instant_exit: !cue.arriving && pressure.is_none() && push.is_none(),
            travel: engine.wave_axes(),
            approach: engine.approach_speed(),
            start: now,
            clock: now,
        })
    }
    pub fn companion(&self) -> Option<Self> {
        self.cue.arriving.then(|| Self {
            cue: self.cue,
            pressure: None,
            motion: self.motion,
            trail: Trail::default(),
            follow: Some(Box::new(filament::Filament::new(
                self.cue.point,
                self.cue.side,
            ))),
            instant_exit: false,
            travel: self.travel,
            approach: self.approach,
            start: self.start,
            clock: self.start,
        })
    }
    pub fn surface(&self, mut fx: Ripple) -> Ripple {
        if self.follow.is_some() {
            fx = fx.following();
        }
        fx
    }
    pub fn restful_frame_pending(&self, engine: &Engine) -> bool {
        self.pressure.is_some() && engine.resting(self.cue) && self.clock.elapsed().as_millis() < 38
    }
    pub fn frame(&mut self, fx: &mut Ripple, buf: &mut [u8], engine: &Engine) -> bool {
        let now = Instant::now();
        let dt = now.duration_since(self.clock).as_secs_f32();
        let elapsed = now.duration_since(self.start).as_secs_f32();
        self.clock = now;
        if self.pressure.is_some() {
            let (n, tangent) = engine.wave_push(self.cue.side);
            self.motion.axis = Axis::new(n, tangent);
            if let Some(point) = engine.pressure_contact(self.cue) {
                fx.cue.point = point;
            }
        }
        let travel = engine.wave_axes();
        let factor = fx.pixels_per_coord / fx.scale;
        if self.approach > 0. {
            self.motion.speed = self.approach * factor;
            self.motion.energy = self
                .motion
                .energy
                .max(((self.motion.speed - 100.) / 1400.).clamp(0., 1.));
            self.approach = 0.;
        }
        if self.pressure.is_some() || self.cue.arriving {
            let [x, y] = [0, 1].map(|i| travel[i].wrapping_sub(self.travel[i]) as f32 * factor);
            let prior = self.motion.energy;
            let shift = if self.cue.arriving {
                0.
            } else {
                engine
                    .wave_sample(self.cue.side)
                    .1
                    .saturating_sub(self.cue.side.along(fx.cue.point)) as f32
                    * factor
            };
            self.motion.step(dt, x.hypot(y), shift);
            if self.cue.arriving || elapsed < 0.09 {
                self.motion.energy = self.motion.energy.max(prior)
            }
            self.travel = travel;
        }
        if let Some(f) = &mut self.follow {
            f.limit = 74. + 146. * self.motion.energy;
            return engine
                .arrival_point()
                .is_some_and(|p| f.frame(fx, buf, elapsed * 1000., p));
        }
        let Some(strength) = &mut self.pressure else {
            if self.cue.arriving {
                let Some(point) = engine.arrival_path_point(self.cue.point) else {
                    return false;
                };
                return self.trail.frame(*fx, buf, elapsed, point, self.motion);
            }
            // No pressure preview when resistance is off. Show the final
            // part of the approach without delaying the actual handoff.
            let elapsed = if self.instant_exit {
                elapsed * 1.65 - 0.084
            } else {
                elapsed
            };
            return fx.release(buf, elapsed, self.motion);
        };
        let resting = engine.resting(self.cue);
        self.motion.contact_ms = Some(elapsed * 1000.);
        let target = engine
            .pressure()
            .filter(|(cue, _)| *cue == self.cue)
            .map_or(if resting { 0.34 } else { 0. }, |(_, fraction)| {
                0.48 + 0.52 * fraction
            });
        let tau = if target == 0. { 0.036 } else { 0.018 };
        *strength += (target - *strength) * (1. - (-dt / tau).exp());
        if *strength < 0.01 {
            return false;
        }
        let mut visual = self.motion;
        if target > 0. && target <= 0.48 {
            visual.energy = visual.energy.max(0.24)
        }
        fx.press(buf, *strength, visual);
        true
    }
}

#[derive(Clone, Copy)]
pub struct Ripple {
    pub cue: Cue,
    pub w: i32,
    pub h: i32,
    scale: f32,
    // Windows supplies screen pixels. Core Graphics supplies screen points.
    pixels_per_coord: f32,
    mac_color: bool,
    follow: Option<crate::engine::Point>,
}
impl Ripple {
    pub fn new(cue: Cue, scale: f32) -> Self {
        let (depth, span) = (DEPTH, SPAN);
        let (w, h) = if cue.side.vertical() {
            (span, depth)
        } else {
            (depth, span)
        };
        Self {
            cue,
            scale,
            pixels_per_coord: 1.,
            // The edge belongs to this screen, including return crossings.
            // Destination colour remains available to the tray status dot.
            mac_color: false,
            follow: None,
            w: (w as f32 * scale).round() as i32,
            h: (h as f32 * scale).round() as i32,
        }
    }
    #[cfg(any(target_os = "macos", test))]
    pub fn mac(cue: Cue) -> Self {
        Self {
            pixels_per_coord: 2.,
            mac_color: true,
            ..Self::new(cue, 2.)
        }
    }
    fn following(mut self) -> Self {
        self.w = (filament::SIZE as f32 * self.scale).round() as i32;
        self.h = self.w;
        self.follow = Some(self.cue.point);
        self
    }
    /// Screen coordinates. Windows uses physical pixels and AppKit uses points.
    pub fn origin(self, w: i32, h: i32) -> (i32, i32) {
        if let Some(p) = self.follow {
            return (p.x, p.y);
        }
        let p = self.cue.point;
        if self.cue.side.vertical() {
            return (
                p.x - w / 2,
                if self.cue.side == Side::Bottom {
                    p.y + 1 - h
                } else {
                    p.y
                },
            );
        }
        (
            if self.cue.side == Side::Right {
                p.x + 1 - w
            } else {
                p.x
            },
            p.y - h / 2,
        )
    }

    fn release(self, buf: &mut [u8], seconds: f32, motion: Motion) -> bool {
        if self.cue.arriving {
            if !(0.0..DURATION).contains(&seconds) {
                return false;
            }
        } else if !(-0.18..CLOSE).contains(&seconds) {
            return false;
        }
        self.arrow(buf, seconds * 1000., motion, 1., None);
        true
    }
    fn press(self, buf: &mut [u8], strength: f32, motion: Motion) {
        let p = strength.clamp(0., 1.);
        let progress = ((p - 0.48) / 0.52).clamp(0., 1.);
        let intensity = if p < 0.48 {
            p * 1.65
        } else {
            0.792 + 0.208 * progress
        };
        self.arrow(buf, (progress - 1.) * 180., motion, intensity, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Point;
    #[test]
    fn held_arrow_keeps_its_slope_in_both_renderers() {
        use crate::engine::{Route, Screen, Screens};
        use std::time::Duration;
        let route = Route {
            me: [2; 32],
            row: vec![[1; 32], [2; 32]],
            macs: vec![],
            cells: vec![],
            auto: true,
            edge_resistance: true,
            keyboard: true,
        };
        for dy in [-6, 6] {
            let mut e = Engine::new(Screens(vec![Screen {
                x: 0,
                y: 0,
                w: 1600,
                h: 900,
            }]));
            let t = Instant::now();
            let p = Point { x: 0, y: 400 };
            e.local_motion(&route, p, Point { x: -8, y: dy }, false, t);
            let cue = e.pressure().unwrap().0;
            let mut animations = [Ripple::new(cue, 1.), Ripple::mac(cue)]
                .map(|fx| (fx, Animation::next(&mut e, None).unwrap()));
            e.local_motion(
                &route,
                p,
                Point { x: -1, y: 0 },
                false,
                t + Duration::from_millis(12),
            );
            e.tick(t + Duration::from_millis(750));
            for (fx, animation) in &mut animations {
                let mut buf = vec![0; (fx.w * fx.h * 4) as usize];
                for age in [750, 1050] {
                    animation.start = Instant::now() - Duration::from_millis(age);
                    animation.clock = animation.start;
                    assert!(animation.frame(fx, &mut buf, &e));
                    // At depth 64 the centre of the light should be 48 units
                    // above or below the contact, even while the pulse moves.
                    let x = (64. * fx.scale) as i32;
                    let (mut mass, mut moment) = (0., 0.);
                    for y in 0..fx.h {
                        let alpha = buf[((y * fx.w + x) * 4 + 3) as usize] as f32;
                        mass += alpha;
                        moment += alpha * (y - fx.h / 2) as f32;
                    }
                    let centre = moment / mass / fx.scale;
                    assert!((centre + dy as f32 * 8.).abs() < 10., "centre {centre}");
                }
            }
        }
    }

    #[test]
    fn equal_pressure_still_animates_and_keeps_the_anchor() {
        for side in [Side::Left, Side::Top, Side::Right, Side::Bottom] {
            let cue = Cue {
                point: Point::default(),
                side,
                arriving: false,
            };
            for fx in [Ripple::new(cue, 1.), Ripple::mac(cue)] {
                let mut a = vec![0; (fx.w * fx.h * 4) as usize];
                let mut b = a.clone();
                let draw = |buf: &mut [u8], age| {
                    fx.press(
                        buf,
                        0.34,
                        Motion {
                            contact_ms: Some(age),
                            energy: 0.24,
                            ..Motion::default()
                        },
                    )
                };
                draw(&mut a, 950.);
                draw(&mut b, 1095.);
                let change = a
                    .iter()
                    .zip(&b)
                    .filter(|(x, y)| x.abs_diff(**y) > 12)
                    .count();
                assert!(change > 100);
                let (x, y) = match side {
                    Side::Left => (0, fx.h / 2),
                    Side::Right => (fx.w - 1, fx.h / 2),
                    Side::Top => (fx.w / 2, 0),
                    Side::Bottom => (fx.w / 2, fx.h - 1),
                };
                let i = ((y * fx.w + x) * 4 + 3) as usize;
                assert!(a[i] > 50 && b[i] > 50);
            }
        }
    }
    #[test]
    fn filtered_reach_scales_with_speed_and_positive_acceleration() {
        let run = |speed: f32, dt: f32| {
            let mut m = Motion::default();
            for _ in 0..(0.6 / dt) as u32 {
                m.step(dt, speed * dt, 0.)
            }
            m
        };
        for dt in [1. / 60., 1. / 120.] {
            let slow = run(150., dt);
            let fast = run(1650., dt);
            assert!((slow.reach() - 111.).abs() < 2.);
            assert!(fast.reach() > 278.);
            let mut ramp = run(200., dt);
            ramp.step(dt, 1600. * dt, 0.);
            assert!(ramp.energy > slow.energy);
        }
    }
    #[test]
    fn faster_push_reaches_farther_and_vertical_motion_settles() {
        let mut gentle = Motion::default();
        let mut fast = gentle;
        for _ in 0..6 {
            gentle.step(0.016, 1., 0.);
            fast.step(0.016, 22., -18.);
        }
        assert!(fast.energy > gentle.energy && fast.reach() > gentle.reach());
        assert!((-18. ..-16.).contains(&fast.offset));
        fast.step(0., 1000., 0.);
        fast.step(0.016, 1e9, -1000.);
        assert!(fast.energy <= 1. && fast.offset >= -24.);
        for _ in 0..60 {
            fast.step(0.016, 0., 0.);
        }
        assert!(fast.energy < 0.001 && fast.offset.abs() < 0.001);
    }

    #[test]
    fn impulse_survives_the_transition_from_push_to_closing_arrow() {
        let fx = Ripple::new(
            Cue {
                point: Point::default(),
                side: Side::Right,
                arriving: false,
            },
            2.,
        );
        let mut push = vec![0; (fx.w * fx.h * 4) as usize];
        let mut release = push.clone();
        let mut motion = Motion::default();
        motion.step(0.016, 24., 15.);
        fx.press(&mut push, 1., motion);
        assert!(fx.release(&mut release, 0., motion));
        assert!(push == release);
        fx.press(&mut push, 1., Motion::default());
        let glow = |b: &[u8]| {
            b.as_chunks::<4>()
                .0
                .iter()
                .map(|p| u64::from(p[3]))
                .sum::<u64>()
        };
        assert!(glow(&release) > glow(&push));
    }

    #[test]
    fn pressure_meets_the_closing_arrow_without_a_flash() {
        for side in [Side::Left, Side::Right] {
            for scale in [1., 1.25, 1.5, 2.] {
                let fx = Ripple::new(
                    Cue {
                        point: Point::default(),
                        side,
                        arriving: false,
                    },
                    scale,
                );
                let mut buf = vec![0; (fx.w * fx.h * 4) as usize];
                let mut edge = 0;
                for p in [0.2, 0.5, 0.75, 1.] {
                    fx.press(&mut buf, p, Motion::default());
                    // The lit area shrinks. Check the rising intensity at the
                    // seam rather than the integral over the old expanding wave.
                    let peak = buf.as_chunks::<4>().0.iter().map(|px| px[3]).max().unwrap();
                    assert!(peak >= edge && peak > 0);
                    edge = peak;
                }
                let mut original = buf.clone();
                assert!(fx.release(&mut original, 0., Motion::default()));
                assert!(buf == original);
                fx.press(&mut buf, 0., Motion::default());
                assert!(buf.iter().all(|&v| v == 0));
            }
        }
    }
    #[test]
    fn colour_belongs_to_the_screen_on_both_halves_and_the_filament() {
        for side in [Side::Left, Side::Top, Side::Right, Side::Bottom] {
            for arriving in [false, true] {
                let cue = Cue {
                    side,
                    arriving,
                    point: Point::default(),
                };
                let pc = Ripple::new(cue, 2.);
                let mac = Ripple::mac(cue);
                assert!(!pc.following().mac_color && mac.following().mac_color);
                let mut a = vec![0; (pc.w * pc.h * 4) as usize];
                let mut b = a.clone();
                let motion = Motion {
                    axis: Axis::new(1., -0.65),
                    ..Motion::default()
                };
                assert!(pc.release(&mut a, 0.044, motion));
                assert!(mac.release(&mut b, 0.044, motion));
                let mut tint = 0;
                for (blue, red) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
                    assert_eq!(blue[3], red[3]);
                    assert_eq!(blue[0], blue[3]);
                    assert_eq!(red[2], red[3]);
                    if blue[0] > blue[2] && red[2] > red[0] {
                        tint += 1
                    }
                }
                assert!(tint > 100);
            }
        }
    }

    #[test]
    fn wings_contract_then_unfold_without_a_second_rebound() {
        for arriving in [false, true] {
            let fx = Ripple::new(
                Cue {
                    side: Side::Left,
                    arriving,
                    point: Point::default(),
                },
                2.,
            );
            let mut buf = vec![0; (fx.w * fx.h * 4) as usize];
            let mut reach = Vec::new();
            for ms in [5., 36., 76.] {
                assert!(fx.release(&mut buf, ms / 1000., Motion::default()));
                let x = buf
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p[3] > 30)
                    .map(|(i, _)| i % fx.w as usize)
                    .max()
                    .unwrap();
                reach.push(x);
            }
            assert!(reach
                .windows(2)
                .all(|x| if arriving { x[0] < x[1] } else { x[0] > x[1] }));
            assert!(!fx.release(
                &mut buf,
                if arriving { DURATION } else { CLOSE },
                Motion::default()
            ));
        }
    }

    #[test]
    fn bounded_mirrored_overlay_at_negative_origins() {
        for arriving in [false, true] {
            let cue = Cue {
                side: Side::Left,
                arriving,
                point: Point { x: -1920, y: 200 },
            };
            let l = Ripple::new(cue, 1.25);
            let r = Ripple::new(
                Cue {
                    side: Side::Right,
                    ..cue
                },
                1.25,
            );
            let (depth, span) = (380, 1040);
            assert_eq!((l.w, l.h), (depth, span));
            assert_eq!(l.origin(l.w, l.h), (-1920, 200 - span / 2));
            assert_eq!(r.origin(r.w, r.h), (-1919 - depth, 200 - span / 2));
            let mut a = vec![0; (l.w * l.h * 4) as usize];
            let mut b = a.clone();
            assert!(l.release(&mut a, 0.07, Motion::default()));
            assert!(r.release(&mut b, 0.07, Motion::default()));
            assert!(a.iter().any(|v| *v > 100));
            for (left, right) in a
                .chunks_exact(l.w as usize * 4)
                .zip(b.chunks_exact(l.w as usize * 4))
            {
                assert!(left
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .eq(right.as_chunks::<4>().0.iter().rev()));
                assert!(left
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
            }
            assert!(!l.release(&mut a, DURATION, Motion::default()));
        }
    }
    #[test]
    #[ignore = "Local release-mode frame cost, excludes the system compositor"]
    fn measure_ripple() {
        for s in [1., 1.25, 2.] {
            let fx = Ripple::new(
                Cue {
                    point: Point::default(),
                    side: Side::Left,
                    arriving: true,
                },
                s,
            );
            let mut buf = vec![0; (fx.w * fx.h * 4) as usize];
            let start = std::time::Instant::now();
            for i in 0..1200 {
                fx.release(
                    std::hint::black_box(&mut buf),
                    (i % 20) as f32 * 0.016,
                    Motion::default(),
                );
                std::hint::black_box(&buf);
            }
            println!(
                "Scale {s}, {} bytes per surface, {:.3} ms/frame",
                buf.len(),
                start.elapsed().as_secs_f64() * 1000. / 1200.
            );
        }
    }

    #[test]
    fn vertical_wave_is_an_exact_transpose() {
        for scale in [1., 1.25, 2.] {
            for (old, new) in [(Side::Left, Side::Top), (Side::Right, Side::Bottom)] {
                let make = |side| {
                    Ripple::new(
                        Cue {
                            point: Point { x: -500, y: 400 },
                            side,
                            arriving: true,
                        },
                        scale,
                    )
                };
                let (a, b) = (make(old), make(new));
                assert_eq!((a.w, a.h), (b.h, b.w));
                assert_eq!(
                    b.origin(b.w, b.h),
                    (
                        -500 - b.w / 2,
                        if new == Side::Top { 400 } else { 401 - b.h }
                    )
                );
                let mut x = vec![0; (a.w * a.h * 4) as usize];
                let mut y = x.clone();
                a.release(&mut x, 0.035, Motion::default());
                b.release(&mut y, 0.035, Motion::default());
                for i in 0..a.w {
                    for j in 0..a.h {
                        let u = ((j * a.w + i) * 4) as usize;
                        let v = ((i * b.w + j) * 4) as usize;
                        assert_eq!(&x[u..u + 4], &y[v..v + 4]);
                    }
                }
            }
        }
    }
}
