//! Arrival-only light in the existing click-through wave surface. Store
//! relative positions for this animation only, sampled once per paint.
use super::{Motion, Ripple};
use crate::engine::Point;

const LENGTH: f32 = 90.;
const WINDOW: f32 = 0.180;
const FADE: f32 = 0.180;
const RADIUS: f32 = 8.;

#[derive(Clone, Copy, Default)]
struct Sample {
    x: f32,
    y: f32,
    time: f32,
}

// Slot zero is the seam. Enough space for 180 ms at 144 Hz, with a hard
// bound even when a platform refreshes faster than its animation timer.
#[derive(Default)]
pub(super) struct Trail {
    samples: [Sample; 32],
    last: usize,
    length: f32,
}

impl Trail {
    fn sample(&mut self, fx: Ripple, now: f32, point: Point) {
        if now >= WINDOW || self.length >= LENGTH || self.last + 1 >= self.samples.len() {
            return;
        }
        let prev = self.samples[self.last];
        let to_logical = fx.pixels_per_coord / fx.scale;
        let dx = point.x.saturating_sub(fx.cue.point.x) as f32 * to_logical - prev.x;
        let dy = point.y.saturating_sub(fx.cue.point.y) as f32 * to_logical - prev.y;
        let dist = dx.hypot(dy);
        // No repeated samples at rest, so the last one fades immediately.
        if dist < 0.25 {
            return;
        }
        let step = dist.min(LENGTH - self.length);
        self.length += step;
        self.last += 1;
        self.samples[self.last] = Sample {
            x: prev.x + dx * (step / dist),
            y: prev.y + dy * (step / dist),
            time: now,
        };
    }

    pub(super) fn frame(
        &mut self,
        fx: Ripple,
        buf: &mut [u8],
        now: f32,
        point: Point,
        motion: Motion,
    ) -> bool {
        let wave = fx.release(buf, now, motion);
        self.sample(fx, now, point);
        if self.last == 0 || now >= self.samples[self.last].time + FADE {
            return wave;
        }
        if !wave {
            buf.fill(0)
        }
        // The screen origin is in physical pixels on Windows and points on
        // macOS. Rasterize in surface pixels in either case.
        let unit = fx.pixels_per_coord as i32;
        let (ox, oy) = fx.origin(fx.w / unit, fx.h / unit);
        let to_pixel = |p: Sample| Sample {
            x: (fx.cue.point.x - ox) as f32 * fx.pixels_per_coord + p.x * fx.scale,
            y: (fx.cue.point.y - oy) as f32 * fx.pixels_per_coord + p.y * fx.scale,
            time: p.time,
        };
        for pair in self.samples[..=self.last].windows(2) {
            if now < pair[1].time + FADE {
                segment(fx, buf, now, to_pixel(pair[0]), to_pixel(pair[1]));
            }
        }
        true
    }
}

