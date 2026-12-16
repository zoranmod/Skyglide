//! Only the physical source chooses the next computer. A receiving peer
//! cannot forward events, choose a third peer, or start a second session.
use crate::{config::Id, layout::Cell};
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
    Top,
    Bottom,
}
impl Side {
    fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
        }
    }
    pub fn vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
    pub fn along(self, p: Point) -> i32 {
        if self.vertical() {
            p.x
        } else {
            p.y
        }
    }
    fn normal(self, p: Point) -> i32 {
        if self.vertical() {
            p.y
        } else {
            p.x
        }
    }
    fn border(self, r: Screen) -> i32 {
        match self {
            Self::Left => r.x,
            Self::Right => r.x + r.w - 1,
            Self::Top => r.y,
            Self::Bottom => r.y + r.h - 1,
        }
    }
}
// The original wire name "height" also carries relative X at top/bottom.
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
                Side::Top => r.y,
                Side::Bottom => -(r.y + r.h),
            })
            .unwrap()
    }
    // Use a common coordinate range for all displays sharing the outer
    // border. A gap keeps its geometry, but cannot receive the pointer.
    fn span(&self, side: Side) -> (i32, i32, i32) {
        let border = side.border(self.exterior(side));
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for &r in &self.0 {
            if side.border(r) == border {
                let (start, len) = if side.vertical() {
                    (r.x, r.w)
                } else {
                    (r.y, r.h)
                };
                lo = lo.min(start);
                hi = hi.max(start + len - 1);
            }
        }
        (border, lo, hi)
    }
    pub fn arrive(&self, edge: Option<Edge>) -> Point {
        let Some(e) = edge else {
            return self.0[0].center();
        };
        let (border, lo, hi) = self.span(e.side);
        let along = lo + (f64::from(hi - lo) * f64::from(e.height) / 65535.).round() as i32;
        let normal = border
            + if matches!(e.side, Side::Left | Side::Top) {
                4
            } else {
                -4
            };
        let point = if e.side.vertical() {
            Point {
                x: along,
                y: normal,
            }
        } else {
            Point {
                x: normal,
                y: along,
            }
        };
        self.0
            .iter()
            .filter(|&&r| e.side.border(r) == border)
            .map(|r| r.near(point))
            .min_by_key(|&p| (along.abs_diff(e.side.along(p)), e.side.along(p)))
            .expect("the exterior display belongs to the border")
    }
    fn edge(&self, p: Point, delta: Point) -> Option<Edge> {
        let r = self.nearest(p);
        let p = r.near(p);
        let horizontal = if delta.x < 0 { Side::Left } else { Side::Right };
        let vertical = if delta.y < 0 { Side::Top } else { Side::Bottom };
        for side in [horizontal, vertical] {
            if side.normal(delta) == 0 || side.normal(p) != side.border(r) {
                continue;
            }
            let (start, len) = if side.vertical() {
                (r.x, r.w)
            } else {
                (r.y, r.h)
            };
            let along = side.along(p) - start;
            let (border, lo, hi) = self.span(side);
            if along < 5 || along >= len - 5 || border != side.border(r) {
                continue;
            }
            return Some(Edge {
                side,
                height: (f64::from(side.along(p) - lo) * 65535. / f64::from(hi - lo)).round()
                    as u16,
            });
        }
        None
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
pub struct Vertical {
    entry: Option<Edge>,
    exits: [bool; 2],
    resistance: bool,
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
        // Keep the old edge field horizontal. A pre-0.1.8 receiver
        // treats vertical arrival as manual entry at screen centre.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vertical: Option<Vertical>,
        // Cosmetic only. The source knows the next destination even if two
        // receivers are not paired with one another. No names or addresses.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mac_exits: Option<[bool; 4]>,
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
    pub macs: Vec<Id>,
    pub cells: Vec<Cell>,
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
        let cell = |i: usize| self.cells.get(i).copied().unwrap_or(Cell(i as i8, 0));
        let Cell(x, y) = cell(i);
        self.row
            .iter()
            .enumerate()
            .filter_map(|(j, id)| {
                let Cell(u, v) = cell(j);
                let d = match side {
                    Side::Left if v == y => x - u,
                    Side::Right if v == y => u - x,
                    Side::Top if u == x => y - v,
                    Side::Bottom if u == x => v - y,
                    _ => 0,
                };
                (d > 0).then_some((d, *id))
            })
            .min_by_key(|p| p.0)
            .map(|p| p.1)
    }
}
const DOUBLE: Duration = Duration::from_millis(400);
const TIMEOUT: Duration = Duration::from_millis(1000);

