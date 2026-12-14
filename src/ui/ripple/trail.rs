//! Arrival-only light in the existing click-through wave surface. Store
//! relative positions for this animation only, sampled once per paint.
use super::{ease_out, Axis, Motion, Ripple, DURATION, WAVE_SCALE};
use crate::engine::Point;

const LENGTH: f32 = 132.;
const WINDOW: f32 = 0.210;
const FADE: f32 = 0.195;
const THICKNESS: f32 = 1.25;
const RADIUS: f32 = 8.;

#[derive(Clone, Copy, Default)]
struct Sample {
    x: f32,
    y: f32,
    time: f32,
}

// Slot zero is the seam. Enough space for 210 ms at 240 Hz, with a hard
// bound even when a platform refreshes faster than its animation timer.
pub(super) struct Trail {
    samples: [Sample; 64],
    last: usize,
    length: f32,
}

impl Default for Trail {
    fn default() -> Self {
        Self {
            samples: [Sample::default(); 64],
            last: 0,
            length: 0.,
        }
    }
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

    // At a bend the crest belongs on the section reached by the wave,
    // not on a straight shortcut to the newest pointer position.
    fn axis_at(&self, fx: Ripple, distance: f32) -> Axis {
        debug_assert!(distance > 0.);
        let mut remaining = distance;
        let mut target = self.samples[self.last];
        for pair in self.samples[..=self.last].windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let length = dx.hypot(dy);
            if remaining <= length {
                let f = remaining / length;
                target.x = a.x + f * dx;
                target.y = a.y + f * dy;
                // The crest travels the chord, not the accumulated arc length.
                let (n, t) = if fx.cue.side.vertical() {
                    (target.y, target.x)
                } else {
                    (target.x, target.y)
                };
                return Axis {
                    inward: n.abs() / distance,
                    along: t / distance,
                };
            }
            remaining -= length;
        }
        if fx.cue.side.vertical() {
            Axis::new(target.y, target.x)
        } else {
            Axis::new(target.x, target.y)
        }
    }

    fn directed(&self, fx: Ripple, now: f32, mut motion: Motion) -> Motion {
        let depth = Ripple::arrival_depth(ease_out(now / DURATION), motion);
        motion.axis = self.axis_at(fx, (depth + 1.1) * WAVE_SCALE);
        motion.offset = 0.;
        motion
    }

    pub(super) fn frame(
        &mut self,
        fx: Ripple,
        buf: &mut [u8],
        now: f32,
        point: Point,
        motion: Motion,
    ) -> bool {
        self.sample(fx, now, point);
        let wave = fx.release(buf, now, self.directed(fx, now, motion));
        if self.last == 0 || now >= self.samples[self.last].time + FADE {
            return wave;
        }
        if !wave {
            buf.fill(0)
        }
        self.paint(fx, buf, now);
        true
    }

    fn paint(&self, fx: Ripple, buf: &mut [u8], now: f32) {
        // Start exactly at the centre of the same seam as the wave, including
        // the far edge on Retina where a coordinate covers two device pixels.
        use crate::engine::Side;
        let (w, h) = (fx.w as f32, fx.h as f32);
        let (x, y) = match fx.cue.side {
            Side::Left => (0., h * 0.5),
            Side::Right => (w, h * 0.5),
            Side::Top => (w * 0.5, 0.),
            Side::Bottom => (w * 0.5, h),
        };
        let to_pixel = |p: Sample| Sample {
            x: x + p.x * fx.scale,
            y: y + p.y * fx.scale,
            time: p.time,
        };
        for pair in self.samples[..=self.last].windows(2) {
            if now < pair[1].time + FADE {
                segment(fx, buf, now, to_pixel(pair[0]), to_pixel(pair[1]));
            }
        }
    }
}

