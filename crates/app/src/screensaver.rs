use crate::popup::Popup;
use crate::prefs;
use nacre_platform::text::{measure, render, Style};
use nacre_platform::{power, sys, time};
use nacre_ui::gfx::Gfx;
use nacre_ui::glass::{GlassParams, Tier};
use std::cell::RefCell;
use std::time::Instant;
use windows::core::w;
use windows::UI::Color;
use windows::UI::Composition::{CompositionStretch, Compositor, ContainerVisual, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::{Vector2, Vector3};

const T_TICK: usize = 1;
const WM_CLOSE_SAVER: u32 = WM_APP + 240;

struct SaverWin {
    popup: Popup,
    comp: Compositor,
    gfx: Gfx,
    kind: u8,
    show_clock: bool,
    lock_on_exit: bool,
    started: Instant,
    origin_mouse: (i32, i32),
    bounds: (i32, i32, i32, i32),
    orbs: Vec<(SpriteVisual, f32, f32, f32, f32, f32)>,
    clock_layer: ContainerVisual,
    last_min: u32,
}

thread_local! {
    static SAVER: RefCell<Option<Box<SaverWin>>> = const { RefCell::new(None) };
    static LAST_IDLE_TRIGGER: RefCell<bool> = const { RefCell::new(false) };
}

pub fn is_running() -> bool {
    SAVER.with(|c| c.borrow().is_some())
}

pub fn preview(comp: &Compositor) {
    let s = prefs::get();
    if s.saver_kind >= 3 && s.saver_kind <= 6 {
        if power::preview_os_screensaver(s.saver_kind) {
            return;
        }
    }
    let kind = if s.saver_kind >= 7 { 0 } else { s.saver_kind };
    start(comp, kind, s.saver_clock, false);
}

pub fn tick_idle(comp: &Compositor) {
    let s = prefs::get();
    if s.saver_mins == 0 || s.saver_kind >= 7 {
        LAST_IDLE_TRIGGER.with(|f| *f.borrow_mut() = false);
        return;
    }
    // OS .scr modes are handled by Windows itself via sync_os_screensaver
    if (3..=6).contains(&s.saver_kind) {
        return;
    }
    if is_running() {
        return;
    }
    if s.game_mode && power::is_fullscreen_game_active() {
        return;
    }
    let idle = sys::idle_ms();
    let threshold = (s.saver_mins as u64) * 60_000;
    if idle < threshold {
        LAST_IDLE_TRIGGER.with(|f| *f.borrow_mut() = false);
        return;
    }
    let already = LAST_IDLE_TRIGGER.with(|f| *f.borrow());
    if !already {
        LAST_IDLE_TRIGGER.with(|f| *f.borrow_mut() = true);
        start(comp, s.saver_kind, s.saver_clock, s.lock_after_saver);
    }
}

pub fn close(triggered_by_user: bool) {
    let Some(win) = SAVER.with(|c| c.borrow_mut().take()) else {
        return;
    };
    let hwnd = win.popup.hwnd;
    let should_lock = triggered_by_user && win.lock_on_exit;
    drop(win);
    unsafe {
        let _ = ShowCursor(true);
        let _ = DestroyWindow(hwnd);
    }
    if should_lock {
        power::lock_workstation();
    }
    sys::trim_later(2000);
}

fn virtual_bounds() -> (i32, i32, i32, i32) {
    let list = nacre_platform::monitors::list();
    if list.is_empty() {
        let (w, h) = sys::screen_size();
        return (0, 0, w, h);
    }
    let x0 = list.iter().map(|m| m.area.x).min().unwrap_or(0);
    let y0 = list.iter().map(|m| m.area.y).min().unwrap_or(0);
    let x1 = list.iter().map(|m| m.area.right()).max().unwrap_or(1920);
    let y1 = list.iter().map(|m| m.area.bottom()).max().unwrap_or(1080);
    (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

fn radial_orb(size: u32, rgb: [u8; 3], peak_alpha: f32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let c = size as f32 * 0.5;
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 + 0.5 - c) / c;
            let dy = (y as f32 + 0.5 - c) / c;
            let r2 = (dx * dx + dy * dy).min(1.0);
            let falloff = (1.0 - r2).powi(3) * peak_alpha;
            let a = (falloff * 255.0).round().clamp(0.0, 255.0) as u8;
            let idx = ((y * size + x) * 4) as usize;
            out[idx] = (rgb[2] as u32 * a as u32 / 255) as u8;
            out[idx + 1] = (rgb[1] as u32 * a as u32 / 255) as u8;
            out[idx + 2] = (rgb[0] as u32 * a as u32 / 255) as u8;
            out[idx + 3] = a;
        }
    }
    out
}

