use crate::dock::menu::{Item as MItem, Menu, MENU_CLOSE, MENU_PICK};
use crate::popup::Popup;
use crate::prefs;
use nacre_core::display::Area;
use nacre_platform::icons::{self, Bitmap, Worker};
use nacre_platform::text::{measure, render, render_face, Style, ICON_FACE};
use nacre_platform::tray::{self, TrayItem};
use nacre_platform::{activity, log, sys};
use nacre_ui::gfx::Gfx;
use nacre_ui::glass::Tier;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use windows::core::w;
use windows::UI::Color;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, Compositor, ContainerVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::{Vector2, Vector3};

const WM_TRAY_ICON: u32 = WM_APP + 210;
const WM_TRAY_CLOSE: u32 = WM_APP + 211;
const WM_MOUSELEAVE_TM: u32 = 0x02A3;

const WIDTH_DP: f32 = 282.0;
const ROW_DP: f32 = 38.0;
const ICON_DP: f32 = 22.0;
const PAD_DP: f32 = 10.0;
const HEAD_DP: f32 = 34.0;
const MAX_VIS_ROWS: usize = 8;

type Rect = (f32, f32, f32, f32);

struct TrayPop {
    popup: Popup,
    comp: Compositor,
    gfx: Gfx,
    dpi: f32,
    size: (f32, f32),
    items: Vec<TrayItem>,
    win_pids: HashSet<u32>,
    hits: Vec<(Rect, usize, bool)>, // (rect, index, is_more_btn)
    hover: Option<usize>,
    scroll: f32,
    max_scroll: f32,
    tracking: bool,
    worker: Worker,
    requested: HashSet<String>,
    icon_cache: HashMap<String, Option<CompositionDrawingSurface>>,
    text_cache: HashMap<String, (CompositionDrawingSurface, i32, i32)>,
    ctx_menu: Option<(Menu, usize)>,
}

thread_local! {
    static TRAY_POP: RefCell<Option<Box<TrayPop>>> = const { RefCell::new(None) };
}

fn with_tp<R>(f: impl FnOnce(&mut TrayPop) -> R) -> Option<R> {
    TRAY_POP.with(|c| c.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(|s| f(s))))
}

