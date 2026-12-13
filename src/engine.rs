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
        // Old peers ignore the offer and reply with an ordinary Ready.
        #[serde(default)]
        handoff: bool,
        // Only peers that understand the parking acknowledgement may use
        // the shared idle cursor or wait for confirmation on the way back.
        #[serde(default)]
        exclusive: bool,
        // Only the physical source knows which exits have a neighbour.
        // Older versions ignore the field and omit it on their own offers.
        #[serde(default)]
        push_edges: Option<[bool; 2]>,
    },
    Ready(u64),
    ReadyWithHandoff(u64),
    ReadyExclusive(u64),
    Handoff(u64),
    Claim(u64),
    Parked(u64),
    Busy(u64),
    Input(u64, Input),
    Boundary(u64, Edge),
    Stop(u64),
}
#[derive(Debug, PartialEq)]
pub enum Effect {
    Send(Id, Msg),
    // Position synchronously at session boundaries. Ordinary movement
    // still needs an OS mouse event for hover and dragging.
    Warp(Point),
    Move(Point),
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
    pub edge_resistance: bool,
    pub keyboard: bool,
}
impl Route {
    fn push_edges(&self, from: Id) -> [bool; 2] {
        [Side::Left, Side::Right]
            .map(|side| self.auto && self.edge_resistance && self.adjacent(from, side).is_some())
    }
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

// Ignore the entire movement that reached the edge, including overshoot.
// Only fresh outward movement adds pressure. A timer can only clear it.
const PUSH_DISTANCE: u32 = 80;
const PUSH_MS: u128 = 180;
const PUSH_IDLE: Duration = Duration::from_millis(300);
const PUSH_DRIFT: u32 = 24;
const SETTLE: Duration = Duration::from_millis(280);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Transfer {
    Reclaim,
    Return(Edge),
}
enum Departure {
    Edge(Side),
    Transit,
}

struct Pressure {
    cue: Cue,
    peer: Id,
    first: Instant,
    last: Instant,
    distance: u32,
}
impl Pressure {
    fn matches(&self, point: Point, now: Instant) -> bool {
        self.cue.point.x == point.x
            && self.cue.point.y.abs_diff(point.y) <= PUSH_DRIFT
            && now.saturating_duration_since(self.last) < PUSH_IDLE
    }
}

/// A one-shot visual hint. Never waits for a frame or sends additional network traffic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cue {
    pub point: Point,
    pub side: Side,
    pub arriving: bool,
}

