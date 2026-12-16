use crate::popup::Popup;
use crate::{paths, prefs};
use nacre_core::display::Area;
use nacre_core::launchpad::{
    compute_grid, filter_apps, order_all_apps, page_count, page_slice, resolve_drag_page, rubber_band_x, GridMetrics,
};
use nacre_core::spotlight::Mode;
use nacre_core::symbols::{self, Sym};
use nacre_platform::apps::{self, App};
use nacre_platform::icons::{self, Bitmap, Worker};
use nacre_platform::text::{measure, render, render_face, Style, ICON_FACE};
use nacre_platform::wins::snapshot;
use nacre_platform::{launch, log, sys};
use nacre_ui::gfx::Gfx;
use nacre_ui::glass::{GlassParams, Tier};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Foundation::{IReference, PropertyValue, TimeSpan};
use windows::UI::Color;
use windows::UI::Composition::{
    AnimationDelayBehavior, CompositionDrawingSurface, CompositionEasingFunction, CompositionObject,
    CompositionStretch, Compositor, ContainerVisual, SpriteVisual,
};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_UP,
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

struct Ctl {
    hwnd: HWND,
    comp: Compositor,
}

struct TileSlot {
    page: usize,
    rect_on_page: Rect,
    app_idx: usize,
    cell_vis: ContainerVisual,
    bg_vis: SpriteVisual,
    icon_vis: SpriteVisual,
    ph_vis: ContainerVisual,
}

struct DragState {
    start_x: f32,
    start_y: f32,
    last_x: f32,
    last_t: Instant,
    vx: f32,
    origin_x: f32,
    active: bool,
}

struct WheelGesture {
    last_t: Instant,
    acc: f32,
    locked_dir: i8,
    low_abs: f32,
    step_t: Instant,
}

impl WheelGesture {
    fn new() -> Self {
        let now = Instant::now();
        Self { last_t: now, acc: 0.0, locked_dir: 0, low_abs: 0.0, step_t: now }
    }

    fn feed(&mut self, delta: f32, threshold: f32) -> i32 {
        let now = Instant::now();
        let gap_ms = now.duration_since(self.last_t).as_millis();
        self.last_t = now;
        let abs = delta.abs();
        let sign = if delta > 0.0 { 1i8 } else if delta < 0.0 { -1i8 } else { 0 };
        if sign == 0 {
            return 0;
        }
        // Reset lock after finger lift pause, direction reversal, or fresh acceleration spike after inertia decay
        if gap_ms > 135
            || (self.locked_dir != 0 && sign != self.locked_dir)
            || (self.locked_dir != 0
                && now.duration_since(self.step_t).as_millis() >= 145
                && abs > (self.low_abs * 1.75).max(18.0))
        {
            self.locked_dir = 0;
            self.acc = 0.0;
            self.low_abs = abs;
        } else if self.locked_dir != 0 {
            self.low_abs = self.low_abs.min(abs);
            return 0;
        }
        self.acc += delta;
        if self.acc.abs() >= threshold {
            let dir = if self.acc > 0.0 { 1 } else { -1 };
            self.locked_dir = dir as i8;
            self.acc = 0.0;
            self.low_abs = abs;
            self.step_t = now;
            dir
        } else {
            0
        }
    }
}

struct FullApps {
    popup: Popup,
    comp: Compositor,
    gfx: Gfx,
    grid_zoom: ContainerVisual,
    pages_track: ContainerVisual,
    search_layer: ContainerVisual,
    dots_layer: ContainerVisual,
    area: Area,
    dpi: f32,
    size: (f32, f32),
    metrics: GridMetrics,
    icon_px: i32,
    apps: Vec<App>,
    app_pairs: Vec<(String, String)>,
    ordered: Vec<usize>,
    filtered: Vec<usize>,
    tiles: Vec<TileSlot>,
    search_hits: Vec<(Rect, Hit)>,
    dot_hits: Vec<(Rect, Hit)>,
    page: usize,
    sel: usize,
    query: String,
    hover: Option<Hit>,
    tracking: bool,
    drag: Option<DragState>,
    vwheel: WheelGesture,
    hwheel: WheelGesture,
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
    (base as u64 * 100 / sp).clamp(40, 900) as u32
}

fn backdrop_glass(w: f32, h: f32) -> GlassParams {
    let s = prefs::get();
    let dim_a = (s.apps_dim.clamp(15, 85) as u32 * 255 / 100) as u8;
    let mut look = prefs::look(prefs::Role::Dark);
    look.blur_sigma = look.blur_sigma.max(32.0);
    look.tint = [dim_a, 10, 14, 24];
    let mut gp = prefs::apply(GlassParams::dark((w, h), 0.0), &look);
    // Borderless edge-to-edge fullscreen frosted glass: zero white rim stroke and zero top milky glare
    gp.radius = 0.0;
    gp.rim = Color { A: 0, R: 0, G: 0, B: 0 };
    gp.highlight = 0.0;
    gp.liquify = false;
    gp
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
    finish_closing();
    match create(&comp, area) {
        Ok(mut w) => {
            w.rebuild_data();
            w.rebuild_scene();
            w.prewarm_first_page(26);
            w.prepare_open_pose();

            let hwnd = w.popup.hwnd;
            let root = w.popup.root().clone();
            let grid_zoom = w.grid_zoom.clone();
            let search_layer = w.search_layer.clone();
            let dots_layer = w.dots_layer.clone();
            let (pw, ph) = w.size;
            let dpi = w.dpi;

            FS_OPEN.store(true, Ordering::Relaxed);
            LP.with(|c| *c.borrow_mut() = Some(w));
            crate::dock::recheck_visibility();
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(Some(hwnd));
            }
            crate::topmost::request_raise();
            animate_open(&comp, &root, &grid_zoom, &search_layer, &dots_layer, pw, ph, dpi);

            let h = LP_CTL.load(Ordering::Relaxed);
            if h != 0 {
                apps::refresh(move || unsafe {
                    let _ = PostMessageW(Some(HWND(h as *mut _)), WM_APPS, WPARAM(0), LPARAM(0));
                });
            }
        }
        Err(e) => log::line("Apps", &format!("gagal buka layar penuh: {e}")),
    }
}

