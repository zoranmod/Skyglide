//! A stationary seam surface and a small moving cursor surface. All distances here are logical
//! pixels. Rendering never holds up the pointer or decides when to cross.
mod filament;
mod trail;
use super::anim::ease_out;
use crate::engine::{Cue, Engine, Side};
use std::time::Instant;
use trail::Trail;

pub const WIDTH: i32 = 96;
pub const HEIGHT: i32 = 272;
const WAVE_SCALE: f32 = 1.22;
const ARRIVAL_DEPTH: i32 = 144; // room for the slanted crest on all four edges
pub const DURATION: f32 = 0.32;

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
    energy: f32,
    offset: f32,
    axis: Axis,
}
impl Motion {
    fn depth(self) -> f32 {
        17. + 8. * self.energy
    }

    fn step(&mut self, seconds: f32, distance: f32, dy: f32) {
        if seconds <= 0. {
            return;
        }
        let velocity = (distance / seconds).min(2400.);
        let previous = self.speed;
        self.speed += (velocity - previous) * (1. - (-seconds / 0.035).exp());
        let acceleration = ((self.speed - previous) / seconds / 18000.).clamp(0., 1.);
        let impact = (self.speed / 1150. + 0.45 * acceleration).min(1.);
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
    mac_color: bool,
    travel: u64,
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
        if pressure.is_none() && !cue.arriving {
            if let Some(a) = current.filter(|a| a.pressure.is_some() && a.cue.side == cue.side) {
                motion = a.motion;
                // The release is already centered on the final point of contact.
                motion.offset = 0.;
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
            mac_color: if cue.arriving {
                cfg!(target_os = "macos")
            } else {
                engine.wave_mac
            },
            travel: engine.wave_sample(cue.side).0,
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
            mac_color: self.mac_color,
            travel: 0,
            start: self.start,
            clock: self.start,
        })
    }
    pub fn surface(&self, mut fx: Ripple) -> Ripple {
        fx.mac_color = self.mac_color;
        if self.follow.is_some() {
            fx = fx.following();
        }
        fx
    }
    pub fn frame(&mut self, fx: &mut Ripple, buf: &mut [u8], engine: &Engine) -> bool {
        let now = Instant::now();
        let dt = now.duration_since(self.clock).as_secs_f32();
        let elapsed = now.duration_since(self.start).as_secs_f32();
        self.clock = now;
        if let Some(f) = &mut self.follow {
            return engine
                .arrival_point()
                .is_some_and(|p| f.frame(fx, buf, elapsed * 1000., p));
        }
        let (travel, y) = engine.wave_sample(self.cue.side);
        if self.pressure.is_some() || self.cue.arriving {
            let delta = travel.wrapping_sub(self.travel) as f32;
            let dy = if self.cue.arriving {
                0.
            } else {
                let (n, tangent) = engine.wave_push(self.cue.side);
                self.motion.axis = Axis::new(n, tangent);
                // Move the existing small surface with the push. Only the
                // short slide since the last outward sample needs easing.
                if let Some(point) = engine.pressure_contact(self.cue) {
                    fx.cue.point = point;
                }
                y.saturating_sub(self.cue.side.along(fx.cue.point)) as f32 * fx.pixels_per_coord
                    / fx.scale
            };
            self.motion.step(dt, delta, dy);
            self.travel = travel;
        }
        let Some(strength) = &mut self.pressure else {
            if self.cue.arriving {
                let Some(point) = engine.arrival_path_point(self.cue.point) else {
                    return false;
                };
                return self.trail.frame(*fx, buf, elapsed, point, self.motion);
            }
            return fx.release(buf, elapsed, self.motion);
        };
        let target = engine
            .pressure()
            .filter(|(cue, _)| *cue == self.cue)
            .map_or(0., |(_, fraction)| 0.23 + 0.77 * fraction);
        let tau = if target == 0. { 0.036 } else { 0.018 };
        *strength += (target - *strength) * (1. - (-dt / tau).exp());
        if *strength < 0.01 {
            return false;
        }
        fx.press(buf, *strength, self.motion);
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
        let (depth, span) = if cue.arriving {
            (ARRIVAL_DEPTH, ARRIVAL_DEPTH * 2)
        } else {
            (WIDTH, HEIGHT)
        };
        let (w, h) = if cue.side.vertical() {
            (span, depth)
        } else {
            (depth, span)
        };
        Self {
            cue,
            scale,
            pixels_per_coord: 1.,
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

    fn arrival_depth(travel: f32, motion: Motion) -> f32 {
        (41. + 9. * motion.energy) * travel
    }
    fn release(self, buf: &mut [u8], seconds: f32, motion: Motion) -> bool {
        if !(0.0..DURATION).contains(&seconds) {
            return false;
        }
        let t = seconds / DURATION;
        let travel = ease_out(t);
        let arrival = self.cue.arriving;
        let energy = (1. - t * t) * (1. - t);
        let radius = 35. + 47. * travel;
        let depth = if arrival {
            Self::arrival_depth(travel, motion)
        } else {
            let recoil = ((t - 0.2) * 1.25).max(0.);
            // Damped rebound. A fast push compresses the crest farther
            // and produces a stronger return after the tip breaks free.
            motion.depth() * (1. - (5. * t).min(1.).powi(2))
                + (15. + 10. * motion.energy) * (recoil * 9.).sin().max(0.) * (-3.2 * recoil).exp()
        };
        let flare = if arrival {
            1. - travel
        } else {
            (1. - (t - 0.19).abs() * 4.).max(0.)
        };
        self.band(buf, travel, energy, radius, depth, flare, motion);
        true
    }
    fn press(self, buf: &mut [u8], strength: f32, motion: Motion) {
        let p = strength.clamp(0., 1.);
        // At full pressure this is exactly the first outgoing ripple frame.
        self.band(
            buf,
            0.,
            p.sqrt(),
            21. + 14. * p,
            motion.depth() * p,
            0.24 * p,
            motion,
        );
    }
    /// Premultiplied BGRA on the small seam surface. No per-frame allocations.
    #[allow(clippy::too_many_arguments)]
    fn band(
        self,
        buf: &mut [u8],
        travel: f32,
        energy: f32,
        radius: f32,
        depth: f32,
        flare: f32,
        motion: Motion,
    ) {
        let offset = motion.offset * (1. - travel);
        let gain = 1.24 + 0.30 * motion.energy;
        let vertical = self.cue.side.vertical();
        let (w, h) = if vertical {
            (self.h, self.w)
        } else {
            (self.w, self.h)
        };
        let step = 1. / (self.scale * WAVE_SCALE);
        let w = w as usize;
        let right = matches!(self.cue.side, Side::Right | Side::Bottom);
        buf.fill(0);
        // Project the wave's depth axis onto the measured direction. At
        // grazing angles several samples land in one column. Keep the
        // brightest instead of skipping the narrow crest between pixels.
        let project = motion.axis.inward < step / 1.25;
        let col_step = if project {
            step
        } else {
            step / motion.axis.inward
        };
        let end = ((depth + 49.) / col_step).ceil() as usize;
        for sample in 0..end {
            let x = (sample as f32 + 0.5) * col_step;
            let i = if project {
                ((sample as f32 + 0.5) * motion.axis.inward) as usize
            } else {
                sample
            };
            if i >= w {
                break;
            }
            let center = h as f32 * 0.5 + offset * self.scale + x * motion.axis.along / step;
            let lo = (center - radius / step).floor().max(0.) as usize;
            let hi = (center + radius / step).ceil().min(h as f32) as usize;
            for j in lo..hi {
                let y = (j as f32 + 0.5 - center) * step;
                let d = y.abs() / radius;
                if d >= 1. {
                    continue;
                }
                let band = (1. - d * d).powi(2);
                let a = band * energy * gain;
                let x0 = 1.1 + depth * band.powi(3);
                let inner = 1.1 + 0.35 * depth * band;
                let spark = (1. - y.abs() / 8.).max(0.).powi(2) * flare;
                let hue = (0.5 + y / 84.).clamp(0., 1.);
                let dist = (x - x0).abs();
                let core = (1. - dist / 1.8).max(0.);
                let rim = (1. - (x - inner).abs() / 1.35).max(0.) * travel;
                let halo = (1. - dist / 28.).max(0.).powi(3);
                let trail = (1. - x / 47.).max(0.).powi(2) * spark;
                let alpha = a
                    * (0.68 * core
                        + 0.4 * halo
                        + 0.54 * rim
                        + 0.18 * (1. - x / x0).max(0.)
                        + 1.2 * trail);
                let light = (core * 0.92 + rim * 0.6 + trail).min(1.);
                let blue = 255. * alpha.min(1.);

                let k = if right { w - 1 - i } else { i };
                let pos = if vertical {
                    k * h as usize + j
                } else {
                    j * w + k
                } * 4;
                if project && buf[pos + 3] >= blue as u8 {
                    continue;
                }
                buf[pos..pos + 4].copy_from_slice(&super::electric::color(
                    self.mac_color,
                    hue,
                    light,
                    blue,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Point;
    #[test]
    fn faster_push_bends_more_and_vertical_motion_settles() {
        let mut gentle = Motion::default();
        let mut fast = gentle;
        for _ in 0..6 {
            gentle.step(0.016, 1., 0.);
            fast.step(0.016, 22., -18.);
        }
        assert!(fast.energy > gentle.energy && fast.depth() > gentle.depth());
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
    fn impulse_survives_the_transition_from_push_to_rebound() {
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
    fn pressure_grows_into_the_original_departure_without_a_flash() {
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
                let mut energy = 0;
                for p in [0.2, 0.5, 0.75, 1.] {
                    fx.press(&mut buf, p, Motion::default());
                    let alpha: u64 = buf.as_chunks::<4>().0.iter().map(|px| px[3] as u64).sum();
                    assert!(alpha > energy);
                    energy = alpha;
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
            let (depth, span) = if arriving { (180, 360) } else { (120, 340) };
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
