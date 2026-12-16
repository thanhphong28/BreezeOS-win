use crate::popup::Popup;
use crate::{paths, prefs};
use nacre_core::appcat;
use nacre_core::display::Area;
use nacre_core::startmenu::{
    filter_section, place_above_dock, rank_apps, Place, PowerAct, Section, POWER_ACTS, SECTIONS, SIDEBAR_PLACES,
};
use nacre_core::symbols::{self, Sym};
use nacre_platform::apps::{self, App};
use nacre_platform::icons::{self, Bitmap};
use nacre_platform::text::{measure, render, render_face, Style, ICON_FACE};
use nacre_platform::{launch, log, sys};
use nacre_ui::gfx::Gfx;
use nacre_ui::glass::Tier;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::core::w;
use windows::Foundation::TimeSpan;
use windows::UI::Color;
use windows::UI::Composition::{
    AnimationDelayBehavior, CompositionDrawingSurface, CompositionEasingFunction, CompositionObject,
    CompositionStretch, Compositor, ContainerVisual,
};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{Interface, HSTRING};
use windows_numerics::{Vector2, Vector3};

const WM_APPS: u32 = WM_APP + 190;
const WM_CLOSE_START: u32 = WM_APP + 191;
const WM_MOUSELEAVE_START: u32 = 0x02A3;
const T_FINISH: usize = 1;
const T_MOMENTUM: usize = 2;
const COLS: usize = 4;

static START_CTL: AtomicIsize = AtomicIsize::new(0);
static IS_OPEN: AtomicBool = std::sync::atomic::AtomicBool::new(false);

type Rect = (f32, f32, f32, f32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    ClearQuery,
    Section(Section),
    Place(Place),
    Cell(usize),
    SearchRow(usize),
    Profile,
    Power(PowerAct),
    ConfirmYes(PowerAct),
    ConfirmNo,
}

#[derive(Clone)]
enum SearchKind {
    App(String),
    Place(Place),
    Power(PowerAct),
    TaskMgr,
}

#[derive(Clone)]
struct SearchItem {
    title: String,
    sub: String,
    kind: SearchKind,
}

#[derive(Clone, PartialEq)]
enum Run {
    None,
    Open(String),
    Place(Place),
    Power(PowerAct),
    TaskMgr,
}

struct Ctl {
    hwnd: HWND,
    comp: Compositor,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StageAnim {
    None,
    Open,
    Section,
}

struct StartWin {
    popup: Popup,
    comp: Compositor,
    gfx: Gfx,
    area: Area,
    dpi: f32,
    size: (f32, f32),
    pivot_x: f32,
    apps: Vec<App>,
    app_pairs: Vec<(String, String)>,
    names: Vec<String>,
    pins: Vec<String>,
    section: Section,
    grid_idxs: Vec<usize>,
    counts: [usize; 7],
    query: String,
    search_rows: Vec<SearchItem>,
    sel: usize,
    gscroll: f32,
    sscroll: usize,
    content_h: f32,
    view_h: f32,
    hover: Option<Hit>,
    confirm: Option<PowerAct>,
    tracking: bool,
    hits: Vec<(Rect, Hit)>,
    text_cache: HashMap<String, (CompositionDrawingSurface, i32, i32)>,
    icon_cache: HashMap<String, Option<CompositionDrawingSurface>>,
    touch_scroll: nacre_platform::touch::TouchScroll,
}

thread_local! {
    static CTL: RefCell<Option<Ctl>> = const { RefCell::new(None) };
    static START: RefCell<Option<Box<StartWin>>> = const { RefCell::new(None) };
    static CLOSING: RefCell<Option<Box<StartWin>>> = const { RefCell::new(None) };
}

fn with_start<R>(f: impl FnOnce(&mut StartWin) -> R) -> Option<R> {
    START.with(|c| c.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(|s| f(s))))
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
    for f in ["pins.txt", "recents.txt"] {
        if let Ok(txt) = std::fs::read_to_string(paths::config_dir().join(f)) {
            for line in txt.lines() {
                let p = line.split('\t').next().unwrap_or("").trim();
                if !p.is_empty() {
                    out.push(p.to_string());
                }
            }
        }
    }
    out
}

fn user_display_name() -> String {
    let g = prefs::get().greet_name;
    let custom = g.as_str().trim();
    if !custom.is_empty() {
        return custom.to_string();
    }
    std::env::var("USERNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "BreezeOS".to_string())
}

pub fn init(comp: &Compositor) -> windows_core::Result<()> {
    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("BreezeOSStartCtl");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ctl_proc), hInstance: hi, lpszClassName: class, ..Default::default() });
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("breezeos-start-ctl"), WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hi), None)?;
        let h = hwnd.0 as isize;
        START_CTL.store(h, Ordering::Relaxed);
        CTL.with(|c| *c.borrow_mut() = Some(Ctl { hwnd, comp: comp.clone() }));
        prefs::listen(hwnd);
        if !apps::is_loaded() {
            apps::refresh(move || {
                let _ = PostMessageW(Some(HWND(h as *mut _)), WM_APPS, WPARAM(0), LPARAM(0));
            });
        }
    }
    Ok(())
}

pub fn shutdown() {
    close_now();
}

pub fn is_open() -> bool {
    IS_OPEN.load(Ordering::Relaxed)
}

pub fn is_open_on(area: Area) -> bool {
    START.with(|c| c.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.area == area)).unwrap_or(false))
}

pub fn toggle() {
    let mon = nacre_platform::monitors::under_cursor();
    toggle_on(mon.area);
}

pub fn toggle_on(area: Area) {
    if !prefs::get().start_menu {
        launch::toggle_start(false);
        return;
    }
    let cur_area = START.with(|c| c.borrow().as_ref().map(|s| s.area));
    match cur_area {
        Some(a) if a == area => {
            close();
            return;
        }
        Some(_) => close_now(),
        None => {}
    }
    open_on(area);
}

fn start_ms(base: u32) -> u32 {
    let sp = prefs::get().start_speed.clamp(50, 150) as u64;
    (base as u64 * 100 / sp).clamp(60, 900) as u32
}

pub fn open_on(area: Area) {
    crate::spotlight::close();
    crate::launchpad::close();
    let comp = CTL.with(|c| c.borrow().as_ref().map(|c| c.comp.clone()));
    let Some(comp) = comp else { return };
    match create(&comp, area) {
        Ok(mut w) => {
            w.rebuild();
            w.render_with(StageAnim::Open);
            let hwnd = w.popup.hwnd;
            let root = w.popup.root().clone();
            let (pw, ph) = w.size;
            let pivot_x = w.pivot_x;
            let dpi = w.dpi;
            IS_OPEN.store(true, Ordering::Relaxed);
            START.with(|c| *c.borrow_mut() = Some(w));
            crate::dock::recheck_visibility();
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(Some(hwnd));
            }
            crate::topmost::request_raise();
            animate_open(&comp, &root, pw, ph, pivot_x, dpi);
            let h = START_CTL.load(Ordering::Relaxed);
            if h != 0 {
                apps::refresh(move || unsafe {
                    let _ = PostMessageW(Some(HWND(h as *mut _)), WM_APPS, WPARAM(0), LPARAM(0));
                });
            }
        }
        Err(e) => log::line("startmenu", &format!("gagal buka: {e}")),
    }
}