fn animate_open(
    comp: &Compositor,
    root: &ContainerVisual,
    grid_zoom: &ContainerVisual,
    search_layer: &ContainerVisual,
    dots_layer: &ContainerVisual,
    w: f32,
    h: f32,
    dpi: f32,
) {
    if prefs::get().reduce_motion || !prefs::get().anim {
        let _ = root.SetOpacity(1.0);
        let _ = grid_zoom.SetOpacity(1.0);
        let _ = grid_zoom.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
        let _ = search_layer.SetOpacity(1.0);
        let _ = search_layer.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        let _ = dots_layer.SetOpacity(1.0);
        let _ = dots_layer.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        return;
    }

    let bg_ms = apps_ms(270);
    let zoom_ms = apps_ms(380);
    let grid_fade_ms = apps_ms(220);
    let chrome_ms = apps_ms(310);
    let warmup = TimeSpan { Duration: 10 * 10_000 }; // 10ms VSync align so Frame 0 DWM shader attach never drops frames

    let go = || -> windows_core::Result<()> {
        grid_zoom.SetCenterPoint(Vector3 { X: w / 2.0, Y: h / 2.0, Z: 0.0 })?;
        // Apple macOS Launchpad critically-damped deceleration curves
        let macos_zoom: CompositionEasingFunction =
            comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.19, Y: 1.0 }, Vector2 { X: 0.22, Y: 1.0 })?.cast()?;
        let silk_out: CompositionEasingFunction =
            comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.22, Y: 1.0 }, Vector2 { X: 0.36, Y: 1.0 })?.cast()?;

        let bg_o = comp.CreateScalarKeyFrameAnimation()?;
        bg_o.InsertKeyFrame(0.0, 0.0)?;
        bg_o.InsertKeyFrameWithEasingFunction(1.0, 1.0, &silk_out)?;
        bg_o.SetDuration(TimeSpan { Duration: bg_ms as i64 * 10_000 })?;
        bg_o.SetDelayTime(warmup)?;
        bg_o.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        root.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Opacity"), &bg_o)?;

        let go_anim = comp.CreateScalarKeyFrameAnimation()?;
        go_anim.InsertKeyFrame(0.0, 0.0)?;
        go_anim.InsertKeyFrameWithEasingFunction(1.0, 1.0, &silk_out)?;
        go_anim.SetDuration(TimeSpan { Duration: grid_fade_ms as i64 * 10_000 })?;
        go_anim.SetDelayTime(warmup)?;
        go_anim.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        grid_zoom.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Opacity"), &go_anim)?;

        let gs = comp.CreateVector3KeyFrameAnimation()?;
        gs.InsertKeyFrame(0.0, Vector3 { X: 1.16, Y: 1.16, Z: 1.0 })?;
        gs.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 1.0, Y: 1.0, Z: 1.0 }, &macos_zoom)?;
        gs.SetDuration(TimeSpan { Duration: zoom_ms as i64 * 10_000 })?;
        gs.SetDelayTime(warmup)?;
        gs.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        grid_zoom.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Scale"), &gs)?;

        let cdur = TimeSpan { Duration: chrome_ms as i64 * 10_000 };
        let so = comp.CreateScalarKeyFrameAnimation()?;
        so.InsertKeyFrame(0.0, 0.0)?;
        so.InsertKeyFrameWithEasingFunction(1.0, 1.0, &silk_out)?;
        so.SetDuration(cdur)?;
        so.SetDelayTime(warmup)?;
        so.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        search_layer.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Opacity"), &so)?;

        let sy = comp.CreateVector3KeyFrameAnimation()?;
        sy.InsertKeyFrame(0.0, Vector3 { X: 0.0, Y: -10.0 * dpi, Z: 0.0 })?;
        sy.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 0.0, Y: 0.0, Z: 0.0 }, &macos_zoom)?;
        sy.SetDuration(cdur)?;
        sy.SetDelayTime(warmup)?;
        sy.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        search_layer.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Offset"), &sy)?;

        let do_anim = comp.CreateScalarKeyFrameAnimation()?;
        do_anim.InsertKeyFrame(0.0, 0.0)?;
        do_anim.InsertKeyFrameWithEasingFunction(1.0, 1.0, &silk_out)?;
        do_anim.SetDuration(cdur)?;
        do_anim.SetDelayTime(warmup)?;
        do_anim.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        dots_layer.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Opacity"), &do_anim)?;

        let dy = comp.CreateVector3KeyFrameAnimation()?;
        dy.InsertKeyFrame(0.0, Vector3 { X: 0.0, Y: 8.0 * dpi, Z: 0.0 })?;
        dy.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 0.0, Y: 0.0, Z: 0.0 }, &macos_zoom)?;
        dy.SetDuration(cdur)?;
        dy.SetDelayTime(warmup)?;
        dy.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        dots_layer.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Offset"), &dy)
    };
    if go().is_err() {
        let _ = root.SetOpacity(1.0);
        let _ = grid_zoom.SetOpacity(1.0);
        let _ = grid_zoom.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
        let _ = search_layer.SetOpacity(1.0);
        let _ = search_layer.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
        let _ = dots_layer.SetOpacity(1.0);
        let _ = dots_layer.SetOffset(Vector3 { X: 0.0, Y: 0.0, Z: 0.0 });
    }
}

