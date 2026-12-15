mod input;
pub mod layer;
pub mod login;
#[cfg(test)]
mod smoke;
pub mod text;
mod tray_toggle;
use crate::{
    app::{Action, App, Command, InputStatus},
    config::Settings,
    engine::Point,
    glass::Layer,
    name_field::Edit,
    ui::{self, anim, Panel},
    wide,
};
pub use input::apply;
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
const CLASS: &str = "SkyGlide.Panel";
const TRAY: u32 = WM_APP + 12;
const PUMP: u32 = WM_APP + 13;
const OPEN: u32 = WM_APP + 14;
const LOST: u32 = WM_APP + 15;
const TICK: usize = 1;
const FRAME: usize = 2;
const RIPPLE: usize = 3;
const OPEN_RETRY: usize = 4;
const ICON_ID: u32 = 1;
static WINDOW: AtomicUsize = AtomicUsize::new(0);
static POSTED: AtomicBool = AtomicBool::new(false);
thread_local! {static HOST:RefCell<Option<Host>>=const{RefCell::new(None)};}
fn with_host<T>(f: impl FnOnce(&mut Host) -> T) -> Option<T> {
    HOST.with(|v| v.try_borrow_mut().ok()?.as_mut().map(f))
}
pub fn name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".into())
}
pub fn error(msg: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(msg).as_ptr(),
            wide("SkyGlide").as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}
pub fn wake() {
    let h = WINDOW.load(Ordering::Relaxed) as HWND;
    if !h.is_null() && !POSTED.swap(true, Ordering::AcqRel) {
        unsafe {
            PostMessageW(h, PUMP, 0, 0);
        }
    }
}
pub fn activate_existing() {
    unsafe {
        let h = FindWindowW(wide(CLASS).as_ptr(), null_mut());
        if option_env!("SKYGLIDE_BUILD_LABEL").is_some()
            && FindWindowW(wide(CLASS).as_ptr(), wide(&crate::build_name()).as_ptr()).is_null()
        {
            let name = crate::build_name();
            let msg = format!("Another copy of SkyGlide is running. Quit it from the system tray, then open {name} again.");
            MessageBoxW(
                null_mut(),
                wide(&msg).as_ptr(),
                wide(&name).as_ptr(),
                MB_OK | MB_ICONINFORMATION,
            );
            return;
        }
        if !h.is_null() {
            PostMessageW(h, OPEN, 0, 0);
        }
    }
}

struct Host {
    hwnd: HWND,
    app: App,
    hooks: Option<input::Hooks>,
    fly: Option<Fly>,
    pulse: Option<Pulse>,
    filament: Option<Pulse>,
    toggle: tray_toggle::TrayToggle,
    restart: u32,
    tip: String,
    tray_retry: Option<Instant>,
    open_attempts: u8,
    watch: bool,
}
struct Pulse {
    hwnd: HWND,
    layer: Layer,
    fx: ui::ripple::Ripple,
    animation: ui::ripple::Animation,
}
impl Pulse {
    unsafe fn new(
        animation: ui::ripple::Animation,
        engine: &crate::engine::Engine,
    ) -> Option<Self> {
        let cue = animation.cue;
        let mut enabled: i32 = 1;
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        );
        if enabled == 0 {
            return None;
        }
        let monitor = MonitorFromPoint(
            POINT {
                x: cue.point.x,
                y: cue.point.y,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let fx = animation.surface(ui::ripple::Ripple::new(
            cue,
            (dx as f32 / 96.).clamp(0.75, 4.),
        ));
        let layer = Layer::new(fx.w, fx.h)?;
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            wide("STATIC").as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            fx.w,
            fx.h,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null_mut()),
            null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }
        let mut pulse = Self {
            hwnd,
            layer,
            fx,
            animation,
        };
        pulse.frame(engine);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Some(pulse)
    }
    fn frame(&mut self, engine: &crate::engine::Engine) -> bool {
        if !self
            .animation
            .frame(&mut self.fx, self.layer.bytes(), engine)
        {
            return false;
        }
        let (x, y) = self.fx.origin(self.fx.w, self.fx.h);
        self.layer.present(self.hwnd, x, y, 255);
        true
    }
}
impl Drop for Pulse {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}
struct Fly {
    panel: Panel,
    layer: Layer,
    bd: Option<tiny_skia::Pixmap>,
    anchor: Point,
    work: RECT,
    tracking: bool,
}
unsafe fn tray_anchor(hwnd: HWND) -> Option<Point> {
    let id = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        guidItem: zeroed(),
    };
    let mut r: RECT = zeroed();
    if Shell_NotifyIconGetRect(&id, &mut r) < 0 || r.right <= r.left || r.bottom <= r.top {
        return None;
    }
    let p = POINT {
        x: r.left + (r.right - r.left) / 2,
        y: r.top + (r.bottom - r.top) / 2,
    };
    (!MonitorFromPoint(p, MONITOR_DEFAULTTONULL).is_null()).then_some(Point { x: p.x, y: p.y })
}