fn hit(r: Rect, x: f32, y: f32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

fn recolor(b: &Bitmap, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = b.bgra.clone();
    for px in out.chunks_exact_mut(4) {
        let a = px[3] as u32;
        px[0] = (rgb[2] as u32 * a / 255) as u8;
        px[1] = (rgb[1] as u32 * a / 255) as u8;
        px[2] = (rgb[0] as u32 * a / 255) as u8;
    }
    out
}

pub fn is_open() -> bool {
    TRAY_POP.with(|c| c.borrow().is_some())
}

pub fn close() {
    if let Some(mut s) = TRAY_POP.with(|c| c.borrow_mut().take()) {
        nacre_platform::input::end_dismiss();
        if let Some((mut m, _)) = s.ctx_menu.take() {
            m.destroy();
        }
        let h = s.popup.hwnd;
        drop(s);
        unsafe {
            let _ = DestroyWindow(h);
        }
        sys::trim_later(3000);
    }
}

pub fn toggle(comp: &Compositor, area: Area, anchor_cx: i32, anchor_y: i32, dpi: f32) {
    if is_open() {
        close();
        return;
    }
    open(comp, area, anchor_cx, anchor_y, dpi);
}

fn open(comp: &Compositor, area: Area, anchor_cx: i32, anchor_y: i32, dpi: f32) {
    close();
    crate::notification_center::close();
    let items = tray::list();
    let mut win_pids = HashSet::new();
    for w in nacre_platform::wins::enumerate::list(std::process::id()) {
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(HWND(w.hwnd as *mut _), Some(&mut pid));
        }
        if pid != 0 {
            win_pids.insert(pid);
        }
    }

    let vis_count = items.len().clamp(1, MAX_VIS_ROWS);
    let w_f = WIDTH_DP * dpi;
    let body_h = if items.is_empty() { 44.0 * dpi } else { vis_count as f32 * ROW_DP * dpi };
    let h_f = HEAD_DP * dpi + body_h + PAD_DP * dpi;
    let (ww, wh) = (w_f.round() as i32, h_f.round() as i32);
    let max_scroll = ((items.len() as f32 * ROW_DP * dpi) - body_h).max(0.0);

    let margin = (8.0 * dpi).round() as i32;
    let x = (anchor_cx - ww / 2).clamp(area.x + margin, (area.right() - ww - margin).max(area.x + margin));
    let y = anchor_y + (6.0 * dpi).round() as i32;

    let glass = prefs::glass((ww as f32, wh as f32), 18.0 * dpi, prefs::Role::Themed);
    let Ok(mut popup) = Popup::new_with(comp, w!("BreezeOSTrayMenu"), Some(tp_proc), WINDOW_EX_STYLE(0), glass, true) else {
        return;
    };
    let tier = {
        let c = sys::conditions();
        if !c.transparency || c.battery_saver || c.remote_session { Tier::Solid } else { Tier::Full }
    };
    let _ = popup.panel.set_tier(tier);
    if let Err(e) = popup.set_rect(x, y, ww, wh) {
        log::line("traymenu", &format!("set_rect gagal: {e}"));
        unsafe {
            let _ = DestroyWindow(popup.hwnd);
        }
        return;
    }
    let _ = popup.panel.set_radius(18.0 * dpi);

    let Ok(gfx) = Gfx::shared(comp) else {
        unsafe {
            let _ = DestroyWindow(popup.hwnd);
        }
        return;
    };
    let hwnd_raw = popup.hwnd.0 as isize;
    let icon_px = ((ICON_DP * dpi * 1.5).round() as i32).clamp(24, 64);
    let worker = icons::spawn_workers(icon_px, 2, move || unsafe {
        let _ = PostMessageW(Some(HWND(hwnd_raw as *mut _)), WM_TRAY_ICON, WPARAM(0), LPARAM(0));
    });

    let mut tp = Box::new(TrayPop {
        popup,
        comp: comp.clone(),
        gfx,
        dpi,
        size: (ww as f32, wh as f32),
        items,
        win_pids,
        hits: Vec::new(),
        hover: None,
        scroll: 0.0,
        max_scroll,
        tracking: false,
        worker,
        requested: HashSet::new(),
        icon_cache: HashMap::new(),
        text_cache: HashMap::new(),
        ctx_menu: None,
    });
    tp.render();
    let hwnd = tp.popup.hwnd;
    let comp_c = comp.clone();
    TRAY_POP.with(|c| *c.borrow_mut() = Some(tp));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    TRAY_POP.with(|c| {
        if let Some(s) = c.borrow().as_ref() {
            s.popup.fade_in(&comp_c, true);
        }
    });
    nacre_platform::input::begin_dismiss((x, y, x + ww, y + wh), hwnd_raw, WM_TRAY_CLOSE);
}

impl TrayPop {
    fn icon_for(&mut self, exe: &str) -> Option<CompositionDrawingSurface> {
        if let Some(c) = self.icon_cache.get(exe) {
            return c.clone();
        }
        if icons::is_themed(exe) {
            let px = ((ICON_DP * self.dpi * 1.5).round() as i32).clamp(24, 64);
            let sf = icons::load(exe, px).and_then(|b| self.gfx.surface_from_bgra(b.w, b.h, &b.bgra).ok());
            self.icon_cache.insert(exe.to_string(), sf.clone());
            return sf;
        }
        if self.requested.insert(exe.to_string()) {
            let _ = self.worker.requests.send(exe.to_string());
        }
        None
    }

    fn drain(&mut self) -> bool {
        let mut any = false;
        while let Ok((exe, bmp)) = self.worker.results.try_recv() {
            let sf = bmp.and_then(|b| self.gfx.surface_from_bgra(b.w, b.h, &b.bgra).ok());
            self.icon_cache.insert(exe, sf);
            any = true;
        }
        any
    }