// Ignore the entire movement that reached the edge, including overshoot.
// Only fresh outward movement adds pressure. A timer can only clear it.
const PUSH_DISTANCE: u32 = 80;
const PUSH_MS: u128 = 180;
const PUSH_IDLE: Duration = Duration::from_millis(300);
// Sliding alone never advances a push. Small gaps between outward samples
// are normal when a trackpad or mouse reports the two axes separately.
const SLIDE_TOLERANCE: u32 = 24;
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

// A final one-axis mouse report can erase an entire diagonal, especially
// when motion is rounded to whole points. Filter only the painted heading.
// Raw motion still determines the edge, pressure, position and handoff.
#[derive(Default)]
struct WaveHeading {
    diagonal: Option<(Instant, Point)>,
    straight: u32,
}
impl WaveHeading {
    fn sample(&mut self, delta: Point, now: Instant, held: bool) -> Point {
        if delta.x != 0 && delta.y != 0 {
            self.diagonal = Some((now, delta));
            self.straight = 0;
        } else if let Some((at, direction)) = self.diagonal {
            let (step, previous) = if delta.x != 0 {
                (delta.x, direction.x)
            } else {
                (delta.y, direction.y)
            };
            // Six consecutive units on one axis are a deliberate correction.
            // A reversal or a new gesture must take effect immediately.
            self.straight = self.straight.saturating_add(step.unsigned_abs());
            if step.signum() == previous.signum()
                && self.straight < 6
                && (held || now.saturating_duration_since(at) < Duration::from_millis(48))
            {
                return direction;
            }
            self.diagonal = None;
        }
        delta
    }
}