fn animate_open(comp: &Compositor, root: &ContainerVisual, _w: f32, h: f32, pivot_x: f32, dpi: f32) {
    if prefs::get().reduce_motion || !prefs::get().anim {
        let _ = root.SetOpacity(1.0);
        let _ = root.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
        let _ = root.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        return;
    }
    let total_ms = start_ms(390);
    let fade_ms = start_ms(250);
    let go = || -> windows_core::Result<()> {
        root.SetCenterPoint(Vector3 { X: pivot_x, Y: h, Z: 0.0 })?;
        let spring_out: CompositionEasingFunction =
            comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.30, Y: 1.0 })?.cast()?;
        let soft_settle: CompositionEasingFunction =
            comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.25, Y: 0.1 }, Vector2 { X: 0.25, Y: 1.0 })?.cast()?;

        let o = comp.CreateScalarKeyFrameAnimation()?;
        o.InsertKeyFrame(0.0, 0.0)?;
        o.InsertKeyFrameWithEasingFunction(1.0, 1.0, &spring_out)?;
        o.SetDuration(TimeSpan { Duration: fade_ms as i64 * 10_000 })?;
        root.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Opacity"), &o)?;

        let dur = TimeSpan { Duration: total_ms as i64 * 10_000 };
        let s = comp.CreateVector3KeyFrameAnimation()?;
        s.InsertKeyFrame(0.0, Vector3 { X: 0.87, Y: 0.83, Z: 1.0 })?;
        s.InsertKeyFrameWithEasingFunction(0.68, Vector3 { X: 1.012, Y: 1.014, Z: 1.0 }, &spring_out)?;
        s.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 1.0, Y: 1.0, Z: 1.0 }, &soft_settle)?;
        s.SetDuration(dur)?;
        root.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Scale"), &s)?;

        let off = comp.CreateVector3KeyFrameAnimation()?;
        off.InsertKeyFrame(0.0, Vector3 { X: 0.0, Y: 30.0 * dpi, Z: 0.0 })?;
        off.InsertKeyFrameWithEasingFunction(0.68, Vector3 { X: 0.0, Y: -2.2 * dpi, Z: 0.0 }, &spring_out)?;
        off.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 0.0, Y: 0.0, Z: 0.0 }, &soft_settle)?;
        off.SetDuration(dur)?;
        root.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Offset"), &off)
    };
    let _ = go();
    let _ = root.SetOpacity(1.0);
    let _ = root.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
}

pub fn close() {
    let s = START.with(|c| c.borrow_mut().take());
    IS_OPEN.store(false, Ordering::Relaxed);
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
        let close_ms = start_ms(215);
        let root = s.popup.root().clone();
        let (_w, h) = s.size;
        let dpi = s.dpi;
        let pivot_x = s.pivot_x;
        let _ = root.SetCenterPoint(Vector3 { X: pivot_x, Y: h, Z: 0.0 });
        let _ = crate::motion::vec3(
            &s.comp,
            &root,
            "Scale",
            Vector3 { X: 1.0, Y: 1.0, Z: 1.0 },
            Vector3 { X: 0.90, Y: 0.87, Z: 1.0 },
            close_ms,
        );
        let _ = crate::motion::vec3(
            &s.comp,
            &root,
            "Offset",
            Vector3 { X: 0.0, Y: 0.0, Z: 0.0 },
            Vector3 { X: 0.0, Y: 22.0 * dpi, Z: 0.0 },
            close_ms,
        );
        let _ = crate::motion::scalar(&s.comp, &root, "Opacity", 1.0, 0.0, (close_ms * 88 / 100).max(60));
        let _ = root.SetOpacity(0.0);
        CLOSING.with(|c| *c.borrow_mut() = Some(s));
        let ctl = CTL.with(|c| c.borrow().as_ref().map(|c| c.hwnd));
        if let Some(ch) = ctl {
            unsafe {
                SetTimer(Some(ch), T_FINISH, close_ms + 20, None);
            }
        }
    }
}

