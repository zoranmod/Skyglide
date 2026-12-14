use super::*;

// Explorer can take focus either before or after delivering the button press.
// Keep the decision until release, even if the panel has already disappeared.
#[derive(Default)]
pub(super) struct TrayToggle {
    dismissed: Option<Instant>,
    pressed_open: Option<bool>,
}

impl TrayToggle {
    pub(super) unsafe fn focus_lost(&mut self, hwnd: HWND) {
        let icon = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: hwnd,
            uID: ICON_ID,
            guidItem: zeroed(),
        };
        let mut r: RECT = zeroed();
        let mut pt: POINT = zeroed();
        // A hidden icon may not have a usable rectangle during activation.
        let possible = GetCursorPos(&mut pt) == 0
            || Shell_NotifyIconGetRect(&icon, &mut r) < 0
            || r.right <= r.left
            || r.bottom <= r.top
            || (pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom);
        self.dismissed = possible.then(Instant::now);
    }

    fn was_open(&mut self, open: bool) -> bool {
        let recent = self
            .dismissed
            .take()
            .is_some_and(|t| t.elapsed().as_millis() < 750);
        open || recent
    }

    pub(super) fn press(&mut self, open: bool) {
        self.pressed_open = Some(self.was_open(open));
    }

    pub(super) fn should_hide(&mut self, open: bool) -> bool {
        let pressed = self.pressed_open.take();
        let current = self.was_open(open);
        pressed.unwrap_or(current)
    }
}

#[test]
fn click_tracks_focus_and_consumes_only_one_release() {
    let mut tray = TrayToggle::default();
    tray.press(false);
    assert!(!tray.should_hide(false));
    tray.press(true);
    assert!(tray.should_hide(true));
    // Focus can leave on mouse-down, well before release.
    tray.press(true);
    tray.dismissed = Some(Instant::now() - std::time::Duration::from_secs(2));
    assert!(tray.should_hide(false));
    assert!(!tray.should_hide(false));
    // Explorer can also send focus loss first, or only a release.
    tray.dismissed = Some(Instant::now());
    tray.press(false);
    assert!(tray.should_hide(false));
    tray.dismissed = Some(Instant::now());
    assert!(tray.should_hide(false));
    assert!(!tray.should_hide(false));
    tray.dismissed = Some(Instant::now() - std::time::Duration::from_secs(2));
    assert!(!tray.should_hide(false));
}