pub fn close() {
    let s = LP.with(|c| c.borrow_mut().take());
    FS_OPEN.store(false, Ordering::Relaxed);
    if let Some(s) = s {
        unsafe {
            let _ = ReleaseCapture();
        }
        crate::dock::recheck_visibility();
        finish_closing();
        if prefs::get().reduce_motion || !prefs::get().anim {
            let h = s.popup.hwnd;
            drop(s);
            unsafe {
                let _ = DestroyWindow(h);
            }
            sys::trim_later(3000);
            return;
        }
        let close_ms = apps_ms(235);
        let fade_ms = (close_ms * 82 / 100).max(60);
        let go = || -> windows_core::Result<()> {
            let (w, h) = s.size;
            s.grid_zoom.SetCenterPoint(Vector3 { X: w / 2.0, Y: h / 2.0, Z: 0.0 })?;
            let ease_out: CompositionEasingFunction =
                s.comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.32, Y: 0.0 }, Vector2 { X: 0.15, Y: 1.0 })?.cast()?;

            let gs = s.comp.CreateVector3KeyFrameAnimation()?;
            gs.InsertKeyFrame(0.0, Vector3 { X: 1.0, Y: 1.0, Z: 1.0 })?;
            gs.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: 1.13, Y: 1.13, Z: 1.0 }, &ease_out)?;
            gs.SetDuration(TimeSpan { Duration: close_ms as i64 * 10_000 })?;
            s.grid_zoom.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Scale"), &gs)?;

            let fdur = TimeSpan { Duration: fade_ms as i64 * 10_000 };
            for vis in [&s.grid_zoom, &s.search_layer, &s.dots_layer] {
                let fo = s.comp.CreateScalarKeyFrameAnimation()?;
                fo.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease_out)?;
                fo.SetDuration(fdur)?;
                vis.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Opacity"), &fo)?;
            }

            let ro = s.comp.CreateScalarKeyFrameAnimation()?;
            ro.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease_out)?;
            ro.SetDuration(TimeSpan { Duration: close_ms as i64 * 10_000 })?;
            s.popup.root().cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Opacity"), &ro)
        };
        if go().is_err() {
            let _ = s.popup.root().SetOpacity(0.0);
        }
        CLOSING.with(|c| *c.borrow_mut() = Some(s));
        let ctl = CTL.with(|c| c.borrow().as_ref().map(|c| c.hwnd));
        if let Some(ch) = ctl {
            unsafe {
                SetTimer(Some(ch), T_FINISH, close_ms + 35, None);
            }
        }
    }
}

fn close_now() {
    FS_OPEN.store(false, Ordering::Relaxed);
    if let Some(s) = LP.with(|c| c.borrow_mut().take()) {
        unsafe {
            let _ = ReleaseCapture();
        }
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
        sys::trim_later(3000);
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

    let gp = backdrop_glass(ww as f32, wh as f32);
    let mut popup = Popup::new_with(comp, w!("BreezeOSApps"), Some(lp_proc), WINDOW_EX_STYLE(0), gp, true)?;
    snapshot::borderless_fullscreen(popup.hwnd.0 as isize);
    let tier = {
        let c = sys::conditions();
        if !c.transparency || c.battery_saver || c.remote_session { Tier::Solid } else { Tier::Full }
    };
    let _ = popup.panel.set_tier(tier);
    popup.set_rect(mon.area.x, mon.area.y, ww, wh)?;
    popup.panel.set_radius(0.0)?;
    popup.panel.set_params(gp)?;

    let kids = popup.content.Children()?;
    let grid_zoom = comp.CreateContainerVisual()?;
    grid_zoom.SetSize(Vector2 { X: ww as f32, Y: wh as f32 })?;
    let pages_track = comp.CreateContainerVisual()?;
    pages_track.SetSize(Vector2 { X: ww as f32, Y: wh as f32 })?;
    grid_zoom.Children()?.InsertAtTop(&pages_track)?;

    let search_layer = comp.CreateContainerVisual()?;
    search_layer.SetSize(Vector2 { X: ww as f32, Y: wh as f32 })?;
    let dots_layer = comp.CreateContainerVisual()?;
    dots_layer.SetSize(Vector2 { X: ww as f32, Y: wh as f32 })?;

    kids.InsertAtTop(&grid_zoom)?;
    kids.InsertAtTop(&search_layer)?;
    kids.InsertAtTop(&dots_layer)?;

    let dock_top_local = if s.dock_enabled {
        crate::dock::card_rect_on(mon.area)
            .map(|r| (r.1 - mon.area.y) as f32)
            .unwrap_or_else(|| wh as f32 - (s.dock_margin as f32 + s.dock_size as f32 + 30.0) * dpi)
    } else {
        wh as f32 - 20.0 * dpi
    };
    let metrics = compute_grid(ww as f32, wh as f32, dpi, s.apps_icon_size, dock_top_local);
    // Crisp native physical-DPI icon resolution (~55% less VRAM than 1.5x oversampling, 2.2x faster decode)
    let icon_px = ((s.apps_icon_size.clamp(52, 92) as f32 * dpi * 1.12).round() as i32).clamp(64, 136);

    let ctl_h = LP_CTL.load(Ordering::Relaxed);
    let worker = icons::spawn_workers(icon_px, 3, move || {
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
        grid_zoom,
        pages_track,
        search_layer,
        dots_layer,
        area: mon.area,
        dpi,
        size: (ww as f32, wh as f32),
        metrics,
        icon_px,
        apps,
        app_pairs,
        ordered,
        filtered: Vec::new(),
        tiles: Vec::new(),
        search_hits: Vec::new(),
        dot_hits: Vec::new(),
        page: 0,
        sel: 0,
        query: String::new(),
        hover: None,
        tracking: false,
        drag: None,
        vwheel: WheelGesture::new(),
        hwheel: WheelGesture::new(),
        worker,
        requested: HashSet::new(),
        icon_cache: HashMap::new(),
        text_cache: HashMap::new(),
    }))
}