fn close_now() {
    IS_OPEN.store(false, Ordering::Relaxed);
    if let Some(s) = START.with(|c| c.borrow_mut().take()) {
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

fn compute_placement(area: Area, dpi: f32) -> nacre_core::startmenu::Placement {
    let s = prefs::get();
    let dock_rect = if s.dock_enabled { crate::dock::card_rect_on(area) } else { None };
    let dock_fb = s
        .dock_enabled
        .then(|| ((s.dock_margin as f32 + s.dock_size as f32 + 30.0) * dpi).round() as i32);
    let rail_h = if s.menubar { (30.0 * dpi).round() as i32 } else { 0 };
    place_above_dock(area, dpi, dock_rect, dock_fb, rail_h, s.start_scale, s.start_gap, s.start_align)
}

fn create(comp: &Compositor, area: Area) -> windows_core::Result<Box<StartWin>> {
    let mon = nacre_platform::monitors::list()
        .into_iter()
        .find(|m| m.area == area)
        .unwrap_or_else(nacre_platform::monitors::under_cursor);
    let dpi = mon.scale() * prefs::ui_scale();
    let pl = compute_placement(mon.area, dpi);
    let (wx, wy, ww, wh) = (pl.x, pl.y, pl.w, pl.h);
    let rad = (24.0 * dpi * prefs::round(prefs::Role::Dock)).clamp(12.0 * dpi, 32.0 * dpi);
    let glass = prefs::glass((ww as f32, wh as f32), rad, prefs::Role::Dock);
    let mut popup = Popup::new_with(comp, w!("BreezeOSStartMenu"), Some(start_proc), WINDOW_EX_STYLE(0), glass, true)?;
    let tier = {
        let c = sys::conditions();
        if !c.transparency || c.battery_saver || c.remote_session { Tier::Solid } else { Tier::Full }
    };
    let _ = popup.panel.set_tier(tier);
    popup.set_rect(wx, wy, ww, wh)?;
    popup.panel.set_radius(rad)?;
    if let Ok(rg) = comp.CreateRoundedRectangleGeometry() {
        let _ = rg.SetSize(Vector2 { X: ww as f32, Y: wh as f32 });
        let _ = rg.SetCornerRadius(Vector2 { X: rad, Y: rad });
        if let Ok(gc) = comp.CreateGeometricClip() {
            let _ = gc.SetGeometry(&rg);
            let _ = popup.content.SetClip(&gc);
        }
    }
    let gfx = Gfx::shared(comp)?;
    let apps = apps::snapshot();
    let app_pairs: Vec<(String, String)> = apps.iter().map(|a| (a.name.clone(), a.path.clone())).collect();
    let names: Vec<String> = apps.iter().map(|a| a.name.clone()).collect();
    let pins = load_pin_paths();
    let mut w = Box::new(StartWin {
        popup,
        comp: comp.clone(),
        gfx,
        area: mon.area,
        dpi,
        size: (ww as f32, wh as f32),
        pivot_x: pl.pivot_x,
        apps,
        app_pairs,
        names,
        pins,
        section: Section::Pinned,
        grid_idxs: Vec::new(),
        counts: [0; 7],
        query: String::new(),
        search_rows: Vec::new(),
        sel: 0,
        gscroll: 0.0,
        sscroll: 0,
        content_h: 0.0,
        view_h: 0.0,
        hover: None,
        confirm: None,
        tracking: false,
        hits: Vec::new(),
        text_cache: HashMap::new(),
        icon_cache: HashMap::new(),
        touch_scroll: nacre_platform::touch::TouchScroll::default(),
    });
    w.recount();
    Ok(w)
}

impl StartWin {
    fn recount(&mut self) {
        for (i, &sec) in SECTIONS.iter().enumerate() {
            self.counts[i] = filter_section(sec, &self.app_pairs, &self.pins, 16).len();
        }
    }

    fn rebuild(&mut self) {
        self.sel = 0;
        self.gscroll = 0.0;
        self.sscroll = 0;
        let q = self.query.trim().to_string();
        if q.is_empty() {
            self.search_rows.clear();
            self.grid_idxs = filter_section(self.section, &self.app_pairs, &self.pins, 16);
        } else {
            let mut rows = Vec::new();
            for i in rank_apps(&q, &self.names, 12) {
                let cat = appcat::guess(&self.apps[i].name, &self.apps[i].path);
                rows.push(SearchItem {
                    title: self.apps[i].name.clone(),
                    sub: prefs::tr(cat.title()).to_string(),
                    kind: SearchKind::App(self.apps[i].path.clone()),
                });
            }
            let ql = q.to_lowercase();
            let cmds: &[(SearchKind, &str, &str)] = &[
                (SearchKind::Place(Place::BreezeSettings), prefs::tr("BreezeOS Settings…"), "BreezeOS"),
                (SearchKind::Place(Place::WinSettings), prefs::tr("System Settings…"), prefs::tr("System")),
                (SearchKind::Place(Place::Explorer), prefs::tr("File Explorer"), prefs::tr("System")),
                (SearchKind::Place(Place::Downloads), prefs::tr("Downloads"), prefs::tr("File")),
                (SearchKind::TaskMgr, "Task Manager", prefs::tr("System")),
                (SearchKind::Power(PowerAct::Lock), prefs::tr("Lock Screen"), prefs::tr("System")),
                (SearchKind::Power(PowerAct::Sleep), prefs::tr("Sleep"), prefs::tr("System")),
                (SearchKind::Power(PowerAct::Restart), prefs::tr("Restart"), prefs::tr("System")),
                (SearchKind::Power(PowerAct::Shutdown), prefs::tr("Shut Down"), prefs::tr("System")),
            ];
            for (kind, title, sub) in cmds {
                if title.to_lowercase().contains(&ql) {
                    rows.push(SearchItem { title: (*title).to_string(), sub: (*sub).to_string(), kind: kind.clone() });
                }
            }
            rows.truncate(12);
            self.search_rows = rows;
        }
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
                if self.text_cache.len() > 160 {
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

    fn text_center(&mut self, parent: &ContainerVisual, s: &str, cx: f32, cy: f32, px: i32, weight: i32, rgb: [u8; 3], op: f32, max_w: f32) {
        let style = Style { px, weight };
        let tw = (measure(s, &style).0 as f32 + 2.0).min(max_w);
        self.text(parent, s, (cx - tw / 2.0).round(), cy, px, weight, rgb, op, max_w);
    }

    fn text_w(&self, s: &str, px: i32, weight: i32) -> f32 {
        measure(s, &Style { px, weight }).0 as f32 + 2.0
    }

    fn raw_text_w(&self, s: &str, px: i32, weight: i32) -> f32 {
        measure(s, &Style { px, weight }).0 as f32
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

    fn icon_surface(&mut self, path: &str, px: i32) -> Option<CompositionDrawingSurface> {
        let key = format!("{px}|{path}");
        if let Some(c) = self.icon_cache.get(&key) {
            return c.clone();
        }
        let p = prefs::get();
        let dark = prefs::icon_dark();
        let s = icons::load(path, px).and_then(|mut b| {
            if !icons::is_themed(path) {
                b.bgra = if b.w == b.h {
                    nacre_core::iconplate::render_icon(&b.bgra, b.w, p.dock_plates, p.icon_style, p.icon_tint, dark)
                } else {
                    nacre_core::iconplate::style_icon_v(&b.bgra, p.icon_style, p.icon_tint, dark)
                };
            }
            self.gfx.surface_from_bgra(b.w, b.h, &b.bgra).ok()
        });
        if self.icon_cache.len() >= 64 {
            self.icon_cache.clear();
        }
        self.icon_cache.insert(key, s.clone());
        s
    }

    fn render(&mut self) {
        self.render_with(StageAnim::None);
    }

    fn animate_stage_vis(&self, vis: &ContainerVisual, anim: StageAnim) {
        if anim == StageAnim::None || prefs::get().reduce_motion || !prefs::get().anim {
            return;
        }
        let d = self.dpi;
        let (delay_ms, dur_ms, dy, op0) = match anim {
            StageAnim::Open => (start_ms(38), start_ms(340), 15.0 * d, 0.0),
            StageAnim::Section => (0, start_ms(210), 9.0 * d, 0.28),
            StageAnim::None => return,
        };
        let go = || -> windows_core::Result<()> {
            let ease: CompositionEasingFunction =
                self.comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.30, Y: 1.0 })?.cast()?;
            let dur = TimeSpan { Duration: dur_ms as i64 * 10_000 };
            let obj = vis.cast::<CompositionObject>()?;

            let o = self.comp.CreateScalarKeyFrameAnimation()?;
            o.InsertKeyFrame(0.0, op0)?;
            o.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease)?;
            o.SetDuration(dur)?;
            if delay_ms > 0 {
                o.SetDelayTime(TimeSpan { Duration: delay_ms as i64 * 10_000 })?;
                o.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
            }
            obj.StartAnimation(&HSTRING::from("Opacity"), &o)?;

            let off = self.comp.CreateVector3KeyFrameAnimation()?;
            off.InsertKeyFrame(0.0, Vector3 { X: 0.0, Y: dy, Z: 0.0 })?;
            off.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 0.0, Y: 0.0, Z: 0.0 }, &ease)?;
            off.SetDuration(dur)?;
            if delay_ms > 0 {
                off.SetDelayTime(TimeSpan { Duration: delay_ms as i64 * 10_000 })?;
                off.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
            }
            obj.StartAnimation(&HSTRING::from("Offset"), &off)
        };
        let _ = go();
    }

    fn render_with(&mut self, anim: StageAnim) {
        let content = self.popup.content.clone();
        if let Ok(k) = content.Children() {
            let _ = k.RemoveAll();
        }
        self.hits.clear();

        let d = self.dpi;
        let (w, h) = self.size;
        let look = prefs::look(prefs::Role::Dock);
        let dark = look.dark;
        let fg: [u8; 3] = if dark { [246, 248, 252] } else { [20, 22, 28] };
        let acc = prefs::accent_c(255);
        let acc_rgb = [acc.R, acc.G, acc.B];

        let Ok(body) = self.comp.CreateContainerVisual() else { return };
        let _ = body.SetSize(Vector2 { X: w, Y: h });
        let _ = content.Children().and_then(|k| k.InsertAtTop(&body));

        // 1. Top Command Search Pill
        let top_h = 64.0 * d;
        let sr: Rect = (16.0 * d, 12.0 * d, w - 32.0 * d, 40.0 * d);
        let typing = !self.query.is_empty();
        let border_col = if typing {
            prefs::accent_c(125)
        } else if dark {
            Color { A: 36, R: 255, G: 255, B: 255 }
        } else {
            Color { A: 32, R: 0, G: 0, B: 0 }
        };
        self.rect(&body, sr, 20.0 * d, border_col);
        let well_col = if dark { Color { A: 58, R: 8, G: 10, B: 15 } } else { Color { A: 120, R: 255, G: 255, B: 255 } };
        self.rect(&body, (sr.0 + 1.0 * d, sr.1 + 1.0 * d, sr.2 - 2.0 * d, sr.3 - 2.0 * d), 19.0 * d, well_col);

        let scy = sr.1 + sr.3 / 2.0;
        self.sym(&body, Sym::Search, sr.0 + 21.0 * d, scy, 16.0 * d, if typing { acc_rgb } else { fg }, if typing { 1.0 } else { 0.65 });
        let tx = sr.0 + 38.0 * d;
        let spx = (14.0 * d).round() as i32;
        if !typing {
            self.text(&body, prefs::tr("Search apps, folders, system…"), tx, scy, spx, 400, fg, 0.48, sr.2 - 104.0 * d);
            let kpx = (11.0 * d).round() as i32;
            let kw = self.text_w("Win", kpx, 600) + 14.0 * d;
            let kr: Rect = (sr.0 + sr.2 - kw - 10.0 * d, scy - 10.5 * d, kw, 21.0 * d);
            self.rect(&body, kr, 7.0 * d, Color { A: 26, R: fg[0], G: fg[1], B: fg[2] });
            self.text_center(&body, "Win", kr.0 + kr.2 / 2.0, scy, kpx, 600, fg, 0.62, kw);
        } else {
            let q = self.query.clone();
            let max_qw = sr.2 - 84.0 * d;
            let _ = self.text(&body, &q, tx, scy, spx, 500, fg, 1.0, max_qw);
            let caret_w = self.raw_text_w(&q, spx, 500).min(max_qw);
            self.rect(&body, (tx + caret_w + 0.5 * d, scy - 8.5 * d, (2.0 * d).max(1.5), 17.0 * d), 1.0 * d, acc);
            let cr: Rect = (sr.0 + sr.2 - 32.0 * d, scy - 12.0 * d, 24.0 * d, 24.0 * d);
            let hov = self.hover == Some(Hit::ClearQuery);
            self.rect(&body, cr, 12.0 * d, Color { A: if hov { 52 } else { 28 }, R: fg[0], G: fg[1], B: fg[2] });
            self.glyph(&body, "\u{E711}", cr.0 + 12.0 * d, scy, 10.5 * d, fg, 0.85);
            self.hits.push((cr, Hit::ClearQuery));
        }

        let foot_h = 56.0 * d;
        let stage_top = top_h;
        let stage_bot = h - foot_h;
        let stage_h = (stage_bot - stage_top).max(100.0);

        // Top separator hairline
        self.rect(&body, (16.0 * d, stage_top - 1.0, w - 32.0 * d, 1.0), 0.0, Color { A: 24, R: fg[0], G: fg[1], B: fg[2] });

        // 2. Middle Content Stage
        if self.query.trim().is_empty() {
            let rail_w = 198.0 * d;
            let rail_tint = if dark { Color { A: 22, R: 0, G: 0, B: 0 } } else { Color { A: 14, R: 0, G: 0, B: 0 } };
            self.rect(&body, (0.0, stage_top, rail_w, stage_h), 0.0, rail_tint);
            self.rect(&body, (rail_w - 1.0, stage_top + 8.0 * d, 1.0, stage_h - 16.0 * d), 0.0, Color { A: 22, R: fg[0], G: fg[1], B: fg[2] });

            // Left Rail: 7 Categories
            let mut ry = stage_top + 8.0 * d;
            let row_h = 31.0 * d;
            let cpx = (12.8 * d).round() as i32;
            let bpx = (11.0 * d).round() as i32;
            for (idx, &sec) in SECTIONS.iter().enumerate() {
                let r: Rect = (10.0 * d, ry, rail_w - 20.0 * d, row_h);
                let active = self.section == sec;
                let hovered = self.hover == Some(Hit::Section(sec));
                if active {
                    self.rect(&body, r, 9.0 * d, prefs::accent_c(if dark { 52 } else { 36 }));
                    self.rect(&body, (r.0 + 3.0 * d, r.1 + 7.5 * d, 3.0 * d, row_h - 15.0 * d), 1.5 * d, acc);
                } else if hovered {
                    self.rect(&body, r, 9.0 * d, Color { A: 22, R: fg[0], G: fg[1], B: fg[2] });
                }
                let rcy = ry + row_h / 2.0;
                let ic_col = if active { acc_rgb } else { fg };
                self.glyph(&body, sec.glyph(), r.0 + 18.0 * d, rcy, 13.5 * d, ic_col, if active { 1.0 } else { 0.72 });
                let cnt = format!("{}", self.counts[idx]);
                let cnt_w = self.text_w(&cnt, bpx, 500);
                self.text(
                    &body,
                    prefs::tr(sec.title()),
                    r.0 + 34.0 * d,
                    rcy,
                    cpx,
                    if active { 600 } else { 400 },
                    fg,
                    if active { 1.0 } else { 0.82 },
                    r.2 - 46.0 * d - cnt_w,
                );
                self.text(&body, &cnt, r.0 + r.2 - cnt_w - 8.0 * d, rcy, bpx, 500, fg, if active { 0.72 } else { 0.38 }, cnt_w + 4.0);
                self.hits.push((r, Hit::Section(sec)));
                ry += row_h + 2.0 * d;
            }

            // Left Rail Bottom: Quick Places
            let place_h = 29.0 * d;
            let places_total = SIDEBAR_PLACES.len() as f32 * (place_h + 2.0 * d);
            let mut py = (stage_bot - places_total - 8.0 * d).max(ry + 10.0 * d);
            self.rect(&body, (18.0 * d, py - 6.0 * d, rail_w - 36.0 * d, 1.0), 0.0, Color { A: 20, R: fg[0], G: fg[1], B: fg[2] });
            for &pl in &SIDEBAR_PLACES {
                if py + place_h <= stage_bot - 4.0 * d {
                    let r: Rect = (10.0 * d, py, rail_w - 20.0 * d, place_h);
                    if self.hover == Some(Hit::Place(pl)) {
                        self.rect(&body, r, 8.0 * d, Color { A: 22, R: fg[0], G: fg[1], B: fg[2] });
                    }
                    let pcy = py + place_h / 2.0;
                    self.glyph(&body, pl.glyph(), r.0 + 18.0 * d, pcy, 13.0 * d, fg, 0.7);
                    let label = prefs::tr(pl.label()).trim_end_matches('…');
                    self.text(&body, label, r.0 + 34.0 * d, pcy, (12.2 * d).round() as i32, 400, fg, 0.8, r.2 - 42.0 * d);
                    self.hits.push((r, Hit::Place(pl)));
                }
                py += place_h + 2.0 * d;
            }

            // Right Stage Header + 4-Col Clipped App Grid
            let gx0 = rail_w + 14.0 * d;
            let gw = (w - gx0 - 14.0 * d).max(160.0);
            let hdr_cy = stage_top + 20.0 * d;
            self.text(&body, prefs::tr(self.section.title()), gx0 + 4.0 * d, hdr_cy, (14.0 * d).round() as i32, 600, fg, 0.92, gw * 0.72);
            let badge = format!("{} {}", self.grid_idxs.len(), prefs::tr("Applications").to_lowercase());
            let bw = self.text_w(&badge, (11.5 * d).round() as i32, 400);
            self.text(&body, &badge, gx0 + gw - bw - 4.0 * d, hdr_cy, (11.5 * d).round() as i32, 400, fg, 0.45, bw + 4.0);

            let grid_top = stage_top + 36.0 * d;
            let grid_bot = stage_bot - 6.0 * d;
            let vh = (grid_bot - grid_top).max(80.0);
            self.view_h = vh;
            let cell_w = gw / COLS as f32;
            let cell_h = 84.0 * d;
            let total_rows = self.grid_idxs.len().div_ceil(COLS);
            self.content_h = total_rows as f32 * cell_h;
            let max_sc = (self.content_h - vh).max(0.0);
            self.gscroll = self.gscroll.clamp(0.0, max_sc);

            if let Ok(grid_clip_vis) = self.comp.CreateContainerVisual() {
                let _ = grid_clip_vis.SetSize(Vector2 { X: w, Y: h });
                if let Ok(ic) = self.comp.CreateInsetClip() {
                    let _ = ic.SetLeftInset(gx0);
                    let _ = ic.SetTopInset(grid_top);
                    let _ = ic.SetRightInset(w - (gx0 + gw));
                    let _ = ic.SetBottomInset(h - grid_bot);
                    let _ = grid_clip_vis.SetClip(&ic);
                }
                let _ = body.Children().and_then(|k| k.InsertAtTop(&grid_clip_vis));
                self.animate_stage_vis(&grid_clip_vis, anim);

                let idxs = self.grid_idxs.clone();
                for (pos, &app_i) in idxs.iter().enumerate() {
                    let (col, row) = (pos % COLS, pos / COLS);
                    let cx = gx0 + col as f32 * cell_w;
                    let cy = grid_top + row as f32 * cell_h - self.gscroll;
                    if cy + cell_h < grid_top - 2.0 || cy > grid_bot + 2.0 {
                        continue;
                    }
                    let cr: Rect = (cx + 3.0 * d, cy + 2.0 * d, cell_w - 6.0 * d, cell_h - 4.0 * d);
                    let selected = pos == self.sel;
                    let hovered = self.hover == Some(Hit::Cell(pos));
                    if selected {
                        self.rect(&grid_clip_vis, cr, 13.0 * d, prefs::accent_c(if dark { 46 } else { 32 }));
                    } else if hovered {
                        self.rect(&grid_clip_vis, cr, 13.0 * d, Color { A: 22, R: fg[0], G: fg[1], B: fg[2] });
                    }
                    let ic_sz = 40.0 * d;
                    let app_path = self.apps[app_i].path.clone();
                    let app_name = self.apps[app_i].name.clone();
                    if let Some(s) = self.icon_surface(&app_path, (ic_sz * 1.6).round() as i32) {
                        self.sprite(&grid_clip_vis, &s, cx + (cell_w - ic_sz) / 2.0, cy + 9.0 * d, ic_sz, ic_sz, 1.0);
                    }
                    self.text_center(
                        &grid_clip_vis,
                        &app_name,
                        cx + cell_w / 2.0,
                        cy + 64.0 * d,
                        (11.8 * d).round() as i32,
                        if selected { 600 } else { 400 },
                        fg,
                        if selected { 1.0 } else { 0.86 },
                        cell_w - 10.0 * d,
                    );
                    let hit_top = cy.max(grid_top);
                    let hit_bot = (cy + cell_h).min(grid_bot);
                    if hit_bot > hit_top + 6.0 * d {
                        self.hits.push(((cr.0, hit_top, cr.2, hit_bot - hit_top), Hit::Cell(pos)));
                    }
                }
            }

            if max_sc > 2.0 {
                let track_h = vh - 8.0 * d;
                let thumb_h = (vh / self.content_h * track_h).clamp(24.0 * d, track_h);
                let thumb_y = grid_top + 4.0 * d + (self.gscroll / max_sc) * (track_h - thumb_h);
                self.rect(&body, (w - 7.0 * d, thumb_y, 3.0 * d, thumb_h), 1.5 * d, Color { A: 68, R: fg[0], G: fg[1], B: fg[2] });
            }
        } else {
            // Full-Width Instant Linux Launcher Search Results
            let rows = self.search_rows.clone();
            if rows.is_empty() {
                let mcy = stage_top + stage_h / 2.0;
                self.sym(&body, Sym::Search, w / 2.0, mcy - 14.0 * d, 26.0 * d, fg, 0.32);
                self.text_center(&body, prefs::tr("No matching items"), w / 2.0, mcy + 16.0 * d, (13.5 * d).round() as i32, 500, fg, 0.55, w - 60.0 * d);
            } else {
                let row_h = 52.0 * d;
                let max_vis = ((stage_h - 16.0 * d) / row_h).floor().max(1.0) as usize;
                if self.sel < self.sscroll {
                    self.sscroll = self.sel;
                } else if self.sel >= self.sscroll + max_vis {
                    self.sscroll = self.sel + 1 - max_vis;
                }
                let mut ry = stage_top + 8.0 * d;
                for i in self.sscroll..(self.sscroll + max_vis).min(rows.len()) {
                    let item = &rows[i];
                    let r: Rect = (16.0 * d, ry, w - 32.0 * d, row_h - 3.0 * d);
                    let selected = i == self.sel;
                    let hovered = self.hover == Some(Hit::SearchRow(i));
                    if selected {
                        self.rect(&body, r, 12.0 * d, prefs::accent_c(if dark { 50 } else { 34 }));
                        self.rect(&body, (r.0 + 3.0 * d, r.1 + 12.0 * d, 3.0 * d, r.3 - 24.0 * d), 1.5 * d, acc);
                    } else if hovered {
                        self.rect(&body, r, 12.0 * d, Color { A: 22, R: fg[0], G: fg[1], B: fg[2] });
                    }
                    let icy = r.1 + r.3 / 2.0;
                    let ic = 32.0 * d;
                    let icx = r.0 + 16.0 * d + ic / 2.0;
                    match &item.kind {
                        SearchKind::App(path) => {
                            if let Some(s) = self.icon_surface(path, (ic * 1.6).round() as i32) {
                                self.sprite(&body, &s, icx - ic / 2.0, icy - ic / 2.0, ic, ic, 1.0);
                            }
                        }
                        SearchKind::Place(pl) => {
                            self.rect(&body, (icx - ic / 2.0, icy - ic / 2.0, ic, ic), 9.0 * d, prefs::accent_c(210));
                            self.glyph(&body, pl.glyph(), icx, icy, 15.0 * d, [255, 255, 255], 1.0);
                        }
                        SearchKind::TaskMgr => {
                            self.rect(&body, (icx - ic / 2.0, icy - ic / 2.0, ic, ic), 9.0 * d, Color { A: 220, R: 99, G: 99, B: 108 });
                            self.glyph(&body, "\u{E9D9}", icx, icy, 15.0 * d, [255, 255, 255], 1.0);
                        }
                        SearchKind::Power(pa) => {
                            let c = if *pa == PowerAct::Shutdown { Color { A: 230, R: 255, G: 78, B: 68 } } else { prefs::accent_c(210) };
                            self.rect(&body, (icx - ic / 2.0, icy - ic / 2.0, ic, ic), 9.0 * d, c);
                            self.glyph(&body, pa.glyph(), icx, icy, 15.0 * d, [255, 255, 255], 1.0);
                        }
                    }
                    let tx0 = icx + ic / 2.0 + 13.0 * d;
                    self.text(&body, &item.title, tx0, icy - 7.5 * d, (13.8 * d).round() as i32, 500, fg, 1.0, r.2 - 140.0 * d);
                    self.text(&body, &item.sub, tx0, icy + 9.5 * d, (11.5 * d).round() as i32, 400, fg, 0.52, r.2 - 140.0 * d);
                    if selected {
                        let kpx = (11.0 * d).round() as i32;
                        let lbl = "Enter \u{21B5}";
                        let kw = self.text_w(lbl, kpx, 600) + 16.0 * d;
                        let kr: Rect = (r.0 + r.2 - kw - 12.0 * d, icy - 11.0 * d, kw, 22.0 * d);
                        self.rect(&body, kr, 7.0 * d, Color { A: 32, R: fg[0], G: fg[1], B: fg[2] });
                        self.text_center(&body, lbl, kr.0 + kr.2 / 2.0, icy, kpx, 600, fg, 0.78, kw);
                    }
                    self.hits.push((r, Hit::SearchRow(i)));
                    ry += row_h;
                }
            }
        }

        // 3. Bottom Linux Session & Power Footer
        let fy = stage_bot;
        let foot_tint = if dark { Color { A: 36, R: 0, G: 0, B: 0 } } else { Color { A: 18, R: 0, G: 0, B: 0 } };
        self.rect(&body, (0.0, fy, w, foot_h), 0.0, foot_tint);
        self.rect(&body, (0.0, fy, w, 1.0), 0.0, Color { A: 26, R: fg[0], G: fg[1], B: fg[2] });

        let fcy = fy + foot_h / 2.0;
        if let Some(pa) = self.confirm {
            let q = pa.question().map(prefs::tr).unwrap_or("");
            let is_shut = pa == PowerAct::Shutdown;
            let pcol = if is_shut { [255, 92, 84] } else { acc_rgb };
            self.glyph(&body, pa.glyph(), 28.0 * d, fcy, 15.0 * d, pcol, 1.0);
            self.text(&body, q, 46.0 * d, fcy, (13.2 * d).round() as i32, 600, fg, 0.95, w - 230.0 * d);

            let bpx = (12.2 * d).round() as i32;
            let yes_lbl = prefs::tr("Confirm");
            let no_lbl = prefs::tr("Cancel");
            let yw = self.text_w(yes_lbl, bpx, 600) + 26.0 * d;
            let nw = self.text_w(no_lbl, bpx, 500) + 24.0 * d;
            let yr: Rect = (w - yw - 16.0 * d, fcy - 15.0 * d, yw, 30.0 * d);
            let nr: Rect = (yr.0 - nw - 8.0 * d, fcy - 15.0 * d, nw, 30.0 * d);

            let nhov = self.hover == Some(Hit::ConfirmNo);
            self.rect(&body, nr, 15.0 * d, Color { A: if nhov { 46 } else { 28 }, R: fg[0], G: fg[1], B: fg[2] });
            self.text_center(&body, no_lbl, nr.0 + nr.2 / 2.0, fcy, bpx, 500, fg, 0.88, nw);
            self.hits.push((nr, Hit::ConfirmNo));

            let ycol = if is_shut { Color { A: 238, R: 255, G: 78, B: 68 } } else { prefs::accent_c(238) };
            self.rect(&body, yr, 15.0 * d, ycol);
            self.text_center(&body, yes_lbl, yr.0 + yr.2 / 2.0, fcy, bpx, 600, [255, 255, 255], 1.0, yw);
            self.hits.push((yr, Hit::ConfirmYes(pa)));
        } else {
            let uname = user_display_name();
            let initial = uname.chars().next().unwrap_or('B').to_uppercase().to_string();
            let pr: Rect = (12.0 * d, fcy - 20.0 * d, 220.0 * d, 40.0 * d);
            if self.hover == Some(Hit::Profile) {
                self.rect(&body, pr, 12.0 * d, Color { A: 20, R: fg[0], G: fg[1], B: fg[2] });
            }
            let av: Rect = (18.0 * d, fcy - 16.0 * d, 32.0 * d, 32.0 * d);
            self.rect(&body, av, 16.0 * d, prefs::accent_c(225));
            self.text_center(&body, &initial, av.0 + 16.0 * d, fcy, (14.0 * d).round() as i32, 700, [255, 255, 255], 1.0, 28.0 * d);

            let hover_power = match self.hover {
                Some(Hit::Power(pa)) => Some(prefs::tr(pa.label())),
                _ => None,
            };
            self.text(&body, &uname, 58.0 * d, fcy - 7.0 * d, (13.2 * d).round() as i32, 600, fg, 0.96, 170.0 * d);
            let sub = hover_power.unwrap_or("BreezeOS \u{00B7} Windows 11");
            let sub_col = if hover_power.is_some() { acc_rgb } else { fg };
            self.text(&body, sub, 58.0 * d, fcy + 8.5 * d, (11.0 * d).round() as i32, 500, sub_col, if hover_power.is_some() { 0.95 } else { 0.48 }, 190.0 * d);
            self.hits.push((pr, Hit::Profile));

            let btn = 34.0 * d;
            let gap = 8.0 * d;
            let mut bx = w - 16.0 * d - (POWER_ACTS.len() as f32 * btn + (POWER_ACTS.len() - 1) as f32 * gap);
            for &pa in &POWER_ACTS {
                let br: Rect = (bx, fcy - btn / 2.0, btn, btn);
                let hov = self.hover == Some(Hit::Power(pa));
                let is_shut = pa == PowerAct::Shutdown;
                let bg = match (hov, is_shut) {
                    (true, true) => Color { A: 68, R: 255, G: 78, B: 68 },
                    (false, true) => Color { A: 28, R: 255, G: 78, B: 68 },
                    (true, false) => Color { A: 44, R: fg[0], G: fg[1], B: fg[2] },
                    (false, false) => Color { A: 22, R: fg[0], G: fg[1], B: fg[2] },
                };
                self.rect(&body, br, btn / 2.0, bg);
                let ic_col = if is_shut { [255, 102, 94] } else { fg };
                self.glyph(&body, pa.glyph(), bx + btn / 2.0, fcy, 14.0 * d, ic_col, if hov { 1.0 } else { 0.85 });
                self.hits.push((br, Hit::Power(pa)));
                bx += btn + gap;
            }
        }
    }

    fn move_sel(&mut self, dx: i32, dy: i32) {
        if self.query.trim().is_empty() {
            let n = self.grid_idxs.len();
            if n == 0 {
                return;
            }
            let next = (self.sel as i32 + dx + dy * COLS as i32).clamp(0, n as i32 - 1) as usize;
            self.sel = next;
            let cell_h = 84.0 * self.dpi;
            let row_y = (self.sel / COLS) as f32 * cell_h;
            if row_y < self.gscroll {
                self.gscroll = row_y;
            } else if row_y + cell_h > self.gscroll + self.view_h {
                self.gscroll = (row_y + cell_h - self.view_h).max(0.0);
            }
        } else {
            let n = self.search_rows.len();
            if n == 0 {
                return;
            }
            let step = if dy != 0 { dy } else { dx };
            self.sel = (self.sel as i32 + step).rem_euclid(n as i32) as usize;
        }
        self.render();
    }

    fn activate_selected(&mut self) -> Run {
        if let Some(pa) = self.confirm {
            return Run::Power(pa);
        }
        if self.query.trim().is_empty() {
            let Some(&app_i) = self.grid_idxs.get(self.sel) else { return Run::None };
            Run::Open(self.apps[app_i].path.clone())
        } else {
            let Some(item) = self.search_rows.get(self.sel).cloned() else { return Run::None };
            match item.kind {
                SearchKind::App(p) => Run::Open(p),
                SearchKind::Place(pl) => Run::Place(pl),
                SearchKind::TaskMgr => Run::TaskMgr,
                SearchKind::Power(pa) => {
                    if pa.question().is_some() {
                        self.confirm = Some(pa);
                        self.render();
                        Run::None
                    } else {
                        Run::Power(pa)
                    }
                }
            }
        }
    }
}

