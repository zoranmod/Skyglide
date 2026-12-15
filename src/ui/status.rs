//! Shared menu-bar and notification-area icon. Reuse the host's existing
//! ticks. Frame changes are bounded even when motion events arrive at 1 kHz.
use super::{
    electric::{Brush, V},
    icons::logo,
};
use crate::{app::App, draw::fill_circle, engine::Role};
use std::time::Instant;
use tiny_skia::PixmapMut;

const STEP_MS: u128 = 50;
const STEPS: u128 = 6;

#[derive(Default)]
pub struct Status {
    active_mac: Option<bool>,
    pulse: Option<(Instant, bool, u8)>,
}

impl Status {
    // Called before Animation::next takes the one-shot crossing cue. The two
    // computers agree on the destination, including a return to local control.
    pub fn update(&mut self, app: &App, motion: impl FnOnce() -> bool) -> bool {
        let e = &app.engine;
        let local_mac = cfg!(target_os = "macos");
        let dot = match e.role {
            Role::Receiver => Some(local_mac),
            Role::Sender => e.peer.map(|id| app.route.macs.contains(&id)),
            Role::Waiting | Role::Local => None,
        };
        let crossing = e
            .cue
            .map(|cue| if cue.arriving { local_mac } else { e.wave_mac });
        self.advance(Instant::now(), dot, crossing, motion)
    }

    fn advance(
        &mut self,
        now: Instant,
        dot: Option<bool>,
        crossing: Option<bool>,
        motion: impl FnOnce() -> bool,
    ) -> bool {
        let changed = self.active_mac != dot;
        self.active_mac = dot;
        // A confirmed manual switch can have no edge cue. A rejected offer
        // must not pulse. A return has a cue even though the dot clears.
        if changed || crossing.is_some() {
            let previous = self.pulse.take();
            self.pulse = crossing
                .or(dot)
                .filter(|_| motion())
                .map(|mac| (now, mac, 0));
            return changed || previous.is_some() || self.pulse.is_some();
        }
        if let Some((start, mac, last)) = self.pulse {
            let step = now.saturating_duration_since(start).as_millis() / STEP_MS;
            if step >= STEPS {
                self.pulse = None;
                return true;
            }
            if step != u128::from(last) {
                self.pulse = Some((start, mac, step as u8));
                return true;
            }
        }
        false
    }