impl FullApps {
    fn prepare_open_pose(&self) {
        if prefs::get().reduce_motion || !prefs::get().anim {
            return;
        }
        let (w, h) = self.size;
        let _ = self.popup.root().SetOpacity(0.0);
        let _ = self.grid_zoom.SetCenterPoint(Vector3 { X: w / 2.0, Y: h / 2.0, Z: 0.0 });
        let _ = self.grid_zoom.SetScale(Vector3 { X: 1.16, Y: 1.16, Z: 1.0 });
        let _ = self.grid_zoom.SetOpacity(0.0);
        let _ = self.search_layer.SetOpacity(0.0);
        let _ = self.search_layer.SetOffset(Vector3 { X: 0.0, Y: -10.0 * self.dpi, Z: 0.0 });
        let _ = self.dots_layer.SetOpacity(0.0);
        let _ = self.dots_layer.SetOffset(Vector3 { X: 0.0, Y: 8.0 * self.dpi, Z: 0.0 });
    }

    fn rebuild_data(&mut self) {
        self.filtered = filter_apps(&self.query, &self.app_pairs, &self.ordered);
        let pages = page_count(self.filtered.len(), self.metrics.per_page);
        if self.page >= pages {
            self.page = pages.saturating_sub(1);
        }
        if self.sel >= self.filtered.len() {
            self.sel = 0;
        }
    }

    fn decode_icon_bmp(&self, path: &str, mut b: Bitmap) -> Option<CompositionDrawingSurface> {
        let p = prefs::get();
        let dark = prefs::icon_dark();
        if !icons::is_themed(path) {
            b.bgra = if b.w == b.h {
                nacre_core::iconplate::render_icon(&b.bgra, b.w, p.dock_plates, p.icon_style, p.icon_tint, dark)
            } else {
                nacre_core::iconplate::style_icon_v(&b.bgra, p.icon_style, p.icon_tint, dark)
            };
        }
        self.gfx.surface_from_bgra(b.w, b.h, &b.bgra).ok()
    }

    fn attach_icon_in_place(&mut self, path: &str, surf: Option<CompositionDrawingSurface>, fade: bool) {
        if self.icon_cache.len() >= 512 {
            self.icon_cache.clear();
            self.requested.clear();
        }
        self.icon_cache.insert(path.to_string(), surf.clone());
        let Some(sf) = surf else { return };

        let animate = fade && !prefs::get().reduce_motion && prefs::get().anim;
        for slot in &self.tiles {
            if self.apps[slot.app_idx].path == path {
                if let Ok(brush) = self.comp.CreateSurfaceBrushWithSurface(&sf) {
                    let _ = brush.SetStretch(CompositionStretch::Uniform);
                    let _ = slot.icon_vis.SetBrush(&brush);
                    let _ = slot.ph_vis.SetOpacity(0.0);
                    if animate && slot.page == self.page {
                        let _ = crate::motion::scalar(&self.comp, &slot.icon_vis, "Opacity", 0.0, 1.0, 130);
                    } else {
                        let _ = slot.icon_vis.SetOpacity(1.0);
                    }
                }
            }
        }
    }

    fn prewarm_first_page(&mut self, budget_ms: u64) {
        let start = Instant::now();
        let first_end = self.filtered.len().min(self.metrics.per_page);
        let mut missing_p0 = 0usize;
        for gi in 0..first_end {
            let p = &self.apps[self.filtered[gi]].path;
            if !self.icon_cache.contains_key(p) {
                missing_p0 += 1;
            }
        }
        while missing_p0 > 0 && start.elapsed() < Duration::from_millis(budget_ms) {
            let remain = Duration::from_millis(budget_ms).saturating_sub(start.elapsed()).min(Duration::from_millis(4));
            match self.worker.results.recv_timeout(remain) {
                Ok((path, bmp)) => {
                    let surf = bmp.and_then(|b| self.decode_icon_bmp(&path, b));
                    let on_p0 = (0..first_end).any(|gi| self.apps[self.filtered[gi]].path == path);
                    if on_p0 && missing_p0 > 0 {
                        missing_p0 -= 1;
                    }
                    self.attach_icon_in_place(&path, surf, false);
                }
                Err(_) => break,
            }
        }
    }

    fn drain_worker(&mut self) {
        while let Ok((path, bmp)) = self.worker.results.try_recv() {
            let surf = bmp.and_then(|b| self.decode_icon_bmp(&path, b));
            self.attach_icon_in_place(&path, surf, true);
        }
    }

    fn cached_or_queue_icon(&mut self, path: &str) -> Option<CompositionDrawingSurface> {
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

    fn make_rect(&self, parent: &ContainerVisual, r: Rect, radius: f32, c: Color, op: f32) -> Option<SpriteVisual> {
        let go = || -> windows_core::Result<SpriteVisual> {
            let v = self.comp.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: r.2.max(0.0), Y: r.3.max(0.0) })?;
            v.SetOffset(Vector3 { X: r.0, Y: r.1, Z: 0.0 })?;
            v.SetBrush(&self.comp.CreateColorBrushWithColor(c)?)?;
            v.SetOpacity(op)?;
            if radius > 0.0 {
                let g = self.comp.CreateRoundedRectangleGeometry()?;
                g.SetSize(Vector2 { X: r.2.max(0.0), Y: r.3.max(0.0) })?;
                g.SetCornerRadius(Vector2 { X: radius, Y: radius })?;
                let clip = self.comp.CreateGeometricClip()?;
                clip.SetGeometry(&g)?;
                v.SetClip(&clip)?;
            }
            parent.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        go().ok()
    }