fn execute(run: Run) {
    match run {
        Run::None => {}
        Run::Open(p) => launch::open(&p),
        Run::TaskMgr => launch::show("taskmgr.exe", ""),
        Run::Place(pl) => match pl {
            Place::Explorer => launch::show("explorer.exe", ""),
            Place::Downloads => {
                if let Some(d) = nacre_platform::downloads::folder() {
                    launch::open(&d.to_string_lossy());
                } else {
                    launch::open("shell:Downloads");
                }
            }
            Place::BreezeSettings => {
                if let Some(comp) = CTL.with(|c| c.borrow().as_ref().map(|c| c.comp.clone())) {
                    crate::settings_win::open_tab(&comp, 9);
                }
            }
            Place::WinSettings => launch::open("ms-settings:"),
        },
        Run::Power(pa) => match pa {
            PowerAct::Lock => launch::run("rundll32.exe", "user32.dll,LockWorkStation"),
            PowerAct::Sleep => launch::run("rundll32.exe", "powrprof.dll,SetSuspendState 0,1,0"),
            PowerAct::Restart => launch::run("shutdown.exe", "/r /t 0"),
            PowerAct::Shutdown => launch::run("shutdown.exe", "/s /t 0"),
        },
    }
}

fn ctrl_down() -> bool {
    unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 }
}