fn segment(fx: Ripple, buf: &mut [u8], now: f32, a: Sample, b: Sample) {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let inv = 1. / (dx * dx + dy * dy);
    let pad = RADIUS * THICKNESS * fx.scale;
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
            let d = d2.sqrt() / (THICKNESS * fx.scale * (0.35 + 0.65 * intensity));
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
    fn angle_does_not_flatten_as_the_wave_fades() {
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            for fx in [Ripple::new(cue(side), 1.25), Ripple::mac(cue(side))] {
                let start = fx.cue.point;
                for degrees in [-85_f32, -65., -45., -25., 0., 25., 45., 65., 85.] {
                    let (sin, cos) = degrees.to_radians().sin_cos();
                    let sign = if matches!(side, Side::Right | Side::Bottom) {
                        -1.
                    } else {
                        1.
                    };
                    let (n, t) = (
                        (cos * 10000. * sign).round() as i32,
                        (sin * 10000.).round() as i32,
                    );
                    let (dx, dy) = if side.vertical() { (t, n) } else { (n, t) };
                    let mut trail = Trail::default();
                    trail.sample(
                        fx,
                        0.01,
                        Point {
                            x: start.x + dx,
                            y: start.y + dy,
                        },
                    );
                    assert!((trail.length - 132.).abs() < 0.001);
                    for time in [0.02, 0.25] {
                        let axis = trail.directed(fx, time, Motion::default()).axis;
                        let angle = axis.along.atan2(axis.inward).to_degrees();
                        assert!((angle - degrees).abs() < 0.01, "{angle} vs {degrees}");
                    }
                }
            }
        }
    }

    #[test]
    fn crest_walks_the_polyline_without_cutting_corners() {
        let fx = Ripple::new(cue(Side::Left), 1.);
        let p = fx.cue.point;
        let mut trail = Trail::default();
        trail.sample(
            fx,
            0.012,
            Point {
                x: p.x + 12,
                y: p.y + 16,
            },
        );
        trail.sample(
            fx,
            0.024,
            Point {
                x: p.x + 42,
                y: p.y + 16,
            },
        );
        for (distance, n, t) in [(10., 6., 8.), (20., 12., 16.), (40., 32., 16.)] {
            let axis = trail.axis_at(fx, distance);
            assert!((axis.inward * distance - n).abs() < 0.001);
            assert!((axis.along * distance - t).abs() < 0.001);
        }
    }

    #[test]
    fn actual_pixels_follow_the_diagonal_on_all_edges() {
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            let fx = Ripple::mac(cue(side));
            let mut buf = buffer(fx);
            let sign = if matches!(side, Side::Right | Side::Bottom) {
                -1.
            } else {
                1.
            };
            for dy in [-1., 1.] {
                let time = 0.095;
                let motion = Motion {
                    axis: Axis::new(1., dy),
                    ..Motion::default()
                };
                let d = (Ripple::arrival_depth(ease_out(time / DURATION), motion) + 1.1)
                    * fx.scale
                    * WAVE_SCALE
                    * motion.axis.inward;
                assert!(fx.release(&mut buf, time, motion));
                let (w, h) = (fx.w as f32, fx.h as f32);
                let sample = |s: f32| {
                    let size = if side.vertical() { h } else { w };
                    let a = if sign > 0. { d } else { size - d };
                    let (x, y) = if side.vertical() {
                        (w * 0.5 + s * d, a)
                    } else {
                        (a, h * 0.5 + s * d)
                    };
                    buf[((y as i32 * fx.w + x as i32) * 4 + 3) as usize]
                };
                assert!(sample(dy) > 100 && sample(-dy) < 8);
            }
        }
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
                fx.release(
                    &mut plain,
                    0.060,
                    trail.directed(fx, 0.060, Motion::default()),
                );
                // The bright crest can now coincide with the bend. Check
                // the trail itself and the exact lighten composite separately.
                let mut light = buffer(fx);
                trail.paint(fx, &mut light, 0.060);
                for p in [a, b] {
                    let i = (((p.y - oy) * fx.w + (p.x - ox)) * unit * 4) as usize;
                    assert!(light[i + 3] > 0);
                }
                assert!(buf
                    .iter()
                    .zip(&plain)
                    .zip(&light)
                    .all(|((&a, &b), &c)| a == b.max(c)));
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
        let i = ((fx.h / 2 * fx.w + 70) * 4) as usize;
        let mut prev = 255;
        for time in [0.03, 0.07, 0.11, 0.17, 0.23] {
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
        assert!((t.samples[1].x - 79.2).abs() < 0.001);
        assert!((t.samples[1].y + 105.6).abs() < 0.001);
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
    #[ignore = "Offline synthetic diagonal and curve reference at 2x"]
    fn render_direction_sheet() {
        let (w, h) = (1040usize, 400usize);
        let mut page = vec![0u8; w * h * 3];
        for (case, degrees) in [-65_f32, -45., 30., 0.].into_iter().enumerate() {
            let fx = Ripple::mac(cue(Side::Left));
            let mut buf = buffer(fx);
            let mut trail = Trail::default();
            for i in 1..=10 {
                let distance = i as f32 * 10.5;
                let (sin, cos) = degrees.to_radians().sin_cos();
                let (x, y) = if case == 3 {
                    (distance * 0.89, -0.005 * distance * distance)
                } else {
                    (distance * cos, distance * sin)
                };
                let point = Point {
                    x: fx.cue.point.x + x.round() as i32,
                    y: fx.cue.point.y + y.round() as i32,
                };
                trail.frame(
                    fx,
                    &mut buf,
                    i as f32 * 0.009,
                    point,
                    Motion {
                        energy: 0.86,
                        ..Motion::default()
                    },
                );
            }
            for row in 0..h {
                for col in 0..260 {
                    let dst = (row * w + case * 260 + col) * 3;
                    let base = if col == 0 {
                        [73, 96, 148]
                    } else {
                        [13, 18, 38]
                    };
                    let src = ((row + (fx.h as usize - h) / 2) * fx.w as usize + col) * 4;
                    for ch in 0..3 {
                        page[dst + ch] = (buf[src + 2 - ch] as u32
                            + base[ch] * (255 - buf[src + 3] as u32) / 255)
                            as u8;
                    }
                }
            }
        }
        std::fs::create_dir_all("target/previews").unwrap();
        let writer = std::fs::File::create("target/previews/direction.png").unwrap();
        let mut encoder = png::Encoder::new(writer, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&page)
            .unwrap();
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
            let frames = 25;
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
                    // Include a steep path and a shallow diagonal.
                    if fx.cue.side == Side::Left {
                        p.x = fx.cue.point.x + d / 3;
                        p.y -= d;
                    } else if fx.cue.side == Side::Top {
                        p.x += d / 2;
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