fn tray_fallback(monitor: &RECT, work: &RECT) -> Point {
    // Explorer may not yet expose a rectangle for a new or hidden icon.
    Point {
        x: if work.left > monitor.left {
            work.left
        } else {
            work.right - 1
        },
        y: if work.top > monitor.top {
            work.top
        } else {
            work.bottom - 1
        },
    }
}

fn place(anchor: Point, work: &RECT, w: i32, h: i32, s: f32) -> (i32, i32) {
    let m = (ui::M * s).round() as i32;
    let x = (anchor.x - w / 2).clamp(
        work.left - m + 5,
        (work.right - w + m - 5).max(work.left - m + 5),
    );
    let top = anchor.y - h + m - (12. * s) as i32;
    let y = if top < work.top - m && anchor.y < work.top + 64 {
        anchor.y - m + (12. * s) as i32
    } else {
        top
    };
    (
        x,
        y.clamp(
            work.top - m + 5,
            (work.bottom - h + m - 5).max(work.top - m + 5),
        ),
    )
}
impl Fly {
    unsafe fn new(app: &App, anchor: Option<Point>) -> Option<Self> {
        let point = anchor.unwrap_or_default();
        let mon = MonitorFromPoint(
            POINT {
                x: point.x,
                y: point.y,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return None;
        }
        let work = mi.rcWork;
        let anchor = anchor.unwrap_or_else(|| tray_fallback(&mi.rcMonitor, &work));
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let s = (dx as f32 / 96.)
            .clamp(0.75, 4.)
            .min((work.bottom - work.top - 8) as f32 / 666.)
            .max(0.65);
        let mut motion: i32 = 1;
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut motion as *mut i32).cast(),
            0,
        );
        anim::set_reduced(motion == 0);
        let panel = Panel::new(app, s);
        let (w, h) = panel.size();
        let (x, y) = place(anchor, &work, w, h, s);
        let mut layer = Layer::new(w, h)?;
        let bd = layer.backdrop(x, y, (s * ui::M).round() as i32);
        Some(Self {
            panel,
            layer,
            bd,
            anchor,
            work,
            tracking: false,
        })
    }
    fn render(&mut self, hwnd: HWND) {
        let (w, h) = self.panel.size();
        if (w, h) != (self.layer.w, self.layer.h) {
            let Some(layer) = Layer::new(w, h) else {
                return;
            };
            self.layer = layer;
        }
        let (x, y) = place(self.anchor, &self.work, w, h, self.panel.scale);
        self.panel.paint(self.layer.bytes(), self.bd.as_ref());
        let t = self.panel.progress();
        let y = y + ((1. - t) * 8. * self.panel.scale).round() as i32;
        self.layer.clip_to_work_area(x, y, &self.work);
        self.layer.present(hwnd, x, y, (t * 255.) as u8);
        unsafe {
            if self.panel.animating() {
                SetTimer(hwnd, FRAME, 15, None);
            } else {
                KillTimer(hwnd, FRAME);
            }
        }
    }
}

fn register_tray(action: u32, mut notify: impl FnMut(u32) -> bool) -> bool {
    let other = if action == NIM_ADD {
        NIM_MODIFY
    } else {
        NIM_ADD
    };
    notify(action) || notify(other)
}

