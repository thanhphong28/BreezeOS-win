use crate::dock::menu::{Item as MItem, Menu, MENU_CLOSE, MENU_PICK};
use crate::popup::Popup;
use crate::prefs;
use nacre_core::display::Area;
use nacre_platform::icons::{self, Bitmap, Worker};
use nacre_platform::text::{measure, render, Style};
use nacre_platform::tray::{self, ContextMenuResult, NativeMenuItem, TrayItem};
use nacre_platform::{log, sys};
use nacre_ui::gfx::Gfx;
use nacre_ui::glass::Tier;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use windows::core::w;
use windows::Foundation::TimeSpan;
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionDrawingSurface, CompositionEasingFunction, CompositionObject, CompositionStretch,
    Compositor, ContainerVisual,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{Interface, HSTRING};
use windows_numerics::{Vector2, Vector3};

const WM_TRAY_ICON: u32 = WM_APP + 210;
const WM_TRAY_CLOSE: u32 = WM_APP + 211;
const WM_TRAY_CTX_READY: u32 = WM_APP + 212;
const WM_MOUSELEAVE_TM: u32 = 0x02A3;
const T_DRAIN: usize = 1;

const COLS: usize = 5;
const CELL_DP: f32 = 46.0;
const ICON_DP: f32 = 24.0;
const PAD_DP: f32 = 12.0;
const HEAD_DP: f32 = 30.0;

type Rect = (f32, f32, f32, f32);

enum CtxAction {
    Fallback(TrayItem),
    Native {
        item: TrayItem,
        owner_hwnd: isize,
        entries: Vec<NativeMenuItem>,
        sx: i32,
        sy: i32,
    },
}

struct PendingCtx {
    idx: usize,
    sx: i32,
    sy: i32,
    result: ContextMenuResult,
}

static PENDING_CTX: Mutex<Option<PendingCtx>> = Mutex::new(None);

struct TrayPop {
    popup: Popup,
    comp: Compositor,
    gfx: Gfx,
    dpi: f32,
    size: (f32, f32),
    items: Vec<TrayItem>,
    hits: Vec<(Rect, usize)>,
    hover: Option<usize>,
    tracking: bool,
    worker: Worker,
    requested: HashSet<String>,
    icon_cache: HashMap<String, Option<CompositionDrawingSurface>>,
    text_cache: HashMap<String, (CompositionDrawingSurface, i32, i32)>,
    ctx_menu: Option<(Menu, CtxAction)>,
    capturing_ctx: bool,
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

fn animate_top_down(popup: &Popup, comp: &Compositor, dpi: f32) {
    let go = || -> windows_core::Result<()> {
        let root = popup.root();
        let w = popup.rect.2 as f32;
        root.SetCenterPoint(Vector3 { X: w / 2.0, Y: 0.0, Z: 0.0 })?;
        let ease: CompositionEasingFunction = comp
            .CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.3, Y: 1.0 })?
            .cast()?;
        let dur = TimeSpan { Duration: 190 * 10_000 };

        let op = comp.CreateScalarKeyFrameAnimation()?;
        op.InsertKeyFrame(0.0, 0.0)?;
        op.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease)?;
        op.SetDuration(dur)?;
        root.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Opacity"), &op)?;

        let sc = comp.CreateVector3KeyFrameAnimation()?;
        sc.InsertKeyFrame(0.0, Vector3 { X: 0.96, Y: 0.92, Z: 1.0 })?;
        sc.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 1.0, Y: 1.0, Z: 1.0 }, &ease)?;
        sc.SetDuration(dur)?;
        root.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Scale"), &sc)?;

        let off = comp.CreateVector3KeyFrameAnimation()?;
        off.InsertKeyFrame(0.0, Vector3 { X: 0.0, Y: -10.0 * dpi, Z: 0.0 })?;
        off.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 0.0, Y: 0.0, Z: 0.0 }, &ease)?;
        off.SetDuration(dur)?;
        root.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Offset"), &off)
    };
    let _ = go();
}

pub fn is_open() -> bool {
    TRAY_POP.with(|c| c.borrow().is_some())
}