fn segment(fx: Ripple, buf: &mut [u8], now: f32, a: Sample, b: Sample) {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let inv = 1. / (dx * dx + dy * dy);
    let pad = RADIUS * fx.scale;
    let left = ((a.x.min(b.x) - pad).floor() as i32).max(0);
    let right = ((a.x.max(b.x) + pad).ceil() as i32).min(fx.w);
    let top = ((a.y.min(b.y) - pad).floor() as i32).max(0);
    let bottom = ((a.y.max(b.y) + pad).ceil() as i32).min(fx.h);
    let brightness = |t: f32| {
        let life = (1. - (now - t) / FADE).clamp(0., 1.);
        life.powf(1.25) * (1. - (t / WINDOW).powi(3))
    };
    let start = brightness(a.time);
    let end = brightness(b.time);
    for y in top..bottom {
        let v = y as f32 + 0.5 - a.y;
        for x in left..right {
            let u = x as f32 + 0.5 - a.x;
            let t = ((u * dx + v * dy) * inv).clamp(0., 1.);
            let d2 = (u - t * dx).powi(2) + (v - t * dy).powi(2);
            if d2 >= pad * pad {
                continue;
            }
            let intensity = start + (end - start) * t;
            let d = d2.sqrt() / (fx.scale * (0.35 + 0.65 * intensity));
            let core = (1. - d / 1.55).max(0.);
            let cyan = (1. - d / 3.6).max(0.).powi(2);
            let glow = (1. - d / RADIUS).max(0.).powi(2);
            let alpha = 255. * intensity * (0.81 * core + 0.68 * cyan + 0.53 * glow).min(1.);
            let color = [
                alpha,
                alpha * (0.31 + 0.36 * cyan + 0.33 * core),
                alpha * (0.09 + 0.74 * core),
                alpha,
            ];
            let offset = ((y * fx.w + x) * 4) as usize;
            // Lighten premultiplied BGRA. Overlapping round caps do not
            // accumulate at joints, even when samples are very close.
            for (dst, c) in buf[offset..offset + 4].iter_mut().zip(color) {
                *dst = (*dst).max(c as u8);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Cue, Side};

    fn cue(side: Side) -> Cue {
        Cue {
            point: Point { x: -1500, y: -750 },
            side,
            arriving: true,
        }
    }
    fn buffer(fx: Ripple) -> Vec<u8> {
        vec![0; (fx.w * fx.h * 4) as usize]
    }

    #[test]
    fn follows_curves_at_all_four_edges_in_pixels_and_points() {
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            for fx in [
                Ripple::new(cue(side), 0.75),
                Ripple::new(cue(side), 1.),
                Ripple::new(cue(side), 1.25),
                Ripple::new(cue(side), 2.),
                Ripple::new(cue(side), 4.),
                Ripple::mac(cue(side)),
            ] {
                let mut trail = Trail::default();
                let mut buf = buffer(fx);
                let mut plain = buf.clone();
                let unit = fx.pixels_per_coord as i32;
                let (ox, oy) = fx.origin(fx.w / unit, fx.h / unit);
                let point = |normal: i32, tangent: i32| {
                    let n = if matches!(side, Side::Right | Side::Bottom) {
                        -normal
                    } else {
                        normal
                    };
                    let (dx, dy) = if side.vertical() {
                        (tangent, n)
                    } else {
                        (n, tangent)
                    };
                    Point {
                        x: fx.cue.point.x + dx / unit,
                        y: fx.cue.point.y + dy / unit,
                    }
                };
                let a = point(24, 16);
                let b = point(48, 0);
                trail.sample(fx, 0.030, a);
                assert!(trail.frame(fx, &mut buf, 0.060, b, Motion::default()));
                fx.release(&mut plain, 0.060, Motion::default());
                for p in [a, b] {
                    let i = (((p.y - oy) * fx.w + (p.x - ox)) * unit * 4) as usize;
                    assert!(buf[i + 3] > plain[i + 3]);
                }
                let mid = point(24, 0);
                let i = (((mid.y - oy) * fx.w + (mid.x - ox)) * unit * 4) as usize;
                assert_eq!(buf[i..i + 4], plain[i..i + 4]);
                assert!(buf
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|c| c[..3].iter().all(|v| *v <= c[3])));
            }
        }
    }

    #[test]
    fn stopped_pointer_fades_without_extending_lifetime() {
        let fx = Ripple::new(cue(Side::Left), 1.);
        let mut t = Trail::default();
        let mut b = buffer(fx);
        let mut plain = b.clone();
        let p = Point {
            x: fx.cue.point.x + 70,
            ..fx.cue.point
        };
        let i = (104 * fx.w as usize + 70) * 4;
        let mut prev = 255;
        for time in [0.03, 0.07, 0.11, 0.17, 0.22] {
            t.frame(fx, &mut b, time, p, Motion::default());
            fx.release(&mut plain, time, Motion::default());
            assert!(b[i] < prev);
            prev = b[i];
        }
        assert_eq!(t.last, 1);
        assert_eq!(b, plain);
        assert!(!t.frame(fx, &mut b, 0.33, p, Motion::default()));
    }

    #[test]
    fn fast_jump_is_capped_and_late_motion_does_not_restart() {
        let fx = Ripple::mac(cue(Side::Bottom));
        let mut t = Trail::default();
        let edge = fx.cue.point;
        t.sample(fx, 0., edge);
        assert_eq!(t.last, 0);
        t.sample(
            fx,
            0.01,
            Point {
                x: edge.x + 300,
                y: edge.y - 400,
            },
        );
        assert_eq!(t.length, LENGTH);
        assert!((t.samples[1].x - 54.).abs() < 0.001);
        assert!((t.samples[1].y + 72.).abs() < 0.001);
        t.sample(fx, 0.02, edge);
        assert_eq!(t.last, 1);
        let mut late = Trail::default();
        late.sample(fx, WINDOW, Point::default());
        assert_eq!(late.last, 0);
        for n in 1..=100 {
            late.sample(
                fx,
                n as f32 * 0.001,
                Point {
                    x: edge.x + n,
                    y: edge.y,
                },
            );
        }
        assert_eq!(late.last, late.samples.len() - 1);
        assert!(!late.frame(fx, &mut buffer(fx), WINDOW + FADE, edge, Motion::default()));
    }

    #[test]
    #[ignore = "Release build arrival renderer including wave and trail, without OS compositing"]
    fn measure_arrival() {
        for fx in [
            Ripple::new(cue(Side::Right), 1.),
            Ripple::new(cue(Side::Top), 1.5),
            Ripple::mac(cue(Side::Left)),
        ] {
            let mut buf = buffer(fx);
            let frames = 22;
            let repeats = 50;
            let start = std::time::Instant::now();
            for _ in 0..repeats {
                let mut trail = Trail::default();
                for i in 0..frames {
                    let d = (i as f32 * 7. * fx.scale / fx.pixels_per_coord).round() as i32;
                    let mut p = fx.cue.point;
                    match fx.cue.side {
                        Side::Right => p.x -= d,
                        Side::Left => p.x += d,
                        Side::Top => p.y += d,
                        _ => unreachable!(),
                    }
                    trail.frame(
                        fx,
                        std::hint::black_box(&mut buf),
                        i as f32 / 60.,
                        p,
                        Motion::default(),
                    );
                }
            }
            println!(
                "Scale {}, {} bytes, {:.3} ms/frame",
                fx.scale,
                buf.len(),
                start.elapsed().as_secs_f64() * 1000. / f64::from(frames * repeats)
            );
        }
    }
}
