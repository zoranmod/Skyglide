// Adapted from Skyshot 0683cde (zoranmod), GPL-3.0-or-later.

use std::sync::atomic::{AtomicBool, Ordering};

static REDUCED: AtomicBool = AtomicBool::new(false);

/// The system says whether the user asked for less motion (each system tells at its start).
pub fn set_reduced(on: bool) {
    REDUCED.store(on, Ordering::Relaxed);
}

pub fn reduced() -> bool {
    REDUCED.load(Ordering::Relaxed)
}

#[cfg(not(test))]
pub fn now() -> std::time::Instant {
    std::time::Instant::now()
}

// Test renders can advance their own clock without affecting concurrent tests.
#[cfg(test)]
thread_local! {
    static FILM: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}
#[cfg(test)]
pub fn now() -> std::time::Instant {
    FILM.get().unwrap_or_else(std::time::Instant::now)
}

/// How long ago `t` was (by `now`).
pub fn since(t: impl std::borrow::Borrow<std::time::Instant>) -> std::time::Duration {
    now().saturating_duration_since(*t.borrow())
}

/// Makes a film: the clock stands at `us` microseconds from the film's start until set again;
/// `None` gives the real clock back.
#[cfg(test)]
pub fn set_film_time(us: Option<u64>) {
    static BASE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    FILM.set(us.map(|time| {
        *BASE.get_or_init(std::time::Instant::now) + std::time::Duration::from_micros(time)
    }));
}

/// For things that arrive: fast at first, settling at the end.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Moves `cur` towards `target` so that the whole way (0 to 1) takes `time` seconds; `dt` is
/// the time since the last frame. True while it is still on its way.
pub fn approach(cur: &mut f32, target: f32, dt: f32, time: f32) -> bool {
    if reduced() || time <= 0.0 {
        *cur = target;
        return false;
    }
    let step = dt / time;
    if (*cur - target).abs() <= step {
        *cur = target;
        false
    } else {
        *cur += step * (target - *cur).signum();
        true
    }
}

/// Between two values.
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A value that glides to where it is sent: fast at first, settling at the end.
#[derive(Clone, Copy)]
pub struct Glide {
    from: f32,
    to: f32,
    since: std::time::Instant,
    time: f32,
}

impl Glide {
    pub fn at(v: f32) -> Glide {
        Glide {
            from: v,
            to: v,
            since: crate::ui::anim::now(),
            time: 0.0,
        }
    }

    /// Sends it to `v` over `time` seconds (at once when nothing is animated).
    pub fn go(&mut self, v: f32, time: f32, animate: bool) {
        if self.to == v {
            return;
        }
        *self = Glide {
            from: if animate { self.val() } else { v },
            to: v,
            since: crate::ui::anim::now(),
            time,
        };
    }

    pub fn val(&self) -> f32 {
        if self.time <= 0.0 || self.from == self.to {
            return self.to;
        }
        let t = crate::ui::anim::since(self.since).as_secs_f32() / self.time;
        self.from + (self.to - self.from) * ease_out(t)
    }

    pub fn busy(&self) -> bool {
        self.from != self.to && crate::ui::anim::since(self.since).as_secs_f32() < self.time
    }
}
