//! A small, independent surface at the seam. All distances here are logical
//! pixels. Rendering never holds up the pointer or decides when to cross.
use super::anim::ease_out;
use crate::engine::{Cue, Engine, Side};
use std::time::Instant;

pub const WIDTH: i32 = 80;
pub const HEIGHT: i32 = 168;
pub const DURATION: f32 = 0.32;

// Both platforms reuse one surface while pressing. Only a confirmed
// crossing starts the original time-based outgoing/arriving animation.
pub struct Animation {
    pub cue: Cue,
    pressure: Option<f32>,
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
        Some(Self {
            cue,
            pressure,
            clock: Instant::now(),
        })
    }
    pub fn frame(&mut self, fx: Ripple, buf: &mut [u8], engine: &Engine) -> bool {
        let Some(strength) = &mut self.pressure else {
            return fx.draw(buf, self.clock.elapsed().as_secs_f32());
        };
        let now = Instant::now();
        let dt = now.duration_since(self.clock).as_secs_f32();
        self.clock = now;
        let target = engine
            .pressure()
            .filter(|(cue, _)| *cue == self.cue)
            .map_or(0., |(_, fraction)| 0.23 + 0.77 * fraction);
        let tau = if target == 0. { 0.036 } else { 0.018 };
        *strength += (target - *strength) * (1. - (-dt / tau).exp());
        if *strength < 0.01 {
            return false;
        }
        fx.draw_pressure(buf, *strength);
        true
    }
}

#[derive(Clone, Copy)]
pub struct Ripple {
    pub cue: Cue,
    pub w: i32,
    pub h: i32,
}
impl Ripple {
    pub fn new(cue: Cue, scale: f32) -> Self {
        Self {
            cue,
            w: (WIDTH as f32 * scale).round() as i32,
            h: (HEIGHT as f32 * scale).round() as i32,
        }
    }
    /// Screen coordinates. Windows uses physical pixels and AppKit uses points.
    pub fn origin(self, w: i32, h: i32) -> (i32, i32) {
        let p = self.cue.point;
        (
            if self.cue.side == Side::Right {
                p.x + 1 - w
            } else {
                p.x
            },
            p.y - h / 2,
        )
    }

    /// Premultiplied BGRA into the native buffer. No screen readback, heap
    /// allocation, or full-screen blur. Draw only the band touched by the wave.
    pub fn draw(self, buf: &mut [u8], seconds: f32) -> bool {
        if !(0.0..DURATION).contains(&seconds) {
            return false;
        }
        let t = seconds / DURATION;
        let travel = ease_out(t);
        let arrival = self.cue.arriving;
        let energy = (1. - t * t) * (1. - t);
        let radius = 32. + 50. * travel;
        let depth = if arrival {
            37. * travel
        } else {
            let recoil = ((t - 0.2) * 1.25).max(0.);
            14. * (1. - (5. * t).min(1.).powi(2))
                + 11. * (recoil * 7.).sin().max(0.) * (1. - recoil).powi(2)
        };
        let flare = if arrival {
            1. - travel
        } else {
            (1. - (t - 0.19).abs() * 4.).max(0.)
        };
        self.band(buf, travel, energy, radius, depth, flare);
        true
    }
    fn draw_pressure(self, buf: &mut [u8], strength: f32) {
        let p = strength.clamp(0., 1.);
        // At full pressure this is exactly the first outgoing ripple frame.
        self.band(buf, 0., p.sqrt(), 20. + 12. * p, 14. * p, 0.24 * p);
    }
    fn band(self, buf: &mut [u8], travel: f32, energy: f32, radius: f32, depth: f32, flare: f32) {
        let step = WIDTH as f32 / self.w as f32;
        let w = self.w as usize;
        let right = self.cue.side == Side::Right;
        buf.fill(0);
        for (j, row) in buf.chunks_exact_mut(w * 4).enumerate() {
            let y = (j as f32 + 0.5 - self.h as f32 * 0.5) * step;
            let d = y.abs() / radius;
            if d >= 1. {
                continue;
            }
            let band = (1. - d * d).powi(2);
            let a = band * energy;
            let x0 = 1.1 + depth * band.powi(3);
            let inner = 1.1 + 0.35 * depth * band;
            let spark = (1. - y.abs() / 8.).max(0.).powi(2) * flare;
            let end = ((x0 + 32. + spark * 15.) / step).ceil() as usize;
            let hue = (0.5 + y / 84.).clamp(0., 1.);
            for i in 0..w.min(end) {
                let x = (i as f32 + 0.5) * step;
                let dist = (x - x0).abs();
                let core = (1. - dist / 1.6).max(0.);
                let rim = (1. - (x - inner).abs() / 1.35).max(0.) * travel;
                let halo = (1. - dist / 24.).max(0.).powi(3);
                let trail = (1. - x / 47.).max(0.).powi(2) * spark;
                let alpha = a
                    * (0.68 * core
                        + 0.4 * halo
                        + 0.54 * rim
                        + 0.18 * (1. - x / x0).max(0.)
                        + 1.2 * trail);
                let light = (core * 0.92 + rim * 0.6 + trail).min(1.);
                let blue = 255. * alpha.min(1.);
                let green = blue * (0.65 - 0.38 * hue);
                let red = blue * (0.08 + 0.40 * hue);
                let pos = if right { w - 1 - i } else { i } * 4;
                row[pos..pos + 4].copy_from_slice(&[
                    blue as u8,
                    (green + (blue - green) * light) as u8,
                    (red + (blue - red) * light) as u8,
                    blue as u8,
                ]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Point;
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
                    fx.draw_pressure(&mut buf, p);
                    let alpha: u64 = buf.as_chunks::<4>().0.iter().map(|px| px[3] as u64).sum();
                    assert!(alpha > energy);
                    energy = alpha;
                }
                let mut original = buf.clone();
                assert!(fx.draw(&mut original, 0.));
                assert!(buf == original);
                fx.draw_pressure(&mut buf, 0.);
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
            assert_eq!(l.origin(l.w, l.h), (-1920, 95));
            assert_eq!(r.origin(r.w, r.h), (-2019, 95));
            let mut a = vec![0; (l.w * l.h * 4) as usize];
            let mut b = a.clone();
            assert!(l.draw(&mut a, 0.07));
            assert!(r.draw(&mut b, 0.07));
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
            assert!(!l.draw(&mut a, DURATION));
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
                fx.draw(std::hint::black_box(&mut buf), (i % 20) as f32 * 0.016);
                std::hint::black_box(&buf);
            }
            println!(
                "Scale {s}, {} bytes per surface, {:.3} ms/frame",
                buf.len(),
                start.elapsed().as_secs_f64() * 1000. / 1200.
            );
        }
    }
}