    fn rect(&self, parent: &ContainerVisual, r: Rect, radius: f32, c: Color) {
        let _ = self.make_rect(parent, r, radius, c, 1.0);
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
                if self.text_cache.len() > 260 {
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

    fn rebuild_scene(&mut self) {
        self.render_search_bar();
        self.rebuild_grid();
        self.render_dots();
    }

    fn render_search_bar(&mut self) {
        let layer = self.search_layer.clone();
        if let Ok(k) = layer.Children() {
            let _ = k.RemoveAll();
        }
        self.search_hits.clear();

        let d = self.dpi;
        let w = self.size.0;
        let m = self.metrics;
        let acc = prefs::accent_c(255);
        let fg: [u8; 3] = [248, 250, 255];

        let typing = !self.query.is_empty();
        let pill_w = (if typing { 344.0 } else { 294.0 } * d).min(w - 48.0 * d);
        let pill_r = m.search_h / 2.0;
        let sr: Rect = ((w - pill_w) / 2.0, m.search_y, pill_w, m.search_h);

        let rim = if typing { prefs::accent_c(170) } else { Color { A: 68, R: 255, G: 255, B: 255 } };
        self.rect(&layer, sr, pill_r, rim);
        self.rect(
            &layer,
            (sr.0 + 1.0 * d, sr.1 + 1.0 * d, sr.2 - 2.0 * d, sr.3 - 2.0 * d),
            pill_r - 1.0 * d,
            Color { A: 58, R: 22, G: 26, B: 38 },
        );
        self.search_hits.push((sr, Hit::SearchBox));

        let scy = sr.1 + sr.3 / 2.0;
        let spx = (13.6 * d).round() as i32;
        if !typing {
            let label = prefs::tr("Search Applications");
            let lw = (measure(label, &Style { px: spx, weight: 400 }).0 as f32 + 2.0).min(pill_w - 86.0 * d);
            let group_w = 18.0 * d + lw;
            let gx = sr.0 + (sr.2 - 28.0 * d - group_w) / 2.0;
            self.sym(&layer, Sym::Search, gx + 7.0 * d, scy, 14.5 * d, fg, 0.78);
            self.text(&layer, label, gx + 20.0 * d, scy, spx, 400, fg, 0.78, lw + 4.0);

            let mr: Rect = (sr.0 + sr.2 - 30.0 * d, scy - 11.5 * d, 23.0 * d, 23.0 * d);
            let mhov = self.hover == Some(Hit::SettingsBtn);
            self.rect(&layer, mr, 11.5 * d, Color { A: if mhov { 68 } else { 32 }, R: 255, G: 255, B: 255 });
            self.glyph(&layer, "\u{E712}", mr.0 + 11.5 * d, scy, 11.0 * d, fg, 0.88);
            self.search_hits.push((mr, Hit::SettingsBtn));
        } else {
            self.sym(&layer, Sym::Search, sr.0 + 20.0 * d, scy, 14.5 * d, [acc.R, acc.G, acc.B], 1.0);
            let q = self.query.clone();
            let max_qw = sr.2 - 76.0 * d;
            let _ = self.text(&layer, &q, sr.0 + 36.0 * d, scy, spx, 500, fg, 1.0, max_qw);
            let caret_w = (measure(&q, &Style { px: spx, weight: 500 }).0 as f32).min(max_qw);
            self.rect(&layer, (sr.0 + 36.0 * d + caret_w + 0.5 * d, scy - 8.0 * d, (2.0 * d).max(1.5), 16.0 * d), 1.0 * d, acc);

            let cr: Rect = (sr.0 + sr.2 - 30.0 * d, scy - 11.5 * d, 23.0 * d, 23.0 * d);
            let chov = self.hover == Some(Hit::ClearQuery);
            self.rect(&layer, cr, 11.5 * d, Color { A: if chov { 68 } else { 34 }, R: 255, G: 255, B: 255 });
            self.glyph(&layer, "\u{E711}", cr.0 + 11.5 * d, scy, 10.0 * d, fg, 0.9);
            self.search_hits.push((cr, Hit::ClearQuery));
        }
    }

    fn rebuild_grid(&mut self) {
        let track = self.pages_track.clone();
        if let Ok(obj) = track.cast::<CompositionObject>() {
            let _ = obj.StopAnimation(&HSTRING::from("Offset.X"));
        }
        if let Ok(k) = track.Children() {
            let _ = k.RemoveAll();
        }
        self.tiles.clear();

        let d = self.dpi;
        let (w, h) = self.size;
        let m = self.metrics;
        let fg: [u8; 3] = [248, 250, 255];
        let typing = !self.query.is_empty();
        let pages = page_count(self.filtered.len(), m.per_page);
        let _ = track.SetSize(Vector2 { X: w * pages.max(1) as f32, Y: h });
        let _ = track.SetOffset(Vector3 { X: -(self.page as f32) * w, Y: 0.0, Z: 0.0 });

        if self.filtered.is_empty() {
            if let Ok(empty_vis) = self.comp.CreateContainerVisual() {
                let _ = empty_vis.SetSize(Vector2 { X: w, Y: h });
                let _ = track.Children().and_then(|k| k.InsertAtTop(&empty_vis));
                let cy = m.grid_top + m.grid_h * 0.44;
                self.sym(&empty_vis, Sym::Search, w / 2.0, cy - 16.0 * d, 32.0 * d, fg, 0.36);
                self.text_center_shadow(&empty_vis, prefs::tr("No matching items"), w / 2.0, cy + 20.0 * d, (15.0 * d).round() as i32, 500, 0.72, w * 0.6);
            }
            return;
        }

        let ic_dp = prefs::get().apps_icon_size.clamp(52, 92) as f32 * d;

        // Build all pages side-by-side on pages_track (Page 0 first so its icons are queued first!)
        for p in 0..pages {
            let Ok(page_vis) = self.comp.CreateContainerVisual() else { continue };
            let _ = page_vis.SetSize(Vector2 { X: w, Y: h });
            let _ = page_vis.SetOffset(Vector3 { X: p as f32 * w, Y: 0.0, Z: 0.0 });
            let _ = track.Children().and_then(|k| k.InsertAtTop(&page_vis));

            let range = page_slice(self.filtered.len(), p, m.per_page);
            let slice: Vec<(usize, usize)> = range.map(|idx| (idx, self.filtered[idx])).collect();

            for (local_i, (global_i, app_i)) in slice.into_iter().enumerate() {
                let (col, row) = (local_i % m.cols, local_i / m.cols);
                let cx = m.pad_x + col as f32 * m.cell_w;
                let cy = m.grid_top + row as f32 * m.cell_h;
                let tile_w = (ic_dp + 44.0 * d).min(m.cell_w - 8.0 * d);
                let tile_h = (ic_dp + 42.0 * d).min(m.cell_h - 4.0 * d);
                let tr: Rect = (cx + (m.cell_w - tile_w) / 2.0, cy + (m.cell_h - tile_h) / 2.0, tile_w, tile_h);

                let Ok(cell_vis) = self.comp.CreateContainerVisual() else { continue };
                let _ = cell_vis.SetOffset(Vector3 { X: tr.0, Y: tr.1, Z: 0.0 });
                let _ = cell_vis.SetSize(Vector2 { X: tr.2, Y: tr.3 });
                let _ = cell_vis.SetCenterPoint(Vector3 { X: tr.2 / 2.0, Y: tr.3 / 2.0, Z: 0.0 });
                let _ = page_vis.Children().and_then(|k| k.InsertAtTop(&cell_vis));

                let selected = typing && global_i == self.sel;
                let bg_color = if selected { prefs::accent_c(62) } else { Color { A: 28, R: 255, G: 255, B: 255 } };
                let Some(bg_vis) = self.make_rect(&cell_vis, (0.0, 0.0, tr.2, tr.3), 20.0 * d, bg_color, if selected { 1.0 } else { 0.0 }) else {
                    continue;
                };

                let ix = (tr.2 - ic_dp) / 2.0;
                let iy = 8.0 * d;
                let path = self.apps[app_i].path.clone();
                let name = self.apps[app_i].name.clone();
                let cached = self.cached_or_queue_icon(&path);

                let Ok(ph_vis) = self.comp.CreateContainerVisual() else { continue };
                let _ = ph_vis.SetOpacity(if cached.is_some() { 0.0 } else { 1.0 });
                let _ = cell_vis.Children().and_then(|k| k.InsertAtTop(&ph_vis));
                self.rect(&ph_vis, (ix, iy, ic_dp, ic_dp), ic_dp * 0.225, Color { A: 32, R: 255, G: 255, B: 255 });
                let ch = name.chars().next().unwrap_or('•').to_uppercase().to_string();
                self.text_center_shadow(&ph_vis, &ch, ix + ic_dp / 2.0, iy + ic_dp / 2.0, (ic_dp * 0.36).round() as i32, 600, 0.62, ic_dp);

                let Ok(icon_vis) = self.comp.CreateSpriteVisual() else { continue };
                let _ = icon_vis.SetSize(Vector2 { X: ic_dp, Y: ic_dp });
                let _ = icon_vis.SetOffset(Vector3 { X: ix, Y: iy, Z: 0.0 });
                if let Some(sf) = cached {
                    if let Ok(b) = self.comp.CreateSurfaceBrushWithSurface(&sf) {
                        let _ = b.SetStretch(CompositionStretch::Uniform);
                        let _ = icon_vis.SetBrush(&b);
                    }
                    let _ = icon_vis.SetOpacity(1.0);
                } else {
                    let _ = icon_vis.SetOpacity(0.0);
                }
                let _ = cell_vis.Children().and_then(|k| k.InsertAtTop(&icon_vis));

                self.text_center_shadow(
                    &cell_vis,
                    &name,
                    tr.2 / 2.0,
                    iy + ic_dp + 16.0 * d,
                    (12.6 * d).round() as i32,
                    500,
                    0.96,
                    m.cell_w - 14.0 * d,
                );

                self.tiles.push(TileSlot {
                    page: p,
                    rect_on_page: tr,
                    app_idx: app_i,
                    cell_vis,
                    bg_vis,
                    icon_vis,
                    ph_vis,
                });
            }
        }
    }

    fn render_dots(&mut self) {
        let layer = self.dots_layer.clone();
        if let Ok(k) = layer.Children() {
            let _ = k.RemoveAll();
        }
        self.dot_hits.clear();

        let d = self.dpi;
        let w = self.size.0;
        let m = self.metrics;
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
                self.rect(&layer, (dx - sz / 2.0, m.dots_cy - sz / 2.0, sz, sz), sz / 2.0, Color { A: a, R: 255, G: 255, B: 255 });
                self.dot_hits.push(((dx - step / 2.0, m.dots_cy - 12.0 * d, step, 24.0 * d), Hit::Dot(p)));
            }
        }
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some((_, k)) = self.search_hits.iter().rfind(|(r, _)| hit(*r, x, y)) {
            return Some(*k);
        }
        if let Some((_, k)) = self.dot_hits.iter().rfind(|(r, _)| hit(*r, x, y)) {
            return Some(*k);
        }
        for (gi, slot) in self.tiles.iter().enumerate() {
            if slot.page == self.page && hit(slot.rect_on_page, x, y) {
                return Some(Hit::Cell(gi));
            }
        }
        None
    }