fn recolor_bmp(bgra: &[u8], rgb: [u8; 3]) -> Vec<u8> {
    let mut out = bgra.to_vec();
    for px in out.chunks_exact_mut(4) {
        let a = px[3] as u32;
        px[0] = (rgb[2] as u32 * a / 255) as u8;
        px[1] = (rgb[1] as u32 * a / 255) as u8;
        px[2] = (rgb[0] as u32 * a / 255) as u8;
    }
    out
}

fn start(comp: &Compositor, kind: u8, show_clock: bool, lock_on_exit: bool) {
    close(false);
    let bounds = virtual_bounds();
    let (vx, vy, vw, vh) = bounds;
    let mut gp = GlassParams::dark((vw as f32, vh as f32), 0.0);
    gp.solid = Color { A: 255, R: 6, G: 8, B: 14 };
    gp.tint = Color { A: 255, R: 6, G: 8, B: 14 };
    gp.liquify = false;
    gp.wacos_liquid = false;
    let Ok(mut popup) = Popup::new_with(comp, w!("BreezeOSScreenSaver"), Some(saver_proc), WINDOW_EX_STYLE(0), gp, true) else {
        return;
    };
    let _ = popup.panel.set_tier(Tier::Solid);
    let _ = popup.panel.set_radius(0.0);
    if popup.set_rect(vx, vy, vw, vh).is_err() {
        unsafe {
            let _ = DestroyWindow(popup.hwnd);
        }
        return;
    }
    let Ok(gfx) = Gfx::shared(comp) else {
        unsafe {
            let _ = DestroyWindow(popup.hwnd);
        }
        return;
    };

    let content = popup.content.clone();
    // Solid midnight backdrop
    if let (Ok(bg), Ok(br)) = (
        comp.CreateSpriteVisual(),
        comp.CreateColorBrushWithColor(Color {
            A: 255,
            R: if kind == 2 { 4 } else { 8 },
            G: if kind == 2 { 4 } else { 10 },
            B: if kind == 2 { 6 } else { 20 },
        }),
    ) {
        let _ = bg.SetBrush(&br);
        let _ = bg.SetSize(Vector2 { X: vw as f32, Y: vh as f32 });
        let _ = content.Children().and_then(|k| k.InsertAtTop(&bg));
    }

    let mut orbs = Vec::new();
    if kind != 2 {
        let palette: &[([u8; 3], f32, f32, f32, f32, f32)] = if kind == 0 {
            // Breeze Aurora: emerald, cyan, indigo, violet ribbons
            &[
                ([16, 215, 148], 0.65, 0.25, 0.35, 0.31, 0.21),
                ([32, 148, 255], 0.72, 0.70, 0.42, -0.24, 0.27),
                ([142, 84, 245], 0.62, 0.48, 0.68, 0.19, -0.29),
                ([0, 212, 212], 0.52, 0.80, 0.28, -0.33, -0.18),
            ]
        } else {
            // Breeze Drift: warm Golden Gate coral, amber, rose, deep blue
            &[
                ([255, 94, 77], 0.68, 0.28, 0.40, 0.26, 0.19),
                ([255, 168, 52], 0.60, 0.66, 0.34, -0.22, 0.25),
                ([196, 68, 182], 0.58, 0.44, 0.72, 0.18, -0.24),
                ([42, 108, 246], 0.64, 0.76, 0.64, -0.28, -0.20),
            ]
        };
        let base_dim = vw.min(vh) as f32;
        for &(rgb, scale_k, nx, ny, sx, sy) in palette {
            let px = radial_orb(192, rgb, 0.58);
            if let Ok(surf) = gfx.surface_from_bgra(192, 192, &px) {
                if let (Ok(br), Ok(sp)) = (comp.CreateSurfaceBrushWithSurface(&surf), comp.CreateSpriteVisual()) {
                    let _ = br.SetStretch(CompositionStretch::Fill);
                    let _ = sp.SetBrush(&br);
                    let d = base_dim * scale_k * 1.35;
                    let _ = sp.SetSize(Vector2 { X: d, Y: d });
                    let _ = content.Children().and_then(|k| k.InsertAtTop(&sp));
                    orbs.push((sp, d, nx * vw as f32, ny * vh as f32, sx, sy));
                }
            }
        }
    }

    let Ok(clock_layer) = comp.CreateContainerVisual() else {
        unsafe {
            let _ = DestroyWindow(popup.hwnd);
        }
        return;
    };
    let _ = content.Children().and_then(|k| k.InsertAtTop(&clock_layer));

    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    let hwnd = popup.hwnd;
    let mut win = Box::new(SaverWin {
        popup,
        comp: comp.clone(),
        gfx,
        kind,
        show_clock: show_clock || kind == 2,
        lock_on_exit,
        started: Instant::now(),
        origin_mouse: (pt.x, pt.y),
        bounds,
        orbs,
        clock_layer,
        last_min: u32::MAX,
    });
    win.tick();
    SAVER.with(|c| *c.borrow_mut() = Some(win));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), vx, vy, vw, vh, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = ShowCursor(false);
        SetTimer(Some(hwnd), T_TICK, 32, None);
    }
}

