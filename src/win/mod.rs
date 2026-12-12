mod input;
pub mod layer;
#[cfg(test)]
mod smoke;
pub mod text;
use crate::{
    app::{Action, App, Command, InputStatus},
    config::Settings,
    engine::Point,
    glass::Layer,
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
    lost: Option<Instant>,
    restart: u32,
    tip: String,
    watch: bool,
}
struct Fly {
    panel: Panel,
    layer: Layer,
    bd: Option<tiny_skia::Pixmap>,
    anchor: Point,
    work: RECT,
    tracking: bool,
}
fn place(anchor: Point, work: &RECT, w: i32, h: i32, s: f32) -> (i32, i32) {
    let m = (ui::M * s).round() as i32;
    let x = (anchor.x - w / 2).clamp(
        work.left - m + 5,
        (work.right - w + m - 5).max(work.left - m + 5),
    );
    let top = anchor.y - h + m - (12. * s) as i32;
    let y = if top < work.top - m && anchor.y < work.top + 64 {
        anchor.y - m + 12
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
    unsafe fn new(app: &App) -> Option<Self> {
        let anchor = input::cursor();
        let mon = MonitorFromPoint(
            POINT {
                x: anchor.x,
                y: anchor.y,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return None;
        }
        let work = mi.rcWork;
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let s = (dx as f32 / 96.)
            .clamp(0.75, 4.)
            .min((work.bottom - work.top - 8) as f32 / 598.)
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
        self.layer.present(
            hwnd,
            x,
            y + ((1. - t) * 8. * self.panel.scale).round() as i32,
            (t * 255.) as u8,
        );
        unsafe {
            if self.panel.animating() {
                SetTimer(hwnd, FRAME, 15, None);
            } else {
                KillTimer(hwnd, FRAME);
            }
        }
    }
}

impl Host {
    unsafe fn tray(&mut self, action: u32) {
        let mut data: NOTIFYICONDATAW = zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.hwnd;
        data.uID = 1;
        data.uCallbackMessage = TRAY;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        self.tip = self.app.tip();
        for (d, c) in data.szTip.iter_mut().take(127).zip(self.tip.encode_utf16()) {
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
        data.hIcon = icon;
        Shell_NotifyIconW(action, &data);
        if !icon.is_null() {
            DestroyIcon(icon);
        }
    }
    unsafe fn refresh(&mut self) {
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
        if self.app.dirty {
            if self.app.tip() != self.tip {
                self.tray(NIM_MODIFY)
            }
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
    unsafe fn open(&mut self) {
        if self.fly.is_some() {
            self.close();
            return;
        }
        self.app.show();
        if let Some(mut f) = Fly::new(&self.app) {
            f.render(self.hwnd);
            self.fly = Some(f);
            ShowWindow(self.hwnd, SW_SHOW);
            SetForegroundWindow(self.hwnd);
            SetFocus(self.hwnd);
        } else {
            self.app.close()
        }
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
            PUMP => {
                POSTED.store(false, Ordering::Release);
                self.app.tick();
                self.refresh()
            }
            WM_TIMER if w == TICK => {
                self.app.tick();
                self.refresh()
            }
            WM_TIMER if w == FRAME => {
                if let Some(f) = &mut self.fly {
                    f.render(self.hwnd)
                }
            }
            TRAY if matches!(l as u32, WM_LBUTTONUP | WM_RBUTTONUP) => {
                if self
                    .lost
                    .take()
                    .is_none_or(|t| t.elapsed() > Duration::from_millis(280))
                {
                    self.open()
                }
            }
            OPEN => {
                if self.fly.is_none() {
                    self.open()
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
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
                let f = self.fly.as_mut()?;
                let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
                let hit = f.panel.hit(x, y);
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
                    if f.panel.point(hit) {
                        f.render(self.hwnd)
                    }
                } else if m == WM_LBUTTONDOWN {
                    f.panel.pressed = hit;
                    SetCapture(self.hwnd);
                } else {
                    ReleaseCapture();
                    if let Some(a) = f.panel.pressed.take().filter(|v| Some(*v) == hit) {
                        self.click(a)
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
            WM_CAPTURECHANGED if l != 0 => {
                if let Some(f) = &mut self.fly {
                    f.panel.pressed = None
                }
            }
            WM_KEYDOWN => {
                let f = self.fly.as_mut()?;
                match w as u16 {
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
                    VK_SPACE | VK_RETURN if l & (1 << 30) == 0 => {
                        if let Some(a) = f.panel.hover {
                            self.click(a)
                        }
                    }
                    _ => {}
                }
            }
            WM_KILLFOCUS => {
                PostMessageW(self.hwnd, LOST, 0, 0);
            }
            LOST if self.fly.is_some() && GetForegroundWindow() != self.hwnd => {
                self.lost = Some(Instant::now());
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
            wide("SkyGlide").as_ptr(),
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
        let first = cfg.row.len() == 1;
        let app = App::new(cfg, input::screens(), true);
        let mut host = Host {
            app,
            hwnd,
            fly: None,
            hooks: None,
            lost: None,
            restart: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            tip: String::new(),
            watch: false,
        };
        host.tray(NIM_ADD);
        HOST.with(|h| *h.borrow_mut() = Some(host));
        SetTimer(hwnd, TICK, 500, None);
        if first {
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
