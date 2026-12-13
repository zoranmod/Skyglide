//! No physical hooks, desktop capture, tray entry or visible window.
use super::*;
use crate::app::Page;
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
            tray_retry: None,
            app,
            fly,
            pulse: None,
            hooks: None,
            lost: None,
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
        assert_eq!(IsWindowVisible(hwnd), 0);
        HOST.with(|v| v.borrow_mut().take());
        DestroyWindow(hwnd);
    }
}
