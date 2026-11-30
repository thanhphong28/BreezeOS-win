use crate::popup::Popup;
use crate::{paths, prefs};
use nacre_core::display::Area;
use nacre_core::launchpad::{compute_grid, filter_apps, order_all_apps, page_count, page_slice, GridMetrics};
use nacre_core::spotlight::Mode;
use nacre_core::symbols::{self, Sym};
use nacre_platform::apps::{self, App};
use nacre_platform::icons::{self, Bitmap, Worker};
use nacre_platform::text::{measure, render, render_face, Style, ICON_FACE};
use nacre_platform::{launch, log, sys};
use nacre_ui::gfx::Gfx;
use nacre_ui::glass::{GlassParams, Tier};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Instant;
use windows::core::w;
use windows::Foundation::TimeSpan;
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionDrawingSurface, CompositionEasingFunction, CompositionObject, CompositionStretch, Compositor,
    ContainerVisual,
};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE,
    VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{Interface, HSTRING};
use windows_numerics::{Vector2, Vector3};

const WM_APPS: u32 = WM_APP + 195;
const WM_ICON_READY: u32 = WM_APP + 196;
const WM_CLOSE_LP: u32 = WM_APP + 197;
const WM_MOUSELEAVE_LP: u32 = 0x02A3;
const WM_MOUSEHWHEEL_MSG: u32 = 0x020E;
const T_FINISH: usize = 1;
const T_DRAIN_ICONS: usize = 2;

static LP_CTL: AtomicIsize = AtomicIsize::new(0);
static FS_OPEN: AtomicBool = AtomicBool::new(false);

type Rect = (f32, f32, f32, f32);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    SearchBox,
    ClearQuery,
    SettingsBtn,
    Cell(usize),
    Dot(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PageAnim {
    None,
    Open,
    Slide(i8),
}

struct Ctl {
    hwnd: HWND,
    comp: Compositor,
}

struct FullApps {
    popup: Popup,
    comp: Compositor,
    gfx: Gfx,
    stage: ContainerVisual,
    area: Area,
    dpi: f32,
    size: (f32, f32),
    metrics: GridMetrics,
    icon_px: i32,
    apps: Vec<App>,
    app_pairs: Vec<(String, String)>,
    ordered: Vec<usize>,
    filtered: Vec<usize>,
    page: usize,
    sel: usize,
    query: String,
    hover: Option<Hit>,
    tracking: bool,
    last_swipe: Instant,
    hits: Vec<(Rect, Hit)>,
    worker: Worker,
    requested: HashSet<String>,
    icon_cache: HashMap<String, Option<CompositionDrawingSurface>>,
    text_cache: HashMap<String, (CompositionDrawingSurface, i32, i32)>,
}

thread_local! {
    static CTL: RefCell<Option<Ctl>> = const { RefCell::new(None) };
    static LP: RefCell<Option<Box<FullApps>>> = const { RefCell::new(None) };
    static CLOSING: RefCell<Option<Box<FullApps>>> = const { RefCell::new(None) };
}

fn with_lp<R>(f: impl FnOnce(&mut FullApps) -> R) -> Option<R> {
    LP.with(|c| c.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(|s| f(s))))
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

fn load_pin_paths() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(txt) = std::fs::read_to_string(paths::config_dir().join("pins.txt")) {
        for line in txt.lines() {
            let p = line.split('\t').next().unwrap_or("").trim();
            if !p.is_empty() {
                out.push(p.to_string());
            }
        }
    }
    out
}

fn apps_ms(base: u32) -> u32 {
    let sp = prefs::get().apps_speed.clamp(50, 150) as u64;
    (base as u64 * 100 / sp).clamp(60, 900) as u32
}

pub fn init(comp: &Compositor) -> windows_core::Result<()> {
    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("BreezeOSAppsCtl");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ctl_proc), hInstance: hi, lpszClassName: class, ..Default::default() });
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("breezeos-apps-ctl"), WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hi), None)?;
        let h = hwnd.0 as isize;
        LP_CTL.store(h, Ordering::Relaxed);
        CTL.with(|c| *c.borrow_mut() = Some(Ctl { hwnd, comp: comp.clone() }));
        prefs::listen(hwnd);
    }
    Ok(())
}

pub fn shutdown() {
    close_now();
}

pub fn is_fullscreen_open_on(area: Area) -> bool {
    LP.with(|c| c.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.area == area)).unwrap_or(false))
}

pub fn is_open_on(area: Area) -> bool {
    if prefs::get().apps_fullscreen {
        is_fullscreen_open_on(area)
    } else {
        false
    }
}