    fn rect(&self, parent: &ContainerVisual, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
        let _ = (|| -> windows_core::Result<()> {
            let v = self.comp.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: w, Y: h })?;
            v.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            v.SetBrush(&self.comp.CreateColorBrushWithColor(c)?)?;
            if r > 0.0 {
                let g = self.comp.CreateRoundedRectangleGeometry()?;
                g.SetSize(Vector2 { X: w, Y: h })?;
                g.SetCornerRadius(Vector2 { X: r, Y: r })?;
                let clip = self.comp.CreateGeometricClip()?;
                clip.SetGeometry(&g)?;
                v.SetClip(&clip)?;
            }
            parent.Children()?.InsertAtTop(&v)
        })();
    }

    fn sprite(&self, parent: &ContainerVisual, s: &CompositionDrawingSurface, x: f32, y: f32, w: f32, h: f32, op: f32) {
        let _ = (|| -> windows_core::Result<()> {
            let b = self.comp.CreateSurfaceBrushWithSurface(s)?;
            b.SetStretch(CompositionStretch::Fill)?;
            let v = self.comp.CreateSpriteVisual()?;
            v.SetBrush(&b)?;
            v.SetSize(Vector2 { X: w, Y: h })?;
            v.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            v.SetOpacity(op)?;
            parent.Children()?.InsertAtTop(&v)
        })();
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, parent: &ContainerVisual, s: &str, x: f32, y: f32, pt: f32, weight: i32, rgb: [u8; 3], op: f32, anchor: u8) {
        if s.is_empty() {
            return;
        }
        let px = (pt * self.dpi).round() as i32;
        let key = format!("{px}|{weight}|{rgb:?}|{s}");
        let entry = self.text_cache.get(&key).cloned().or_else(|| {
            if self.text_cache.len() > 160 {
                self.text_cache.clear();
            }
            let st = Style { px, weight };
            let (tw, th) = measure(s, &st);
            let bmp = render(s, &st, (tw + 2).max(2), th.max(2))?;
            let sf = self.gfx.surface_from_bgra(bmp.w, bmp.h, &recolor(&bmp, rgb)).ok()?;
            let v = (sf, tw + 2, th);
            self.text_cache.insert(key, v.clone());
            Some(v)
        });
        let Some((surf, tw, th)) = entry else { return };
        let lx = match anchor {
            1 => x - tw as f32 * 0.5,
            2 => x - tw as f32,
            _ => x,
        };
        let _ = (|| -> windows_core::Result<()> {
            let b = self.comp.CreateSurfaceBrushWithSurface(&surf)?;
            b.SetStretch(CompositionStretch::None)?;
            let v = self.comp.CreateSpriteVisual()?;
            v.SetBrush(&b)?;
            v.SetSize(Vector2 { X: tw as f32, Y: th as f32 })?;
            v.SetOffset(Vector3 { X: lx, Y: y, Z: 0.0 })?;
            v.SetOpacity(op)?;
            parent.Children()?.InsertAtTop(&v)
        })();
    }

    fn glyph(&mut self, parent: &ContainerVisual, g: &str, cx: f32, cy: f32, pt: f32, rgb: [u8; 3], op: f32) {
        let px = (pt * self.dpi).round() as i32;
        let b = (pt * 1.8 * self.dpi).round() as i32;
        let Some(bmp) = render_face(g, &Style { px, weight: 400 }, ICON_FACE, b, b) else { return };
        let Some((cd, cw, ch)) = nacre_core::symbols::crop_ink(&recolor(&bmp, rgb), bmp.w, bmp.h) else { return };
        let Ok(surf) = self.gfx.surface_from_bgra(cw, ch, &cd) else { return };
        let _ = (|| -> windows_core::Result<()> {
            let br = self.comp.CreateSurfaceBrushWithSurface(&surf)?;
            br.SetStretch(CompositionStretch::None)?;
            let v = self.comp.CreateSpriteVisual()?;
            v.SetBrush(&br)?;
            v.SetSize(Vector2 { X: cw as f32, Y: ch as f32 })?;
            v.SetOffset(Vector3 { X: cx - cw as f32 * 0.5, Y: cy - ch as f32 * 0.5, Z: 0.0 })?;
            v.SetOpacity(op)?;
            parent.Children()?.InsertAtTop(&v)
        })();
    }

    fn render(&mut self) {
        let content = self.popup.content.clone();
        if let Ok(k) = content.Children() {
            let _ = k.RemoveAll();
        }
        self.hits.clear();
        let d = self.dpi;
        let (ww, wh) = self.size;
        let look = prefs::look(prefs::Role::Themed);
        let fg = look.fg;
        let accent = prefs::accent();

        // Header
        self.text(&content, prefs::tr("Background apps"), 14.0 * d, 10.0 * d, 12.2, 600, fg, 0.72, 0);
        if !self.items.is_empty() {
            let cnt = format!("{}", self.items.len());
            self.rect(&content, ww - 34.0 * d, 9.0 * d, 22.0 * d, 17.0 * d, 8.5 * d, Color { A: 32, R: fg[0], G: fg[1], B: fg[2] });
            self.text(&content, &cnt, ww - 23.0 * d, 10.0 * d, 10.8, 600, fg, 0.80, 1);
        }
        self.rect(&content, 12.0 * d, HEAD_DP * d - 1.0, ww - 24.0 * d, 1.0, 0.0, Color { A: 24, R: fg[0], G: fg[1], B: fg[2] });

        if self.items.is_empty() {
            self.text(&content, prefs::tr("No background apps"), ww * 0.5, HEAD_DP * d + 12.0 * d, 12.5, 400, fg, 0.55, 1);
            return;
        }

        let view_top = HEAD_DP * d + 2.0 * d;
        let view_h = (wh - view_top - 6.0 * d).max(10.0);
        let list_parent = match (self.comp.CreateContainerVisual(), self.comp.CreateContainerVisual()) {
            (Ok(vp), Ok(body)) => {
                let _ = vp.SetOffset(Vector3 { X: 0.0, Y: view_top, Z: 0.0 });
                let _ = vp.SetSize(Vector2 { X: ww, Y: view_h });
                if let Ok(clip) = self.comp.CreateInsetClip() {
                    let _ = vp.SetClip(&clip);
                }
                let _ = body.SetOffset(Vector3 { X: 0.0, Y: -self.scroll, Z: 0.0 });
                let _ = content.Children().and_then(|k| k.InsertAtTop(&vp));
                let _ = vp.Children().and_then(|k| k.InsertAtTop(&body));
                body
            }
            _ => content.clone(),
        };

        let rh = ROW_DP * d;
        let isz = ICON_DP * d;
        for i in 0..self.items.len() {
            let item = self.items[i].clone();
            let ry = i as f32 * rh;
            let screen_y = view_top + ry - self.scroll;
            let hovered = self.hover == Some(i);
            let rx = 6.0 * d;
            let rw = ww - 12.0 * d;
            if hovered {
                self.rect(&list_parent, rx, ry + 1.0 * d, rw, rh - 2.0 * d, 9.0 * d, Color { A: 225, R: accent[0], G: accent[1], B: accent[2] });
            }
            let r_fg = if hovered { [255, 255, 255] } else { fg };
            if let Some(ic) = self.icon_for(&item.exe) {
                self.sprite(&list_parent, &ic, rx + 8.0 * d, ry + (rh - isz) * 0.5, isz, isz, 1.0);
            } else {
                self.rect(&list_parent, rx + 8.0 * d, ry + (rh - isz) * 0.5, isz, isz, 5.0 * d, Color { A: 36, R: r_fg[0], G: r_fg[1], B: r_fg[2] });
            }

            let nm: String = item.name.chars().take(26).collect();
            self.text(&list_parent, &nm, rx + 38.0 * d, ry + 4.0 * d, 12.8, if hovered { 600 } else { 500 }, r_fg, 0.96, 0);
            let has_win = self.win_pids.contains(&item.pid);
            let sub = if has_win { prefs::tr("Open window") } else { prefs::tr("Running in background") };
            self.text(&list_parent, sub, rx + 38.0 * d, ry + 20.5 * d, 10.5, 400, r_fg, if hovered { 0.82 } else { 0.48 }, 0);

            // Right `⋯` menu trigger pill
            let mx = rx + rw - 28.0 * d;
            let my = ry + (rh - 22.0 * d) * 0.5;
            if hovered {
                self.rect(&list_parent, mx, my, 22.0 * d, 22.0 * d, 6.0 * d, Color { A: 48, R: 255, G: 255, B: 255 });
            }
            self.glyph(&list_parent, "\u{E712}", mx + 11.0 * d, ry + rh * 0.5, 11.0, r_fg, if hovered { 0.95 } else { 0.50 });

            if screen_y + rh > view_top && screen_y < view_top + view_h {
                let vis_top = screen_y.max(view_top);
                let vis_h = (screen_y + rh).min(view_top + view_h) - vis_top;
                self.hits.push(((rx, vis_top, rw - 30.0 * d, vis_h), i, false));
                self.hits.push(((mx - 2.0 * d, vis_top, 26.0 * d, vis_h), i, true));
            }
        }
    }

    fn open_context_menu(&mut self, idx: usize, screen_x: i32, screen_y: i32) {
        let Some(item) = self.items.get(idx) else { return };
        if let Some((mut m, _)) = self.ctx_menu.take() {
            m.destroy();
        }
        let tier = self.popup.panel.tier();
        let Ok(mut m) = Menu::new(&self.comp, self.popup.hwnd, self.dpi, tier) else { return };
        let menu_items = vec![
            MItem::action(1, &format!("{} {}", prefs::tr("Open"), item.name), true),
            MItem::action(2, prefs::tr("Show in Explorer"), true),
            MItem::separator(),
            MItem::action(3, prefs::tr("Quit app"), true),
            MItem::action(4, prefs::tr("Force Quit"), true),
        ];
        if m.show_below(&self.comp, &self.gfx, menu_items, screen_x, screen_y).is_ok() {
            self.ctx_menu = Some((m, idx));
        }
    }
}

