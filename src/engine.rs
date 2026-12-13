//! Only the physical source chooses the next computer. A receiving peer
//! cannot forward events, choose a third peer, or start a second session.
use crate::config::Id;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Screen {
    pub fn near(self, p: Point) -> Point {
        Point {
            x: p.x.clamp(self.x, self.x + self.w - 1),
            y: p.y.clamp(self.y, self.y + self.h - 1),
        }
    }
    pub fn center(&self) -> Point {
        Point {
            x: self.x + self.w / 2,
            y: self.y + self.h / 2,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
}
impl Side {
    fn other(self) -> Self {
        if self == Side::Left {
            Side::Right
        } else {
            Side::Left
        }
    }
}
// Heights are fractions of an edge, independent of DPI or resolution.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub side: Side,
    pub height: u16,
}
impl Edge {
    fn across(self) -> Self {
        Edge {
            side: self.side.other(),
            ..self
        }
    }
}

pub struct Screens(pub Vec<Screen>);
impl Screens {
    fn nearest(&self, p: Point) -> Screen {
        *self
            .0
            .iter()
            .min_by_key(|r| {
                let q = r.near(p);
                i64::from(p.x - q.x).pow(2) + i64::from(p.y - q.y).pow(2)
            })
            .unwrap()
    }
    fn exterior(&self, s: Side) -> Screen {
        *self
            .0
            .iter()
            .min_by_key(|r| match s {
                Side::Left => r.x,
                Side::Right => -(r.x + r.w),
            })
            .unwrap()
    }
    pub fn arrive(&self, edge: Option<Edge>) -> Point {
        let Some(e) = edge else {
            return self.0[0].center();
        };
        let r = self.exterior(e.side);
        let x = if e.side == Side::Left {
            r.x + 4
        } else {
            r.x + r.w - 5
        };
        r.near(Point {
            x,
            y: r.y + ((r.h - 1) as f64 * e.height as f64 / 65535.).round() as i32,
        })
    }
    fn edge(&self, p: Point, dx: i32) -> Option<Edge> {
        let side = if dx < 0 {
            Side::Left
        } else if dx > 0 {
            Side::Right
        } else {
            return None;
        };
        let r = self.nearest(p);
        // Never steal an internal seam or the corners used for window controls.
        let outer = self.exterior(side);
        if p.y < r.y + 5 || p.y >= r.y + r.h - 5 {
            return None;
        }
        if match side {
            Side::Left => p.x > r.x || r.x != outer.x,
            Side::Right => p.x < r.x + r.w - 1 || r.x + r.w != outer.x + outer.w,
        } {
            return None;
        }
        Some(Edge {
            side,
            height: ((p.y - r.y) as f64 * 65535. / (r.h - 1) as f64).round() as u16,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Held {
    Button(u8),
    Key(u16),
}
pub const ESC: Held = Held::Key(1);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Input {
    Move(i16, i16),
    Press(Held, bool),
    Scroll(i16, i16),
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Msg {
    Ping,
    Enter {
        epoch: u64,
        edge: Option<Edge>,
        keyboard: bool,
        auto: bool,
    },
    Ready(u64),
    Input(u64, Input),
    Boundary(u64, Edge),
    Stop(u64),
}
#[derive(Debug, PartialEq)]
pub enum Effect {
    Send(Id, Msg),
    Warp(Point),
    Press(Held, bool),
    Scroll(i16, i16),
    Park(Point),
    Unpark,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Local,
    Waiting,
    Sender,
    Receiver,
}

pub struct Route {
    pub me: Id,
    pub row: Vec<Id>,
    pub auto: bool,
    pub keyboard: bool,
}
impl Route {
    fn adjacent(&self, from: Id, side: Side) -> Option<Id> {
        let i = self.row.iter().position(|p| *p == from)?;
        self.row
            .get(match side {
                Side::Left => i.checked_sub(1)?,
                Side::Right => i + 1,
            })
            .copied()
    }
}
const DOUBLE: Duration = Duration::from_millis(400);
const TIMEOUT: Duration = Duration::from_millis(1000);

/// A one-shot visual hint. Never waits for a frame or sends additional network traffic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cue {
    pub point: Point,
    pub side: Side,
    pub arriving: bool,
}

pub struct Engine {
    pub cue: Option<Cue>,
    leaving: Option<Side>,
    boundary: Option<(Cue, Instant)>,
    pub role: Role,
    pub peer: Option<Id>,
    pub screens: Screens,
    pub out: Vec<Effect>,
    pub keys: bool,
    auto: bool,
    epoch: u64,
    seq: u64,
    last: Instant,
    cursor: Point,
    home: Point,
    blocked_until: Instant,
    held: BTreeSet<Held>,
    pending_esc: Option<Instant>,
    esc_held: bool,
    suppress_up: bool,
    last_local: Option<Point>,
}
impl Engine {
    pub fn new(screens: Screens) -> Self {
        let now = Instant::now();
        Self {
            cue: None,
            leaving: None,
            boundary: None,
            screens,
            role: Role::Local,
            peer: None,
            out: vec![],
            keys: false,
            auto: false,
            epoch: 0,
            seq: 0,
            last: now,
            blocked_until: now,
            cursor: Point::default(),
            home: Point::default(),
            held: BTreeSet::new(),
            pending_esc: None,
            esc_held: false,
            suppress_up: false,
            last_local: None,
        }
    }
    fn send(&mut self, m: Msg) {
        if let Some(peer) = self.peer {
            self.out.push(Effect::Send(peer, m))
        }
    }
    pub fn sending(&self) -> bool {
        self.role == Role::Sender
    }
    pub fn active(&self) -> bool {
        self.role != Role::Local
    }
    pub fn stop(&mut self, now: Instant) {
        self.cue = None;
        if self.active() {
            self.send(Msg::Stop(self.epoch));
            self.finish(now, None);
        }
    }
    fn arrival(&mut self, edge: Edge) {
        let r = self.screens.exterior(edge.side);
        let mut point = self.screens.arrive(Some(edge));
        point.x = if edge.side == Side::Left {
            r.x
        } else {
            r.x + r.w - 1
        };
        self.cue = Some(Cue {
            point,
            side: edge.side,
            arriving: true,
        });
    }
    fn finish(&mut self, now: Instant, edge: Option<Edge>) {
        self.boundary = None;
        self.leaving = None;
        if self.role == Role::Receiver {
            for key in std::mem::take(&mut self.held) {
                self.out.push(Effect::Press(key, false));
            }
        } else if self.sending() {
            self.out.push(Effect::Unpark);
            self.out.push(Effect::Warp(if edge.is_some() {
                self.screens.arrive(edge)
            } else {
                self.home
            }));
        }
        self.held.clear();
        self.role = Role::Local;
        self.peer = None;
        self.pending_esc = None;
        self.suppress_up |= self.esc_held;
        self.esc_held = false;
        self.last_local = None;
        self.keys = false;
        self.blocked_until = now + Duration::from_millis(280);
    }
    pub fn start(&mut self, route: &Route, id: Id, edge: Option<Edge>, home: Point, now: Instant) {
        if id == route.me || !route.row.contains(&id) || self.active() {
            return;
        }
        self.home = home;
        self.seq = self.seq.wrapping_add(1);
        self.epoch = self.seq;
        self.peer = Some(id);
        self.last = now;
        self.role = Role::Waiting;
        self.keys = route.keyboard;
        self.auto = route.auto;
        self.send(Msg::Enter {
            epoch: self.epoch,
            edge,
            keyboard: self.keys,
            auto: self.auto,
        });
    }
    pub fn heartbeat(&mut self, id: Id, now: Instant) {
        if self.peer == Some(id) && self.role != Role::Waiting {
            self.last = now
        }
    }
    pub fn tick(&mut self, now: Instant) {
        if self.active() && now.saturating_duration_since(self.last) >= TIMEOUT {
            self.stop(now);
            return;
        }
        if self
            .pending_esc
            .is_some_and(|t| now.saturating_duration_since(t) >= DOUBLE)
        {
            self.single_esc()
        }
    }
    fn single_esc(&mut self) {
        self.pending_esc = None;
        if self.sending() && self.keys {
            self.send(Msg::Input(self.epoch, Input::Press(ESC, true)));
            self.send(Msg::Input(self.epoch, Input::Press(ESC, false)));
        } else {
            self.out.push(Effect::Press(ESC, true));
            self.out.push(Effect::Press(ESC, false));
        }
    }
    // Always local, even if the user chose to keep the keyboard here.
    pub fn escape(&mut self, down: bool, now: Instant) -> bool {
        if self.suppress_up {
            if !down {
                self.suppress_up = false
            }
            return true;
        }
        if !self.active() {
            return false;
        }
        if down && !self.esc_held {
            self.esc_held = true;
            if self
                .pending_esc
                .is_some_and(|t| now.saturating_duration_since(t) <= DOUBLE)
            {
                self.stop(now);
            } else {
                if self.pending_esc.is_some() {
                    self.single_esc()
                }
                self.pending_esc = Some(now);
            }
        } else if !down {
            self.esc_held = false
        }
        true
    }
    pub fn local_move(&mut self, route: &Route, p: Point, dx: i32, drag: bool, now: Instant) {
        let last = self.last_local.replace(p);
        if self.active() || !route.auto || drag || now < self.blocked_until {
            return;
        }
        let dx = if dx != 0 {
            dx
        } else {
            last.map(|l| p.x - l.x).unwrap_or(0)
        };
        if let Some(edge) = self.screens.edge(p, dx) {
            if let Some(next) = route.adjacent(route.me, edge.side) {
                self.start(route, next, Some(edge.across()), p, now);
                self.leaving = Some(edge.side);
            }
        }
    }
    pub fn forward(&mut self, input: Input) -> bool {
        if !self.sending() {
            return false;
        }
        if matches!(input, Input::Press(Held::Key(_), _)) && !self.keys {
            return false;
        }
        if let Input::Press(k, on) = input {
            if on {
                self.held.insert(k);
            } else if !self.held.remove(&k) {
                return false;
            }
        }
        self.send(Msg::Input(self.epoch, input));
        true
    }
    pub fn network(&mut self, r: &Route, id: Id, m: Msg, now: Instant, available: bool) {
        if id == r.me || !r.row.contains(&id) {
            return;
        }
        if let Msg::Enter {
            epoch,
            edge,
            keyboard,
            auto,
        } = m
        {
            if !available || self.active() || now < self.blocked_until {
                self.out.push(Effect::Send(id, Msg::Stop(epoch)));
                return;
            }
            self.role = Role::Receiver;
            self.epoch = epoch;
            self.last = now;
            self.keys = keyboard;
            self.auto = auto;
            self.peer = Some(id);
            self.cursor = self.screens.arrive(edge);
            self.out.push(Effect::Warp(self.cursor));
            self.send(Msg::Ready(epoch));
            if let Some(edge) = edge {
                self.arrival(edge)
            }
            return;
        }
        if self.peer != Some(id) {
            return;
        }
        self.heartbeat(id, now);
        match m {
            Msg::Ready(e) if self.role == Role::Waiting && e == self.epoch => {
                self.role = Role::Sender;
                self.last = now;
                self.out
                    .push(Effect::Park(self.screens.nearest(self.home).center()));
                if let Some(side) = self.leaving.take() {
                    self.cue = Some(Cue {
                        point: self.home,
                        side,
                        arriving: false,
                    });
                }
            }
            Msg::Stop(e) if e == self.epoch => {
                if let Some((cue, t)) = self.boundary.take() {
                    if now.saturating_duration_since(t) < Duration::from_millis(200) {
                        self.cue = Some(cue)
                    }
                }
                self.finish(now, None)
            }
            Msg::Boundary(e, edge)
                if self.sending() && e == self.epoch && self.auto && self.held.is_empty() =>
            {
                if let Some(next) = r.adjacent(id, edge.side) {
                    let home = self.home;
                    self.send(Msg::Stop(e));
                    self.finish(now, Some(edge.across()));
                    if next != r.me {
                        self.start(r, next, Some(edge.across()), home, now)
                    } else {
                        self.arrival(edge.across())
                    }
                }
            }
            Msg::Input(e, input) if self.role == Role::Receiver && e == self.epoch => {
                self.accept(input, now)
            }
            _ => {}
        }
    }
    fn accept(&mut self, input: Input, now: Instant) {
        match input {
            Input::Move(dx, dy) => {
                let p = Point {
                    x: self.cursor.x + dx as i32,
                    y: self.cursor.y + dy as i32,
                };
                let q = self.screens.nearest(p).near(p);
                self.cursor = q;
                self.boundary = None;
                self.out.push(Effect::Warp(q));
                if self.held.is_empty() && self.auto {
                    if let Some(edge) = self.screens.edge(q, dx as i32) {
                        self.boundary = Some((
                            Cue {
                                point: q,
                                side: edge.side,
                                arriving: false,
                            },
                            now,
                        ));
                        self.send(Msg::Boundary(self.epoch, edge))
                    }
                }
            }
            Input::Press(k, on) => {
                match k {
                    Held::Key(sc) if !self.keys || !crate::keys::supported(sc) => return,
                    Held::Button(b) if b > 4 => return,
                    _ => {}
                }
                if on {
                    self.held.insert(k);
                } else if !self.held.remove(&k) {
                    return;
                }
                self.out.push(Effect::Press(k, on))
            }
            Input::Scroll(x, y) => self.out.push(Effect::Scroll(x, y)),
        }
    }
}
#[cfg(test)]
mod tests;
