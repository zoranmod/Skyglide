use super::with_host;
use crate::engine::{Effect, Held, Input, Point, Screen, Screens};
use std::{
    cell::Cell,
    mem::{size_of, zeroed},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::{KeyboardAndMouse::*, *},
        WindowsAndMessaging::*,
    },
};

thread_local! {
    static PARK:Cell<HWND>=const{Cell::new(null_mut())};
    static PARKED:Cell<Option<Point>>=const{Cell::new(None)};
    static PLACING:Cell<Option<Point>>=const{Cell::new(None)};
    static RELEASES:Cell<u8>=const{Cell::new(0)};
}
const OURS: usize = 0x53474c44;
pub fn cursor() -> Point {
    unsafe {
        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        Point { x: p.x, y: p.y }
    }
}
pub fn screens() -> Screens {
    unsafe extern "system" fn add(_: HMONITOR, _: HDC, r: *mut RECT, p: LPARAM) -> BOOL {
        let s = &mut *(p as *mut Vec<Screen>);
        let r = *r;
        if r.right > r.left && r.bottom > r.top {
            s.push(Screen {
                x: r.left,
                y: r.top,
                w: r.right - r.left,
                h: r.bottom - r.top,
            })
        }
        1
    }
    unsafe {
        let mut v: Vec<Screen> = vec![];
        EnumDisplayMonitors(
            null_mut(),
            std::ptr::null(),
            Some(add),
            &mut v as *mut _ as isize,
        );
        if v.is_empty() {
            v.push(Screen {
                x: 0,
                y: 0,
                w: GetSystemMetrics(SM_CXSCREEN).max(1),
                h: GetSystemMetrics(SM_CYSCREEN).max(1),
            })
        }
        v.sort_by_key(|d| !(d.x == 0 && d.y == 0));
        Screens(v)
    }
}

pub struct Hooks {
    mouse: HHOOK,
    keyboard: HHOOK,
    edge_motion: bool,
}
impl Hooks {
    pub fn install() -> Option<Self> {
        unsafe {
            let module = GetModuleHandleW(null_mut());
            let h = Self {
                mouse: SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0),
                keyboard: SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0),
                edge_motion: false,
            };
            if h.mouse.is_null() || h.keyboard.is_null() {
                None
            } else {
                Some(h)
            }
        }
    }
    pub fn track_edge(&mut self, hwnd: HWND, enabled: bool) -> bool {
        if enabled == self.edge_motion {
            return true;
        }
        // Generic desktop mouse only. Keep normal mouse messages enabled.
        let device = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: if enabled {
                RIDEV_INPUTSINK
            } else {
                RIDEV_REMOVE
            },
            hwndTarget: if enabled { hwnd } else { null_mut() },
        };
        if unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) } == 0 {
            return false;
        }
        self.edge_motion = enabled;
        true
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        self.track_edge(null_mut(), false);
        apply(Effect::Unpark);
        unsafe {
            if !self.mouse.is_null() {
                UnhookWindowsHookEx(self.mouse);
            }
            if !self.keyboard.is_null() {
                UnhookWindowsHookEx(self.keyboard);
            }
        }
    }
}