unsafe extern "system" fn ctl_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_APPS => {
            with_start(|s| {
                s.apps = apps::snapshot();
                s.app_pairs = s.apps.iter().map(|a| (a.name.clone(), a.path.clone())).collect();
                s.names = s.apps.iter().map(|a| a.name.clone()).collect();
                s.pins = load_pin_paths();
                s.recount();
                s.rebuild();
                s.render();
            });
            LRESULT(0)
        }
        WM_TIMER if wp.0 == T_FINISH => {
            let _ = KillTimer(Some(hwnd), T_FINISH);
            finish_closing();
            LRESULT(0)
        }
        m if m == prefs::WM_PREFS => {
            if !prefs::get().start_menu {
                close();
            } else {
                with_start(|s| s.render());
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn start_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        m if m == nacre_platform::touch::WM_TABLET_GESTURE_STATUS => LRESULT(nacre_platform::touch::TABLET_DISABLE_FLAGS),
        WM_TIMER if wp.0 == T_MOMENTUM => {
            let keep = with_start(|s| {
                if let Some(step) = s.touch_scroll.step_momentum(s.dpi) {
                    let max_sc = (s.content_h - s.view_h).max(0.0);
                    let next = (s.gscroll + step).clamp(0.0, max_sc);
                    if (next - s.gscroll).abs() > 0.25 {
                        s.gscroll = next;
                        s.render();
                        return true;
                    }
                }
                false
            })
            .unwrap_or(false);
            if !keep {
                let _ = KillTimer(Some(hwnd), T_MOMENTUM);
            }
            LRESULT(0)
        }
        WM_CHAR => {
            let c = wp.0 as u32;
            if c >= 32 && c != 127 && !ctrl_down() {
                if let Some(ch) = char::from_u32(c) {
                    with_start(|s| {
                        s.confirm = None;
                        if s.query.chars().count() < 64 {
                            s.query.push(ch);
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
                let keep = with_start(|s| {
                    if s.confirm.take().is_some() {
                        s.render();
                        return true;
                    }
                    if !s.query.is_empty() {
                        s.query.clear();
                        s.rebuild();
                        s.render();
                        return true;
                    }
                    false
                })
                .unwrap_or(false);
                if !keep {
                    close();
                }
                return LRESULT(0);
            }
            if vk == VK_BACK.0 {
                with_start(|s| {
                    if ctrl_down() {
                        s.query.clear();
                    } else {
                        s.query.pop();
                    }
                    s.rebuild();
                    s.render();
                });
                return LRESULT(0);
            }
            if vk == VK_TAB.0 {
                with_start(|s| {
                    if s.query.trim().is_empty() {
                        let i = SECTIONS.iter().position(|&x| x == s.section).unwrap_or(0);
                        s.section = SECTIONS[(i + 1) % SECTIONS.len()];
                        s.rebuild();
                        s.render_with(StageAnim::Section);
                    }
                });
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 {
                let run = with_start(|s| s.activate_selected()).unwrap_or(Run::None);
                if run != Run::None {
                    close();
                    execute(run);
                }
                return LRESULT(0);
            }
            let (dx, dy) = match vk {
                x if x == VK_LEFT.0 => (-1, 0),
                x if x == VK_RIGHT.0 => (1, 0),
                x if x == VK_UP.0 => (0, -1),
                x if x == VK_DOWN.0 => (0, 1),
                _ => (0, 0),
            };
            if dx != 0 || dy != 0 {
                with_start(|s| s.move_sel(dx, dy));
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let _ = KillTimer(Some(hwnd), T_MOMENTUM);
            let delta = ((wp.0 >> 16) as i16) as f32 / 120.0;
            with_start(|s| {
                s.touch_scroll.cancel();
                if s.query.trim().is_empty() {
                    let max_sc = (s.content_h - s.view_h).max(0.0);
                    let next = (s.gscroll - delta * 56.0 * s.dpi).clamp(0.0, max_sc);
                    if (next - s.gscroll).abs() > 0.5 {
                        s.gscroll = next;
                        s.render();
                    }
                } else if !s.search_rows.is_empty() {
                    let step = if delta < 0.0 { 1 } else { -1 };
                    s.sel = (s.sel as i32 + step).clamp(0, s.search_rows.len() as i32 - 1) as usize;
                    s.render();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = KillTimer(Some(hwnd), T_MOMENTUM);
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            if nacre_platform::touch::is_touch_message() {
                let now_ms = windows::Win32::System::SystemInformation::GetTickCount64();
                let arm = with_start(|s| {
                    s.touch_scroll.cancel();
                    if s.query.trim().is_empty() && s.content_h > s.view_h + 1.0 {
                        s.touch_scroll.begin(x, y, s.gscroll, 1, now_ms);
                        return true;
                    }
                    false
                })
                .unwrap_or(false);
                if arm {
                    let _ = SetCapture(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            let is_touch = nacre_platform::touch::is_touch_message();
            let now_ms = windows::Win32::System::SystemInformation::GetTickCount64();
            with_start(|s| {
                if s.touch_scroll.is_active() {
                    if let Some(next) = s.touch_scroll.update(x, y, s.dpi, now_ms) {
                        let max_sc = (s.content_h - s.view_h).max(0.0);
                        let clamped = next.clamp(0.0, max_sc);
                        if (clamped - s.gscroll).abs() > 0.4 {
                            s.gscroll = clamped;
                            s.hover = None;
                            s.render();
                        }
                    }
                    return;
                }
                if is_touch {
                    return;
                }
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
                let mut changed = h != s.hover;
                s.hover = h;
                match h {
                    Some(Hit::Cell(i)) if s.sel != i => {
                        s.sel = i;
                        changed = true;
                    }
                    Some(Hit::SearchRow(i)) if s.sel != i => {
                        s.sel = i;
                        changed = true;
                    }
                    _ => {}
                }
                if changed {
                    s.render();
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE_START => {
            with_start(|s| {
                s.tracking = false;
                if s.hover.take().is_some() {
                    s.render();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let is_touch = nacre_platform::touch::is_touch_message();
            let now_ms = windows::Win32::System::SystemInformation::GetTickCount64();
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            let pan_done = with_start(|s| {
                if s.touch_scroll.is_active() {
                    let (was_pan, coast) = s.touch_scroll.end(now_ms, s.dpi);
                    if coast {
                        SetTimer(Some(hwnd), T_MOMENTUM, 16, None);
                    }
                    return was_pan;
                }
                false
            })
            .unwrap_or(false);
            if pan_done {
                return LRESULT(0);
            }
            let run = with_start(|s| {
                if is_touch {
                    s.hover = None;
                }
                let Some(h) = s.hits.iter().rfind(|(r, _)| hit(*r, x, y)).map(|(_, k)| *k) else { return Run::None };
                match h {
                    Hit::ClearQuery => {
                        s.query.clear();
                        s.rebuild();
                        s.render();
                        Run::None
                    }
                    Hit::Section(sec) => {
                        s.confirm = None;
                        if s.section != sec {
                            s.section = sec;
                            s.rebuild();
                            s.render_with(StageAnim::Section);
                        }
                        Run::None
                    }
                    Hit::Place(pl) => Run::Place(pl),
                    Hit::Cell(i) => s.grid_idxs.get(i).map(|&ai| Run::Open(s.apps[ai].path.clone())).unwrap_or(Run::None),
                    Hit::SearchRow(i) => {
                        s.sel = i;
                        s.activate_selected()
                    }
                    Hit::Profile => Run::Open("ms-settings:yourinfo".to_string()),
                    Hit::Power(pa) => {
                        if pa.question().is_some() {
                            s.confirm = Some(pa);
                            s.render();
                            Run::None
                        } else {
                            Run::Power(pa)
                        }
                    }
                    Hit::ConfirmNo => {
                        s.confirm = None;
                        s.render();
                        Run::None
                    }
                    Hit::ConfirmYes(pa) => Run::Power(pa),
                }
            })
            .unwrap_or(Run::None);
            if run != Run::None {
                close();
                execute(run);
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wp.0 & 0xFFFF) == 0 {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE_START, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        m if m == WM_CLOSE_START => {
            close();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