    fn update_tile_visual(&self, gi: usize, hovered: bool, selected: bool) {
        let Some(slot) = self.tiles.get(gi) else { return };
        let bg_col = if selected { prefs::accent_c(62) } else { Color { A: 28, R: 255, G: 255, B: 255 } };
        if let Ok(brush) = self.comp.CreateColorBrushWithColor(bg_col) {
            let _ = slot.bg_vis.SetBrush(&brush);
        }
        let target_scale = if hovered { 1.06 } else { 1.0 };
        let target_bg_op = if hovered || selected { 1.0 } else { 0.0 };
        if prefs::get().reduce_motion || !prefs::get().anim {
            let _ = slot.cell_vis.SetScale(Vector3 { X: target_scale, Y: target_scale, Z: 1.0 });
            let _ = slot.bg_vis.SetOpacity(target_bg_op);
            return;
        }
        let go = || -> windows_core::Result<()> {
            let ease: CompositionEasingFunction =
                self.comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.22, Y: 1.0 }, Vector2 { X: 0.36, Y: 1.0 })?.cast()?;
            let s = self.comp.CreateVector3KeyFrameAnimation()?;
            s.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: target_scale, Y: target_scale, Z: 1.0 }, &ease)?;
            s.SetDuration(TimeSpan { Duration: 165 * 10_000 })?;
            slot.cell_vis.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Scale"), &s)?;

            let o = self.comp.CreateScalarKeyFrameAnimation()?;
            o.InsertKeyFrameWithEasingFunction(1.0, target_bg_op, &ease)?;
            o.SetDuration(TimeSpan { Duration: 135 * 10_000 })?;
            slot.bg_vis.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Opacity"), &o)
        };
        if go().is_err() {
            let _ = slot.cell_vis.SetScale(Vector3 { X: target_scale, Y: target_scale, Z: 1.0 });
            let _ = slot.bg_vis.SetOpacity(target_bg_op);
        }
    }

    fn set_hover(&mut self, next: Option<Hit>) {
        if self.hover == next {
            return;
        }
        let prev = self.hover;
        self.hover = next;
        let typing = !self.query.is_empty();

        if let Some(Hit::Cell(old_i)) = prev {
            self.update_tile_visual(old_i, false, typing && old_i == self.sel);
        }
        if let Some(Hit::Cell(new_i)) = next {
            if !typing {
                self.sel = new_i;
            }
            self.update_tile_visual(new_i, true, typing && new_i == self.sel);
        }

        let search_btn_changed = matches!(prev, Some(Hit::SettingsBtn | Hit::ClearQuery))
            || matches!(next, Some(Hit::SettingsBtn | Hit::ClearQuery));
        if search_btn_changed {
            self.render_search_bar();
        }

        let dot_changed = matches!(prev, Some(Hit::Dot(_))) || matches!(next, Some(Hit::Dot(_)));
        if dot_changed {
            self.render_dots();
        }
    }

    fn set_selected(&mut self, next_sel: usize) {
        if self.sel == next_sel {
            return;
        }
        let old_sel = self.sel;
        self.sel = next_sel;
        let typing = !self.query.is_empty();
        if typing {
            self.update_tile_visual(old_sel, self.hover == Some(Hit::Cell(old_sel)), false);
            self.update_tile_visual(next_sel, self.hover == Some(Hit::Cell(next_sel)), true);
        }
    }

    fn spring_to_page(&mut self, target_page: usize) {
        let pages = page_count(self.filtered.len(), self.metrics.per_page);
        let next = target_page.min(pages.saturating_sub(1));
        let page_changed = next != self.page;
        self.page = next;
        if page_changed {
            self.set_hover(None);
            if self.query.is_empty() {
                self.sel = next * self.metrics.per_page;
            }
            self.render_dots();
        }

        let target_x = -(next as f32) * self.size.0;
        if prefs::get().reduce_motion || !prefs::get().anim {
            if let Ok(obj) = self.pages_track.cast::<CompositionObject>() {
                let _ = obj.StopAnimation(&HSTRING::from("Offset.X"));
            }
            let _ = self.pages_track.SetOffset(Vector3 { X: target_x, Y: 0.0, Z: 0.0 });
            return;
        }

        // Critically-damped GPU SpringScalarAnimation automatically preserves current sub-pixel Offset.X & momentum!
        let period = apps_ms(52).clamp(28, 95);
        let go = || -> windows_core::Result<()> {
            let a = self.comp.CreateSpringScalarAnimation()?;
            a.SetDampingRatio(0.96)?;
            a.SetPeriod(TimeSpan { Duration: period as i64 * 10_000 })?;
            a.SetFinalValue(&PropertyValue::CreateSingle(target_x)?.cast::<IReference<f32>>()?)?;
            self.pages_track.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Offset.X"), &a)
        };
        if go().is_err() {
            let _ = self.pages_track.SetOffset(Vector3 { X: target_x, Y: 0.0, Z: 0.0 });
        }
    }

    fn step_page(&mut self, delta: i32) {
        let pages = page_count(self.filtered.len(), self.metrics.per_page);
        if pages <= 1 || delta == 0 {
            return;
        }
        let next = (self.page as i32 + delta).clamp(0, pages as i32 - 1) as usize;
        if next != self.page {
            self.spring_to_page(next);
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
                let fresh = apps::snapshot();
                let fresh_pairs: Vec<(String, String)> = fresh.iter().map(|a| (a.name.clone(), a.path.clone())).collect();
                // Skip full scene rebuild if app list did not actually change (prevents mid-open animation hitch!)
                if fresh_pairs != s.app_pairs {
                    s.apps = fresh;
                    s.app_pairs = fresh_pairs;
                    s.ordered = order_all_apps(&s.app_pairs, &load_pin_paths());
                    s.rebuild_data();
                    s.rebuild_scene();
                }
            });
            LRESULT(0)
        }
        WM_ICON_READY => {
            SetTimer(Some(hwnd), T_DRAIN_ICONS, 14, None);
            LRESULT(0)
        }
        WM_TIMER if wp.0 == T_DRAIN_ICONS => {
            let _ = KillTimer(Some(hwnd), T_DRAIN_ICONS);
            with_lp(|s| s.drain_worker());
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
                with_lp(|s| {
                    let (w, h) = s.size;
                    let _ = s.popup.panel.set_params(backdrop_glass(w, h));
                    let dock_top_local = if prefs::get().dock_enabled {
                        crate::dock::card_rect_on(s.area)
                            .map(|r| (r.1 - s.area.y) as f32)
                            .unwrap_or_else(|| h - (prefs::get().dock_margin as f32 + prefs::get().dock_size as f32 + 30.0) * s.dpi)
                    } else {
                        h - 20.0 * s.dpi
                    };
                    s.metrics = compute_grid(w, h, s.dpi, prefs::get().apps_icon_size, dock_top_local);
                    s.rebuild_data();
                    s.rebuild_scene();
                });
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn lp_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        m if m == nacre_platform::touch::WM_TABLET_GESTURE_STATUS => LRESULT(nacre_platform::touch::TABLET_DISABLE_FLAGS),
        WM_NCHITTEST => {
            if !FS_OPEN.load(Ordering::Relaxed) {
                return LRESULT(HTTRANSPARENT as isize);
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_CHAR => {
            let c = wp.0 as u32;
            if c >= 32 && c != 127 && !ctrl_down() {
                if let Some(ch) = char::from_u32(c) {
                    with_lp(|s| {
                        if s.query.chars().count() < 64 {
                            s.query.push(ch);
                            s.page = 0;
                            s.sel = 0;
                            s.hover = None;
                            s.rebuild_data();
                            s.rebuild_scene();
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
                        s.sel = 0;
                        s.hover = None;
                        s.rebuild_data();
                        s.rebuild_scene();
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
                    if !s.query.is_empty() {
                        if ctrl_down() {
                            s.query.clear();
                        } else {
                            s.query.pop();
                        }
                        s.page = 0;
                        s.sel = 0;
                        s.hover = None;
                        s.rebuild_data();
                        s.rebuild_scene();
                    }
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
                        s.set_selected(next);
                        if new_page != s.page {
                            s.spring_to_page(new_page);
                        }
                    }
                });
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = (wp.0 >> 16) as i16 as f32;
            with_lp(|s| {
                // Negative vertical wheel = scroll down/right -> next page (+1)
                let dir = s.vwheel.feed(-delta, 72.0);
                if dir != 0 {
                    s.step_page(dir);
                }
            });
            LRESULT(0)
        }
        m if m == WM_MOUSEHWHEEL_MSG => {
            let delta = (wp.0 >> 16) as i16 as f32;
            with_lp(|s| {
                // Positive horizontal wheel = 2-finger swipe left -> next page (+1)
                let dir = s.hwheel.feed(delta, 36.0);
                if dir != 0 {
                    s.step_page(dir);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            with_lp(|s| {
                let on_chrome = s.search_hits.iter().any(|(r, _)| hit(*r, x, y))
                    || s.dot_hits.iter().any(|(r, _)| hit(*r, x, y));
                if !on_chrome && page_count(s.filtered.len(), s.metrics.per_page) > 1 {
                    let now = Instant::now();
                    s.drag = Some(DragState {
                        start_x: x,
                        start_y: y,
                        last_x: x,
                        last_t: now,
                        vx: 0.0,
                        origin_x: -(s.page as f32) * s.size.0,
                        active: false,
                    });
                    SetCapture(hwnd);
                }
            });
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

                // Live 1:1 horizontal drag tracking with macOS edge rubber-banding
                if let Some(mut dg) = s.drag.take() {
                    let dx = x - dg.start_x;
                    let dy = y - dg.start_y;
                    if !dg.active && dx.abs() > 6.0 * s.dpi && dx.abs() > dy.abs() * 0.75 {
                        dg.active = true;
                        if let Ok(obj) = s.pages_track.cast::<CompositionObject>() {
                            let _ = obj.StopAnimation(&HSTRING::from("Offset.X"));
                        }
                        s.set_hover(None);
                    }
                    if dg.active {
                        let dt = dg.last_t.elapsed().as_secs_f32().max(0.001);
                        let inst_vx = (x - dg.last_x) / dt;
                        dg.vx = dg.vx * 0.45 + inst_vx * 0.55;
                        dg.last_x = x;
                        dg.last_t = Instant::now();

                        let pages = page_count(s.filtered.len(), s.metrics.per_page);
                        let min_x = -((pages.saturating_sub(1)) as f32) * s.size.0;
                        let raw_x = rubber_band_x(dg.origin_x + dx, min_x, 0.0);
                        let _ = s.pages_track.SetOffset(Vector3 { X: raw_x, Y: 0.0, Z: 0.0 });
                        s.drag = Some(dg);
                        return;
                    }
                    s.drag = Some(dg);
                }

                let h = s.hit_at(x, y);
                s.set_hover(h);
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE_LP => {
            with_lp(|s| {
                s.tracking = false;
                if s.drag.as_ref().map(|d| !d.active).unwrap_or(true) {
                    s.set_hover(None);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let is_touch = nacre_platform::touch::is_touch_message();
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            enum ClickAct {
                Stay,
                Dismiss,
                Launch(String),
                OpenSettings,
            }
            let act = with_lp(|s| {
                if let Some(dg) = s.drag.take() {
                    if dg.active {
                        let dx = x - dg.start_x;
                        let vx = if dg.last_t.elapsed().as_millis() > 85 { 0.0 } else { dg.vx };
                        let pages = page_count(s.filtered.len(), s.metrics.per_page);
                        let target = resolve_drag_page(s.page, pages, dx, vx, s.size.0, s.dpi);
                        s.spring_to_page(target);
                        if is_touch {
                            s.set_hover(None);
                        }
                        return ClickAct::Stay;
                    }
                }
                if is_touch {
                    s.set_hover(None);
                }

                let Some(h) = s.hit_at(x, y) else {
                    return ClickAct::Dismiss;
                };
                match h {
                    Hit::SearchBox => ClickAct::Stay,
                    Hit::ClearQuery => {
                        s.query.clear();
                        s.page = 0;
                        s.sel = 0;
                        s.hover = None;
                        s.rebuild_data();
                        s.rebuild_scene();
                        ClickAct::Stay
                    }
                    Hit::SettingsBtn => ClickAct::OpenSettings,
                    Hit::Dot(p) => {
                        if p != s.page {
                            s.spring_to_page(p);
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