pub fn close() {
    tray::close_native_overflow();
    if let Ok(mut g) = PENDING_CTX.lock() {
        *g = None;
    }
    if let Some(mut s) = TRAY_POP.with(|c| c.borrow_mut().take()) {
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
    let items = tray::list();
    let rows = if items.is_empty() { 1 } else { items.len().div_ceil(COLS) };
    let cols = if items.is_empty() { 4 } else { COLS.min(items.len().max(3)) };

    let w_f = PAD_DP * 2.0 * dpi + cols as f32 * CELL_DP * dpi;
    let body_h = if items.is_empty() { 44.0 * dpi } else { rows as f32 * CELL_DP * dpi };
    let h_f = (HEAD_DP + PAD_DP) * dpi + body_h + 6.0 * dpi;
    let (ww, wh) = (w_f.round() as i32, h_f.round() as i32);

    let margin = (8.0 * dpi).round() as i32;
    let x = (anchor_cx - ww / 2).clamp(area.x + margin, (area.right() - ww - margin).max(area.x + margin));
    let y = anchor_y + (6.0 * dpi).round() as i32;

    let glass = prefs::glass((ww as f32, wh as f32), 20.0 * dpi, prefs::Role::Themed);
    let Ok(mut popup) = Popup::new_with(comp, w!("BreezeOSTrayMenu"), Some(tp_proc), WINDOW_EX_STYLE(0), glass, true) else {
        return;
    };
    let tier = {
        let c = sys::conditions();
        if !c.transparency || c.battery_saver || c.remote_session { Tier::Solid } else { Tier::Full }
    };
    let _ = popup.panel.set_tier(tier);
    if let Err(e) = popup.set_rect(x, y, ww, wh) {
        log::line("traymenu", &format!("set_rect failed: {e}"));
        unsafe {
            let _ = DestroyWindow(popup.hwnd);
        }
        return;
    }
    let _ = popup.panel.set_radius(20.0 * dpi);

    let Ok(gfx) = Gfx::shared(comp) else {
        unsafe {
            let _ = DestroyWindow(popup.hwnd);
        }
        return;
    };
    let hwnd_raw = popup.hwnd.0 as isize;
    let icon_px = ((ICON_DP * dpi * 1.4).round() as i32).clamp(24, 64);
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
        hits: Vec::new(),
        hover: None,
        tracking: false,
        worker,
        requested: HashSet::new(),
        icon_cache: HashMap::new(),
        text_cache: HashMap::new(),
        ctx_menu: None,
        capturing_ctx: false,
    });
    tp.render();
    let hwnd = tp.popup.hwnd;
    let comp_c = comp.clone();
    TRAY_POP.with(|c| *c.borrow_mut() = Some(tp));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
    TRAY_POP.with(|c| {
        if let Some(s) = c.borrow().as_ref() {
            animate_top_down(&s.popup, &comp_c, dpi);
        }
    });
}