pub struct Engine {
    pub cue: Option<Cue>,
    // Visual sampling only. Count relative travel even after the OS clamps
    // the absolute position. No velocity or animation state on the wire.
    wave_travel: u64,
    wave_y: i32,
    pressure: Option<Pressure>,
    push_edges: [bool; 2],
    legacy_dx: i16,
    leaving: Option<Departure>,
    boundary: Option<(Cue, Instant)>,
    // After an edge return or a physical takeover, forwarding has stopped
    // but the other computer still has the visible pointer.
    departed: Option<Id>,
    // Only one of peer, departed and owner_peer may be set. The last two
    // describe the hidden and visible ends of the same idle session.
    owner_peer: Option<Id>,
    exclusive: bool,
    pending: Option<(Transfer, Instant)>,
    local_buttons: u8,
    last_motion: Option<Instant>,
    entered: Option<Instant>,
    handoff: bool,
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
    suppress_button_up: u8,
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
            wave_travel: 0,
            wave_y: 0,
            pressure: None,
            push_edges: [false; 2],
            legacy_dx: 0,
            leaving: None,
            boundary: None,
            departed: None,
            owner_peer: None,
            exclusive: false,
            pending: None,
            local_buttons: 0,
            last_motion: None,
            entered: None,
            handoff: false,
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
            suppress_button_up: 0,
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
    // Only the OS placement of an unmodified hover may be superseded.
    // A drag, scroll, key, session change or boundary must stay ordered.
    pub fn pending_hover(&self) -> bool {
        self.role == Role::Receiver
            && self.held.is_empty()
            && matches!(self.out.as_slice(), [Effect::Move(_)])
    }
    pub fn active(&self) -> bool {
        self.role != Role::Local
    }
    pub fn cursor_peer(&self) -> Option<Id> {
        self.peer.or(self.departed).or(self.owner_peer)
    }
    pub fn hidden(&self) -> bool {
        self.departed.is_some() || self.sending() || self.leaving.is_some()
    }
    pub fn pressure(&self) -> Option<(Cue, f32)> {
        // An older receiver may need us to count the push on its behalf.
        // Never paint that feedback on the hidden source screen.
        if self.sending() {
            return None;
        }
        self.pressure
            .as_ref()
            .map(|p| (p.cue, p.distance as f32 / PUSH_DISTANCE as f32))
    }
    pub fn wave_sample(&self) -> (u64, i32) {
        (self.wave_travel, self.wave_y)
    }
    fn sample_motion(&mut self, dx: i32, y: i32) {
        self.wave_travel = self.wave_travel.wrapping_add(u64::from(dx.unsigned_abs()));
        self.wave_y = y;
    }
    pub fn cancel_pressure(&mut self) {
        self.pressure = None;
        self.legacy_dx = 0;
    }
    // Windows may clamp a mouse move before the hook sees any change in
    // position. Arm relative motion before contact, even on a fresh session.
    #[cfg(any(windows, test))]
    pub fn needs_edge_motion(&self, route: &Route) -> bool {
        route.auto
            && !self.active()
            && !self.hidden()
            && route.row.len() > 1
            && route.row.contains(&route.me)
    }
    #[cfg(any(windows, test))]
    pub fn raw_edge_sample(&self, route: &Route, point: Point, dx: i32) -> bool {
        dx != 0
            && self.needs_edge_motion(route)
            && (self.pressure.is_some()
                || self
                    .screens
                    .edge(point, dx)
                    .is_some_and(|edge| route.adjacent(route.me, edge.side).is_some()))
    }
    #[cfg(any(windows, test))]
    pub fn hook_dx(&self, route: &Route, p: Point, previous: Point, raw: bool) -> i32 {
        if self.active() || self.hidden() {
            return p.x - previous.x;
        }
        // A hook can begin the wave even if both coordinates are already
        // clamped. The first sample contributes zero travel. Once armed,
        // only the relative path can add pressure at the same edge.
        if raw && self.pressure.is_some() {
            return 0;
        }
        if p == previous && self.pressure.is_none() && route.edge_resistance {
            return [-1, 1]
                .into_iter()
                .find(|&dx| self.raw_edge_sample(route, p, dx))
                .unwrap_or(0);
        }
        p.x - previous.x
    }
    fn push(&mut self, peer: Id, point: Point, side: Side, dx: i32, now: Instant) -> bool {
        if let Some(p) = &mut self.pressure {
            if p.peer == peer && p.cue.side == side && p.matches(point, now) {
                // A fast flick cannot punch through in one frame. Limit how
                // much travel counts early in the push, even at high DPI.
                let ms = now.saturating_duration_since(p.first).as_millis();
                let cap = (ms.min(PUSH_MS) * PUSH_DISTANCE as u128 / PUSH_MS) as u32;
                p.distance = p.distance.saturating_add(dx.unsigned_abs()).min(cap);
                p.last = now;
                return p.distance == PUSH_DISTANCE;
            }
        }
        self.pressure = Some(Pressure {
            cue: Cue {
                point,
                side,
                arriving: false,
            },
            peer,
            first: now,
            last: now,
            distance: 0,
        });
        false
    }
    fn off_edge(&mut self, point: Point, dx: i32, now: Instant) {
        // Small vertical jitter while pushing doesn't add or renew pressure.
        if dx != 0
            || !self.pressure.as_ref().is_some_and(|p| {
                let outward = if p.cue.side == Side::Right { 1 } else { -1 };
                p.matches(point, now) && self.screens.edge(point, outward).is_some()
            })
        {
            self.cancel_pressure();
        }
    }
    fn reveal_cursor(&mut self) -> bool {
        if self.departed.take().is_none() {
            return false;
        }
        self.out.push(Effect::Unpark);
        true
    }
    fn end_idle(&mut self, next: Option<Id>) {
        if let Some(id) = self.departed.or(self.owner_peer) {
            if self.exclusive && next != Some(id) {
                self.out.push(Effect::Send(id, Msg::Stop(self.epoch)));
            }
        }
        self.owner_peer = None;
        self.pending = None;
        self.exclusive = false;
    }
    // Only physical pointer events can take over. A pending outgoing
    // crossing may continue on motion, but a local click cancels it.
    fn local_pointer(&mut self, motion: bool, now: Instant) -> bool {
        if self.role == Role::Receiver {
            self.send(self.leave_message());
            if self.exclusive {
                self.owner_peer = self.peer;
            }
            self.finish(now, None);
            self.last_local = Some(self.cursor);
        } else if self.role == Role::Waiting && !motion {
            self.stop(now);
        } else if let Some(id) = self.departed.filter(|_| self.exclusive) {
            // A movement on the old source is just a request. Never show
            // the cursor until the other end has actually parked its own.
            if now >= self.blocked_until && self.pending.is_none() {
                self.pending = Some((Transfer::Reclaim, now));
                self.out.push(Effect::Send(id, Msg::Claim(self.epoch)));
            }
        } else if !self.reveal_cursor() {
            return false;
        }
        self.cue = None;
        true
    }
    pub fn pointer_action(&mut self, input: Input, now: Instant) -> bool {
        self.cancel_pressure();
        let hidden = self.hidden() && (!self.sending() || self.pending.is_some());
        if let Input::Press(Held::Button(b @ 0..=4), down) = input {
            let bit = 1 << b;
            let swallow = self.suppress_button_up & bit != 0;
            self.suppress_button_up &= !bit;
            if swallow && !down {
                return true;
            }
            // A click at an invisible edge must not activate the item
            // beneath it. Consume both halves of this one wake-up click.
            if down && hidden {
                self.suppress_button_up |= bit;
            } else if !down {
                self.local_buttons &= !bit;
            } else if !self.sending() {
                self.local_buttons |= bit;
            }
        }
        if self.local_pointer(false, now) {
            return hidden;
        }
        self.forward(input)
    }
    fn leave_message(&self) -> Msg {
        if self.handoff {
            Msg::Handoff(self.epoch)
        } else {
            Msg::Stop(self.epoch)
        }
    }
    pub fn stop(&mut self, now: Instant) {
        self.cancel_pressure();
        self.local_buttons = 0;
        self.end_idle(None);
        self.reveal_cursor();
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
        self.wave_y = point.y;
        self.cue = Some(Cue {
            point,
            side: edge.side,
            arriving: true,
        });
    }
    fn finish(&mut self, now: Instant, edge: Option<Edge>) {
        self.cancel_pressure();
        self.boundary = None;
        self.pending = None;
        self.entered = None;
        let waiting_hidden = self.leaving.take().is_some();
        if self.role == Role::Receiver {
            for key in std::mem::take(&mut self.held) {
                self.out.push(Effect::Press(key, false));
            }
        } else if self.sending() || waiting_hidden {
            // The receiver releases forwarded buttons. Their physical ups
            // must not wake this computer or click through after a takeover.
            for k in &self.held {
                if let Held::Button(b @ 0..=4) = *k {
                    self.suppress_button_up |= 1 << b;
                }
            }
            if self.departed.is_none() {
                // Move before revealing the Windows relative-motion anchor.
                self.out.push(Effect::Warp(if edge.is_some() {
                    self.screens.arrive(edge)
                } else {
                    self.home
                }));
                self.out.push(Effect::Unpark);
            }
        }
        self.held.clear();
        self.role = Role::Local;
        self.peer = None;
        self.pending_esc = None;
        self.suppress_up |= self.esc_held;
        self.esc_held = false;
        self.last_local = None;
        self.keys = false;
        self.handoff = false;
        self.exclusive &= self.departed.is_some() || self.owner_peer.is_some();
        self.blocked_until = now + SETTLE;
    }
    fn anchor(&self) -> Point {
        // Allow relative motion in both directions even at a clamped
        // Windows edge. Keep the anchor near the exit at its actual height.
        let s = self.screens.nearest(self.home);
        let margin = 32.min((s.w - 1) / 2);
        let mut p = s.near(self.home);
        p.x = p.x.clamp(s.x + margin, s.x + s.w - 1 - margin);
        p
    }
    pub fn start(&mut self, route: &Route, id: Id, edge: Option<Edge>, home: Point, now: Instant) {
        if id == route.me || !route.row.contains(&id) || self.active() {
            return;
        }
        self.end_idle(Some(id));
        self.reveal_cursor();
        if edge.is_none() {
            self.cancel_pressure();
        }
        self.home = home;
        if let Some(entry) = edge {
            self.leaving = Some(Departure::Edge(entry.side.other()));
            self.out.push(Effect::Park(self.anchor()));
        }
        self.offer(route, id, edge, now);
    }
    fn offer(&mut self, route: &Route, id: Id, edge: Option<Edge>, now: Instant) {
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
            handoff: true,
            exclusive: true,
            push_edges: Some(route.push_edges(id)),
        });
    }
    pub fn heartbeat(&mut self, id: Id, now: Instant) {
        if self.cursor_peer() == Some(id) && self.role != Role::Waiting {
            self.last = now
        }
    }
    pub fn tick(&mut self, now: Instant) {
        if self
            .pressure
            .as_ref()
            .is_some_and(|p| now.saturating_duration_since(p.last) >= PUSH_IDLE)
        {
            self.cancel_pressure();
        }
        if (self.cursor_peer().is_some() && now.saturating_duration_since(self.last) >= TIMEOUT)
            || self
                .pending
                .is_some_and(|(_, sent)| now.saturating_duration_since(sent) >= TIMEOUT)
        {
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
        if down {
            self.cancel_pressure();
        }
        if down && self.departed.is_some() {
            self.stop(now);
            self.suppress_up = true;
        }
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
        if self.local_pointer(true, now) {
            if !self.hidden() {
                self.last_local = Some(p);
                self.last_motion = Some(now);
            }
            return;
        }
        if self.active() {
            return;
        }
        // A proposed hook location may overshoot the desktop. Always use
        // the same physical edge as the clipped cursor in a raw mouse event.
        let p = self.screens.nearest(p).near(p);
        self.sample_motion(dx, p.y);
        self.last_motion = Some(now);
        let last = self.last_local.replace(p);
        if !route.auto || drag || now < self.blocked_until {
            self.cancel_pressure();
            return;
        }
        let dx = if dx != 0 {
            dx
        } else {
            last.map(|l| p.x - l.x).unwrap_or(0)
        };
        if let Some(edge) = self.screens.edge(p, dx) {
            if let Some(next) = route.adjacent(route.me, edge.side) {
                if route.edge_resistance && !self.push(next, p, edge.side, dx, now) {
                    return;
                }
                self.start(route, next, Some(edge.across()), p, now);
                return;
            }
        }
        self.off_edge(p, dx, now);
    }
    pub fn forward(&mut self, input: Input) -> bool {
        if !self.sending() {
            return false;
        }
        if self.pending.is_some() {
            // During an edge return neither end may receive a blind click.
            // Keyboard events stay local while no buttons/keys are forwarded.
            return !matches!(input, Input::Press(Held::Key(_), _));
        }
        if !self.handoff {
            if let Input::Move(dx, _) = input {
                if dx != 0
                    && self
                        .pressure
                        .as_ref()
                        .is_some_and(|p| (p.cue.side == Side::Right) != (dx > 0))
                {
                    self.cancel_pressure();
                }
                self.legacy_dx = dx;
            } else {
                self.cancel_pressure();
            }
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
    // Ordered, authenticated links carry the grant only after Park succeeds.
    // Late acknowledgements cannot wake an idle cursor without a matching request.
    fn idle_message(&mut self, id: Id, m: Msg, now: Instant, available: bool) {
        if self.cursor_peer() != Some(id) || !self.exclusive {
            return;
        }
        let reclaiming = matches!(self.pending, Some((Transfer::Reclaim, _)));
        match m {
            Msg::Claim(e) if e == self.epoch && self.owner_peer == Some(id) => {
                let moving = self
                    .last_motion
                    .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(120));
                if !available || self.local_buttons != 0 || moving {
                    self.out.push(Effect::Send(id, Msg::Busy(e)));
                    return;
                }
                self.cancel_pressure();
                self.cue = None;
                self.owner_peer = None;
                self.departed = Some(id);
                self.blocked_until = now + SETTLE;
                self.out
                    .push(Effect::Park(self.last_local.unwrap_or(self.home)));
                self.out.push(Effect::Send(id, Msg::Parked(e)));
            }
            Msg::Parked(e) if e == self.epoch && reclaiming => {
                self.pending = None;
                self.reveal_cursor();
                self.owner_peer = Some(id);
                self.blocked_until = now + SETTLE;
                self.last_motion = Some(now);
            }
            Msg::Busy(e) if e == self.epoch && reclaiming => {
                self.pending = None;
                self.blocked_until = now + Duration::from_millis(120);
            }
            Msg::Stop(e) if e == self.epoch => {
                self.end_idle(Some(id));
                self.reveal_cursor();
                self.cancel_pressure();
            }
            _ => return,
        }
        self.last = now;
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
            handoff,
            exclusive,
            push_edges,
        } = m
        {
            if !available
                || self.active()
                || self.local_buttons != 0
                || (now < self.blocked_until && self.departed != Some(id))
            {
                self.out.push(Effect::Send(id, Msg::Stop(epoch)));
                return;
            }
            self.end_idle(Some(id));
            self.cancel_pressure();
            self.push_edges = push_edges.unwrap_or_else(|| r.push_edges(r.me));
            self.role = Role::Receiver;
            self.epoch = epoch;
            self.seq = self.seq.max(epoch);
            self.last = now;
            self.keys = keyboard;
            self.auto = auto;
            self.handoff = handoff;
            self.exclusive = handoff && exclusive;
            self.peer = Some(id);
            self.entered = edge.map(|_| now);
            self.cursor = self.screens.arrive(edge);
            self.out.push(Effect::Warp(self.cursor));
            self.reveal_cursor();
            self.send(if self.exclusive {
                Msg::ReadyExclusive(epoch)
            } else if handoff {
                Msg::ReadyWithHandoff(epoch)
            } else {
                Msg::Ready(epoch)
            });
            if let Some(edge) = edge {
                self.arrival(edge)
            }
            return;
        }
        if !self.active() {
            self.idle_message(id, m, now, available);
            return;
        }
        if self.peer != Some(id) {
            return;
        }
        self.heartbeat(id, now);
        match m {
            Msg::Ready(e) | Msg::ReadyWithHandoff(e) | Msg::ReadyExclusive(e)
                if self.role == Role::Waiting && e == self.epoch =>
            {
                self.role = Role::Sender;
                self.cancel_pressure();
                self.handoff = !matches!(m, Msg::Ready(_));
                self.exclusive = matches!(m, Msg::ReadyExclusive(_));
                self.last = now;
                match self.leaving.take() {
                    Some(Departure::Edge(side)) => {
                        self.cue = Some(Cue {
                            point: self.home,
                            side,
                            arriving: false,
                        })
                    }
                    Some(Departure::Transit) => (),
                    None => self.out.push(Effect::Park(self.anchor())),
                }
            }
            Msg::Handoff(e) if self.handoff && e == self.epoch => {
                let returning = self.role == Role::Receiver && self.exclusive;
                let park = if self.sending() {
                    // The other user moved their own pointer. Stay hidden,
                    // but move the Windows anchor back to the departure point.
                    self.home
                } else {
                    // Motion already in transit can move away from the edge
                    // before its acknowledgement arrives. It still left.
                    self.cue = self.boundary.take().map(|(cue, _)| cue);
                    self.cursor
                };
                self.departed = Some(id);
                self.out.push(Effect::Park(park));
                self.finish(now, None);
                self.last_local = Some(park);
                if returning {
                    self.out.push(Effect::Send(id, Msg::Parked(e)));
                }
            }
            Msg::Parked(e) if self.sending() && self.exclusive && e == self.epoch => {
                if let Some((Transfer::Return(edge), _)) = self.pending {
                    self.owner_peer = Some(id);
                    self.finish(now, Some(edge));
                    self.last_local = Some(self.screens.arrive(Some(edge)));
                    self.arrival(edge);
                }
            }
            Msg::Stop(e) if e == self.epoch => {
                // Legacy senders use Stop both for returning at an edge
                // and for cancellation. Never infer this for new peers.
                if let Some((cue, t)) = self.boundary.take() {
                    if !self.handoff
                        && now.saturating_duration_since(t) < Duration::from_millis(200)
                    {
                        self.cue = Some(cue);
                        self.departed = Some(id);
                        self.out.push(Effect::Park(self.cursor));
                    }
                }
                self.finish(now, None)
            }
            Msg::Boundary(e, edge)
                if self.sending()
                    && e == self.epoch
                    && self.auto
                    && self.held.is_empty()
                    && self.pending.is_none() =>
            {
                if let Some(next) = r.adjacent(id, edge.side) {
                    // Published 0.1.3 reports every outward movement at
                    // the boundary. Count at most one fresh delta per report.
                    if !self.handoff && r.edge_resistance {
                        let dx = std::mem::take(&mut self.legacy_dx);
                        let point = self.screens.arrive(Some(edge.across()));
                        if dx == 0
                            || (edge.side == Side::Right) != (dx > 0)
                            || !self.push(next, point, edge.side, dx as i32, now)
                        {
                            return;
                        }
                    }
                    self.send(self.leave_message());
                    if next != r.me {
                        // Crossing between two remote monitors never reveals
                        // the physical source or animates its own screen.
                        self.cancel_pressure();
                        self.exclusive = false;
                        self.handoff = false;
                        self.leaving = Some(Departure::Transit);
                        self.offer(r, next, Some(edge.across()), now);
                    } else if self.exclusive {
                        self.pending = Some((Transfer::Return(edge.across()), now));
                    } else {
                        self.finish(now, Some(edge.across()));
                        self.arrival(edge.across())
                    }
                }
            }
            Msg::Input(e, input) if self.role == Role::Receiver && e == self.epoch => {
                self.accept(id, input, now)
            }
            _ => {}
        }
    }
    fn accept(&mut self, id: Id, input: Input, now: Instant) {
        match input {
            Input::Move(dx, dy) => {
                if let Some(entered) = self.entered {
                    // A mixed-version sender can report its own cursor warp
                    // as a half-screen physical delta just after edge entry.
                    if now.saturating_duration_since(entered) < Duration::from_millis(80) {
                        let screen = self.screens.nearest(self.cursor);
                        if i32::from(dx).abs() > (screen.w / 4).max(96)
                            || i32::from(dy).abs() > (screen.h / 4).max(96)
                        {
                            return;
                        }
                    } else {
                        self.entered = None;
                    }
                }
                let p = Point {
                    x: self.cursor.x + dx as i32,
                    y: self.cursor.y + dy as i32,
                };
                let q = self.screens.nearest(p).near(p);
                self.sample_motion(i32::from(dx), q.y);
                self.cursor = q;
                if self.boundary.is_some_and(|(cue, _)| cue.point.x != q.x) {
                    self.boundary = None;
                }
                // Process every delta, including reversals at clamped edges.
                // Replace only a placement still queued in this UI turn.
                if self.pending_hover() {
                    self.out[0] = Effect::Move(q);
                } else {
                    self.out.push(Effect::Move(q));
                }
                if self.held.is_empty() && self.auto {
                    if let Some(edge) = self.screens.edge(q, dx as i32) {
                        if self.push_edges[usize::from(edge.side == Side::Right)]
                            && !self.push(id, q, edge.side, dx as i32, now)
                        {
                            return;
                        }
                        self.boundary = Some((
                            Cue {
                                point: q,
                                side: edge.side,
                                arriving: false,
                            },
                            now,
                        ));
                        self.send(Msg::Boundary(self.epoch, edge));
                    } else {
                        self.off_edge(q, dx as i32, now);
                    }
                }
            }
            Input::Press(k, on) => {
                self.cancel_pressure();
                self.boundary = None;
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
            Input::Scroll(x, y) => {
                self.cancel_pressure();
                self.boundary = None;
                self.out.push(Effect::Scroll(x, y))
            }
        }
    }
}
#[cfg(test)]
mod tests;
