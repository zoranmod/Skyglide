use super::with_host;
use crate::engine::{Effect, Held, Input, Point, Role, Screen, Screens};
use std::{
    cell::Cell,
    mem::{size_of, zeroed},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

thread_local! {
    static PARK:Cell<HWND>=const{Cell::new(null_mut())};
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
}
impl Hooks {
    pub fn install() -> Option<Self> {
        unsafe {
            let module = GetModuleHandleW(null_mut());
            let h = Self {
                mouse: SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0),
                keyboard: SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0),
            };
            if h.mouse.is_null() || h.keyboard.is_null() {
                None
            } else {
                Some(h)
            }
        }
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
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

unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let ev = &*(l as *const MSLLHOOKSTRUCT);
        if ev.flags & LLMHF_INJECTED == 0 && ev.dwExtraInfo != OURS {
            let eaten = with_host(|h| {
                let app = &mut h.app;
                let msg = w as u32;
                let data = (ev.mouseData >> 16) as i16;
                if msg == WM_MOUSEMOVE {
                    let p = Point {
                        x: ev.pt.x,
                        y: ev.pt.y,
                    };
                    if app.engine.sending() {
                        let old = cursor();
                        let dx = (p.x - old.x).clamp(-4096, 4096) as i16;
                        let dy = (p.y - old.y).clamp(-4096, 4096) as i16;
                        if dx != 0 || dy != 0 {
                            app.forward(Input::Move(dx, dy));
                        }
                        return true;
                    }
                    if !app.open && !app.engine.active() && app.cfg.auto {
                        let down = |k: u16| GetAsyncKeyState(k as i32) < 0;
                        let drag = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
                            .into_iter()
                            .any(down)
                            || app.cfg.keyboard
                                && [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
                                    .into_iter()
                                    .any(down);
                        let old = cursor();
                        app.local_move(p, p.x - old.x, drag);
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
                if matches!(app.engine.role, Role::Receiver | Role::Waiting) {
                    app.stop();
                    return false;
                }
                app.forward(input)
            });
            if eaten == Some(true) {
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
fn warp(point: Point) -> bool {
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
        Effect::Warp(p) => warp(p),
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
            if !hwnd.is_null() {
                unsafe {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        p.x - 5,
                        p.y - 5,
                        11,
                        11,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            }
            warp(p)
        }
        Effect::Unpark => {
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
    if !hwnd.is_null() {
        SetLayeredWindowAttributes(hwnd, 0, 1, LWA_ALPHA);
        PARK.with(|v| v.set(hwnd))
    }
}
