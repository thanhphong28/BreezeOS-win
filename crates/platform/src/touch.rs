use windows::core::{s, w};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::GetMessageExtraInfo;

/// `WM_TABLET_QUERYSYSTEMGESTURESTATUS` — returning `TABLET_DISABLE_FLAGS` eliminates the
/// ~300ms Windows "press-and-hold for right-click" delay and legacy flick lag so capacitive
/// touch contacts deliver `WM_LBUTTONDOWN` and `WM_MOUSEMOVE` in 0 ms.
pub const WM_TABLET_GESTURE_STATUS: u32 = 0x02CC;
pub const TABLET_DISABLE_FLAGS: isize = 0x0000_0001 | 0x0000_0008 | 0x0000_0010 | 0x0001_0000;

const MI_WP_SIGNATURE_MASK: usize = 0xFFFF_FF00;
const MI_WP_SIGNATURE: usize = 0xFF51_5700;

/// Pure check for Win32 `GetMessageExtraInfo` values synthesized from a touchscreen or pen digitizer.
#[inline]
pub fn is_from_touch_extra(extra: usize) -> bool {
    (extra & MI_WP_SIGNATURE_MASK) == MI_WP_SIGNATURE
}

/// Returns `true` when the currently dispatched Win32 mouse message originated from
/// a capacitive touchscreen finger (`PT_TOUCH`) or stylus (`PT_PEN`) rather than a mouse/touchpad.
#[inline]
pub fn is_touch_message() -> bool {
    let extra = unsafe { GetMessageExtraInfo().0 as usize };
    is_from_touch_extra(extra)
}

/// Disables legacy Windows touch visual rings (`FEEDBACK_TOUCH_*`) and press-and-hold delays
/// on `hwnd` so BreezeOS's own 60fps glass & spring animations render cleanly.
pub fn configure_window(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    type SetFeedbackFn = unsafe extern "system" fn(HWND, u32, u32, u32, *const i32) -> i32;
    static FN_PTR: std::sync::OnceLock<Option<SetFeedbackFn>> = std::sync::OnceLock::new();
    let Some(set_fb) = *FN_PTR.get_or_init(|| unsafe {
        let u32_mod = GetModuleHandleW(w!("user32.dll")).ok()?;
        let proc = GetProcAddress(u32_mod, s!("SetWindowFeedbackSetting"))?;
        Some(std::mem::transmute::<_, SetFeedbackFn>(proc))
    }) else {
        return;
    };
    let off: i32 = 0;
    // Feedback IDs 1..=11 cover touch contact rings, taps, double-taps, press-and-hold, and right-tap.
    for id in 1u32..=11 {
        unsafe {
            let _ = set_fb(hwnd, id, 0, std::mem::size_of::<i32>() as u32, &off);
        }
    }
}

/// Smooth 1-finger vertical touch pan + 60fps inertial momentum controller.
#[derive(Clone, Debug, Default)]
pub struct TouchScroll {
    active: bool,
    panning: bool,
    pub target_zone: u8,
    start_x: f32,
    start_y: f32,
    last_y: f32,
    last_ms: u64,
    origin_scroll: f32,
    pub velocity: f32,
}

impl TouchScroll {
    pub fn begin(&mut self, x: f32, y: f32, origin_scroll: f32, zone: u8, now_ms: u64) {
        self.active = true;
        self.panning = false;
        self.target_zone = zone;
        self.start_x = x;
        self.start_y = y;
        self.last_y = y;
        self.last_ms = now_ms;
        self.origin_scroll = origin_scroll;
        self.velocity = 0.0;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn is_panning(&self) -> bool {
        self.panning
    }

    /// Updates touch position; returns `Some(new_scroll)` once finger movement exceeds slop.
    pub fn update(&mut self, x: f32, y: f32, dpi: f32, now_ms: u64) -> Option<f32> {
        if !self.active {
            return None;
        }
        let dx = x - self.start_x;
        let dy = y - self.start_y;
        let slop = 7.0 * dpi.max(1.0);
        if !self.panning {
            if dy.abs() > slop && dy.abs() >= dx.abs() * 0.7 {
                self.panning = true;
                self.origin_scroll += if dy > 0.0 { slop } else { -slop };
                self.last_y = y;
                self.last_ms = now_ms;
            } else {
                return None;
            }
        }
        let dt = now_ms.saturating_sub(self.last_ms).max(1) as f32;
        let inst_v = -(y - self.last_y) / dt * 16.0; // pixels per 16ms frame
        self.velocity = self.velocity * 0.45 + inst_v * 0.55;
        self.last_y = y;
        self.last_ms = now_ms;
        Some((self.origin_scroll - dy).max(0.0))
    }

    /// Finishes the finger contact. Returns `(was_panning, should_coast_momentum)`.
    pub fn end(&mut self, now_ms: u64, dpi: f32) -> (bool, bool) {
        let was_panning = self.panning;
        self.active = false;
        self.panning = false;
        if !was_panning || now_ms.saturating_sub(self.last_ms) > 90 {
            self.velocity = 0.0;
            return (was_panning, false);
        }
        let coast = self.velocity.abs() > 1.2 * dpi.max(1.0);
        if !coast {
            self.velocity = 0.0;
        }
        (true, coast)
    }

    pub fn cancel(&mut self) {
        self.active = false;
        self.panning = false;
        self.velocity = 0.0;
    }

    /// Advances inertial momentum by one 16ms frame; returns `Some(delta_scroll)` while coasting.
    pub fn step_momentum(&mut self, dpi: f32) -> Option<f32> {
        if self.velocity.abs() < 0.45 * dpi.max(1.0) {
            self.velocity = 0.0;
            return None;
        }
        let step = self.velocity;
        self.velocity *= 0.91;
        Some(step)
    }
}

/// 1-finger touch gesture recognizer for an expanded Breeze Notch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotchTouchAct {
    None,
    StepTab(i32),
    Collapse,
}