struct Pressure {
    cue: Cue, // Stable identity for one animation, even when the contact moves.
    contact: Point,
    peer: Id,
    first: Instant,
    last: Instant,
    distance: u32,
}
impl Pressure {
    fn matches(&self, point: Point, now: Instant) -> bool {
        self.cue.side.normal(self.cue.point) == self.cue.side.normal(point)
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
    wave_travel: [u64; 2],
    // A short visual speed estimate only. A resting glow cannot complete a push.
    wave_start: Instant,
    wave_base: [u64; 2],
    wave_velocity: f32,
    resting_edge: Option<Cue>,
    wave_point: Point,
    arrival_origin: Option<(Point, Edge)>,
    wave_heading: WaveHeading,
    wave_push: Point,
    pub wave_mac: bool,
    mac_exits: [bool; 4],
    vertical: Option<Vertical>,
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
            wave_travel: [0; 2],
            wave_start: now,
            wave_base: [0; 2],
            wave_velocity: 0.,
            resting_edge: None,
            wave_point: Point::default(),
            arrival_origin: None,
            wave_heading: WaveHeading::default(),
            wave_push: Point::default(),
            wave_mac: false,
            mac_exits: [false; 4],
            vertical: None,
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
    pub fn pressure_contact(&self, cue: Cue) -> Option<Point> {
        self.pressure
            .as_ref()
            .filter(|p| p.cue == cue)
            .map(|p| p.contact)
    }
    pub fn wave_sample(&self, side: Side) -> (u64, i32) {
        (
            self.wave_travel[side.vertical() as usize],
            side.along(self.wave_point),
        )
    }
    // Sample the existing position only at paint time. Never start a trail
    // from a manual switch, a parked pointer or an interrupted handoff.
    pub fn arrival_point(&self) -> Option<Point> {
        (self.arrival_origin.is_some() && !self.hidden()).then_some(self.wave_point)
    }
    // Project motion onto the seam without including the four-coordinate
    // cursor placement inset in the angle of the wave. The filament uses the real tip.
    pub fn arrival_path_point(&self, seam: Point) -> Option<Point> {
        let p = self.arrival_point()?;
        let (start, _) = self.arrival_origin?;
        Some(Point {
            x: seam.x.saturating_add(p.x.saturating_sub(start.x)),
            y: seam.y.saturating_add(p.y.saturating_sub(start.y)),
        })
    }
    // The last outward vector survives the handoff acknowledgement. A
    // clamped cursor position alone cannot describe an oblique push.
    pub fn wave_push(&self, side: Side) -> (f32, f32) {
        (
            side.normal(self.wave_push).unsigned_abs() as f32,
            -(side.along(self.wave_push) as f32),
        )
    }
    pub fn wave_axes(&self) -> [u64; 2] {
        self.wave_travel
    }
    pub fn resting(&self, cue: Cue) -> bool {
        self.resting_edge == Some(cue) && !self.hidden()
    }
    pub fn approach_speed(&self) -> f32 {
        // Include travel received before the first 8 ms sample completes.
        let [x, y] = [0, 1].map(|i| self.wave_travel[i].wrapping_sub(self.wave_base[i]) as f32);
        self.wave_velocity.max((x.hypot(y) / 0.035).min(6000.))
    }
    fn sample_heading(&mut self, delta: Point, now: Instant) -> Point {
        let held = self.resting_edge.take().is_some() || self.pressure.is_some();
        self.wave_heading.sample(delta, now, held)
    }
    fn sample_motion(&mut self, delta: Point, point: Point, now: Instant) {
        for (sum, d) in self.wave_travel.iter_mut().zip([delta.x, delta.y]) {
            *sum = sum.wrapping_add(u64::from(d.unsigned_abs()))
        }
        let dt = now.saturating_duration_since(self.wave_start).as_secs_f32();
        if dt >= 0.008 {
            let [x, y] = [0, 1].map(|i| self.wave_travel[i].wrapping_sub(self.wave_base[i]) as f32);
            if dt > 0.09 {
                self.wave_velocity = 0.;
            }
            let measured = (x.hypot(y) / dt.min(0.035)).min(6000.);
            self.wave_velocity += (measured - self.wave_velocity) * (dt / 0.035).min(1.);
            self.wave_base = self.wave_travel;
            self.wave_start = now;
        }
        self.wave_point = point;
    }
    pub fn cancel_pressure(&mut self) {
        self.wave_heading = WaveHeading::default();
        self.resting_edge = None;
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
    pub fn raw_motion(&self, route: &Route, point: Point, delta: Point) -> bool {
        delta != Point::default()
            && self.needs_edge_motion(route)
            && (self.pressure.is_some()
                || self
                    .screens
                    .edge(point, delta)
                    .is_some_and(|edge| route.adjacent(route.me, edge.side).is_some()))
    }
    #[cfg(any(windows, test))]
    pub fn hook_motion(
        &self,
        route: &Route,
        p: Point,
        previous: Point,
        raw: bool,
    ) -> Option<Point> {
        let delta = Point {
            x: p.x - previous.x,
            y: p.y - previous.y,
        };
        if self.active() || self.hidden() {
            return Some(delta);
        }
        if raw {
            if let Some(push) = &self.pressure {
                // The hook can report only the along-edge part before the
                // matching raw packet. A zero delta would still be inferred
                // from p and cancel a fast diagonal as a pure slide.
                let side = push.cue.side;
                let clipped = self.screens.nearest(p).near(p);
                if side.normal(clipped) == side.normal(push.contact) {
                    return None;
                }
                return Some(Point::default());
            }
        }
        if p == previous && self.pressure.is_none() && route.edge_resistance {
            return Some(
                [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .into_iter()
                    .map(|(x, y)| Point { x, y })
                    .find(|&d| self.raw_motion(route, p, d))
                    .unwrap_or_default(),
            );
        }
        Some(delta)
    }
    fn push(&mut self, peer: Id, point: Point, side: Side, dx: i32, now: Instant) -> bool {
        if let Some(p) = &mut self.pressure {
            if p.peer == peer && p.cue.side == side && p.matches(point, now) {
                // A fast flick cannot punch through in one frame. Limit how
                // much travel counts early in the push, even at high DPI.
                let ms = now.saturating_duration_since(p.first).as_millis();
                let cap = (ms.min(PUSH_MS) * PUSH_DISTANCE as u128 / PUSH_MS) as u32;
                p.distance = p.distance.saturating_add(dx.unsigned_abs()).min(cap);
                // Count only the outward component. A diagonal push can move
                // arbitrarily far along this same edge without losing progress.
                p.contact = point;
                p.last = now;
                return p.distance == PUSH_DISTANCE;
            }
        }
        self.pressure = Some(Pressure {
            contact: point,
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
    fn off_edge(&mut self, point: Point, delta: Point, now: Instant) {
        if self.pressure.as_ref().is_some_and(|p| {
            let side = p.cue.side;
            side.normal(delta) != 0
                || !p.matches(point, now)
                || side.along(p.contact).abs_diff(side.along(point)) > SLIDE_TOLERANCE
        }) {
            self.cancel_pressure()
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
        self.arrival_origin = None;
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
        let entry = self.screens.arrive(Some(edge));
        let mut point = entry;
        if edge.side.vertical() {
            point.y = edge.side.border(r)
        } else {
            point.x = edge.side.border(r)
        }
        self.wave_velocity = 0.;
        self.wave_base = self.wave_travel;
        self.wave_start = Instant::now();
        self.wave_point = entry;
        self.arrival_origin = Some((entry, edge));
        self.cue = Some(Cue {
            point,
            side: edge.side,
            arriving: true,
        });
    }
    fn finish(&mut self, now: Instant, edge: Option<Edge>) {
        self.arrival_origin = None;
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
    fn anchor(&self, vertical: bool) -> Point {
        // Allow relative motion in both directions even at a clamped
        // Windows edge. Keep the anchor near the exit at its actual height.
        let s = self.screens.nearest(self.home);
        let margin = 32.min((s.w - 1) / 2);
        let mut p = s.near(self.home);
        p.x = p.x.clamp(s.x + margin, s.x + s.w - 1 - margin);
        if vertical {
            let margin = 32.min((s.h - 1) / 2);
            p.y = p.y.clamp(s.y + margin, s.y + s.h - 1 - margin);
        }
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
            self.out
                .push(Effect::Park(self.anchor(entry.side.vertical())));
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
            edge: edge.filter(|e| !e.side.vertical()),
            vertical: Some(Vertical {
                entry: edge.filter(|e| e.side.vertical()),
                exits: [Side::Top, Side::Bottom]
                    .map(|s| route.auto && route.adjacent(id, s).is_some()),
                resistance: route.edge_resistance,
            }),
            keyboard: self.keys,
            auto: self.auto,
            handoff: true,
            exclusive: true,
            push_edges: Some(route.push_edges(id)),
            mac_exits: Some(
                [Side::Left, Side::Right, Side::Top, Side::Bottom].map(|side| {
                    route
                        .adjacent(id, side)
                        .is_some_and(|next| route.macs.contains(&next))
                }),
            ),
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
            // Expire the push, but preserve the visual heading through a
            // small nudge at rest. Clicks, retreat and teardown reset both.
            self.resting_edge = self.pressure().map(|(cue, _)| cue);
            self.pressure = None;
            self.legacy_dx = 0;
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
    #[cfg(test)]
    pub fn local_move(&mut self, route: &Route, p: Point, dx: i32, drag: bool, now: Instant) {
        self.local_motion(route, p, Point { x: dx, y: 0 }, drag, now)
    }
    pub fn local_motion(
        &mut self,
        route: &Route,
        p: Point,
        mut delta: Point,
        drag: bool,
        now: Instant,
    ) {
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
        self.sample_motion(delta, p, now);
        self.last_motion = Some(now);
        let last = self.last_local.replace(p);
        if !route.auto || drag || now < self.blocked_until {
            self.cancel_pressure();
            return;
        }
        if let Some(last) = last {
            if delta.x == 0 {
                delta.x = p.x - last.x
            }
            if delta.y == 0 {
                delta.y = p.y - last.y
            }
        }
        let heading = self.sample_heading(delta, now);
        if let Some(edge) = self.screens.edge(p, delta) {
            if let Some(next) = route.adjacent(route.me, edge.side) {
                self.wave_mac = route.macs.contains(&next);
                self.wave_push = heading;
                if route.edge_resistance
                    && !self.push(next, p, edge.side, edge.side.normal(delta), now)
                {
                    return;
                }
                self.start(route, next, Some(edge.across()), p, now);
                return;
            }
        }
        self.off_edge(p, delta, now);
    }
    #[cfg(any(test, target_os = "macos"))]
    pub fn mac_modifier(&self, key: u16, scan: u16, flags: u64) -> bool {
        crate::keys::modifier_down(key, flags, self.held.contains(&Held::Key(scan)))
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
                self.arrival_origin = None;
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
        // After A -> B -> C, B may still be parked for A. A physical
        // request from B ends just that old session. Stop is epoch-checked
        // on B, and cannot release or interrupt the new peer C.
        if let Msg::Claim(epoch) = m {
            if self.cursor_peer() != Some(id) {
                self.out.push(Effect::Send(id, Msg::Stop(epoch)));
                return;
            }
        }
        if let Msg::Enter {
            epoch,
            edge,
            keyboard,
            auto,
            handoff,
            exclusive,
            push_edges,
            vertical,
            mac_exits,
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
            self.vertical = vertical;
            self.mac_exits = mac_exits.unwrap_or([r.macs.contains(&id); 4]);
            let edge = edge.or_else(|| vertical?.entry.filter(|e| e.side.vertical()));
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
                    None => self.out.push(Effect::Park(self.anchor(false))),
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
                let delta = Point {
                    x: dx as i32,
                    y: dy as i32,
                };
                self.sample_motion(delta, q, now);
                self.cursor = q;
                if self
                    .boundary
                    .is_some_and(|(cue, _)| cue.side.normal(cue.point) != cue.side.normal(q))
                {
                    self.boundary = None;
                }
                // Process every delta, including reversals at clamped edges.
                // Replace only a placement still queued in this UI turn.
                if self.pending_hover() {
                    self.out[0] = Effect::Move(q);
                } else {
                    self.out.push(Effect::Move(q));
                }
                let heading = self.sample_heading(delta, now);
                if self.held.is_empty() && self.auto {
                    if let Some(mut edge) = self.screens.edge(q, delta) {
                        let resist = if edge.side.vertical() {
                            let Some(v) = self
                                .vertical
                                .filter(|v| v.exits[usize::from(edge.side == Side::Bottom)])
                            else {
                                self.cancel_pressure();
                                return;
                            };
                            v.resistance
                        } else {
                            self.push_edges[usize::from(edge.side == Side::Right)]
                        };
                        self.wave_mac = self.mac_exits[edge.side as usize];
                        self.wave_push = heading;
                        if resist && !self.push(id, q, edge.side, edge.side.normal(delta), now) {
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
                        // Going straight back through the same seam should
                        // not round the position twice on different displays.
                        if let Some((origin, entry)) = self.arrival_origin {
                            if entry.side == edge.side
                                && edge.side.along(q) == edge.side.along(origin)
                            {
                                edge.height = entry.height;
                            }
                        }
                        self.send(Msg::Boundary(self.epoch, edge));
                    } else {
                        self.off_edge(q, delta, now);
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