impl TrayPop {
    fn icon_for(&mut self, exe: &str) -> Option<CompositionDrawingSurface> {
        if exe.is_empty() {
            return None;
        }
        if let Some(c) = self.icon_cache.get(exe) {
            return c.clone();
        }
        if icons::is_themed(exe) {
            let px = ((ICON_DP * self.dpi * 1.4).round() as i32).clamp(24, 64);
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
        let plates = prefs::get().dock_plates;
        let p = prefs::get();
        let dark = prefs::icon_dark();
        while let Ok((exe, bmp)) = self.worker.results.try_recv() {
            let sf = bmp.and_then(|mut b| {
                if !icons::is_themed(&exe) {
                    if plates && b.w == b.h {
                        b.bgra = nacre_core::iconplate::plate(&b.bgra, b.w);
                    }
                    b.bgra = nacre_core::iconplate::style_icon_v(&b.bgra, p.icon_style, p.icon_tint, dark);
                }
                self.gfx.surface_from_bgra(b.w, b.h, &b.bgra).ok()
            });
            self.icon_cache.insert(exe, sf);
            any = true;
        }
        any
    }

    fn sprite(&self, parent: &ContainerVisual, s: &CompositionDrawingSurface, x: f32, y: f32, w: f32, h: f32, op: f32) {
        let go = || -> windows_core::Result<()> {
            let b = self.comp.CreateSurfaceBrushWithSurface(s)?;
            b.SetStretch(CompositionStretch::Uniform)?;
            let v = self.comp.CreateSpriteVisual()?;
            v.SetBrush(&b)?;
            v.SetSize(Vector2 { X: w, Y: h })?;
            v.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            v.SetOpacity(op)?;
            parent.Children()?.InsertAtTop(&v)
        };
        let _ = go();
    }

    fn rect(&self, parent: &ContainerVisual, r: Rect, radius: f32, c: Color) {
        let go = || -> windows_core::Result<()> {
            let v = self.comp.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: r.2.max(0.0), Y: r.3.max(0.0) })?;
            v.SetOffset(Vector3 { X: r.0, Y: r.1, Z: 0.0 })?;
            v.SetBrush(&self.comp.CreateColorBrushWithColor(c)?)?;
            if radius > 0.0 {
                let g = self.comp.CreateRoundedRectangleGeometry()?;
                g.SetSize(Vector2 { X: r.2.max(0.0), Y: r.3.max(0.0) })?;
                g.SetCornerRadius(Vector2 { X: radius, Y: radius })?;
                let clip = self.comp.CreateGeometricClip()?;
                clip.SetGeometry(&g)?;
                v.SetClip(&clip)?;
            }
            parent.Children()?.InsertAtTop(&v)
        };
        let _ = go();
    }

    fn text(&mut self, parent: &ContainerVisual, s: &str, x: f32, cy: f32, px: i32, weight: i32, rgb: [u8; 3], op: f32, max_w: f32) -> f32 {
        if s.is_empty() || max_w <= 4.0 {
            return 0.0;
        }
        let key = format!("t|{px}|{weight}|{rgb:?}|{}|{s}", max_w as i32);
        let hit = self.text_cache.get(&key).cloned();
        let (surf, w, h) = match hit {
            Some(v) => v,
            None => {
                let style = Style { px, weight };
                let (tw, th) = measure(s, &style);
                let tw = (tw + 2).min(max_w as i32).max(2);
                let Some(bmp) = render(s, &style, tw, th) else { return 0.0 };
                let Ok(sf) = self.gfx.surface_from_bgra(bmp.w, bmp.h, &recolor(&bmp, rgb)) else { return 0.0 };
                if self.text_cache.len() > 120 {
                    self.text_cache.clear();
                }
                let v = (sf, tw, th);
                self.text_cache.insert(key, v.clone());
                v
            }
        };
        self.sprite(parent, &surf, x, cy - h as f32 / 2.0, w as f32, h as f32, op);
        w as f32
    }

    fn show_glass_menu(&mut self, hwnd: HWND, items: Vec<MItem>, sx: i32, sy: i32, action: CtxAction) {
        if let Some((mut old, _)) = self.ctx_menu.take() {
            old.destroy();
        }
        let tier = {
            let c = sys::conditions();
            if !c.transparency || c.battery_saver || c.remote_session { Tier::Solid } else { Tier::Full }
        };
        if let Ok(mut m) = Menu::new(&self.comp, hwnd, self.dpi, tier) {
            if m.show_card(&self.comp, &self.gfx, items, sx, sy, false).is_ok() {
                self.ctx_menu = Some((m, action));
            } else {
                m.destroy();
            }
        }
    }

    fn render(&mut self) {
        let root = self.popup.content.clone();
        if let Ok(k) = root.Children() {
            let _ = k.RemoveAll();
        }
        self.hits.clear();

        let d = self.dpi;
        let (w, _h) = self.size;
        let l = prefs::look(prefs::Role::Themed);
        let fg = l.fg;

        let title = self
            .hover
            .and_then(|i| self.items.get(i))
            .map(|it| it.name.clone())
            .unwrap_or_else(|| prefs::tr("Background apps").to_string());
        let hcy = (PAD_DP + HEAD_DP * 0.42) * d;
        self.text(&root, &title, PAD_DP * d, hcy, (12.0 * d).round() as i32, 600, fg, 0.92, w - 50.0 * d);

        let cnt = format!("{}", self.items.len());
        let cpx = (11.0 * d).round() as i32;
        let cw = measure(&cnt, &Style { px: cpx, weight: 600 }).0 as f32 + 12.0 * d;
        let cr: Rect = (w - PAD_DP * d - cw, hcy - 9.0 * d, cw, 18.0 * d);
        self.rect(&root, cr, 9.0 * d, Color { A: 26, R: fg[0], G: fg[1], B: fg[2] });
        let tw = measure(&cnt, &Style { px: cpx, weight: 600 }).0 as f32;
        self.text(&root, &cnt, cr.0 + (cr.2 - tw) / 2.0, hcy, cpx, 600, fg, 0.72, cw);

        let top_y = (PAD_DP + HEAD_DP) * d;
        self.rect(&root, (PAD_DP * d, top_y - 4.0 * d, w - PAD_DP * 2.0 * d, 1.0), 0.0, Color { A: 24, R: fg[0], G: fg[1], B: fg[2] });

        if self.items.is_empty() {
            self.text(
                &root,
                prefs::tr("No background apps"),
                PAD_DP * d,
                top_y + 18.0 * d,
                (12.0 * d).round() as i32,
                400,
                fg,
                0.62,
                w - PAD_DP * 2.0 * d,
            );
            return;
        }

        let cell = CELL_DP * d;
        let ic = ICON_DP * d;
        let mono_px = (12.0 * d).round() as i32;
        for i in 0..self.items.len() {
            let col = i % COLS;
            let row = i / COLS;
            let r: Rect = (PAD_DP * d + col as f32 * cell, top_y + row as f32 * cell, cell, cell);
            if self.hover == Some(i) {
                self.rect(&root, (r.0 + 2.0 * d, r.1 + 2.0 * d, r.2 - 4.0 * d, r.3 - 4.0 * d), 12.0 * d, Color { A: 36, R: fg[0], G: fg[1], B: fg[2] });
            }
            let exe = self.items[i].exe.clone();
            let ix = r.0 + (cell - ic) / 2.0;
            let iy = r.1 + (cell - ic) / 2.0;
            if let Some(sf) = self.icon_for(&exe) {
                self.sprite(&root, &sf, ix, iy, ic, ic, 1.0);
            } else {
                self.rect(&root, (ix, iy, ic, ic), 7.0 * d, Color { A: 34, R: fg[0], G: fg[1], B: fg[2] });
                let ch = self.items[i]
                    .name
                    .chars()
                    .find(|c| c.is_alphanumeric())
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_else(|| "•".to_string());
                let mw = measure(&ch, &Style { px: mono_px, weight: 600 }).0 as f32;
                self.text(&root, &ch, ix + (ic - mw) / 2.0, iy + ic / 2.0, mono_px, 600, fg, 0.85, ic);
            }
            self.hits.push((r, i));
        }
    }
}