pub fn toggle() {
    let mon = nacre_platform::monitors::under_cursor();
    toggle_on(mon.area);
}

pub fn toggle_on(area: Area) {
    crate::startmenu::close();
    if !prefs::get().apps_fullscreen {
        close_now();
        crate::spotlight::toggle_mode(Mode::Apps);
        return;
    }
    crate::spotlight::close();
    let cur = LP.with(|c| c.borrow().as_ref().map(|s| s.area));
    match cur {
        Some(a) if a == area => {
            close();
            return;
        }
        Some(_) => close_now(),
        None => {}
    }
    open_fullscreen(area);
}

fn open_fullscreen(area: Area) {
    let comp = CTL.with(|c| c.borrow().as_ref().map(|c| c.comp.clone()));
    let Some(comp) = comp else { return };
    match create(&comp, area) {
        Ok(mut w) => {
            w.rebuild();
            w.render_with(PageAnim::Open);
            let hwnd = w.popup.hwnd;
            let root = w.popup.root().clone();
            let stage = w.stage.clone();
            let (pw, ph) = w.size;
            FS_OPEN.store(true, Ordering::Relaxed);
            LP.with(|c| *c.borrow_mut() = Some(w));
            crate::dock::recheck_visibility();
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(Some(hwnd));
            }
            crate::topmost::request_raise();
            animate_open(&comp, &root, &stage, pw, ph);
            let h = LP_CTL.load(Ordering::Relaxed);
            if h != 0 {
                apps::refresh(move || unsafe {
                    let _ = PostMessageW(Some(HWND(h as *mut _)), WM_APPS, WPARAM(0), LPARAM(0));
                });
            }
        }
        Err(e) => log::line("apps", &format!("gagal buka layar penuh: {e}")),
    }
}

fn animate_open(comp: &Compositor, root: &ContainerVisual, stage: &ContainerVisual, w: f32, h: f32) {
    if prefs::get().reduce_motion || !prefs::get().anim {
        let _ = root.SetOpacity(1.0);
        let _ = stage.SetOpacity(1.0);
        let _ = stage.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
        return;
    }
    let fade_ms = apps_ms(240);
    let zoom_ms = apps_ms(390);
    let go = || -> windows_core::Result<()> {
        stage.SetCenterPoint(Vector3 { X: w / 2.0, Y: h / 2.0, Z: 0.0 })?;
        let spring_out: CompositionEasingFunction =
            comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.30, Y: 1.0 })?.cast()?;
        let soft_settle: CompositionEasingFunction =
            comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.25, Y: 0.1 }, Vector2 { X: 0.25, Y: 1.0 })?.cast()?;

        let bg_o = comp.CreateScalarKeyFrameAnimation()?;
        bg_o.InsertKeyFrame(0.0, 0.0)?;
        bg_o.InsertKeyFrameWithEasingFunction(1.0, 1.0, &spring_out)?;
        bg_o.SetDuration(TimeSpan { Duration: fade_ms as i64 * 10_000 })?;
        root.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Opacity"), &bg_o)?;

        let st_o = comp.CreateScalarKeyFrameAnimation()?;
        st_o.InsertKeyFrame(0.0, 0.0)?;
        st_o.InsertKeyFrameWithEasingFunction(1.0, 1.0, &spring_out)?;
        st_o.SetDuration(TimeSpan { Duration: fade_ms as i64 * 10_000 })?;
        stage.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Opacity"), &st_o)?;

        let s = comp.CreateVector3KeyFrameAnimation()?;
        s.InsertKeyFrame(0.0, Vector3 { X: 1.11, Y: 1.11, Z: 1.0 })?;
        s.InsertKeyFrameWithEasingFunction(0.70, Vector3 { X: 0.994, Y: 0.994, Z: 1.0 }, &spring_out)?;
        s.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 1.0, Y: 1.0, Z: 1.0 }, &soft_settle)?;
        s.SetDuration(TimeSpan { Duration: zoom_ms as i64 * 10_000 })?;
        stage.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Scale"), &s)
    };
    let _ = go();
    let _ = root.SetOpacity(1.0);
    let _ = stage.SetOpacity(1.0);
}

