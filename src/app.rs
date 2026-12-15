use crate::{
    config::{Id, Settings, MAX},
    engine::{Effect, Engine, Input, Msg, Point, Role, Route, Screens},
    name_field::{Edit, NameField},
    net::{self, Access, Event, Link, Review},
    platform,
    update::{Step, Updater},
};
use std::{
    collections::HashMap,
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Home,
    Settings,
    Pair,
    Forget(Id),
    Rename(Id),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputStatus {
    Idle,
    Ready,
    Unavailable,
    #[cfg(any(target_os = "macos", test))]
    Needs(Permission),
}
#[cfg(any(target_os = "macos", test))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Permission {
    Accessibility,
    DeviceControl,
    AppControl,
    InputMonitoring,
}
#[cfg(any(target_os = "macos", test))]
impl Permission {
    // Different names for the same Core Graphics posting permission in System Settings.
    pub fn posting(major: isize, minor: isize) -> Self {
        match (major, minor) {
            (..=26, _) => Self::Accessibility,
            (27, ..=2) => Self::DeviceControl,
            _ => Self::AppControl,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Select(Id),
    Auto,
    EdgeResistance,
    Keyboard,
    Settings,
    Back,
    Quit,
    Pair,
    Agree,
    Cancel,
    Theme(u8),
    Pick(Id),
    TogglePause(Id),
    Place(Id, usize),
    Position(Id, crate::layout::Position),
    SwapSides,
    Login,
    Rename(Id),
    SaveName,
    ResetName,
    Update(Step),
    Forget(Id),
    Remove,
    #[cfg(any(target_os = "macos", test))]
    Permissions(Permission),
}
#[derive(Default, Clone, Copy, PartialEq)]
pub enum Command {
    #[default]
    None,
    Close,
    Quit,
    #[cfg(any(target_os = "macos", test))]
    Permissions {
        permission: Permission,
        prompt: bool,
    },
}

struct Pairing {
    expires: Instant,
    review: Option<Review>,
    approved: bool,
}

pub struct App {
    pub cfg: Settings,
    pub engine: Engine,
    pub route: Route,
    links: HashMap<Id, Link>,
    rx: Option<Receiver<Event>>,
    access: Option<Access>,
    pairing: Option<Pairing>,
    pub page: Page,
    pub name: NameField,
    pub updater: Updater,
    pub selected: Id,
    pub login: bool,
    pub open: bool,
    pub dirty: bool,
    pub warning: Option<&'static str>,
    pub input: InputStatus,
    #[cfg(any(target_os = "macos", test))]
    pub requested: Option<Permission>,
    pub network_failed: bool,
    last_ping: Instant,
}
impl App {
    pub fn new(cfg: Settings, screens: Screens, live: bool) -> Self {
        let (access, rx) = if live {
            let (a, b) = net::start(&cfg);
            (Some(a), Some(b))
        } else {
            (None, None)
        };
        let route = Route {
            me: cfg.me,
            row: vec![cfg.me],
            macs: Vec::new(),
            cells: Vec::new(),
            auto: cfg.auto,
            edge_resistance: cfg.edge_resistance,
            keyboard: cfg.keyboard,
        };
        Self {
            route,
            selected: cfg.me,
            login: false,
            cfg,
            engine: Engine::new(screens),
            access,
            rx,
            links: HashMap::new(),
            pairing: None,
            page: Page::Home,
            name: NameField::default(),
            updater: Updater::default(),
            open: false,
            dirty: true,
            warning: None,
            network_failed: false,
            #[cfg(any(target_os = "macos", test))]
            requested: None,
            input: if live {
                InputStatus::Idle
            } else {
                InputStatus::Ready
            },
            last_ping: Instant::now(),
        }
    }
    pub fn online(&self, id: &Id) -> bool {
        self.route.row.contains(id)
    }
    pub fn needs_input(&self) -> bool {
        !self.links.is_empty()
    }
    pub fn set_input(&mut self, status: InputStatus) {
        if status != self.input {
            #[cfg(any(target_os = "macos", test))]
            {
                self.requested = None;
            }
            let was_ready = self.input == InputStatus::Ready;
            self.input = status;
            self.dirty = true;
            if was_ready {
                self.stop()
            }
        }
    }
    pub fn tip(&self) -> String {
        if let Some(id) = self.engine.peer {
            let name = self
                .cfg
                .row
                .iter()
                .find(|p| p.id == id)
                .map_or("computer", |p| p.label());
            let role = match self.engine.role {
                Role::Receiver => "Controlled by",
                Role::Sender => "On",
                _ => "Connecting to",
            };
            format!("SkyGlide · {role} {name} · Esc twice to return")
        } else {
            format!("SkyGlide · {} connected", self.route.row.len() - 1)
        }
    }
    pub fn pair_view(&self) -> (Option<(&str, u32)>, bool) {
        self.pairing.as_ref().map_or((None, false), |v| {
            (
                v.review.as_ref().map(|r| (r.peer.name.as_str(), r.code)),
                v.approved,
            )
        })
    }
    fn refresh(&mut self) {
        self.engine.cancel_pressure();
        self.route.auto = self.cfg.auto;
        self.route.edge_resistance = self.cfg.edge_resistance;
        self.route.keyboard = self.cfg.keyboard;
        self.route.cells.clear();
        self.route.row.clear();
        self.route.macs.clear();
        for (cell, p) in self.cfg.cells().into_iter().zip(&self.cfg.row) {
            if p.id == self.cfg.me
                || (self.links.contains_key(&p.id) && !self.cfg.paused.contains(&p.id))
            {
                self.route.cells.push(cell);
                self.route.row.push(p.id);
                if p.mac {
                    self.route.macs.push(p.id);
                }
            }
        }
        if let Some(a) = &self.access {
            a.update(&self.cfg, self.pairing.as_ref().map(|p| p.expires))
        }
        self.dirty = true;
    }
    fn save(&mut self, updated: Settings) -> bool {
        if self.access.is_some() && updated.save().is_err() {
            self.warning = Some("Could not save settings.");
            self.dirty = true;
            return false;
        }
        self.cfg = updated;
        self.refresh();
        true
    }
    fn cancel_pair(&mut self) {
        self.pairing = None;
        self.page = Page::Home;
        self.refresh()
    }
    pub fn show(&mut self) {
        // Input sharing never grants access to local pairing or device settings.
        if self.engine.cursor_peer().is_some() {
            self.stop()
        }
        self.engine.cancel_pressure();
        self.selected = self.cfg.me;
        self.page = Page::Home;
        self.open = true;
        self.dirty = true;
    }
    pub fn close(&mut self) {
        self.open = false;
        if self.pairing.is_some() {
            self.cancel_pair()
        }
        self.page = Page::Home;
        self.name = NameField::default();
    }
    pub fn allows_switch(&self) -> bool {
        self.input == InputStatus::Ready && (!self.open || self.page == Page::Home)
    }

    // A trusted peer can enter only after the idle home window is gone.
    // Never dismiss a pressed control, pairing review or settings editor.
    fn prepare_entry(&mut self, dismiss: &mut impl FnMut() -> bool) -> bool {
        if !self.allows_switch() {
            return false;
        }
        if self.open {
            if !dismiss() {
                return false;
            }
            self.close();
        }
        true
    }
    pub fn editing_name(&self) -> bool {
        self.open && matches!(self.page, Page::Rename(_))
    }
    pub fn edit_name(&mut self, key: Edit<'_>, shift: bool) {
        if self.editing_name() {
            self.name.edit(key, shift);
            self.warning = None;
            self.dirty = true;
        }
    }
    pub fn click(&mut self, a: Action, cursor: Point) -> Command {
        self.dirty = true;
        self.warning = None;
        let now = Instant::now();
        let mut cfg = self.cfg.clone();
        let a = match a {
            Action::Pick(id) if self.page == Page::Home => Action::Select(id),
            Action::SwapSides if self.page == Page::Home && cfg.row.len() == 2 => {
                Action::Place(cfg.row[0].id, 1)
            }
            other => other,
        };
        match a {
            Action::TogglePause(id)
                if self.open
                    && matches!(self.page, Page::Home | Page::Settings)
                    && id != cfg.me
                    && cfg.row.iter().any(|p| p.id == id) =>
            {
                if cfg.paused.contains(&id) {
                    cfg.paused.retain(|p| *p != id);
                    self.save(cfg);
                } else {
                    cfg.paused.push(id);
                    // Save and close admission before dropping the live transport.
                    // A failed save keeps the previous session and tile intact.
                    if self.save(cfg) {
                        if self.engine.cursor_peer() == Some(id) {
                            self.stop()
                        }
                        self.links.remove(&id);
                    }
                }
            }
            Action::Select(id) => {
                if id != cfg.me
                    && !cfg.paused.contains(&id)
                    && self.input == InputStatus::Ready
                    && self.online(&id)
                {
                    self.engine.start(&self.route, id, None, cursor, now);
                    self.flush();
                    return Command::Close;
                } else if id == cfg.me {
                    return Command::Close;
                }
            }
            Action::Auto => {
                cfg.auto = !cfg.auto;
                self.save(cfg);
            }
            Action::EdgeResistance => {
                cfg.edge_resistance = !cfg.edge_resistance;
                self.save(cfg);
            }
            Action::Keyboard => {
                cfg.keyboard = !cfg.keyboard;
                self.save(cfg);
            }
            Action::Settings => {
                self.selected = cfg.me;
                self.login = self.access.is_some() && platform::login::enabled();
                self.page = Page::Settings;
            }
            Action::Login if self.page == Page::Settings && self.open && self.access.is_some() => {
                if let Err(reason) = platform::login::set(!self.login) {
                    self.warning = Some(reason);
                }
                self.login = platform::login::enabled();
            }
            Action::Update(step)
                if self.open && self.page == Page::Settings && self.access.is_some() =>
            {
                if self.updater.click(step) {
                    self.stop();
                    return Command::Quit;
                }
            }
            Action::Back | Action::Cancel => {
                if matches!(self.page, Page::Forget(_) | Page::Rename(_)) {
                    self.name = NameField::default();
                    self.page = Page::Settings
                } else {
                    self.cancel_pair()
                }
            }
            Action::Theme(t) => {
                cfg.theme = t.min(2);
                self.save(cfg);
            }
            Action::Pick(id)
                if self.page == Page::Settings && cfg.row.iter().any(|p| p.id == id) =>
            {
                self.selected = id
            }
            Action::Position(id, pos)
                if self.open && matches!(self.page, Page::Home | Page::Settings) =>
            {
                if cfg.position(id, pos) {
                    self.selected = id;
                    self.save(cfg);
                }
            }
            Action::Place(id, at)
                if self.open
                    && matches!(self.page, Page::Home | Page::Settings)
                    && at < cfg.row.len() =>
            {
                if let Some(from) = cfg.row.iter().position(|p| p.id == id) {
                    self.selected = id;
                    if at != from {
                        cfg.place(from, at);
                        self.save(cfg);
                    }
                }
            }
            Action::Rename(id) if self.page == Page::Settings => {
                if let Some(peer) = cfg.row.iter().find(|p| p.id == id) {
                    self.name = NameField::new(peer.label());
                    self.page = Page::Rename(id);
                }
            }
            Action::SaveName | Action::ResetName => {
                if let Page::Rename(id) = self.page {
                    let value = if a == Action::ResetName {
                        ""
                    } else {
                        self.name.text.trim()
                    };
                    if a == Action::SaveName && value.is_empty() {
                        self.warning = Some("Enter a name or choose Reset.");
                        return Command::None;
                    }
                    if let Some(peer) = cfg.row.iter_mut().find(|p| p.id == id) {
                        peer.rename(value);
                        let announce = id == cfg.me && peer.label() != self.cfg.local().label();
                        if self.save(cfg) {
                            if announce {
                                // Reuse the authenticated hello for backwards compatibility.
                                // The next discovery cycle reconnects without a new pairing.
                                self.stop();
                                self.links.clear();
                                self.refresh();
                            }
                            self.name = NameField::default();
                            self.page = Page::Settings;
                        }
                    }
                }
            }
            Action::Forget(id) if id != cfg.me => self.page = Page::Forget(id),
            Action::Remove => {
                if let Page::Forget(id) = self.page {
                    if id != cfg.me {
                        cfg.row.retain(|p| p.id != id);
                        cfg.paused.retain(|p| *p != id);
                        cfg.normalize_layout();
                        if self.save(cfg) {
                            self.links.remove(&id);
                            self.selected = self.cfg.me;
                            self.page = Page::Settings;
                            self.refresh()
                        }
                    }
                }
            }
            Action::Pair if !self.network_failed && cfg.row.len() < MAX => {
                self.page = Page::Pair;
                self.pairing = Some(Pairing {
                    expires: now + Duration::from_secs(100),
                    review: None,
                    approved: false,
                });
                self.refresh()
            }
            Action::Agree => {
                if let Some(p) = self.pairing.as_mut() {
                    if let Some(r) = &p.review {
                        if !p.approved && now < p.expires {
                            p.approved = r.reply.try_send(true).is_ok()
                        }
                    }
                }
            }
            #[cfg(any(target_os = "macos", test))]
            Action::Permissions(p)
                if self.input == InputStatus::Needs(p) && !self.network_failed =>
            {
                // A second click should go to Settings without asking macOS
                // to present the same prompt again. set_input clears this on
                // a new permission, a successful check or disconnection.
                let prompt = self.requested.replace(p) != Some(p);
                return Command::Permissions {
                    permission: p,
                    prompt,
                };
            }
            Action::Quit => {
                self.stop();
                return Command::Quit;
            }
            _ => {}
        }
        Command::None
    }
    fn session(&mut self, e: Event, dismiss: &mut impl FnMut() -> bool) {
        if !matches!(e, Event::Message(_, _, Msg::Input(_, Input::Move(..)), _)) {
            self.flush();
        }
        let now = Instant::now();
        match e {
            Event::Failed => {
                self.network_failed = true;
                self.cancel_pair()
            }
            Event::Review(r) => {
                if self.cfg.paused.contains(&r.peer.id) {
                    return;
                }
                if let Some(p) = self.pairing.as_mut() {
                    if p.review.is_none() && now < p.expires && self.open {
                        p.review = Some(r);
                        self.dirty = true
                    }
                }
            }
            Event::Online(link) => {
                let id = link.peer.id;
                let approved = self.pairing.as_ref().is_some_and(|p| {
                    p.approved
                        && now < p.expires
                        && p.review
                            .as_ref()
                            .is_some_and(|r| r.serial == link.serial && r.peer.id == id)
                });
                let known = self.cfg.row.iter().any(|p| p.id == id);
                if self.cfg.paused.contains(&id) || (!known && !approved) || id == self.cfg.me {
                    return;
                }
                if approved {
                    if !known {
                        if self.cfg.row.len() >= MAX {
                            return;
                        }
                        let mut cfg = self.cfg.clone();
                        cfg.add_peer(link.peer.clone());
                        if !self.save(cfg) {
                            self.cancel_pair();
                            return;
                        }
                    }
                    self.cancel_pair();
                    self.selected = id;
                    self.login = self.access.is_some() && platform::login::enabled();
                    self.page = Page::Settings;
                }
                // A name learned over the authenticated connection never
                // overwrites a nickname the user set on this computer.
                if let Some(p) = self.cfg.row.iter().find(|p| p.id == id) {
                    if p.name != link.peer.name || p.mac != link.peer.mac {
                        let mut cfg = self.cfg.clone();
                        let updated = cfg.row.iter_mut().find(|p| p.id == id).unwrap();
                        updated.name.clone_from(&link.peer.name);
                        updated.mac = link.peer.mac;
                        self.save(cfg);
                    }
                }
                if self.engine.cursor_peer() == Some(id) {
                    self.stop()
                }
                let _ = link.tx.try_send(Msg::Ping);
                self.links.insert(id, link);
                self.refresh();
            }
            Event::Down(id, serial) => {
                if self
                    .pairing
                    .as_ref()
                    .and_then(|p| p.review.as_ref())
                    .is_some_and(|r| r.serial == serial)
                {
                    self.cancel_pair();
                    self.warning = Some("Pairing cancelled. Try again.");
                }
                if self.links.get(&id).is_some_and(|s| s.serial == serial) {
                    self.links.remove(&id);
                    self.refresh();
                    if self.engine.cursor_peer() == Some(id) {
                        self.stop()
                    }
                }
            }
            Event::Message(id, serial, m, at) => {
                if self.cfg.paused.contains(&id)
                    || !self.links.get(&id).is_some_and(|s| s.serial == serial)
                {
                    return;
                }
                if now.saturating_duration_since(at) > Duration::from_millis(800) {
                    self.links.remove(&id);
                    self.refresh();
                    if self.engine.cursor_peer() == Some(id) {
                        self.stop()
                    }
                    return;
                }
                if m == Msg::Ping {
                    self.engine.heartbeat(id, at);
                    return;
                }
                let old = self.engine.role;
                let available = if matches!(m, Msg::Enter { .. }) {
                    self.prepare_entry(dismiss)
                } else {
                    self.input == InputStatus::Ready && !self.open
                };
                self.engine.network(&self.route, id, m, at, available);
                self.dirty |= old != self.engine.role;
                if !self.engine.pending_hover() {
                    self.flush();
                }
            }
        }
    }
    pub fn tick(&mut self, mut dismiss: impl FnMut() -> bool) {
        self.dirty |= self.updater.poll();
        let now = Instant::now();
        let old = self.engine.role;
        self.engine.tick(now);
        if self.pairing.as_ref().is_some_and(|p| now >= p.expires) {
            self.cancel_pair();
            self.warning = Some("Pairing timed out. Try again.");
        }
        let mut more = false;
        for i in 0..256 {
            let Some(e) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) else {
                break;
            };
            self.session(e, &mut dismiss);
            more = i == 255;
        }
        // Never wait for another packet, paint or timer to place the pointer.
        self.flush();
        if more {
            platform::wake()
        }
        if !self.links.is_empty()
            && now.saturating_duration_since(self.last_ping) >= Duration::from_millis(200)
        {
            self.last_ping = now;
            let before = self.links.len();
            self.links.retain(|_, l| l.tx.try_send(Msg::Ping).is_ok());
            if self.links.len() != before {
                self.refresh();
                if self
                    .engine
                    .cursor_peer()
                    .is_some_and(|id| !self.links.contains_key(&id))
                {
                    self.stop()
                }
            }
        }
        self.dirty |= old != self.engine.role;
        self.flush()
    }
    pub fn stop(&mut self) {
        self.engine.stop(Instant::now());
        self.dirty = true;
        self.flush();
    }
    pub fn escape(&mut self, on: bool) -> bool {
        let eat = self.engine.escape(on, Instant::now());
        if eat {
            self.dirty = true;
            self.flush()
        }
        eat
    }
    #[cfg(test)]
    pub fn local_move(&mut self, p: Point, dx: i32, drag: bool) -> bool {
        self.local_motion(p, Point { x: dx, y: 0 }, drag)
    }
    pub fn local_motion(&mut self, p: Point, delta: Point, drag: bool) -> bool {
        if !self.allows_switch() {
            return false;
        }
        let hidden = self.engine.hidden();
        let preview = self.engine.pressure().is_some();
        self.engine
            .local_motion(&self.route, p, delta, drag, Instant::now());
        let leaving = self.open && self.engine.hidden();
        if leaving {
            self.close();
        }
        if (leaving || (!preview && self.engine.pressure().is_some())) && self.access.is_some() {
            // Schedule the first frame outside the OS input callback.
            platform::wake();
        }
        if !self.engine.out.is_empty() {
            self.dirty = true;
            self.flush()
        }
        hidden || self.engine.hidden()
    }
    pub fn pointer_action(&mut self, input: Input) -> bool {
        let role = self.engine.role;
        let eat = self.engine.pointer_action(input, Instant::now());
        self.dirty |= role != self.engine.role;
        self.flush();
        eat
    }
    pub fn forward(&mut self, input: Input) -> bool {
        let eat = self.engine.forward(input);
        self.flush();
        eat
    }
    fn flush(&mut self) {
        if self.engine.out.is_empty() {
            return;
        }
        let mut queue = std::mem::take(&mut self.engine.out);
        let mut failed = false;
        for effect in queue.drain(..) {
            match effect {
                // Never transfer control after a failed park or placement.
                Effect::Send(
                    _,
                    Msg::Enter { .. }
                    | Msg::Ready(_)
                    | Msg::ReadyWithHandoff(_)
                    | Msg::ReadyExclusive(_)
                    | Msg::Parked(_),
                ) if failed => {}
                Effect::Send(id, m) => {
                    if !self
                        .links
                        .get(&id)
                        .is_some_and(|l| l.tx.try_send(m).is_ok())
                    {
                        self.links.remove(&id);
                        self.refresh();
                        failed |= self.engine.cursor_peer() == Some(id);
                    }
                }
                op => {
                    if self.access.is_some() {
                        failed |= !platform::apply(op)
                    }
                }
            }
        }
        self.engine.out = queue;
        if failed {
            self.engine.cue = None;
        }
        if failed && self.engine.cursor_peer().is_some() {
            self.engine.stop(Instant::now());
            self.warning = Some("Control returned to this computer.");
            self.dirty = true;
            self.flush()
        }
    }
}

#[cfg(test)]
mod panel_tests {
    use super::*;
    #[test]
    fn pausing_a_live_peer_closes_its_socket_and_rejects_late_events() {
        use std::io::Read;
        let mut app = App::new(Settings::new("Desktop").unwrap(), Screens(vec![]), false);
        let peer = Settings::new("Laptop").unwrap().local().clone();
        let other = Settings::new("Studio").unwrap().local().clone();
        app.cfg.add_peer(peer.clone());
        app.cfg.add_peer(other.clone());
        app.show();
        let (live, mut socket, _rx) = net::loopback_link(peer.clone(), 1);
        let (second, _second_socket, _second_rx) = net::loopback_link(other.clone(), 2);
        app.session(Event::Online(live), &mut || false);
        app.session(Event::Online(second), &mut || false);
        assert!(app.online(&peer.id) && app.online(&other.id));
        app.click(Action::TogglePause(peer.id), Point::default());
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        assert_eq!(socket.read(&mut [0; 1]).unwrap(), 0);
        assert!(!app.online(&peer.id) && app.online(&other.id));
        let (late, _late_socket, _late_rx) = net::loopback_link(peer.clone(), 3);
        app.session(Event::Online(late), &mut || false);
        assert!(!app.online(&peer.id));
        app.session(
            Event::Message(
                peer.id,
                1,
                Msg::Enter {
                    epoch: 4,
                    edge: None,
                    keyboard: true,
                    auto: true,
                    handoff: true,
                    exclusive: true,
                    push_edges: None,
                    mac_exits: None,
                    vertical: None,
                },
                Instant::now(),
            ),
            &mut || panic!("paused peer attempted entry"),
        );
        assert!(app.open && !app.engine.active());
        app.click(Action::TogglePause(peer.id), Point::default());
        let (back, _socket, _again) = net::loopback_link(peer.clone(), 4);
        app.session(Event::Online(back), &mut || false);
        app.session(Event::Down(peer.id, 1), &mut || false);
        assert!(app.online(&peer.id) && app.online(&other.id));
    }
    #[test]
    fn only_an_idle_home_panel_can_yield_to_a_trusted_peer() {
        let mut app = App::new(Settings::new("Local").unwrap(), Screens(vec![]), false);
        app.show();
        for page in [
            Page::Settings,
            Page::Pair,
            Page::Rename(app.cfg.me),
            Page::Forget(app.cfg.me),
        ] {
            app.page = page;
            assert!(!app.prepare_entry(&mut || panic!("dismissed a protected page")));
            assert!(app.open && app.page == page);
        }
        app.page = Page::Home;
        app.set_input(InputStatus::Unavailable);
        assert!(!app.prepare_entry(&mut || panic!("input unavailable")));
        app.set_input(InputStatus::Ready);
        assert!(!app.prepare_entry(&mut || false));
        assert!(app.open);
        assert!(app.prepare_entry(&mut || true));
        assert!(!app.open);
        assert!(app.prepare_entry(&mut || panic!("already closed")));
    }
}