#[derive(Clone, Debug, Default)]
pub struct NotchTouch {
    active: bool,
    consumed: bool,
    start_x: f32,
    start_y: f32,
    anchor_x: f32,
    max_move: f32,
}

impl NotchTouch {
    pub fn begin(&mut self, x: f32, y: f32) {
        self.active = true;
        self.consumed = false;
        self.start_x = x;
        self.start_y = y;
        self.anchor_x = x;
        self.max_move = 0.0;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn update(&mut self, x: f32, y: f32, dpi: f32) -> NotchTouchAct {
        if !self.active {
            return NotchTouchAct::None;
        }
        let d = dpi.max(1.0);
        let total_dx = x - self.start_x;
        let total_dy = y - self.start_y;
        self.max_move = self.max_move.max(total_dx.hypot(total_dy));

        // Swipe up collapses Breeze Notch cleanly
        if !self.consumed && total_dy < -24.0 * d && total_dy.abs() > total_dx.abs() * 1.2 {
            self.consumed = true;
            self.active = false;
            return NotchTouchAct::Collapse;
        }

        // Horizontal 1-finger swipe switches tabs (natural direction: swipe left -> next tab +1)
        let dx = x - self.anchor_x;
        let threshold = 34.0 * d;
        if dx.abs() >= threshold && dx.abs() > total_dy.abs() * 1.15 {
            self.consumed = true;
            self.anchor_x = x;
            return NotchTouchAct::StepTab(if dx < 0.0 { 1 } else { -1 });
        }
        NotchTouchAct::None
    }

    /// Ends touch contact; returns `true` if the gesture was consumed (so click should be suppressed).
    pub fn end(&mut self, dpi: f32) -> bool {
        let suppress = self.consumed || self.max_move > 12.0 * dpi.max(1.0);
        self.active = false;
        self.consumed = false;
        suppress
    }
}

#[cfg(test)]
mod tests {
    use super::{is_from_touch_extra, NotchTouch, NotchTouchAct, TouchScroll};

    #[test]
    fn recognizes_win32_touch_and_pen_signature() {
        assert!(is_from_touch_extra(0xFF51_5780));
        assert!(is_from_touch_extra(0xFF51_5701));
        assert!(!is_from_touch_extra(0));
    }

    #[test]
    fn touch_scroll_distinguishes_tap_from_kinetic_pan() {
        let mut ts = TouchScroll::default();
        ts.begin(100.0, 200.0, 50.0, 1, 1000);
        // Tiny finger wobble (< 7 * 2.5 = 17.5 px) stays a tap
        assert_eq!(ts.update(102.0, 192.0, 2.5, 1016), None);
        assert_eq!(ts.end(1030, 2.5), (false, false));

        // Deliberate upward drag scrolls down and triggers momentum
        ts.begin(100.0, 300.0, 40.0, 1, 2000);
        assert!(ts.update(101.0, 250.0, 2.5, 2016).is_some());
        let sc = ts.update(101.0, 190.0, 2.5, 2032).unwrap();
        assert!(sc > 40.0);
        let (was_pan, coast) = ts.end(2040, 2.5);
        assert!(was_pan);
        assert!(coast);
        assert!(ts.step_momentum(2.5).unwrap() > 0.0);
    }

    #[test]
    fn notch_touch_swipes_tabs_and_collapses_upward() {
        let mut nt = NotchTouch::default();
        nt.begin(300.0, 180.0);
        // Natural swipe left -> next tab (+1)
        assert_eq!(nt.update(200.0, 182.0, 2.5), NotchTouchAct::StepTab(1));
        assert!(nt.end(2.5));

        // Swipe up -> collapse
        nt.begin(300.0, 220.0);
        assert_eq!(nt.update(298.0, 140.0, 2.5), NotchTouchAct::Collapse);
    }
}