unsafe extern "system" fn tp_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_TRAY_ICON => {
            with_tp(|s| {
                if s.drain() {
                    s.render();
                }
            });
            LRESULT(0)
        }
        WM_TRAY_CLOSE => {
            let has_ctx = with_tp(|s| s.ctx_menu.as_ref().is_some_and(|(m, _)| m.is_open())).unwrap_or(false);
            if !has_ctx {
                close();
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) as i16) as f32;
            with_tp(|s| {
                let next = (s.scroll - delta / 120.0 * 36.0 * s.dpi).clamp(0.0, s.max_scroll);
                if (next - s.scroll).abs() > 0.2 {
                    s.scroll = next;
                    s.render();
                }
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            with_tp(|s| {
                if !s.tracking {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut t);
                    s.tracking = true;
                }
                let next = s.hits.iter().find(|(r, _, _)| hit(*r, x, y)).map(|(_, i, _)| *i);
                if next != s.hover {
                    s.hover = next;
                    s.render();
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE_TM => {
            with_tp(|s| {
                s.tracking = false;
                if s.hover.take().is_some() {
                    s.render();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let picked = with_tp(|s| s.hits.iter().find(|(r, _, _)| hit(*r, x, y)).map(|(_, i, more)| (*i, *more, s.items[*i].clone()))).flatten();
            if let Some((idx, more, item)) = picked {
                if more {
                    with_tp(|s| s.open_context_menu(idx, pt.x, pt.y));
                } else {
                    close();
                    tray::activate(&item);
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            with_tp(|s| {
                if let Some((_, idx, _)) = s.hits.iter().find(|(r, _, _)| hit(*r, x, y)).copied() {
                    s.open_context_menu(idx, pt.x, pt.y);
                }
            });
            LRESULT(0)
        }
        MENU_PICK => {
            let cmd = wp.0;
            let target = with_tp(|s| {
                let (_, idx) = s.ctx_menu.take()?;
                s.items.get(idx).cloned()
            })
            .flatten();
            close();
            if let Some(item) = target {
                match cmd {
                    1 => tray::activate(&item),
                    2 => tray::open_folder(&item),
                    3 => tray::quit_app(&item),
                    4 => {
                        let _ = activity::force_quit(item.pid);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        MENU_CLOSE => {
            with_tp(|s| {
                if let Some((mut m, _)) = s.ctx_menu.take() {
                    m.destroy();
                }
            });
            let (rx, ry, rw, rh) = with_tp(|s| s.popup.rect).unwrap_or((0, 0, 0, 0));
            if rw > 0 {
                nacre_platform::input::begin_dismiss((rx, ry, rx + rw, ry + rh), hwnd.0 as isize, WM_TRAY_CLOSE);
            }
            LRESULT(0)
        }
        WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => {
            close();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