pub fn close() {
    let s = LP.with(|c| c.borrow_mut().take());
    FS_OPEN.store(false, Ordering::Relaxed);
    if let Some(s) = s {
        crate::dock::recheck_visibility();
        finish_closing();
        if prefs::get().reduce_motion || !prefs::get().anim {
            let h = s.popup.hwnd;
            drop(s);
            unsafe {
                let _ = DestroyWindow(h);
            }
            sys::trim_later(3500);
            return;
        }
        let close_ms = apps_ms(220);
        let root = s.popup.root().clone();
        let stage = s.stage.clone();
        let (w, h) = s.size;
        let _ = stage.SetCenterPoint(Vector3 { X: w / 2.0, Y: h / 2.0, Z: 0.0 });
        let _ = crate::motion::vec3(
            &s.comp,
            &stage,
            "Scale",
            Vector3 { X: 1.0, Y: 1.0, Z: 1.0 },
            Vector3 { X: 1.09, Y: 1.09, Z: 1.0 },
            close_ms,
        );
        let _ = crate::motion::scalar(&s.comp, &stage, "Opacity", 1.0, 0.0, (close_ms * 85 / 100).max(60));
        let _ = crate::motion::scalar(&s.comp, &root, "Opacity", 1.0, 0.0, close_ms);
        let _ = root.SetOpacity(0.0);
        CLOSING.with(|c| *c.borrow_mut() = Some(s));
        let ctl = CTL.with(|c| c.borrow().as_ref().map(|c| c.hwnd));
        if let Some(ch) = ctl {
            unsafe {
                SetTimer(Some(ch), T_FINISH, close_ms + 25, None);
            }
        }
    }
}

fn close_now() {
    FS_OPEN.store(false, Ordering::Relaxed);
    if let Some(s) = LP.with(|c| c.borrow_mut().take()) {
        crate::dock::recheck_visibility();
        let h = s.popup.hwnd;
        drop(s);
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
    finish_closing();
}

fn finish_closing() {
    if let Some(s) = CLOSING.with(|c| c.borrow_mut().take()) {
        let h = s.popup.hwnd;
        drop(s);
        unsafe {
            let _ = DestroyWindow(h);
        }
        sys::trim_later(3500);
    }
}

fn create(comp: &Compositor, area: Area) -> windows_core::Result<Box<FullApps>> {
    let mon = nacre_platform::monitors::list()
        .into_iter()
        .find(|m| m.area == area)
        .unwrap_or_else(nacre_platform::monitors::under_cursor);
    let dpi = mon.scale() * prefs::ui_scale();
    let s = prefs::get();
    let (ww, wh) = (mon.area.w, mon.area.h);

    let dim_a = (s.apps_dim.clamp(15, 85) as u32 * 255 / 100) as u8;
    let mut look = prefs::look(prefs::Role::Dark);
    look.blur_sigma = look.blur_sigma.max(30.0);
    look.tint = [dim_a, 10, 14, 24];
    let base = GlassParams::dark((ww as f32, wh as f32), 0.0);
    let mut popup = Popup::new_with(comp, w!("BreezeOSApps"), Some(lp_proc), WINDOW_EX_STYLE(0), prefs::apply(base, &look), true)?;
    let tier = {
        let c = sys::conditions();
        if !c.transparency || c.battery_saver || c.remote_session { Tier::Solid } else { Tier::Full }
    };
    let _ = popup.panel.set_tier(tier);
    popup.set_rect(mon.area.x, mon.area.y, ww, wh)?;
    popup.panel.set_radius(0.0)?;

    let stage = comp.CreateContainerVisual()?;
    stage.SetSize(Vector2 { X: ww as f32, Y: wh as f32 })?;
    popup.content.Children()?.InsertAtTop(&stage)?;

    let dock_top_local = if s.dock_enabled {
        crate::dock::card_rect_on(mon.area)
            .map(|r| (r.1 - mon.area.y) as f32)
            .unwrap_or_else(|| wh as f32 - (s.dock_margin as f32 + s.dock_size as f32 + 30.0) * dpi)
    } else {
        wh as f32 - 20.0 * dpi
    };
    let metrics = compute_grid(ww as f32, wh as f32, dpi, s.apps_icon_size, dock_top_local);
    let icon_px = ((s.apps_icon_size.clamp(52, 92) as f32 * dpi * 1.5).round() as i32).clamp(64, 192);

    let ctl_h = LP_CTL.load(Ordering::Relaxed);
    let worker = icons::spawn_worker(icon_px, move || {
        if ctl_h != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(ctl_h as *mut _)), WM_ICON_READY, WPARAM(0), LPARAM(0));
            }
        }
    });

    let gfx = Gfx::shared(comp)?;
    let apps = apps::snapshot();
    let app_pairs: Vec<(String, String)> = apps.iter().map(|a| (a.name.clone(), a.path.clone())).collect();
    let pins = load_pin_paths();
    let ordered = order_all_apps(&app_pairs, &pins);

    Ok(Box::new(FullApps {
        popup,
        comp: comp.clone(),
        gfx,
        stage,
        area: mon.area,
        dpi,
        size: (ww as f32, wh as f32),
        metrics,
        icon_px,
        apps,
        app_pairs,
        ordered,
        filtered: Vec::new(),
        page: 0,
        sel: 0,
        query: String::new(),
        hover: None,
        tracking: false,
        last_swipe: Instant::now(),
        hits: Vec::new(),
        worker,
        requested: HashSet::new(),
        icon_cache: HashMap::new(),
        text_cache: HashMap::new(),
    }))
}