    pub fn paint(&self, p: &mut PixmapMut) {
        let d = p.width() as f32;
        let s = d / 18.;
        logo(p, 0., 0., d, None);
        if let Some((_, mac, i)) = self.pulse {
            // Sweep the electrical contact around the arrow, then recede.
            let ms = 32. + f32::from(i) * 50.;
            let mut b = Brush::panel(p, s, mac);
            let head = (ms / 165.).min(1.);
            let tail = ((ms - 115.) / 200.).max(0.);
            let level = 1. - tail;
            let position = |j: i32| {
                let u = j as f32 / 24.;
                let angle = std::f32::consts::TAU * (0.43 + tail + (head - tail) * u);
                let radius = 5.64
                    + 0.56 * super::electric::flicker(13 * j, ms, 59.)
                    + if j % 2 == 0 { 0.28 } else { -0.28 };
                V(8.75, 8.45) + V::polar(angle) * radius
            };
            let mut last = position(0);
            for j in 1..=24 {
                let pt = position(j);
                let f = j as f32 / 24.;
                b.line(last, pt, 0.46, level * (0.25 + 0.59 * f), 1. - f);
                last = pt;
            }
            b.line(last, last, 0.6, level * 0.86, 0.28);
        }
        if let Some(mac) = self.active_mac {
            let (edge, rim, core) = if mac {
                (0x55162d, 0xff3862, 0xff8491)
            } else {
                (0x112d61, 0x216eff, 0x51caff)
            };
            let c = d * 0.78;
            fill_circle(p, c, c, d * 0.213, edge, 255);
            fill_circle(p, c, c, d * 0.164, rim, 255);
            fill_circle(p, c, c, d * 0.123, core, 255);
            fill_circle(p, c - d * 0.034, c - d * 0.04, d * 0.056, 0xffffff, 198);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    fn pixels(state: &Status, size: u32) -> Vec<u8> {
        let mut p = tiny_skia::Pixmap::new(size, size).unwrap();
        state.paint(&mut p.as_mut());
        p.data().to_vec()
    }
    #[test]
    fn confirmed_sender_receiver_and_return_track_the_destination() {
        use crate::{
            config::Settings,
            engine::{Cue, Point, Screen, Screens, Side},
        };
        let mut app = App::new(
            Settings::new("Local").unwrap(),
            Screens(vec![Screen {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            }]),
            false,
        );
        let mut icon = Status::default();
        let remote = [8; 32];
        let local_mac = cfg!(target_os = "macos");
        app.engine.peer = Some(remote);
        app.route.row.push(remote);
        if !local_mac {
            app.route.macs.push(remote)
        }
        app.engine.role = Role::Waiting;
        assert!(!icon.update(&app, || panic!()));
        app.engine.role = Role::Sender;
        assert!(icon.update(&app, || true));
        assert_eq!(icon.active_mac, Some(!local_mac));
        app.engine.role = Role::Local;
        app.engine.peer = None;
        app.engine.cue = Some(Cue {
            side: Side::Right,
            point: Point::default(),
            arriving: true,
        });
        assert!(icon.update(&app, || true));
        assert_eq!(icon.active_mac, None);
        assert_eq!(icon.pulse.unwrap().1, local_mac);
        app.engine.role = Role::Receiver;
        app.engine.peer = Some(remote);
        app.engine.cue = None;
        assert!(icon.update(&app, || false));
        assert_eq!(icon.active_mac, Some(local_mac));
        assert!(icon.pulse.is_none());
    }
    #[test]
    fn idle_pulse_steady_and_return_have_bounded_updates() {
        let now = Instant::now();
        for mac in [true, false] {
            let mut icon = Status::default();
            let idle = pixels(&icon, 54);
            assert!(!icon.advance(now, None, None, || panic!()));
            assert!(icon.advance(now, Some(mac), Some(mac), || true));
            let initial = pixels(&icon, 54);
            let mut changes = 0;
            for i in 1..=650 {
                if icon.advance(now + Duration::from_millis(i), Some(mac), None, || panic!()) {
                    changes += 1
                }
            }
            assert_eq!(changes, 6);
            let steady = pixels(&icon, 54);
            assert_ne!(initial, steady);
            assert_ne!(steady, idle);
            assert!(icon.advance(now + Duration::from_secs(1), None, Some(!mac), || true));
            assert_ne!(pixels(&icon, 54), idle);
            assert!(icon.advance(now + Duration::from_secs(2), None, None, || panic!()));
            assert_eq!(pixels(&icon, 54), idle);
        }
    }
    #[test]
    fn reduced_motion_keeps_the_destination_without_animating() {
        let now = Instant::now();
        let mut icon = Status::default();
        for size in [16, 18, 20, 24, 32, 48, 54, 64] {
            for mac in [true, false] {
                assert!(icon.advance(now, Some(mac), None, || false));
                assert!(icon.pulse.is_none());
                let p = pixels(&icon, size);
                let xy = (size as f32 * 0.80) as usize;
                let off = 4 * xy * (size as usize + 1);
                assert_eq!(p[off + 2] > p[off], mac);
                assert!(p
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|c| c[..3].iter().all(|v| *v <= c[3])));
                assert!(icon.advance(now, None, None, || false));
            }
        }
    }
    #[test]
    #[ignore = "Render a synthetic icon sequence without a tray or screen capture"]
    fn status_sheet() {
        let mut pix = tiny_skia::Pixmap::new(640, 160).unwrap();
        let mut icon = Status::default();
        for row in 0..2 {
            let mac = row == 1;
            let start = Instant::now();
            icon.advance(start, None, None, || false);
            for col in 0..8 {
                if col > 0 {
                    icon.advance(
                        start + Duration::from_millis((col - 1) * 50),
                        Some(mac),
                        (col == 1).then_some(mac),
                        || true,
                    );
                }
                let px = pixels(&icon, 54);
                for y in 0..80 {
                    for x in 0..80 {
                        let idx = 4 * ((80 * row + y) * 640 + 80 * col as usize + x);
                        let dst = &mut pix.data_mut()[idx..idx + 4];
                        let bg = if row == 0 {
                            [26, 30, 42]
                        } else {
                            [240, 243, 250]
                        };
                        dst[3] = 255;
                        if (13..67).contains(&x) && (13..67).contains(&y) {
                            let k = 4 * ((y - 13) * 54 + x - 13);
                            for i in 0..3 {
                                dst[i] = px[k + 2 - i]
                                    + (bg[i] as u16 * (255 - u16::from(px[k + 3])) / 255) as u8
                            }
                        } else {
                            dst[..3].copy_from_slice(&bg)
                        }
                    }
                }
            }
        }
        std::fs::create_dir_all("target/previews").unwrap();
        let mut enc = png::Encoder::new(
            std::fs::File::create("target/previews/status-016.png").unwrap(),
            640,
            160,
        );
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(pix.data())
            .unwrap();
    }
}