fn fallback_menu_items(item: &TrayItem) -> Vec<MItem> {
    let mut items = vec![MItem::action(1, prefs::tr("Open app"), true)];
    if !item.exe.is_empty() {
        items.push(MItem::action(2, prefs::tr("Open file location"), true));
    }
    if item.pid != 0 {
        items.push(MItem::separator());
        items.push(MItem::action(3, prefs::tr("Quit app"), true));
    }
    items
}

unsafe extern "system" fn tp_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY_ICON => {
            SetTimer(Some(hwnd), T_DRAIN, 16, None);
            LRESULT(0)
        }
        WM_TIMER if wp.0 == T_DRAIN => {
            let _ = KillTimer(Some(hwnd), T_DRAIN);
            with_tp(|s| {
                if s.drain() {
                    s.render();
                }
            });
            LRESULT(0)
        }
        WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => {
            close();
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
                    if TrackMouseEvent(&mut t).is_ok() {
                        s.tracking = true;
                    }
                }
                let h = s.hits.iter().rfind(|(r, _)| hit(*r, x, y)).map(|(_, i)| *i);
                if h != s.hover {
                    s.hover = h;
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
            let picked = with_tp(|s| {
                s.hits
                    .iter()
                    .rfind(|(r, _)| hit(*r, x, y))
                    .and_then(|(_, i)| s.items.get(*i).cloned())
            })
            .flatten();
            if let Some(item) = picked {
                close();
                tray::activate(&item);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            let job = with_tp(|s| {
                if s.capturing_ctx {
                    return None;
                }
                let (_, idx) = s.hits.iter().rfind(|(r, _)| hit(*r, x, y)).copied()?;
                let item = s.items.get(idx)?.clone();
                if let Some((mut old, _)) = s.ctx_menu.take() {
                    old.destroy();
                }
                let (sx, sy) = (s.popup.rect.0 + x.round() as i32, s.popup.rect.1 + y.round() as i32);
                s.capturing_ctx = true;
                let dark = prefs::look(prefs::Role::Themed).dark;
                Some((idx, item, sx, sy, dark))
            })
            .flatten();

            if let Some((idx, item, sx, sy, dark)) = job {
                let hwnd_raw = hwnd.0 as isize;
                std::thread::spawn(move || {
                    let result = tray::capture_context_menu(&item, sx, sy, dark);
                    if let Ok(mut g) = PENDING_CTX.lock() {
                        *g = Some(PendingCtx { idx, sx, sy, result });
                    }
                    let _ = PostMessageW(Some(HWND(hwnd_raw as *mut _)), WM_TRAY_CTX_READY, WPARAM(0), LPARAM(0));
                });
            }
            LRESULT(0)
        }
        m if m == WM_TRAY_CTX_READY => {
            let pending = PENDING_CTX.lock().ok().and_then(|mut g| g.take());
            let mut should_close = false;
            if let Some(p) = pending {
                with_tp(|s| {
                    s.capturing_ctx = false;
                    let Some(item) = s.items.get(p.idx).cloned() else {
                        return;
                    };
                    match p.result {
                        ContextMenuResult::Captured { items, owner_hwnd } => {
                            let menu_items: Vec<MItem> = items
                                .iter()
                                .enumerate()
                                .map(|(i, it)| {
                                    if it.separator {
                                        MItem::separator()
                                    } else {
                                        let lbl = if it.checked {
                                            format!("✓  {}", it.label)
                                        } else {
                                            it.label.clone()
                                        };
                                        let mut mi = MItem::action(100 + i, &lbl, it.enabled);
                                        if !it.accel.is_empty() {
                                            mi = mi.with_accel(&it.accel);
                                        }
                                        mi
                                    }
                                })
                                .collect();
                            let _ = SetForegroundWindow(hwnd);
                            s.show_glass_menu(
                                hwnd,
                                menu_items,
                                p.sx,
                                p.sy,
                                CtxAction::Native {
                                    item,
                                    owner_hwnd,
                                    entries: items,
                                    sx: p.sx,
                                    sy: p.sy,
                                },
                            );
                        }
                        ContextMenuResult::NativeShown => {
                            // App's own styled menu is already open at cursor; close TrayPop cleanly
                            should_close = true;
                        }
                        ContextMenuResult::Fallback => {
                            let _ = SetForegroundWindow(hwnd);
                            let menu_items = fallback_menu_items(&item);
                            s.show_glass_menu(hwnd, menu_items, p.sx, p.sy, CtxAction::Fallback(item));
                        }
                    }
                });
            }
            if should_close {
                close();
            }
            LRESULT(0)
        }
        m if m == MENU_PICK => {
            enum RunAct {
                Open(TrayItem),
                Folder(TrayItem),
                Quit(TrayItem),
                Native {
                    item: TrayItem,
                    owner_hwnd: isize,
                    pos: u32,
                    cmd_id: u32,
                    sx: i32,
                    sy: i32,
                },
            }
            let act = with_tp(|s| {
                let (mut m, action) = s.ctx_menu.take()?;
                m.destroy();
                match action {
                    CtxAction::Fallback(item) => match wp.0 {
                        1 => Some(RunAct::Open(item)),
                        2 => Some(RunAct::Folder(item)),
                        3 => Some(RunAct::Quit(item)),
                        _ => None,
                    },
                    CtxAction::Native { item, owner_hwnd, entries, sx, sy } => {
                        let i = wp.0.checked_sub(100)?;
                        let entry = entries.get(i)?;
                        Some(RunAct::Native {
                            item,
                            owner_hwnd,
                            pos: entry.pos,
                            cmd_id: entry.id,
                            sx,
                            sy,
                        })
                    }
                }
            })
            .flatten();

            match act {
                Some(RunAct::Open(it)) => {
                    close();
                    tray::activate(&it);
                }
                Some(RunAct::Folder(it)) => {
                    close();
                    tray::open_folder(&it);
                }
                Some(RunAct::Quit(it)) => {
                    close();
                    tray::quit_app(&it);
                }
                Some(RunAct::Native { item, owner_hwnd, pos, cmd_id, sx, sy }) => {
                    close();
                    tray::invoke_context_item(&item, owner_hwnd, pos, cmd_id, sx, sy);
                }
                None => {}
            }
            LRESULT(0)
        }
        m if m == MENU_CLOSE => {
            with_tp(|s| {
                if let Some((mut m, _)) = s.ctx_menu.take() {
                    m.destroy();
                }
            });
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wp.0 & 0xFFFF) == 0 {
                let keep = with_tp(|s| s.ctx_menu.is_some() || s.capturing_ctx).unwrap_or(false);
                if !keep {
                    let _ = PostMessageW(Some(hwnd), WM_TRAY_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        m if m == WM_TRAY_CLOSE => {
            close();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