impl FullApps {
    fn rebuild(&mut self) {
        self.filtered = filter_apps(&self.query, &self.app_pairs, &self.ordered);
        let pages = page_count(self.filtered.len(), self.metrics.per_page);
        if self.page >= pages {
            self.page = pages.saturating_sub(1);
        }
        if self.sel >= self.filtered.len() {
            self.sel = 0;
        }
    }

    fn drain_worker(&mut self) -> bool {
        let mut any = false;
        let plates = prefs::get().dock_plates;
        let p = prefs::get();
        let dark = prefs::icon_dark();
        while let Ok((path, bmp)) = self.worker.results.try_recv() {
            let surf = bmp.and_then(|mut b| {
                if !icons::is_themed(&path) {
                    if plates && b.w == b.h {
                        b.bgra = nacre_core::iconplate::plate(&b.bgra, b.w);
                    }
                    b.bgra = nacre_core::iconplate::style_icon_v(&b.bgra, p.icon_style, p.icon_tint, dark);
                }
                self.gfx.surface_from_bgra(b.w, b.h, &b.bgra).ok()
            });
            if self.icon_cache.len() >= 96 {
                self.icon_cache.clear();
                self.requested.clear();
            }
            self.icon_cache.insert(path, surf);
            any = true;
        }
        any
    }