impl Host {
    unsafe fn tray(&mut self, action: u32) {
        let mut data: NOTIFYICONDATAW = zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.hwnd;
        data.uID = ICON_ID;
        data.uCallbackMessage = TRAY;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        if action == NIM_DELETE {
            Shell_NotifyIconW(action, &data);
            return;
        }
        let tip = self.app.tip();
        for (d, c) in data.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *d = c
        }
        let size = GetSystemMetrics(SM_CXSMICON).clamp(16, 64) as u32;
        let mut pix = tiny_skia::Pixmap::new(size, size).unwrap();
        ui::icons::logo(&mut pix.as_mut(), 0., 0., size as f32, None);
        if self.app.engine.active() {
            let d = size as f32;
            crate::draw::fill_circle(
                &mut pix.as_mut(),
                d * 0.78,
                d * 0.78,
                d * 0.22,
                0x14313a,
                255,
            );
            crate::draw::fill_circle(
                &mut pix.as_mut(),
                d * 0.78,
                d * 0.78,
                d * 0.16,
                0x39d792,
                255,
            );
        }
        let mask = vec![0u8; size.div_ceil(16) as usize * 2 * size as usize];
        let icon = CreateIcon(
            GetModuleHandleW(null_mut()),
            size as i32,
            size as i32,
            1,
            32,
            mask.as_ptr(),
            pix.data().as_ptr(),
        );
        data.hIcon = if icon.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            icon
        };
        // Explorer can be absent while starting or rebuilding the taskbar.
        // Recover both a duplicate add and an update for a lost registration.
        let registered = !data.hIcon.is_null()
            && register_tray(action, |operation| Shell_NotifyIconW(operation, &data) != 0);
        if registered {
            self.tip = tip;
            self.tray_retry = None;
        } else {
            self.tray_retry = Some(Instant::now() + Duration::from_secs(2));
        }
        if !icon.is_null() {
            DestroyIcon(icon);
        }
    }
    unsafe fn refresh(&mut self) {
        if let Some(animation) = ui::ripple::Animation::next(
            &mut self.app.engine,
            self.pulse.as_ref().map(|p| &p.animation),
        ) {
            let companion = animation.companion();
            self.pulse = Pulse::new(animation, &self.app.engine);
            self.filament = companion.and_then(|a| Pulse::new(a, &self.app.engine));
            if (self.pulse.is_some() || self.filament.is_some())
                && SetTimer(self.hwnd, RIPPLE, 15, None) == 0
            {
                self.pulse = None;
                self.filament = None;
            }
        }
        if self.app.needs_input() != self.watch {
            self.watch = self.app.needs_input();
            self.hooks = if self.watch {
                input::Hooks::install()
            } else {
                None
            };
            self.app.set_input(if !self.watch {
                InputStatus::Idle
            } else if self.hooks.is_some() {
                InputStatus::Ready
            } else {
                InputStatus::Unavailable
            });
            SetTimer(self.hwnd, TICK, if self.watch { 50 } else { 500 }, None);
        }
        if let Some(hooks) = &mut self.hooks {
            let armed =
                self.app.allows_switch() && self.app.engine.needs_edge_motion(&self.app.route);
            if !hooks.track_edge(self.hwnd, armed) && armed {
                self.app.warning = Some("Edge unavailable. Select a computer manually.");
                self.app.engine.cancel_pressure();
            }
        }
        if let Some(retry) = self.tray_retry {
            if Instant::now() >= retry {
                self.tray(NIM_ADD);
            }
        } else if self.app.dirty && self.app.tip() != self.tip {
            self.tray(NIM_MODIFY)
        }
        if self.app.dirty {
            if let Some(f) = &mut self.fly {
                f.panel.sync(&self.app);
                f.render(self.hwnd)
            }
            self.app.dirty = false;
        }
    }
    unsafe fn close(&mut self) {
        self.app.close();
        self.fly = None;
        KillTimer(self.hwnd, FRAME);
        ShowWindow(self.hwnd, SW_HIDE);
    }
    unsafe fn open(&mut self, clicked: bool) {
        KillTimer(self.hwnd, OPEN_RETRY);
        let anchor = tray_anchor(self.hwnd).or_else(|| clicked.then(input::cursor));
        // After an update the mouse is still over the old Install button.
        // Give Explorer a short chance to publish the new icon before drawing.
        if anchor.is_none()
            && self.open_attempts < 6
            && SetTimer(self.hwnd, OPEN_RETRY, 50, None) != 0
        {
            self.open_attempts += 1;
            return;
        }
        self.open_attempts = 0;
        if self.fly.is_some() {
            self.close();
            return;
        }
        self.toggle = Default::default();
        self.app.show();
        if let Some(mut f) = Fly::new(&self.app, anchor) {
            f.render(self.hwnd);
            self.fly = Some(f);
            ShowWindow(self.hwnd, SW_SHOW);
            SetForegroundWindow(self.hwnd);
            SetFocus(self.hwnd);
        } else {
            self.app.close()
        }
    }
    unsafe fn tick(&mut self) {
        input::flush_releases(&mut self.app);
        if !self.app.open && self.fly.is_some() {
            self.close();
        }
        self.app.tick(|| {
            if self.fly.as_ref().is_some_and(|f| f.panel.pressed.is_some())
                || GetCapture() == self.hwnd
            {
                return false;
            }
            self.fly = None;
            KillTimer(self.hwnd, FRAME);
            ShowWindow(self.hwnd, SW_HIDE);
            true
        });
        self.refresh();
    }
    unsafe fn click(&mut self, a: Action) {
        match self.app.click(a, input::cursor()) {
            Command::Close => self.close(),
            Command::Quit => {
                self.close();
                PostQuitMessage(0);
            }
            _ => {}
        }
        self.refresh()
    }
    unsafe fn handle(&mut self, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        if m == self.restart && m != 0 {
            self.tray(NIM_ADD);
            return Some(0);
        }
        match m {
            WM_INPUT => {
                input::edge_move(&mut self.app, l);
                // Retain DefWindowProcW cleanup for foreground input.
                return None;
            }
            PUMP => {
                POSTED.store(false, Ordering::Release);
                self.tick()
            }
            WM_TIMER if w == TICK => self.tick(),
            WM_TIMER if w == OPEN_RETRY => {
                KillTimer(self.hwnd, OPEN_RETRY);
                if self.open_attempts > 0 && self.fly.is_none() {
                    self.open(false);
                }
            }
            WM_TIMER if w == RIPPLE => {
                for slot in [&mut self.pulse, &mut self.filament] {
                    if slot.as_mut().is_some_and(|p| !p.frame(&self.app.engine)) {
                        *slot = None;
                    }
                }
                if self.pulse.is_none() && self.filament.is_none() {
                    KillTimer(self.hwnd, RIPPLE);
                }
            }
            WM_TIMER if w == FRAME => {
                if let Some(f) = &mut self.fly {
                    f.render(self.hwnd)
                }
            }
            TRAY if matches!(
                l as u32,
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK
            ) =>
            {
                self.toggle.press(self.fly.is_some());
            }
            TRAY if matches!(l as u32, WM_LBUTTONUP | WM_RBUTTONUP) => {
                if self.toggle.should_hide(self.fly.is_some()) {
                    if self.fly.is_some() {
                        self.close();
                    }
                } else {
                    self.open(true);
                }
            }
            OPEN => {
                if self.fly.is_none() {
                    self.open(false)
                }
            }
            WM_NCHITTEST => {
                let f = self.fly.as_ref()?;
                let mut pt = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                ScreenToClient(self.hwnd, &mut pt);
                return Some(if f.panel.inside(pt.x, pt.y) {
                    HTCLIENT as isize
                } else {
                    HTTRANSPARENT as isize
                });
            }
            WM_RBUTTONDOWN | WM_RBUTTONUP => {
                let f = self.fly.as_mut()?;
                let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
                if m == WM_RBUTTONDOWN {
                    if f.panel.right_down(x, y) {
                        SetCapture(self.hwnd);
                    }
                } else if matches!(f.panel.pressed, Some(Action::TogglePause(_))) {
                    let action = f.panel.right_up(x, y);
                    ReleaseCapture();
                    if let Some(a) = action {
                        self.click(a)
                    }
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
                let f = self.fly.as_mut()?;
                let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
                if m == WM_MOUSEMOVE {
                    if !f.tracking {
                        let mut t = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: self.hwnd,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut t);
                        f.tracking = true
                    }
                    if f.panel.motion(x, y) {
                        f.render(self.hwnd)
                    }
                } else if m == WM_LBUTTONDOWN {
                    if f.panel.name_click(&mut self.app, x, y) {
                        self.refresh();
                        return Some(0);
                    }
                    f.panel.down(x, y);
                    SetCapture(self.hwnd);
                } else {
                    let action = f.panel.up(x, y);
                    ReleaseCapture();
                    if let Some(a) = action {
                        self.click(a)
                    } else {
                        f.render(self.hwnd)
                    }
                }
            }
            0x02A3 => {
                if let Some(f) = &mut self.fly {
                    f.tracking = false;
                    if f.panel.point(None) {
                        f.render(self.hwnd)
                    }
                }
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                if let Some(f) = &mut self.fly {
                    if f.panel.cancel_drag() {
                        f.render(self.hwnd)
                    }
                }
                if m == WM_CANCELMODE && GetCapture() == self.hwnd {
                    ReleaseCapture();
                }
            }
            WM_CHAR if self.app.editing_name() => {
                if let Some(c) = char::from_u32(w as u32).filter(|c| !c.is_control()) {
                    self.app.edit_name(Edit::Type(&c.to_string()), false);
                    self.refresh();
                }
            }
            WM_KEYDOWN if self.app.editing_name() => {
                let shift = GetKeyState(VK_SHIFT as i32) < 0;
                let edit = match w as u16 {
                    VK_A if GetKeyState(VK_CONTROL as i32) < 0 => Some(Edit::All),
                    VK_LEFT => Some(Edit::Left),
                    VK_RIGHT => Some(Edit::Right),
                    VK_HOME => Some(Edit::Start),
                    VK_END => Some(Edit::End),
                    VK_BACK => Some(Edit::Backspace),
                    VK_DELETE => Some(Edit::Delete),
                    VK_ESCAPE => {
                        self.click(Action::Cancel);
                        None
                    }
                    VK_RETURN if l & (1 << 30) == 0 => {
                        self.click(Action::SaveName);
                        None
                    }
                    _ => None,
                };
                if let Some(key) = edit {
                    self.app.edit_name(key, shift);
                    self.refresh();
                }
            }
            WM_KEYDOWN => {
                let f = self.fly.as_mut()?;
                match w as u16 {
                    VK_ESCAPE if f.panel.cancel_drag() => {
                        ReleaseCapture();
                        f.render(self.hwnd);
                    }
                    VK_UP | VK_DOWN if GetKeyState(VK_SHIFT as i32) < 0 => {
                        if let Some(action) = f.panel.vertical(w as u16 == VK_UP) {
                            self.click(action)
                        }
                    }
                    VK_LEFT | VK_RIGHT => {
                        if let Some(action) = f.panel.reorder(w as u16 == VK_RIGHT) {
                            self.click(action)
                        }
                    }
                    VK_ESCAPE => {
                        if let Some(a) = f.panel.escape(&self.app) {
                            self.click(a)
                        } else {
                            self.close()
                        }
                    }
                    VK_TAB | VK_UP | VK_DOWN => {
                        f.panel
                            .step(w == VK_UP as usize || GetKeyState(VK_SHIFT as i32) < 0);
                        f.render(self.hwnd)
                    }
                    VK_SPACE if matches!(f.panel.hover, Some(Action::Rename(_))) => {
                        // Let WM_CHAR activate this row so Space isn't also typed in the field.
                    }
                    VK_SPACE | VK_RETURN if l & (1 << 30) == 0 => {
                        if let Some(a) = f.panel.hover {
                            self.click(a)
                        }
                    }
                    _ => {}
                }
            }
            WM_CHAR if w == VK_SPACE as usize && l & (1 << 30) == 0 => {
                if let Some(a @ Action::Rename(_)) = self.fly.as_ref().and_then(|f| f.panel.hover) {
                    self.click(a)
                }
            }
            WM_KILLFOCUS => {
                PostMessageW(self.hwnd, LOST, 0, 0);
            }
            LOST if self.fly.is_some() && GetForegroundWindow() != self.hwnd => {
                self.toggle.focus_lost(self.hwnd);
                self.close()
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                self.app.stop();
                self.app.engine.screens = input::screens();
                if self.fly.is_some() {
                    self.close()
                }
            }
            WM_POWERBROADCAST if w == PBT_APMSUSPEND as usize => {
                self.app.stop();
                self.close();
                return Some(1);
            }
            WM_CLOSE => self.close(),
            WM_ENDSESSION | WM_DESTROY => {
                self.app.stop();
                PostQuitMessage(0)
            }
            _ => return None,
        }
        Some(0)
    }
}
unsafe extern "system" fn procedure(hwnd: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(result) = with_host(|h| h.handle(m, w, l)).flatten() {
        return result;
    }
    DefWindowProcW(hwnd, m, w, l)
}
pub fn run(cfg: Settings) -> std::io::Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = wide(CLASS);
        let ins = GetModuleHandleW(null_mut());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: ins,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            wide(&crate::build_name()).as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            ins,
            null_mut(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        WINDOW.store(hwnd as usize, Ordering::Release);
        input::setup_park();
        let app = App::new(cfg, input::screens(), true);
        let mut host = Host {
            app,
            hwnd,
            fly: None,
            pulse: None,
            filament: None,
            hooks: None,
            toggle: Default::default(),
            restart: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            tip: String::new(),
            tray_retry: None,
            open_attempts: 0,
            watch: false,
        };
        host.tray(NIM_ADD);
        HOST.with(|h| *h.borrow_mut() = Some(host));
        SetTimer(hwnd, TICK, 500, None);
        // A manual launch always opens the panel, even if the icon is in
        // Windows' hidden icons menu or Explorer is still starting.
        if !crate::login_launch() {
            PostMessageW(hwnd, OPEN, 0, 0);
        }
        let mut m = zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        with_host(|h| {
            h.app.stop();
            h.tray(NIM_DELETE);
            h.hooks = None;
        });
        WINDOW.store(0, Ordering::Release);
        HOST.with(|h| h.borrow_mut().take());
        DestroyWindow(hwnd);
    }
    Ok(())
}