unsafe fn dragging(keyboard: bool) -> bool {
    let down = |k: u16| GetAsyncKeyState(k as i32) < 0;
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
        .into_iter()
        .any(down)
        || keyboard
            && [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
                .into_iter()
                .any(down)
}

pub unsafe fn edge_move(app: &mut crate::app::App, handle: LPARAM) {
    if !app.allows_switch() || !app.engine.needs_edge_motion(&app.route) {
        return;
    }
    let mut packet: RAWINPUT = zeroed();
    let mut size = size_of::<RAWINPUT>() as u32;
    let count = GetRawInputData(
        handle as HRAWINPUT,
        RID_INPUT,
        (&mut packet as *mut RAWINPUT).cast(),
        &mut size,
        size_of::<RAWINPUTHEADER>() as u32,
    );
    if count != size_of::<RAWINPUT>() as u32 || packet.header.dwType != RIM_TYPEMOUSE {
        return;
    }
    let m = packet.data.mouse;
    if m.usFlags & MOUSE_MOVE_ABSOLUTE != 0
        || m.ulExtraInformation == OURS as u32
        || (m.lLastX == 0 && m.lLastY == 0)
    {
        return;
    }
    // This is an independent path to the edge. A clamped LL mouse move
    // may have produced no delta, or the UI could have missed that callback.
    let point = cursor();
    let delta = Point {
        x: m.lLastX,
        y: m.lLastY,
    };
    if app.engine.raw_motion(&app.route, point, delta) {
        app.local_motion(point, delta, dragging(app.cfg.keyboard));
    }
}

// A nested callback during a window or tray operation cannot borrow Host.
// Never leak parked clicks locally. Remember only outstanding button ups,
// so an interrupted drag cannot leave the remote button pressed.
fn busy_mouse(msg: u32, data: i16, p: Point) -> bool {
    if PARKED.with(Cell::get).is_none()
        || (msg == WM_MOUSEMOVE && PLACING.with(Cell::get) == Some(p))
    {
        return false;
    }
    let button = match msg {
        WM_LBUTTONUP => 0,
        WM_RBUTTONUP => 1,
        WM_MBUTTONUP => 2,
        WM_XBUTTONUP if data == 1 => 3,
        WM_XBUTTONUP => 4,
        _ => return true,
    };
    RELEASES.with(|v| v.set(v.get() | (1 << button)));
    super::wake();
    true
}

pub fn flush_releases(app: &mut crate::app::App) {
    let bits = RELEASES.with(Cell::take);
    if bits != 0 && app.engine.sending() {
        for button in 0..=4 {
            if bits & (1 << button) != 0 {
                app.forward(Input::Press(Held::Button(button), false));
            }
        }
    }
}

#[test]
fn busy_hook_does_not_click_through_or_trap_the_app_warp() {
    let p = Point { x: 32, y: 700 };
    assert!(!busy_mouse(WM_MOUSEMOVE, 0, p));
    assert!(!busy_mouse(WM_LBUTTONDOWN, 0, p));
    PARKED.with(|v| v.set(Some(p)));
    assert!(busy_mouse(WM_MOUSEMOVE, 0, p));
    assert!(busy_mouse(WM_LBUTTONDOWN, 0, p));
    assert!(busy_mouse(WM_LBUTTONUP, 0, p));
    assert!(busy_mouse(WM_XBUTTONUP, 2, p));
    assert_eq!(RELEASES.with(Cell::take), 0b10001);
    PLACING.with(|v| v.set(Some(p)));
    assert!(!busy_mouse(WM_MOUSEMOVE, 0, p));
    assert!(busy_mouse(WM_LBUTTONDOWN, 0, p));
    PLACING.with(|v| v.set(None));
    PARKED.with(|v| v.set(None));
}

unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let ev = &*(l as *const MSLLHOOKSTRUCT);
        if w as u32 == WM_MOUSEMOVE && ev.dwExtraInfo == OURS && PARKED.with(Cell::get).is_some() {
            return 1;
        }
        if ev.flags & LLMHF_INJECTED == 0 && ev.dwExtraInfo != OURS {
            let msg = w as u32;
            let data = (ev.mouseData >> 16) as i16;
            let p = Point {
                x: ev.pt.x,
                y: ev.pt.y,
            };
            let eaten = with_host(|h| {
                let app = &mut h.app;
                flush_releases(app);
                if msg == WM_MOUSEMOVE {
                    if app.engine.sending() {
                        // This is the verified, fixed anchor. GetCursorPos
                        // can already report this event's proposed position.
                        let old = PARKED.with(Cell::get).unwrap_or_else(cursor);
                        let dx = (p.x - old.x).clamp(-4096, 4096) as i16;
                        let dy = (p.y - old.y).clamp(-4096, 4096) as i16;
                        if dx != 0 || dy != 0 {
                            app.forward(Input::Move(dx, dy));
                        }
                        return true;
                    }
                    if app.allows_switch() && (app.cfg.auto || app.engine.cursor_peer().is_some()) {
                        let old = cursor();
                        if old == p && (app.engine.active() || app.engine.hidden()) {
                            return app.engine.hidden();
                        }
                        let raw = h.hooks.as_ref().is_some_and(|hooks| hooks.edge_motion);
                        let drag = dragging(app.cfg.keyboard);
                        let Some(delta) = app.engine.hook_motion(&app.route, p, old, raw && !drag)
                        else {
                            return false;
                        };
                        return app.local_motion(p, delta, drag);
                    }
                    return false;
                }
                let input = match msg {
                    WM_MOUSEWHEEL => Input::Scroll(0, data),
                    WM_MOUSEHWHEEL => Input::Scroll(data, 0),
                    WM_LBUTTONDOWN | WM_LBUTTONUP => {
                        Input::Press(Held::Button(0), msg == WM_LBUTTONDOWN)
                    }
                    WM_RBUTTONDOWN | WM_RBUTTONUP => {
                        Input::Press(Held::Button(1), msg == WM_RBUTTONDOWN)
                    }
                    WM_MBUTTONDOWN | WM_MBUTTONUP => {
                        Input::Press(Held::Button(2), msg == WM_MBUTTONDOWN)
                    }
                    WM_XBUTTONDOWN | WM_XBUTTONUP => Input::Press(
                        Held::Button(if data == 1 { 3 } else { 4 }),
                        msg == WM_XBUTTONDOWN,
                    ),
                    _ => return false,
                };
                app.pointer_action(input)
            });
            if eaten.unwrap_or_else(|| busy_mouse(msg, data, p)) {
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}
unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let ev = &*(l as *const KBDLLHOOKSTRUCT);
        if ev.flags & LLKHF_INJECTED == 0 && ev.dwExtraInfo != OURS {
            let eaten = with_host(|h| {
                let app = &mut h.app;
                let down = ev.flags & LLKHF_UP == 0;
                if ev.vkCode == VK_ESCAPE as u32 {
                    return app.escape(down);
                }
                // Never convert a local key to a wire event unless sharing is on.
                if !app.engine.sending() || !app.engine.keys {
                    return false;
                }
                let scan = ev.scanCode as u16
                    | if ev.flags & LLKHF_EXTENDED != 0 {
                        0x100
                    } else {
                        0
                    };
                crate::keys::supported(scan) && app.forward(Input::Press(Held::Key(scan), down))
            });
            if eaten == Some(true) {
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

fn mouse_input(flags: u32, data: u32, x: i32, y: i32) -> bool {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: x,
                dy: y,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: OURS,
            },
        },
    };
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) == 1 }
}
fn place(point: Point) -> bool {
    // Never acknowledge an async or clipped jump at the start of a session.
    PLACING.with(|v| v.set(Some(point)));
    let placed = unsafe { SetCursorPos(point.x, point.y) != 0 && cursor() == point };
    PLACING.with(|v| v.set(None));
    placed
}
fn move_to(point: Point) -> bool {
    let metric = |n| unsafe { GetSystemMetrics(n) };
    let unit = |v: i32, min, span| {
        let offset = v - metric(min);
        ((offset as f64 + 0.5) * 65536. / metric(span).max(1) as f64).clamp(0., 65535.) as i32
    };
    mouse_input(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        0,
        unit(point.x, SM_XVIRTUALSCREEN, SM_CXVIRTUALSCREEN),
        unit(point.y, SM_YVIRTUALSCREEN, SM_CYVIRTUALSCREEN),
    )
}
pub fn apply(op: Effect) -> bool {
    match op {
        Effect::Send(..) => unreachable!(),
        Effect::Warp(p) => place(p),
        Effect::Move(p) => move_to(p),
        Effect::Press(Held::Key(scan), on) => {
            let flags = KEYEVENTF_SCANCODE
                | if scan & 0x100 != 0 {
                    KEYEVENTF_EXTENDEDKEY
                } else {
                    0
                }
                | if on { 0 } else { KEYEVENTF_KEYUP };
            let input = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: scan & 255,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: OURS,
                    },
                },
            };
            unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) == 1 }
        }
        Effect::Press(Held::Button(b), on) => {
            let (down, up, data) = match b {
                0 => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
                1 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
                2 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
                3 | 4 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, (b - 2) as u32),
                _ => return false,
            };
            mouse_input(if on { down } else { up }, data, 0, 0)
        }
        Effect::Scroll(x, y) => {
            (x == 0 || mouse_input(MOUSEEVENTF_HWHEEL, x as u32, 0, 0))
                && (y == 0 || mouse_input(MOUSEEVENTF_WHEEL, y as u32, 0, 0))
        }
        Effect::Park(p) => {
            // A tiny non-activating window owns just the parked cursor. No
            // system cursor changes, clipping or global visibility settings.
            let hwnd = PARK.with(Cell::get);
            if hwnd.is_null() {
                return false;
            }
            unsafe {
                if SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    p.x - 5,
                    p.y - 5,
                    11,
                    11,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                ) == 0
                    || !place(p)
                {
                    ShowWindow(hwnd, SW_HIDE);
                    return false;
                }
                SetCursor(null_mut());
            }
            PARKED.with(|v| v.set(Some(p)));
            true
        }
        Effect::Unpark => {
            PARKED.with(|v| v.set(None));
            RELEASES.with(|v| v.set(0));
            let hwnd = PARK.with(Cell::get);
            if !hwnd.is_null() {
                unsafe {
                    ShowWindow(hwnd, SW_HIDE);
                }
            }
            true
        }
    }
}
pub unsafe fn setup_park() {
    unsafe extern "system" fn procedure(hwnd: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_SETCURSOR {
            SetCursor(null_mut());
            return 1;
        }
        DefWindowProcW(hwnd, m, w, l)
    }
    let class = crate::wide("SkyGlide.Park");
    let ins = GetModuleHandleW(null_mut());
    let wc = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: ins,
        lpszClassName: class.as_ptr(),
        ..zeroed()
    };
    RegisterClassW(&wc);
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOPMOST,
        class.as_ptr(),
        class.as_ptr(),
        WS_POPUP,
        0,
        0,
        11,
        11,
        null_mut(),
        null_mut(),
        ins,
        null_mut(),
    );
    if !hwnd.is_null() && SetLayeredWindowAttributes(hwnd, 0, 1, LWA_ALPHA) != 0 {
        PARK.with(|v| v.set(hwnd))
    }
}