    fn icon_for(&mut self, path: &str) -> Option<CompositionDrawingSurface> {
        if let Some(cached) = self.icon_cache.get(path) {
            return cached.clone();
        }
        if icons::is_themed(path) {
            let surf = icons::load(path, self.icon_px).and_then(|b| self.gfx.surface_from_bgra(b.w, b.h, &b.bgra).ok());
            self.icon_cache.insert(path.to_string(), surf.clone());
            return surf;
        }
        if self.requested.insert(path.to_string()) {
            let _ = self.worker.requests.send(path.to_string());
        }
        None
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
                if self.text_cache.len() > 180 {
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

    fn text_center_shadow(&mut self, parent: &ContainerVisual, s: &str, cx: f32, cy: f32, px: i32, weight: i32, op: f32, max_w: f32) {
        let style = Style { px, weight };
        let tw = (measure(s, &style).0 as f32 + 2.0).min(max_w);
        let x = (cx - tw / 2.0).round();
        self.text(parent, s, x, cy + 1.0 * self.dpi, px, weight, [0, 0, 0], op * 0.62, max_w);
        self.text(parent, s, x, cy, px, weight, [250, 252, 255], op, max_w);
    }

    fn sym(&mut self, parent: &ContainerVisual, s: Sym, cx: f32, cy: f32, size: f32, rgb: [u8; 3], op: f32) {
        let n = size.round().max(8.0) as u32;
        let key = format!("sym|{s:?}|{n}|{rgb:?}");
        let hit = self.text_cache.get(&key).cloned();
        let (surf, w, h) = match hit {
            Some(v) => v,
            None => {
                let data = symbols::render(s, n, rgb);
                let Some((cd, cw, ch)) = symbols::crop_ink(&data, n, n) else { return };
                let Ok(sf) = self.gfx.surface_from_bgra(cw, ch, &cd) else { return };
                let v = (sf, cw as i32, ch as i32);
                self.text_cache.insert(key, v.clone());
                v
            }
        };
        self.sprite(parent, &surf, cx - w as f32 / 2.0, cy - h as f32 / 2.0, w as f32, h as f32, op);
    }

    fn glyph(&mut self, parent: &ContainerVisual, g: &str, cx: f32, cy: f32, size: f32, rgb: [u8; 3], op: f32) {
        let px = size.round() as i32;
        let b = (size * 1.6).round() as i32;
        let key = format!("g|{px}|{rgb:?}|{g}");
        let hit = self.text_cache.get(&key).cloned();
        let (surf, w, h) = match hit {
            Some(v) => v,
            None => {
                let Some(bmp) = render_face(g, &Style { px, weight: 400 }, ICON_FACE, b, b) else { return };
                let Some((cd, cw, ch)) = symbols::crop_ink(&recolor(&bmp, rgb), bmp.w, bmp.h) else { return };
                let Ok(sf) = self.gfx.surface_from_bgra(cw, ch, &cd) else { return };
                let v = (sf, cw as i32, ch as i32);
                self.text_cache.insert(key, v.clone());
                v
            }
        };
        self.sprite(parent, &surf, cx - w as f32 / 2.0, cy - h as f32 / 2.0, w as f32, h as f32, op);
    }

    fn render(&mut self) {
        self.render_with(PageAnim::None);
    }

    fn render_with(&mut self, anim: PageAnim) {
        if let Ok(k) = self.stage.Children() {
            let _ = k.RemoveAll();
        }
        self.hits.clear();

        let d = self.dpi;
        let (w, h) = self.size;
        let m = self.metrics;
        let stage = self.stage.clone();
        let acc = prefs::accent_c(255);
        let fg: [u8; 3] = [248, 250, 255];

        // 1. Floating Top Liquid Glass Search Pill (exact macOS Launchpad aesthetic)
        let typing = !self.query.is_empty();
        let pill_w = (if typing { 344.0 } else { 294.0 } * d).min(w - 48.0 * d);
        let pill_r = m.search_h / 2.0;
        let sr: Rect = ((w - pill_w) / 2.0, m.search_y, pill_w, m.search_h);

        let rim = if typing { prefs::accent_c(170) } else { Color { A: 72, R: 255, G: 255, B: 255 } };
        self.rect(&stage, sr, pill_r, rim);
        self.rect(
            &stage,
            (sr.0 + 1.0 * d, sr.1 + 1.0 * d, sr.2 - 2.0 * d, sr.3 - 2.0 * d),
            pill_r - 1.0 * d,
            Color { A: 54, R: 22, G: 26, B: 38 },
        );
        self.hits.push((sr, Hit::SearchBox));

        let scy = sr.1 + sr.3 / 2.0;
        let spx = (13.6 * d).round() as i32;
        if !typing {
            let label = prefs::tr("Cari Aplikasi");
            let lw = (measure(label, &Style { px: spx, weight: 400 }).0 as f32 + 2.0).min(pill_w - 86.0 * d);
            let group_w = 18.0 * d + lw;
            let gx = sr.0 + (sr.2 - 28.0 * d - group_w) / 2.0;
            self.sym(&stage, Sym::Search, gx + 7.0 * d, scy, 14.5 * d, fg, 0.78);
            self.text(&stage, label, gx + 20.0 * d, scy, spx, 400, fg, 0.78, lw + 4.0);

            // Right circular (···) button inside search pill matching Image 1
            let mr: Rect = (sr.0 + sr.2 - 30.0 * d, scy - 11.5 * d, 23.0 * d, 23.0 * d);
            let mhov = self.hover == Some(Hit::SettingsBtn);
            self.rect(&stage, mr, 11.5 * d, Color { A: if mhov { 64 } else { 32 }, R: 255, G: 255, B: 255 });
            self.glyph(&stage, "\u{E712}", mr.0 + 11.5 * d, scy, 11.0 * d, fg, 0.88);
            self.hits.push((mr, Hit::SettingsBtn));
        } else {
            self.sym(&stage, Sym::Search, sr.0 + 20.0 * d, scy, 14.5 * d, [acc.R, acc.G, acc.B], 1.0);
            let q = self.query.clone();
            let qw = self.text(&stage, &q, sr.0 + 36.0 * d, scy, spx, 500, fg, 1.0, sr.2 - 76.0 * d);
            self.rect(&stage, (sr.0 + 36.0 * d + qw + 2.0 * d, scy - 8.0 * d, (2.0 * d).max(1.5), 16.0 * d), 1.0 * d, acc);

            let cr: Rect = (sr.0 + sr.2 - 30.0 * d, scy - 11.5 * d, 23.0 * d, 23.0 * d);
            let chov = self.hover == Some(Hit::ClearQuery);
            self.rect(&stage, cr, 11.5 * d, Color { A: if chov { 64 } else { 34 }, R: 255, G: 255, B: 255 });
            self.glyph(&stage, "\u{E711}", cr.0 + 11.5 * d, scy, 10.0 * d, fg, 0.9);
            self.hits.push((cr, Hit::ClearQuery));
        }

        // 2. Fullscreen Paginated App Grid
        let Ok(page_vis) = self.comp.CreateContainerVisual() else { return };
        let _ = page_vis.SetSize(Vector2 { X: w, Y: h });
        let _ = stage.Children().and_then(|k| k.InsertAtTop(&page_vis));
        if let PageAnim::Slide(dir) = anim {
            self.animate_page_slide(&page_vis, dir);
        }

        if self.filtered.is_empty() {
            let cy = m.grid_top + m.grid_h * 0.44;
            self.sym(&page_vis, Sym::Search, w / 2.0, cy - 16.0 * d, 32.0 * d, fg, 0.36);
            self.text_center_shadow(&page_vis, prefs::tr("Tidak ada hasil cocok"), w / 2.0, cy + 20.0 * d, (15.0 * d).round() as i32, 500, 0.72, w * 0.6);
        } else {
            let ic_dp = prefs::get().apps_icon_size.clamp(52, 92) as f32 * d;
            let range = page_slice(self.filtered.len(), self.page, m.per_page);
            let slice: Vec<(usize, usize)> = range.clone().map(|idx| (idx, self.filtered[idx])).collect();

            for (local_i, (global_i, app_i)) in slice.into_iter().enumerate() {
                let (col, row) = (local_i % m.cols, local_i / m.cols);
                let cx = m.pad_x + col as f32 * m.cell_w;
                let cy = m.grid_top + row as f32 * m.cell_h;
                let tile_w = (ic_dp + 44.0 * d).min(m.cell_w - 8.0 * d);
                let tile_h = (ic_dp + 42.0 * d).min(m.cell_h - 4.0 * d);
                let tr: Rect = (cx + (m.cell_w - tile_w) / 2.0, cy + (m.cell_h - tile_h) / 2.0, tile_w, tile_h);

                let hovered = self.hover == Some(Hit::Cell(global_i));
                let selected = typing && global_i == self.sel;

                let cell_parent = if hovered {
                    if let Ok(hv) = self.comp.CreateContainerVisual() {
                        let _ = hv.SetCenterPoint(Vector3 { X: tr.0 + tr.2 / 2.0, Y: tr.1 + tr.3 / 2.0, Z: 0.0 });
                        let _ = hv.SetScale(Vector3 { X: 1.055, Y: 1.055, Z: 1.0 });
                        let _ = page_vis.Children().and_then(|k| k.InsertAtTop(&hv));
                        hv
                    } else {
                        page_vis.clone()
                    }
                } else {
                    page_vis.clone()
                };

                if selected {
                    self.rect(&cell_parent, tr, 20.0 * d, prefs::accent_c(58));
                } else if hovered {
                    self.rect(&cell_parent, tr, 20.0 * d, Color { A: 26, R: 255, G: 255, B: 255 });
                }

                let ix = cx + (m.cell_w - ic_dp) / 2.0;
                let iy = tr.1 + 8.0 * d;
                let path = self.apps[app_i].path.clone();
                let name = self.apps[app_i].name.clone();
                match self.icon_for(&path) {
                    Some(surf) => self.sprite(&cell_parent, &surf, ix, iy, ic_dp, ic_dp, 1.0),
                    None => {
                        self.rect(&cell_parent, (ix, iy, ic_dp, ic_dp), ic_dp * 0.225, Color { A: 36, R: 255, G: 255, B: 255 });
                        let ch = name.chars().next().unwrap_or('•').to_uppercase().to_string();
                        self.text_center_shadow(&cell_parent, &ch, ix + ic_dp / 2.0, iy + ic_dp / 2.0, (ic_dp * 0.36).round() as i32, 600, 0.65, ic_dp);
                    }
                }

                self.text_center_shadow(
                    &cell_parent,
                    &name,
                    cx + m.cell_w / 2.0,
                    iy + ic_dp + 16.0 * d,
                    (12.6 * d).round() as i32,
                    500,
                    0.96,
                    m.cell_w - 14.0 * d,
                );
                self.hits.push((tr, Hit::Cell(global_i)));
            }
        }

        // 3. Pagination Dots right above Breeze Bar
        let pages = page_count(self.filtered.len(), m.per_page);
        if pages > 1 {
            let step = 16.0 * d;
            let total_w = (pages - 1) as f32 * step;
            let x0 = w / 2.0 - total_w / 2.0;
            for p in 0..pages {
                let active = p == self.page;
                let hov = self.hover == Some(Hit::Dot(p));
                let sz = if active { 7.5 * d } else if hov { 7.0 * d } else { 6.0 * d };
                let dx = x0 + p as f32 * step;
                let a = if active { 242 } else if hov { 165 } else { 92 };
                self.rect(&stage, (dx - sz / 2.0, m.dots_cy - sz / 2.0, sz, sz), sz / 2.0, Color { A: a, R: 255, G: 255, B: 255 });
                self.hits.push(((dx - step / 2.0, m.dots_cy - 12.0 * d, step, 24.0 * d), Hit::Dot(p)));
            }
        }
    }

    fn animate_page_slide(&self, vis: &ContainerVisual, dir: i8) {
        if prefs::get().reduce_motion || !prefs::get().anim || dir == 0 {
            return;
        }
        let dur_ms = apps_ms(265);
        let dx = dir as f32 * 92.0 * self.dpi;
        let go = || -> windows_core::Result<()> {
            let ease: CompositionEasingFunction =
                self.comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.30, Y: 1.0 })?.cast()?;
            let dur = TimeSpan { Duration: dur_ms as i64 * 10_000 };
            let obj = vis.cast::<CompositionObject>()?;

            let off = self.comp.CreateVector3KeyFrameAnimation()?;
            off.InsertKeyFrame(0.0, Vector3 { X: dx, Y: 0.0, Z: 0.0 })?;
            off.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 0.0, Y: 0.0, Z: 0.0 }, &ease)?;
            off.SetDuration(dur)?;
            obj.StartAnimation(&HSTRING::from("Offset"), &off)?;

