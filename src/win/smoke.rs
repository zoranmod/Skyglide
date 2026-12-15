//! No physical hooks, desktop capture or tray entry. Only the opt-in test shows a window.
use super::*;
use crate::app::Page;
#[test]
fn post_update_panel_uses_tray_and_stays_inside_work_area() {
    for origin in [-1920, 0, 1920] {
        let monitor = RECT {
            left: origin,
            top: 0,
            right: origin + 1920,
            bottom: 1080,
        };
        let work = RECT {
            bottom: 1032,
            ..monitor
        };
        let anchor = Point {
            x: origin + 1460,
            y: 1055,
        };
        for scale in [1., 1.25, 1.5, 2.] {
            let (w, h) = ((392. * scale) as i32, (454. * scale) as i32);
            let m = (ui::M * scale).round() as i32;
            let (x, y) = place(anchor, &work, w, h, scale);
            assert_eq!(x + w / 2, anchor.x);
            assert_eq!(y + h - m, work.bottom - 5);
            let (x, y) = place(tray_fallback(&monitor, &work), &work, w, h, scale);
            assert_eq!(x + w - m, work.right - 5);
            assert!(y + h - m <= work.bottom && y + h - m >= work.bottom - 30);
        }
        let top = RECT { top: 48, ..monitor };
        let (_, y) = place(tray_fallback(&monitor, &top), &top, 392, 454, 1.);
        assert_eq!(y + ui::M as i32, top.top + 12);
    }
}
#[test]
fn tray_registration_recovers_when_explorer_loses_or_keeps_the_icon() {
    for (first, fallback) in [(NIM_ADD, NIM_MODIFY), (NIM_MODIFY, NIM_ADD)] {
        let mut calls = Vec::new();
        assert!(register_tray(first, |op| {
            calls.push(op);
            op == fallback
        }));
        assert_eq!(calls, [first, fallback]);
        assert!(!register_tray(first, |_| false));
        assert!(register_tray(first, |op| {
            assert_eq!(op, first);
            true
        }));
    }
}
#[test]
fn hidden_window_panel() {
    unsafe {
        let class = wide("SkyGlide.QA");
        let ins = GetModuleHandleW(null_mut());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: ins,
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            class.as_ptr(),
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
        assert!(!hwnd.is_null());
        anim::set_reduced(true);
        let mut app = App::new(Settings::new("Desktop").unwrap(), input::screens(), false);
        app.show();
        let panel = Panel::new(&app, 1.);
        let (w, h) = panel.size();
        let fly = Some(Fly {
            panel,
            anchor: Point { x: 900, y: 900 },
            work: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            tracking: false,
            bd: None,
            layer: Layer::new(w, h).unwrap(),
        });
        let mut host = Host {
            hwnd,
            tip: app.tip(),
            status: Default::default(),
            tray_retry: None,
            open_attempts: 0,
            app,
            fly,
            pulse: None,
            filament: None,
            hooks: None,
            toggle: Default::default(),
            restart: 0,
            watch: false,
        };
        host.refresh();
        HOST.with(|v| *v.borrow_mut() = Some(host));
        let mut win: RECT = zeroed();
        assert_ne!(GetWindowRect(hwnd, &mut win), 0);
        assert_eq!((win.right - win.left, win.bottom - win.top), (w, h));
        let hit = |x: i32, y: i32| {
            SendMessageW(
                hwnd,
                WM_NCHITTEST,
                0,
                (((win.top + y) as isize) << 16) | ((win.left + x) as isize),
            )
        };
        assert_eq!(hit(3, 3), HTTRANSPARENT as isize);
        assert_eq!(hit(80, 80), HTCLIENT as isize);
        SendMessageW(hwnd, WM_MOUSEMOVE, 0, (216 << 16) | 196);
        assert_eq!(
            with_host(|h| h.fly.as_ref().unwrap().panel.hover),
            Some(Some(Action::Pair))
        );
        SendMessageW(hwnd, WM_KEYDOWN, VK_RETURN as usize, 0);
        assert_eq!(with_host(|h| h.app.page), Some(Page::Pair));
        SendMessageW(hwnd, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        assert_eq!(with_host(|h| h.app.page), Some(Page::Home));
        with_host(|h| h.click(Action::Settings));
        assert_eq!(with_host(|h| h.app.page), Some(Page::Settings));
        with_host(|h| h.click(Action::Rename(h.app.cfg.me)));
        for ch in "Moj PC".encode_utf16() {
            SendMessageW(hwnd, WM_CHAR, ch as usize, 0);
        }
        SendMessageW(hwnd, WM_KEYDOWN, VK_RETURN as usize, 0);
        assert_eq!(
            with_host(|h| h.app.cfg.local().label().to_owned()).as_deref(),
            Some("Moj PC")
        );
        assert_eq!(with_host(|h| h.app.page), Some(Page::Settings));
        with_host(|h| {
            h.app.cfg.row.push(crate::config::Peer {
                id: [3; 32],
                mac: true,
                name: "MacBook".into(),
                alias: None,
            });
            h.app.dirty = true;
            h.refresh();
        });
        for paused in [true, false] {
            SendMessageW(hwnd, WM_RBUTTONDOWN, 2, (158 << 16) | 292);
            SendMessageW(hwnd, WM_RBUTTONUP, 0, (158 << 16) | 292);
            assert_eq!(
                with_host(|h| h.app.cfg.paused.contains(&[3; 32])),
                Some(paused)
            );
            assert_eq!(with_host(|h| h.app.page), Some(Page::Settings));
        }
        let drag = |end: u32| {
            SendMessageW(hwnd, WM_LBUTTONDOWN, 1, (158 << 16) | 140);
            SendMessageW(hwnd, WM_MOUSEMOVE, 1, (158 << 16) | 292);
            SendMessageW(hwnd, end, 0, (158 << 16) | 292);
        };
        drag(WM_CANCELMODE);
        assert_eq!(with_host(|h| h.app.cfg.row[1].mac), Some(true));
        drag(WM_LBUTTONUP);
        assert_eq!(with_host(|h| h.app.cfg.row[0].mac), Some(true));
        SendMessageW(hwnd, WM_KEYDOWN, VK_LEFT as usize, 0);
        assert_eq!(with_host(|h| h.app.cfg.row[1].mac), Some(true));
        SendMessageW(hwnd, TRAY, ICON_ID as usize, WM_LBUTTONDOWN as isize);
        SendMessageW(hwnd, TRAY, ICON_ID as usize, WM_LBUTTONUP as isize);
        assert_eq!(with_host(|h| h.fly.is_none() && !h.app.open), Some(true));
        assert_ne!(IsWindow(hwnd), 0);
        assert_eq!(IsWindowVisible(hwnd), 0);
        HOST.with(|v| v.borrow_mut().take());
        DestroyWindow(hwnd);
    }
}

// Directly posting TRAY skips the native hit test. Verify that Windows can
// still deliver a click to the pinned icon underneath the panel shadow.
#[test]
#[ignore = "Needs an interactive Windows desktop with SkyGlide pinned and closed"]
fn pinned_tray_hit_test() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let live = FindWindowW(wide(CLASS).as_ptr(), null_mut());
        assert!(!live.is_null() && IsWindowVisible(live) == 0);
        let anchor = tray_anchor(live).expect("pin the icon on the taskbar");
        let point = POINT {
            x: anchor.x,
            y: anchor.y,
        };
        let tray = WindowFromPoint(point);
        assert!(!tray.is_null());
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        assert_ne!(GetMonitorInfoW(monitor, &mut mi), 0);
        let work = mi.rcWork;
        assert!(point.y >= work.bottom, "needs a bottom taskbar");
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let scale = dx as f32 / 96.;
        let class = wide("SkyGlide.TrayQA");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: GetModuleHandleW(null_mut()),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        assert_ne!(RegisterClassW(&wc), 0);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class.as_ptr(),
            null_mut(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null_mut()),
            null_mut(),
        );
        assert!(!hwnd.is_null());
        anim::set_reduced(true);
        let mut app = App::new(Settings::new("Desktop").unwrap(), input::screens(), false);
        app.show();
        let panel = Panel::new(&app, scale);
        let (w, h) = panel.size();
        let mut fly = Fly {
            panel,
            anchor,
            work,
            tracking: false,
            bd: None,
            layer: Layer::new(w, h).unwrap(),
        };
        let (x, y) = place(anchor, &work, w, h, scale);
        assert!(y + h > point.y && x <= point.x && x + w > point.x);
        // Positive control: without clipping the same drawing blocks the icon.
        fly.panel.paint(fly.layer.bytes(), None);
        fly.layer.present(hwnd, x, y, 255);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        std::thread::sleep(Duration::from_millis(100));
        let blocked = WindowFromPoint(point) == hwnd;
        fly.render(hwnd);
        std::thread::sleep(Duration::from_millis(100));
        let through = WindowFromPoint(point) == tray;
        let body = WindowFromPoint(POINT {
            x: x + w / 2,
            y: y + h / 2,
        }) == hwnd;
        DestroyWindow(hwnd);
        println!(
            "Original blocked={blocked}, fixed reaches tray={through}, body interactive={body}"
        );
        assert!(
            blocked,
            "test setup did not reproduce the original obstruction"
        );
        assert!(through, "the shadow intercepted the icon");
        assert!(body, "the panel must stay interactive");
    }
}