impl SaverWin {
    fn tick(&mut self) {
        let t = self.started.elapsed().as_secs_f32();
        let (_, _, vw, vh) = self.bounds;
        let (vwf, vhf) = (vw as f32, vh as f32);
        for (i, (sp, d, cx, cy, sx, sy)) in self.orbs.iter().enumerate() {
            let phase = i as f32 * 1.57;
            let ox = cx + (t * sx + phase).sin() * (vwf * 0.22) - d * 0.5;
            let oy = cy + (t * sy + phase * 0.7).cos() * (vhf * 0.18) - d * 0.5;
            let _ = sp.SetOffset(Vector3 { X: ox, Y: oy, Z: 0.0 });
        }

        if !self.show_clock {
            return;
        }
        let now = time::local_now();
        let key = now.hour * 60 + now.minute;
        if key == self.last_min {
            return;
        }
        self.last_min = key;
        if let Ok(kids) = self.clock_layer.Children() {
            let _ = kids.RemoveAll();
        }
        let primary = nacre_platform::monitors::primary();
        let dpi = primary.scale();
        let px0 = (primary.area.x - self.bounds.0) as f32;
        let py0 = (primary.area.y - self.bounds.1) as f32;
        let pw = primary.area.w as f32;
        let ph = primary.area.h as f32;

        let s = prefs::get();
        let time_str = if s.clock_24h {
            format!("{:02}:{:02}", now.hour, now.minute)
        } else {
            let h12 = match now.hour % 12 {
                0 => 12,
                h => h,
            };
            format!("{h12}:{:02}", now.minute)
        };
        let wdays = nacre_core::i18n::weekday_labels(s.lang, false, ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]);
        let wday = wdays[(nacre_core::island::calendar::weekday(now.year, now.month, now.day) as usize) % 7];
        let month = nacre_core::i18n::month_name(s.lang, now.month, "");
        let date_str = format!("{wday}, {} {month}", now.day);

        let date_st = Style { px: (22.0 * dpi).round() as i32, weight: 600 };
        let time_st = Style { px: (96.0 * dpi).round() as i32, weight: 700 };
        let base_y = py0 + ph * if self.kind == 2 { 0.36 } else { 0.14 };

        for (txt, st, dy, op) in [(&date_str, &date_st, 0.0, 0.82f32), (&time_str, &time_st, 30.0 * dpi, 0.94f32)] {
            let (tw, th) = measure(txt, st);
            if let Some(bmp) = render(txt, st, tw + 4, th + 2) {
                let bgra = recolor_bmp(&bmp.bgra, [255, 255, 255]);
                if let Ok(surf) = self.gfx.surface_from_bgra(bmp.w, bmp.h, &bgra) {
                    if let (Ok(br), Ok(sp)) = (self.comp.CreateSurfaceBrushWithSurface(&surf), self.comp.CreateSpriteVisual()) {
                        let _ = br.SetStretch(CompositionStretch::None);
                        let _ = sp.SetBrush(&br);
                        let _ = sp.SetSize(Vector2 { X: bmp.w as f32, Y: bmp.h as f32 });
                        let _ = sp.SetOffset(Vector3 {
                            X: px0 + (pw - bmp.w as f32) * 0.5,
                            Y: base_y + dy,
                            Z: 0.0,
                        });
                        let _ = sp.SetOpacity(op);
                        let _ = self.clock_layer.Children().and_then(|k| k.InsertAtTop(&sp));
                    }
                }
            }
        }
    }
}

unsafe extern "system" fn saver_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp.0 == T_TICK => {
            SAVER.with(|c| {
                if let Some(w) = c.borrow_mut().as_mut() {
                    w.tick();
                }
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let should_close = SAVER.with(|c| {
                let b = c.borrow();
                let Some(w) = b.as_ref() else { return false };
                if w.started.elapsed().as_millis() < 350 {
                    return false;
                }
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                (pt.x - w.origin_mouse.0).abs() > 8 || (pt.y - w.origin_mouse.1).abs() > 8
            });
            if should_close {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE_SAVER, WPARAM(1), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            let ready = SAVER.with(|c| c.borrow().as_ref().is_some_and(|w| w.started.elapsed().as_millis() >= 180));
            if ready {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE_SAVER, WPARAM(1), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_CLOSE_SAVER => {
            let _ = KillTimer(Some(hwnd), T_TICK);
            close(wp.0 != 0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