            let o = self.comp.CreateScalarKeyFrameAnimation()?;
            o.InsertKeyFrame(0.0, 0.32)?;
            o.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease)?;
            o.SetDuration(dur)?;
            obj.StartAnimation(&HSTRING::from("Opacity"), &o)
        };
        let _ = go();
    }

    fn step_page(&mut self, delta: i32) {
        let pages = page_count(self.filtered.len(), self.metrics.per_page);
        if pages <= 1 {
            return;
        }
        let next = (self.page as i32 + delta).clamp(0, pages as i32 - 1) as usize;
        if next != self.page {
            let dir = if next > self.page { 1 } else { -1 };
            self.page = next;
            self.sel = next * self.metrics.per_page;
            self.hover = None;
            self.render_with(PageAnim::Slide(dir));
        }
    }
}

fn ctrl_down() -> bool {
    unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 }
}

unsafe extern "system" fn ctl_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_APPS => {
            with_lp(|s| {
                s.apps = apps::snapshot();
                s.app_pairs = s.apps.iter().map(|a| (a.name.clone(), a.path.clone())).collect();
                s.ordered = order_all_apps(&s.app_pairs, &load_pin_paths());
                s.rebuild();
                s.render();
            });
            LRESULT(0)
        }
        WM_ICON_READY => {
            SetTimer(Some(hwnd), T_DRAIN_ICONS, 18, None);
            LRESULT(0)
        }
        WM_TIMER if wp.0 == T_DRAIN_ICONS => {
            let _ = KillTimer(Some(hwnd), T_DRAIN_ICONS);
            with_lp(|s| {
                if s.drain_worker() {
                    s.render();
                }
            });
            LRESULT(0)
        }
        WM_TIMER if wp.0 == T_FINISH => {
            let _ = KillTimer(Some(hwnd), T_FINISH);
            finish_closing();
            LRESULT(0)
        }
        m if m == prefs::WM_PREFS => {
            if !prefs::get().apps_fullscreen && FS_OPEN.load(Ordering::Relaxed) {
                close();
            } else {
                with_lp(|s| s.render());
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn lp_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CHAR => {
            let c = wp.0 as u32;
            if c >= 32 && c != 127 && !ctrl_down() {
                if let Some(ch) = char::from_u32(c) {
                    with_lp(|s| {
                        if s.query.chars().count() < 64 {
                            s.query.push(ch);
                            s.page = 0;
                            s.sel = 0;
                            s.rebuild();
                            s.render();
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wp.0 as u16;
            if vk == VK_ESCAPE.0 {
                let cleared = with_lp(|s| {
                    if !s.query.is_empty() {
                        s.query.clear();
                        s.page = 0;
                        s.rebuild();
                        s.render();
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false);
                if !cleared {
                    close();
                }
                return LRESULT(0);
            }
            if vk == VK_BACK.0 {
                with_lp(|s| {
                    if ctrl_down() {
                        s.query.clear();
                    } else {
                        s.query.pop();
                    }
                    s.page = 0;
                    s.sel = 0;
                    s.rebuild();
                    s.render();
                });
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 {
                let path = with_lp(|s| s.filtered.get(s.sel).map(|&ai| s.apps[ai].path.clone())).flatten();
                if let Some(p) = path {
                    close();
                    launch::open(&p);
                }
                return LRESULT(0);
            }
            if vk == VK_PRIOR.0 {
                with_lp(|s| s.step_page(-1));
                return LRESULT(0);
            }
            if vk == VK_NEXT.0 {
                with_lp(|s| s.step_page(1));
                return LRESULT(0);
            }
            if vk == VK_LEFT.0 || vk == VK_RIGHT.0 || vk == VK_UP.0 || vk == VK_DOWN.0 {
                with_lp(|s| {
                    if s.query.is_empty() && (vk == VK_LEFT.0 || vk == VK_RIGHT.0) {
                        s.step_page(if vk == VK_RIGHT.0 { 1 } else { -1 });
                    } else if !s.filtered.is_empty() {
                        let cols = s.metrics.cols as i32;
                        let d = match vk {
                            x if x == VK_LEFT.0 => -1,
                            x if x == VK_RIGHT.0 => 1,
                            x if x == VK_UP.0 => -cols,
                            _ => cols,
                        };
                        let next = (s.sel as i32 + d).clamp(0, s.filtered.len() as i32 - 1) as usize;
                        let new_page = next / s.metrics.per_page.max(1);
                        let dir = if new_page > s.page { 1 } else if new_page < s.page { -1 } else { 0 };
                        s.sel = next;
                        s.page = new_page;
                        s.render_with(if dir != 0 { PageAnim::Slide(dir) } else { PageAnim::None });
                    }
                });
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = (wp.0 >> 16) as i16;
            with_lp(|s| {
                if s.last_swipe.elapsed().as_millis() >= 180 {
                    s.last_swipe = Instant::now();
                    s.step_page(if delta < 0 { 1 } else { -1 });
                }
            });
            LRESULT(0)
        }
        m if m == WM_MOUSEHWHEEL_MSG => {
            let delta = (wp.0 >> 16) as i16;
            if delta.abs() >= 24 {
                with_lp(|s| {
                    if s.last_swipe.elapsed().as_millis() >= 240 {
                        s.last_swipe = Instant::now();
                        s.step_page(if delta > 0 { 1 } else { -1 });
                    }
                });
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            with_lp(|s| {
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
                let h = s.hits.iter().rfind(|(r, _)| hit(*r, x, y)).map(|(_, k)| *k);
                if h != s.hover {
                    s.hover = h;
                    if let Some(Hit::Cell(i)) = h {
                        s.sel = i;
                    }
                    s.render();
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE_LP => {
            with_lp(|s| {
                s.tracking = false;
                if s.hover.take().is_some() {
                    s.render();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            enum ClickAct {
                Stay,
                Dismiss,
                Launch(String),
                OpenSettings,
            }
            let act = with_lp(|s| {
                let Some(h) = s.hits.iter().rfind(|(r, _)| hit(*r, x, y)).map(|(_, k)| *k) else {
                    return ClickAct::Dismiss;
                };
                match h {
                    Hit::SearchBox => ClickAct::Stay,
                    Hit::ClearQuery => {
                        s.query.clear();
                        s.page = 0;
                        s.sel = 0;
                        s.rebuild();
                        s.render();
                        ClickAct::Stay
                    }
                    Hit::SettingsBtn => ClickAct::OpenSettings,
                    Hit::Dot(p) => {
                        if p != s.page {
                            let dir = if p > s.page { 1 } else { -1 };
                            s.page = p;
                            s.sel = p * s.metrics.per_page;
                            s.render_with(PageAnim::Slide(dir));
                        }
                        ClickAct::Stay
                    }
                    Hit::Cell(gi) => s
                        .filtered
                        .get(gi)
                        .map(|&ai| ClickAct::Launch(s.apps[ai].path.clone()))
                        .unwrap_or(ClickAct::Dismiss),
                }
            })
            .unwrap_or(ClickAct::Dismiss);

            match act {
                ClickAct::Stay => {}
                ClickAct::Dismiss => close(),
                ClickAct::Launch(path) => {
                    close();
                    launch::open(&path);
                }
                ClickAct::OpenSettings => {
                    close();
                    if let Some(comp) = CTL.with(|c| c.borrow().as_ref().map(|c| c.comp.clone())) {
                        crate::settings_win::open_tab(&comp, 10);
                    }
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wp.0 & 0xFFFF) == 0 {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE_LP, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        m if m == WM_CLOSE_LP => {
            close();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
