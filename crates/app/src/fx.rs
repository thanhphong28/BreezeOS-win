use crate::prefs;
use nacre_platform::wins::park::{self, Parked};
use nacre_platform::wins::{enumerate, focus, snapshot, tracker};
use nacre_platform::{log, sys};
use nacre_ui::gfx::Gfx;
use nacre_ui::host::{attach, Host, Surface};
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;
use windows::core::w;
use windows::Foundation::TimeSpan;
use windows::UI::Composition::{
    AnimationDelayBehavior, CompositionBitmapInterpolationMode, CompositionDrawingSurface, CompositionEasingFunction, CompositionObject,
    CompositionPropertySet, CompositionStretch, Compositor, ContainerVisual, SpriteVisual,
};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{Interface, HSTRING};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

const WM_FX: u32 = WM_APP + 60;
const WM_SNAP_READY: u32 = WM_APP + 61;
const T_CAPTURE: usize = 1;
const T_REFRESH: usize = 2;
const T_HIDE: usize = 3;
const T_RESTORE: usize = 4;
const REFRESH_MS: u32 = 15_000;
const MAX_PARKED: usize = 4;

struct SnapJob {
    req: Option<(isize, isize)>,
    ready: Option<(isize, snapshot::Shot)>,
}

static SNAP_JOB: std::sync::OnceLock<std::sync::Arc<(Mutex<SnapJob>, std::sync::Condvar)>> = std::sync::OnceLock::new();

fn request_snap_async(target: isize, notify_hwnd: HWND) {
    let pair = SNAP_JOB
        .get_or_init(|| {
            let arc = std::sync::Arc::new((
                Mutex::new(SnapJob { req: None, ready: None }),
                std::sync::Condvar::new(),
            ));
            let worker = arc.clone();
            let _ = std::thread::Builder::new().name("breezeos-fx-snap".into()).spawn(move || {
                sys::set_thread_eco_qos();
                let (lock, cvar) = &*worker;
                loop {
                    let (hwnd, notify) = {
                        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
                        while g.req.is_none() {
                            g = cvar.wait(g).unwrap_or_else(|e| e.into_inner());
                        }
                        g.req.take().unwrap()
                    };
                    if let Some(shot) = snapshot::capture_adaptive(hwnd).filter(|s| !crate::stage::blank(&s.bmp)) {
                        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
                        g.ready = Some((hwnd, shot));
                        drop(g);
                        unsafe {
                            let _ = PostMessageW(Some(HWND(notify as *mut _)), WM_SNAP_READY, WPARAM(0), LPARAM(0));
                        }
                    }
                }
            });
            arc
        })
        .clone();
    let (lock, cvar) = &*pair;
    let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
    g.req = Some((target, notify_hwnd.0 as isize));
    cvar.notify_one();
}

fn take_ready_snap() -> Option<(isize, snapshot::Shot)> {
    let pair = SNAP_JOB.get()?;
    pair.0.lock().unwrap_or_else(|e| e.into_inner()).ready.take()
}

static FX_HWND: AtomicIsize = AtomicIsize::new(0);
static FLAGGED: Mutex<Vec<isize>> = Mutex::new(Vec::new());
static OPEN_PARKED: Mutex<Option<Parked>> = Mutex::new(None);
static MIN_HINT: Mutex<Option<(isize, (i32, i32, i32, i32), std::time::Instant)>> = Mutex::new(None);

pub fn hint_minimize_icon(hwnd: isize, icon: (i32, i32, i32, i32)) {
    *MIN_HINT.lock().unwrap_or_else(|e| e.into_inner()) = Some((hwnd, icon, std::time::Instant::now()));
}

fn take_minimize_hint(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    let mut g = MIN_HINT.lock().unwrap_or_else(|e| e.into_inner());
    let (h, icon, at) = (*g)?;
    *g = None;
    (h == hwnd && at.elapsed().as_millis() < 800).then_some(icon)
}
const T_OPEN_POLL: usize = 7;
const T_OPEN_END: usize = 8;
const OPEN_WAIT_MS: u128 = 320;

struct Opening {
    hwnd: isize,
    target: (i32, i32, i32, i32),
    since: std::time::Instant,
    playing: bool,
}

fn open_file() -> std::path::PathBuf {
    crate::paths::config_dir().join("opening.txt")
}

fn hold_parked(p: Option<Parked>) {
    let mut g = OPEN_PARKED.lock().unwrap_or_else(|e| e.into_inner());
    *g = p;
    match p {
        Some(p) => park::save(&open_file(), &[p]),
        None => {
            let _ = std::fs::remove_file(open_file());
        }
    }
}

fn release_parked() {
    let p = OPEN_PARKED.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(p) = p {
        if park::is_parked(p.hwnd) || !park::is_on_screen(p.hwnd) {
            park::unpark(&p);
        }
    }
    let _ = std::fs::remove_file(open_file());
}

#[derive(Clone)]
struct Snap {
    hwnd: isize,
    rect: (i32, i32, i32, i32),
    surface: CompositionDrawingSurface,
}

struct Fx {
    hwnd: HWND,
    comp: Compositor,
    gfx: Gfx,
    surface: Surface,
    screen: (i32, i32),
    snap: Option<Snap>,
    parked: Vec<Snap>,
    current: isize,
    sprite: Option<SpriteVisual>,
    genie: Option<ContainerVisual>,
    genie_drive: Option<CompositionPropertySet>,
    pending_restore: Option<(isize, isize)>,
    seen: HashSet<isize>,
    opened: HashSet<isize>,
    opening: Option<Opening>,
    shadow: Option<ShadowWin>,
    shadow_target: isize,
    shadow_key: (i32, i32, i32),
    shadow_rect: (i32, i32, i32, i32),
}

struct ShadowWin {
    hwnd: HWND,
    surface: Surface,
    sprite: SpriteVisual,
}

const T_SHADOW: usize = 5;
const T_SHADOW_WATCH: usize = 6;
const SHADOW_MARGIN: i32 = 44;

thread_local! {
    static FX: RefCell<Option<Fx>> = const { RefCell::new(None) };
}

fn with_fx<R>(f: impl FnOnce(&mut Fx) -> R) -> Option<R> {
    FX.with(|c| c.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

fn enabled() -> bool {
    prefs::get().anim
}

fn genie_on() -> bool {
    prefs::get().min_effect == 0
}

const START_DELAY: u32 = 16;

fn noop() {}

fn hook(event: u32, hwnd: isize) {
    let h = FX_HWND.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), WM_FX, WPARAM(event as usize), LPARAM(hwnd));
        }
    }
}

pub fn init(host: &Host) -> windows_core::Result<()> {
    let n = park::restore_file(&open_file());
    if n > 0 {
        log::line("fx", &format!("{n} jendela yang sedang dibuka sesi lalu dikembalikan"));
    }
    if !prefs::get().stage {
        let rescued = park::rescue_all_stranded(std::process::id(), &[]);
        if rescued > 0 {
            log::line("fx", &format!("{rescued} jendela di luar layar diselamatkan"));
        }
    }
    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("BreezeOSFx");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi, lpszClassName: class, ..Default::default() });
        let screen = sys::screen_size();
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            class,
            w!("breezeos-fx"),
            WS_POPUP,
            0, 0, screen.0, screen.1,
            None, None, Some(hi), None,
        )?;
            let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 255, LWA_ALPHA);
        let surface = attach(&host.compositor, hwnd, (screen.0 as f32, screen.1 as f32))?;
        let gfx = Gfx::shared(&host.compositor)?;
        FX_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
        FX.with(|c| {
            *c.borrow_mut() = Some(Fx {
                hwnd,
                comp: host.compositor.clone(),
                gfx,
                surface,
                screen,
                snap: None,
                parked: Vec::new(),
                current: 0,
                sprite: None,
                genie: None,
                genie_drive: None,
                pending_restore: None,
                seen: HashSet::new(),
                opened: HashSet::new(),
                opening: None,
                shadow: None,
                shadow_target: 0,
                shadow_key: (0, 0, 0),
                shadow_rect: (0, 0, 0, 0),
            })
        });
        prefs::listen(hwnd);
        tracker::install(noop);
        tracker::install_fx(hook);
        if enabled() {
            SetTimer(Some(hwnd), T_REFRESH, REFRESH_MS, None);
            let fg = focus::foreground();
            if eligible(fg) {
                flag(fg);
                with_fx(|fx| fx.current = fg);
                SetTimer(Some(hwnd), T_CAPTURE, 600, None);
            }
        }
        {
            let fg = focus::foreground();
            if eligible(fg) {
                with_fx(|fx| fx.update_shadow(fg, true));
            }
        }
        log::line("fx", "Ready");
    }
    Ok(())
}

pub fn restore_all() {
    release_parked();
    let list: Vec<isize> = std::mem::take(&mut *FLAGGED.lock().unwrap_or_else(|e| e.into_inner()));
    for h in list {
        snapshot::set_transitions_disabled(h, false);
    }
}

fn shadow_bitmap(w: i32, h: i32, m: i32, dy: f32, radius: f32, k: i32) -> (u32, u32, Vec<u8>) {
    let (fw, fh) = (w + 2 * m, h + 2 * m);
    let (bw, bh) = (((fw / k).max(2)) as u32, ((fh / k).max(2)) as u32);
    let (hx, hy) = (w as f32 / 2.0, h as f32 / 2.0);
    let (wcx, wcy) = (fw as f32 / 2.0, fh as f32 / 2.0);
    let (cx, cy) = (wcx, wcy + dy);
    let r = radius.min(hx).min(hy);
    let blur = 30.0f32;
    let peak = 0.26f32;
    let mut out = vec![0u8; (bw * bh * 4) as usize];
    for y in 0..bh {
        let py = (y as f32 + 0.5) * k as f32;
        let wy = (py - wcy).abs() - (hy - r);
        let qy = (py - cy).abs() - (hy - r);
        if qy >= blur + r {
            continue;
        }
        for x in 0..bw {
            let px = (x as f32 + 0.5) * k as f32;
            let wx = (px - wcx).abs() - (hx - r);
            if wx <= -4.0 && wy <= -4.0 {
                continue;
            }
            let qx = (px - cx).abs() - (hx - r);
            if qx >= blur + r {
                continue;
            }
            let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
            if d >= blur {
                continue;
            }
            let t = (d / blur).clamp(0.0, 1.0);
            let a_sh = peak * (1.0 - t) * (1.0 - t) * (1.0 - t);
            // Hollow out the window interior so even transient topmost races can never dim the client area.
            let d_win = (wx.max(0.0).powi(2) + wy.max(0.0).powi(2)).sqrt() + wx.max(wy).min(0.0) - r;
            let mask = ((d_win + 4.0) / 4.0).clamp(0.0, 1.0);
            let i = ((y * bw + x) * 4) as usize;
            out[i + 3] = (a_sh * mask * 255.0).round() as u8;
        }
    }
    (bw, bh, out)
}

fn flag(h: isize) {
    let mut g = FLAGGED.lock().unwrap_or_else(|e| e.into_inner());
    if !g.contains(&h) {
        if snapshot::set_transitions_disabled(h, true) {
            g.push(h);
            log::line("fx", &format!("transisi DWM dimatikan hwnd={h}"));
        }
        if g.len() > 400 {
            g.retain(|x| focus::is_alive(*x));
        }
    }
}

fn virtual_area(screen: (i32, i32)) -> (i32, i32, i32, i32) {
    let list = nacre_platform::monitors::list();
    if list.is_empty() {
        return (0, 0, screen.0, screen.1);
    }
    let x0 = list.iter().map(|m| m.area.x).min().unwrap_or(0);
    let y0 = list.iter().map(|m| m.area.y).min().unwrap_or(0);
    let x1 = list.iter().map(|m| m.area.right()).max().unwrap_or(screen.0);
    let y1 = list.iter().map(|m| m.area.bottom()).max().unwrap_or(screen.1);
    (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

fn openable(h: isize, screen: (i32, i32)) -> bool {
    if !eligible(h) || enumerate::cloaked(h) || park::is_parked(h) {
        return false;
    }
    unsafe {
        let hw = HWND(h as *mut _);
        if GetAncestor(hw, GA_ROOT) != hw || GetWindow(hw, GW_OWNER).is_ok_and(|o| !o.0.is_null()) {
            return false;
        }
        if IsZoomed(hw).as_bool() || IsIconic(hw).as_bool() {
            return false;
        }
    }
    match snapshot::frame_rect(h) {
        Some((_, _, w, hh)) => w >= 120 && hh >= 80 && !(w >= screen.0 && hh >= screen.1) && park::is_on_screen(h),
        None => false,
    }
}

fn eligible(h: isize) -> bool {
    unsafe {
        let hw = HWND(h as *mut _);
        if !IsWindow(Some(hw)).as_bool() || !IsWindowVisible(hw).as_bool() {
            return false;
        }
        let style = GetWindowLongPtrW(hw, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(hw, GWL_EXSTYLE) as u32;
        if style & WS_CAPTION.0 != WS_CAPTION.0 || ex & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hw, Some(&mut pid));
        pid != std::process::id()
    }
}

pub fn surface_for(hwnd: isize) -> Option<(CompositionDrawingSurface, i32, i32)> {
    with_fx(|fx| {
        fx.parked
            .iter()
            .rev()
            .find(|s| s.hwnd == hwnd)
            .or_else(|| fx.snap.as_ref().filter(|s| s.hwnd == hwnd))
            .map(|s| (s.surface.clone(), s.rect.2, s.rect.3))
    })
    .flatten()
}

pub fn restore(target: isize, icon: (i32, i32, i32, i32), dock: isize) -> bool {
    if !enabled() {
        return false;
    }
    with_fx(|fx| {
        if fx.pending_restore.is_some() {
            return false;
        }
        let Some(pos) = fx.parked.iter().position(|p| p.hwnd == target) else { return false };
        let s = fx.parked.remove(pos);
        let (x, y, w, h) = s.rect;
        fx.play(s.surface.clone(), icon, (x, y, w, h), Kind::Restore);
        fx.snap = Some(s);
        fx.pending_restore = Some((target, dock));
        // Muelle settle pattern: activate the real window right as the reverse Genie reaches full
        // size while keeping the sharp overlay up for SETTLE_MS so there is zero blank-window flash.
        let restore_at = if genie_on() {
            START_DELAY + Kind::Restore.ms()
        } else {
            START_DELAY + Kind::Restore.ms() - 30
        };
        unsafe {
            SetTimer(Some(fx.hwnd), T_RESTORE, restore_at, None);
        }
        true
    })
    .unwrap_or(false)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Minimize,
    Restore,
    Close,
    Open,
}

impl Kind {
    fn ms(self) -> u32 {
        let g = genie_on();
        match self {
            Kind::Minimize => if g { nacre_core::genie::MINIMIZE_MS } else { 360 },
            Kind::Restore => if g { nacre_core::genie::RESTORE_MS } else { 320 },
            Kind::Close => 270,
            Kind::Open => 300,
        }
    }
}

fn span(ms: u32) -> TimeSpan {
    TimeSpan { Duration: ms as i64 * 10_000 }
}

impl Fx {
    fn ease(&self, a: (f32, f32), b: (f32, f32)) -> windows_core::Result<CompositionEasingFunction> {
        self.comp.CreateCubicBezierEasingFunction(Vector2 { X: a.0, Y: a.1 }, Vector2 { X: b.0, Y: b.1 })?.cast()
    }

    fn vec3(&self, obj: &CompositionObject, prop: &str, from: Vector3, frames: &[(f32, Vector3, (f32, f32), (f32, f32))], ms: u32) -> windows_core::Result<()> {
        let a = self.comp.CreateVector3KeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, from)?;
        for (t, v, c1, c2) in frames {
            a.InsertKeyFrameWithEasingFunction(*t, *v, &self.ease(*c1, *c2)?)?;
        }
        a.SetDuration(span(ms))?;
        a.SetDelayTime(span(START_DELAY))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        obj.StartAnimation(&HSTRING::from(prop), &a)
    }

    fn scalar(&self, obj: &CompositionObject, prop: &str, frames: &[(f32, f32)], ms: u32) -> windows_core::Result<()> {
        let a = self.comp.CreateScalarKeyFrameAnimation()?;
        for (t, v) in frames {
            a.InsertKeyFrame(*t, *v)?;
        }
        a.SetDuration(span(ms))?;
        a.SetDelayTime(span(START_DELAY))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
        obj.StartAnimation(&HSTRING::from(prop), &a)
    }

    fn cover(&self, behind_dock_area: Option<nacre_core::display::Area>) {
        let (x, y, w, h) = virtual_area(self.screen);
        let _ = self.surface.root.SetSize(Vector2 { X: w as f32, Y: h as f32 });
        let _ = self.surface.root.SetOffset(Vector3 { X: -x as f32, Y: -y as f32, Z: 0.0 });
        let insert_after = behind_dock_area
            .and_then(crate::dock::hwnd_on)
            .map(|h| HWND(h as *mut _))
            .unwrap_or(HWND_TOPMOST);
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(insert_after), x, y, w, h, SWP_NOACTIVATE);
        }
    }

    fn play(&mut self, surface: CompositionDrawingSurface, a: (i32, i32, i32, i32), b: (i32, i32, i32, i32), kind: Kind) {
        if matches!(kind, Kind::Minimize | Kind::Restore) && genie_on() {
            let (win, icon) = if kind == Kind::Restore { (b, a) } else { (a, b) };
            let area = nacre_platform::monitors::at(icon.0 + icon.2 / 2, icon.1 + icon.3 / 2).area;
            match self.play_genie(surface, win, icon, kind == Kind::Restore) {
                Ok(()) => {
                    let hide_ms = if kind == Kind::Restore {
                        START_DELAY + kind.ms() + nacre_core::genie::SETTLE_MS
                    } else {
                        START_DELAY + kind.ms() + 40
                    };
                    log::line("fx", &format!("animasi {} genie ({} ms) jendela {win:?} ikon {icon:?}", if kind == Kind::Restore { "restore" } else { "minimize" }, kind.ms()));
                    unsafe {
                        // Muelle tuck_under: place the Genie overlay right behind the Dock glass.
                        self.cover(Some(area));
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                        SetTimer(Some(self.hwnd), T_HIDE, hide_ms, None);
                    }
                }
                Err(e) => log::line("fx", &format!("genie gagal: {e}")),
            }
            return;
        }
        let mut go = || -> windows_core::Result<()> {
            let (win, icon) = match kind {
                Kind::Restore => (b, a),
                _ => (a, b),
            };
            let (wx, wy, ww, wh) = (win.0 as f32, win.1 as f32, win.2.max(1) as f32, win.3.max(1) as f32);
            let (ix, iy, iw, ih) = (icon.0 as f32, icon.1 as f32, icon.2.max(1) as f32, icon.3.max(1) as f32);
            if let Some(old) = self.sprite.take() {
                let _ = self.surface.root.Children()?.Remove(&old);
            }
            let sprite = self.comp.CreateSpriteVisual()?;
            let brush = self.comp.CreateSurfaceBrushWithSurface(&surface)?;
            brush.SetStretch(CompositionStretch::Fill)?;
            sprite.SetBrush(&brush)?;
            sprite.SetSize(Vector2 { X: ww, Y: wh })?;
            sprite.SetCenterPoint(Vector3 { X: ww / 2.0, Y: wh / 2.0, Z: 0.0 })?;
            self.surface.root.Children()?.InsertAtTop(&sprite)?;
            let obj: CompositionObject = sprite.cast()?;
            let at_win = Vector3 { X: wx, Y: wy, Z: 0.0 };
            let at_icon = Vector3 { X: ix + iw / 2.0 - ww / 2.0, Y: iy + ih / 2.0 - wh / 2.0, Z: 0.0 };
            let (sx, sy) = (iw / ww, ih / wh);
            let one = Vector3 { X: 1.0, Y: 1.0, Z: 1.0 };
            let ms = kind.ms();
            match kind {
                Kind::Minimize => {
                    sprite.SetOffset(at_win)?;
                    sprite.SetScale(one)?;
                    self.vec3(&obj, "Offset", at_win, &[(1.0, at_icon, (0.45, 0.0), (0.2, 1.0))], ms)?;
                    self.vec3(
                        &obj,
                        "Scale",
                        one,
                        &[
                            (0.55, Vector3 { X: 0.82, Y: 0.35, Z: 1.0 }, (0.3, 0.0), (0.5, 1.0)),
                            (1.0, Vector3 { X: sx, Y: sy, Z: 1.0 }, (0.5, 0.0), (0.2, 1.0)),
                        ],
                        ms,
                    )?;
                    self.scalar(&obj, "Opacity", &[(0.0, 1.0), (0.82, 1.0), (1.0, 0.0)], ms)?;
                }
                Kind::Restore => {
                    let from = Vector3 { X: sx, Y: sy, Z: 1.0 };
                    sprite.SetOffset(at_icon)?;
                    sprite.SetScale(from)?;
                    self.vec3(&obj, "Offset", at_icon, &[(1.0, at_win, (0.2, 0.8), (0.2, 1.0))], ms)?;
                    self.vec3(
                        &obj,
                        "Scale",
                        from,
                        &[
                            (0.45, Vector3 { X: 0.82, Y: 0.35, Z: 1.0 }, (0.2, 0.7), (0.3, 1.0)),
                            (1.0, one, (0.2, 0.8), (0.2, 1.0)),
                        ],
                        ms,
                    )?;
                    self.scalar(&obj, "Opacity", &[(0.0, 0.0), (0.12, 1.0), (1.0, 1.0)], ms)?;
                }
                Kind::Close => {
                    sprite.SetOffset(at_win)?;
                    sprite.SetScale(one)?;
                    self.vec3(&obj, "Scale", one, &[(1.0, Vector3 { X: 0.06, Y: 0.06, Z: 1.0 }, (0.33, 0.55), (0.45, 1.0))], ms)?;
                    self.scalar(&obj, "Opacity", &[(0.0, 1.0), (0.55, 0.92), (1.0, 0.0)], ms)?;
                }
                Kind::Open => {
                    let from = Vector3 { X: 0.86, Y: 0.86, Z: 1.0 };
                    sprite.SetOffset(at_win)?;
                    sprite.SetScale(from)?;
                    sprite.SetOpacity(0.0)?;
                    self.vec3(&obj, "Scale", from, &[(1.0, one, (0.16, 1.0), (0.3, 1.0))], ms)?;
                    self.scalar(&obj, "Opacity", &[(0.0, 0.0), (0.45, 1.0), (1.0, 1.0)], ms)?;
                }
            }
            self.sprite = Some(sprite);
            log::line("fx", &format!("animasi {} ({ms} ms) dari {a:?} ke {b:?}", match kind { Kind::Minimize => "minimize", Kind::Restore => "restore", Kind::Close => "Close", Kind::Open => "Open" }));
            unsafe {
                self.cover(None);
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                SetTimer(Some(self.hwnd), T_HIDE, START_DELAY + ms + 80, None);
            }
            Ok(())
        };
        if let Err(e) = go() {
            log::line("fx", &format!("animasi gagal: {e}"));
        }
    }

    /// Muelle-style compositor-driven Genie effect: cuts the window surface into thin horizontal
    /// overlapping strips driven by two shared DWM ExpressionAnimations reading a single animated
    /// PropertySet (`bend`, `shift`), running natively at the monitor's refresh rate.
    fn play_genie(&mut self, surface: CompositionDrawingSurface, win: (i32, i32, i32, i32), icon: (i32, i32, i32, i32), reverse: bool) -> windows_core::Result<()> {
        use nacre_core::genie::{Edges, Genie, KEYFRAMES, MAX_STRIPS, OVERLAP_ROWS, STRIP_ROWS};
        if let Some(old) = self.genie.take() {
            let _ = self.surface.root.Children()?.Remove(&old);
        }
        self.genie_drive = None;
        if let Some(old) = self.sprite.take() {
            let _ = self.surface.root.Children()?.Remove(&old);
        }
        let img = surface.Size()?;
        let (img_w, img_h) = (img.Width.max(1.0), img.Height.max(1.0));
        let window = Edges {
            left: win.0 as f32,
            top: win.1 as f32,
            right: (win.0 + win.2.max(1)) as f32,
            bottom: (win.1 + win.3.max(1)) as f32,
        };
        let slot = Edges {
            left: icon.0 as f32,
            top: icon.1 as f32,
            right: (icon.0 + icon.2.max(1)) as f32,
            bottom: (icon.1 + icon.3.max(1)) as f32,
        };
        let genie = Genie { window, slot };
        let win_h = (window.bottom - window.top).max(1.0);
        let count = ((win_h as u32) / STRIP_ROWS).clamp(1, MAX_STRIPS);
        let exact = (img_h - win_h).abs() < 0.5;
        let row_at = |idx: u32| -> f32 {
            let r = idx as f32 * img_h / count as f32;
            if exact { r.floor() } else { r }
        };

        let root = self.comp.CreateContainerVisual()?;
        let (vx, vy, vw, vh) = virtual_area(self.screen);
        root.SetOffset(Vector3 { X: vx as f32, Y: vy as f32, Z: 0.0 })?;
        root.SetSize(Vector2 { X: vw as f32, Y: vh as f32 })?;
        // Clip cleanly at slot.bottom so strips vanish as they enter the Dock icon.
        let clip_bottom = ((vy + vh) as f32 - slot.bottom).max(0.0);
        let clip = self.comp.CreateInsetClipWithInsets(0.0, 0.0, 0.0, clip_bottom)?;
        root.SetClip(&clip)?;
        self.surface.root.Children()?.InsertAtTop(&root)?;

        // Convert window/slot coordinates into root-local coordinates.
        let lw = Edges {
            left: window.left - vx as f32,
            top: window.top - vy as f32,
            right: window.right - vx as f32,
            bottom: window.bottom - vy as f32,
        };
        let ls = Edges {
            left: slot.left - vx as f32,
            top: slot.top - vy as f32,
            right: slot.right - vx as f32,
            bottom: slot.bottom - vy as f32,
        };
        let travel = (ls.bottom - lw.top).max(0.0);
        let at = |progress: f32| if reverse { 1.0 - progress } else { progress };

        let drive = self.comp.CreatePropertySet()?;
        drive.InsertScalar(&HSTRING::from("bend"), Genie::bend(at(0.0)))?;
        drive.InsertScalar(&HSTRING::from("shift"), Genie::slide(at(0.0)) * travel)?;

        let curve = format!(
            "((1 - Cos(3.14159265 * Clamp(((y0 + Min(y1, {bottom:.3} - d.shift)) * 0.5 + d.shift - ({top:.3})) / {span:.3}, 0, 1))) * 0.5 * d.bend)",
            bottom = ls.bottom,
            top = lw.top,
            span = (ls.top - lw.top).max(1.0),
        );
        let offset_expr = format!(
            "Vector3(({left:.3}) + ({shrink:.3}) * {curve}, y0 + d.shift, 0)",
            left = lw.left,
            shrink = ls.left - lw.left,
        );
        let scale_expr = format!(
            "Vector3((({width:.3}) + ({narrow:.3}) * {curve}) / {source:.3}, Max(Min(y1, {bottom:.3} - d.shift) - y0, 0) / rows, 1)",
            width = lw.right - lw.left,
            narrow = (ls.right - ls.left) - (lw.right - lw.left),
            source = img_w,
            bottom = ls.bottom,
        );
        let offset_anim = self.comp.CreateExpressionAnimationWithExpression(&HSTRING::from(offset_expr))?;
        let scale_anim = self.comp.CreateExpressionAnimationWithExpression(&HSTRING::from(scale_expr))?;
        let drive_obj: CompositionObject = drive.cast()?;
        offset_anim.SetReferenceParameter(&HSTRING::from("d"), &drive_obj)?;
        scale_anim.SetReferenceParameter(&HSTRING::from("d"), &drive_obj)?;

        let stretch = (lw.bottom - lw.top) / img_h;
        let children = root.Children()?;
        for idx in 0..count {
            let top = row_at(idx);
            let rows = (row_at(idx + 1) - top).max(0.5);
            let brush = self.comp.CreateSurfaceBrushWithSurface(&surface)?;
            brush.SetStretch(CompositionStretch::None)?;
            brush.SetHorizontalAlignmentRatio(0.0)?;
            brush.SetVerticalAlignmentRatio(0.0)?;
            brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::Linear)?;
            brush.SetTransformMatrix(Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: -top })?;

            let visual = self.comp.CreateSpriteVisual()?;
            visual.SetSize(Vector2 { X: img_w, Y: rows + OVERLAP_ROWS })?;
            visual.SetBrush(&brush)?;
            children.InsertAtTop(&visual)?;

            let y0 = lw.top + top * stretch;
            let y1 = y0 + rows * stretch;
            offset_anim.SetScalarParameter(&HSTRING::from("y0"), y0)?;
            offset_anim.SetScalarParameter(&HSTRING::from("y1"), y1)?;
            scale_anim.SetScalarParameter(&HSTRING::from("y0"), y0)?;
            scale_anim.SetScalarParameter(&HSTRING::from("y1"), y1)?;
            scale_anim.SetScalarParameter(&HSTRING::from("rows"), rows)?;
            let obj: CompositionObject = visual.cast()?;
            obj.StartAnimation(&HSTRING::from("Offset"), &offset_anim)?;
            obj.StartAnimation(&HSTRING::from("Scale"), &scale_anim)?;
        }

        let linear: CompositionEasingFunction = self.comp.CreateLinearEasingFunction()?.cast()?;
        let ms = if reverse { Kind::Restore.ms() } else { Kind::Minimize.ms() };
        let (dur, delay) = (span(ms), span(START_DELAY));
        let start_curve = |name: &str, curve_fn: fn(f32) -> f32, amount: f32| -> windows_core::Result<()> {
            let a = self.comp.CreateScalarKeyFrameAnimation()?;
            a.SetDuration(dur)?;
            a.SetDelayTime(delay)?;
            a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
            for step in 0..=KEYFRAMES {
                let p = step as f32 / KEYFRAMES as f32;
                a.InsertKeyFrameWithEasingFunction(p, curve_fn(at(p)) * amount, &linear)?;
            }
            drive_obj.StartAnimation(&HSTRING::from(name), &a)
        };
        start_curve("bend", Genie::bend, 1.0)?;
        start_curve("shift", Genie::slide, travel)?;

        // Keep `genie` used for sanity and store drive so the compositor expressions keep reading it.
        let _ = genie;
        self.genie_drive = Some(drive);
        self.genie = Some(root);
        Ok(())
    }

    fn begin_open(&mut self, h: isize) {
        if self.opened.contains(&h) || self.opening.as_ref().is_some_and(|o| o.hwnd == h) {
            return;
        }
        // Never park or hijack a window created while dragging (e.g. tearing off a browser tab).
        if park::user_dragging() {
            if eligible(h) {
                flag(h);
                self.opened.insert(h);
            }
            return;
        }
        if !openable(h, self.screen) {
            return;
        }
        self.opened.insert(h);
        if self.opened.len() > 600 {
            self.opened.retain(|x| focus::is_alive(*x));
        }
        self.end_open();
        let Some(target) = snapshot::frame_rect(h) else { return };
        flag(h);
        let Some(p) = park::park(h) else { return };
        if !park::is_parked(h) {
            park::unpark(&p);
            return;
        }
        hold_parked(Some(p));
        self.opening = Some(Opening { hwnd: h, target, since: std::time::Instant::now(), playing: false });
        unsafe {
            SetTimer(Some(self.hwnd), T_OPEN_POLL, 16, None);
        }
    }

    fn poll_open(&mut self) {
        let Some((h, target, waited, playing)) = self.opening.as_ref().map(|o| (o.hwnd, o.target, o.since.elapsed().as_millis(), o.playing)) else {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), T_OPEN_POLL);
            }
            return;
        };
        if !focus::is_alive(h) {
            self.opening = None;
            hold_parked(None);
            unsafe {
                let _ = KillTimer(Some(self.hwnd), T_OPEN_POLL);
            }
            return;
        }
        if park::user_dragging() || !park::is_parked(h) {
            self.end_open();
            return;
        }
        if playing {
            return;
        }
        let shot = snapshot::capture_adaptive(h).filter(|s| !crate::stage::blank(&s.bmp));
        match shot {
            Some(shot) => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), T_OPEN_POLL);
                }
                match self.gfx.surface_from_bgra(shot.bmp.w, shot.bmp.h, &shot.bmp.bgra) {
                    Ok(surface) => {
                        if let Some(o) = self.opening.as_mut() {
                            o.playing = true;
                        }
                        self.play(surface.clone(), target, target, Kind::Open);
                        self.snap = Some(Snap { hwnd: h, rect: target, surface });
                        unsafe {
                            SetTimer(Some(self.hwnd), T_OPEN_END, START_DELAY + Kind::Open.ms() - 16, None);
                        }
                    }
                    Err(_) => self.end_open(),
                }
            }
            None if waited > OPEN_WAIT_MS => self.end_open(),
            None => {}
        }
    }

    fn end_open(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), T_OPEN_POLL);
            let _ = KillTimer(Some(self.hwnd), T_OPEN_END);
        }
        if self.opening.take().is_some() {
            release_parked();
        }
    }

    fn capture_current(&mut self, periodic: bool) {
        self.parked.retain(|p| focus::is_alive(p.hwnd) && focus::is_minimized(p.hwnd));
        let h = self.current;
        if h == 0 || !enabled() || !eligible(h) || focus::is_minimized(h) || park::is_parked(h) {
            return;
        }
        if periodic && self.snap.as_ref().is_some_and(|s| s.hwnd == h) && sys::idle_ms() > (REFRESH_MS as u64 + 1_000) {
            return;
        }
        request_snap_async(h, self.hwnd);
    }

    fn on_snap_ready(&mut self) {
        let Some((h, shot)) = take_ready_snap() else { return };
        if !enabled() || h != self.current || !eligible(h) || focus::is_minimized(h) || park::is_parked(h) {
            return;
        }
        let t0 = std::time::Instant::now();
        if let Ok(surface) = self.gfx.surface_from_bgra(shot.bmp.w, shot.bmp.h, &shot.bmp.bgra) {
            log::line(
                "fx",
                &format!(
                    "tangkap hwnd={h} {}x{} (px {}x{}) unggah={}ms",
                    shot.rect.2,
                    shot.rect.3,
                    shot.bmp.w,
                    shot.bmp.h,
                    t0.elapsed().as_millis()
                ),
            );
            self.snap = Some(Snap { hwnd: h, rect: shot.rect, surface });
        }
    }

    fn icon_rect(&self, hwnd: isize, win_rect: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
        if let Some(r) = take_minimize_hint(hwnd) {
            return r;
        }
        crate::dock::icon_rect_near(hwnd, win_rect).unwrap_or_else(|| {
            let area = nacre_platform::monitors::at(win_rect.0 + win_rect.2 / 2, win_rect.1 + win_rect.3 / 2).area;
            (area.x + area.w / 2 - 24, area.bottom() - 70, 48, 48)
        })
    }

    fn on_event(&mut self, event: u32, h: isize) {
        self.on_look_event(event, h);
        if !enabled() {
            return;
        }
        match event {
            tracker::EV_SHOW | tracker::EV_UNCLOAKED => self.begin_open(h),
            tracker::EV_FOREGROUND => {
                if eligible(h) {
                    flag(h);
                    self.seen.insert(h);
                    self.current = h;
                    unsafe {
                        SetTimer(Some(self.hwnd), T_CAPTURE, 350, None);
                    }
                }
            }
            tracker::EV_MOVESIZE_END | tracker::EV_LOCATION if h == self.current && !focus::is_minimized(h) => unsafe {
                SetTimer(Some(self.hwnd), T_CAPTURE, 350, None);
            },
            tracker::EV_MINIMIZE_START => {
                if let Some(s) = &self.snap {
                    if s.hwnd == h && self.pending_restore.is_none() {
                        let (surface, rect) = (s.surface.clone(), s.rect);
                        let icon = self.icon_rect(h, rect);
                        crate::dock::reveal_at(icon, START_DELAY + Kind::Minimize.ms() + 450);
                        let keep = s.clone();
                        self.play(surface, rect, icon, Kind::Minimize);
                        self.parked.retain(|p| p.hwnd != h && focus::is_alive(p.hwnd) && focus::is_minimized(p.hwnd));
                        self.parked.push(keep);
                        if self.parked.len() > MAX_PARKED {
                            self.parked.remove(0);
                            sys::trim_later(3000);
                        }
                    }
                }
            }
            tracker::EV_DESTROY => {
                self.parked.retain(|p| p.hwnd != h);
                self.opened.remove(&h);
                if self.opening.as_ref().is_some_and(|o| o.hwnd == h) {
                    self.opening = None;
                    hold_parked(None);
                }
                if let Some(s) = &self.snap {
                    if s.hwnd == h && !focus::is_alive(h) {
                        let (surface, rect) = (s.surface.clone(), s.rect);
                        self.play(surface, rect, rect, Kind::Close);
                        self.snap = None;
                        if self.current == h {
                            self.current = 0;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn hide_shadow(&mut self) {
        self.shadow_target = 0;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), T_SHADOW_WATCH);
        }
        if let Some(s) = &self.shadow {
            unsafe {
                let _ = ShowWindow(s.hwnd, SW_HIDE);
            }
        }
    }

    fn watch_shadow(&mut self) {
        let t = self.shadow_target;
        if t == 0 {
            self.hide_shadow();
            return;
        }
        let fg = focus::foreground();
        if fg != t {
            if eligible(fg) {
                self.update_shadow(fg, true);
            } else {
                self.hide_shadow();
            }
            return;
        }
        let gone = unsafe { IsIconic(HWND(t as *mut _)).as_bool() } || enumerate::cloaked(t);
        if gone {
            self.hide_shadow();
            return;
        }
        let topmost_mismatch = self.shadow.as_ref().is_some_and(|sh| unsafe {
            let t_top = GetWindowLongW(HWND(t as *mut _), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
            let s_top = GetWindowLongW(sh.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
            t_top != s_top
        });
        if snapshot::frame_rect(t) != Some(self.shadow_rect) || topmost_mismatch {
            self.update_shadow(t, true);
        }
    }

    fn on_look_event(&mut self, event: u32, h: isize) {
        match event {
            tracker::EV_FOREGROUND => {
                if eligible(h) {
                    self.update_shadow(h, true);
                } else {
                    self.hide_shadow();
                }
            }
            tracker::EV_LOCATION if h == self.shadow_target => {
                self.update_shadow(h, false);
                unsafe {
                    SetTimer(Some(self.hwnd), T_SHADOW, 120, None);
                }
            }
            tracker::EV_MOVESIZE_END if h == self.shadow_target => {
                self.update_shadow(h, true);
            }
            tracker::EV_MINIMIZE_START | tracker::EV_DESTROY if h == self.shadow_target => self.hide_shadow(),
            _ => {}
        }
    }

    fn ensure_shadow_window(&mut self) -> windows_core::Result<()> {
        if self.shadow.is_some() {
            return Ok(());
        }
        unsafe {
            let hi: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = w!("BreezeOSShadow");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(shadow_proc), hInstance: hi, lpszClassName: class, ..Default::default() });
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED,
                class,
                w!("breezeos-shadow"),
                WS_POPUP,
                0, 0, 100, 100,
                None, None, Some(hi), None,
            )?;
            let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 255, LWA_ALPHA);
            let surface = attach(&self.comp, hwnd, (100.0, 100.0))?;
            let sprite = self.comp.CreateSpriteVisual()?;
            surface.root.Children()?.InsertAtTop(&sprite)?;
            self.shadow = Some(ShadowWin { hwnd, surface, sprite });
        }
        Ok(())
    }

    fn update_shadow(&mut self, h: isize, full: bool) {
        let p = prefs::get();
        if !p.win_shadow || h == 0 || !eligible(h) {
            self.hide_shadow();
            return;
        }
        unsafe {
            let hw = HWND(h as *mut _);
            if IsZoomed(hw).as_bool() || IsIconic(hw).as_bool() {
                self.hide_shadow();
                return;
            }
        }
        let Some((x, y, w, ht)) = snapshot::frame_rect(h) else { return };
        if w < 80 || ht < 60 {
            self.hide_shadow();
            return;
        }
        if self.ensure_shadow_window().is_err() {
            return;
        }
        let scale = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() }.max(96) as f32 / 96.0;
        let (m, dy, radius) = ((SHADOW_MARGIN as f32 * scale) as i32, 10.0 * scale, 8.0 * scale);
        let (fw, fh) = (w + 2 * m, ht + 2 * m);
        let key = (fw, fh, radius as i32);
        let go = |this: &mut Fx| -> windows_core::Result<()> {
            let Some(sh) = &this.shadow else { return Ok(()) };
            if full && key != this.shadow_key {
                let (bw, bh, data) = shadow_bitmap(w, ht, m, dy, radius, 4);
                let surface = this.gfx.surface_from_bgra(bw, bh, &data)?;
                let brush = this.comp.CreateSurfaceBrushWithSurface(&surface)?;
                brush.SetStretch(CompositionStretch::Fill)?;
                sh.sprite.SetBrush(&brush)?;
                sh.sprite.SetSize(Vector2 { X: fw as f32, Y: fh as f32 })?;
                sh.surface.root.SetSize(Vector2 { X: fw as f32, Y: fh as f32 })?;
                this.shadow_key = key;
            }
            unsafe {
                let target = HWND(h as *mut _);
                let t_top = GetWindowLongW(target, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
                let s_top = GetWindowLongW(sh.hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
                if !t_top && s_top {
                    let _ = SetWindowPos(sh.hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                let _ = SetWindowPos(sh.hwnd, Some(target), x - m, y - m, fw, fh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            Ok(())
        };
        if go(self).is_ok() {
            self.shadow_target = h;
            self.shadow_rect = (x, y, w, ht);
            unsafe {
                SetTimer(Some(self.hwnd), T_SHADOW_WATCH, 1200, None);
            }
        }
    }

    fn hide_overlay(&mut self) {
        if let Some(old) = self.genie.take() {
            if let Ok(k) = self.surface.root.Children() {
                let _ = k.Remove(&old);
            }
        }
        self.genie_drive = None;
        if let Some(old) = self.sprite.take() {
            if let Ok(k) = self.surface.root.Children() {
                let _ = k.Remove(&old);
            }
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn apply_prefs(&mut self) {
        let fg = focus::foreground();
        if eligible(fg) {
            self.update_shadow(fg, true);
        } else if !prefs::get().win_shadow {
            self.hide_shadow();
        }
        unsafe {
            if enabled() {
                SetTimer(Some(self.hwnd), T_REFRESH, REFRESH_MS, None);
                if self.current == 0 {
                    let fg = focus::foreground();
                    if eligible(fg) {
                        flag(fg);
                        self.current = fg;
                        SetTimer(Some(self.hwnd), T_CAPTURE, 200, None);
                    }
                }
            } else {
                let _ = KillTimer(Some(self.hwnd), T_REFRESH);
                self.end_open();
                self.snap = None;
                self.parked.clear();
                self.hide_overlay();
                restore_all();
                sys::trim_later(1500);
            }
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_FX => {
            with_fx(|fx| fx.on_event(wp.0 as u32, lp.0));
            LRESULT(0)
        }
        WM_SNAP_READY => {
            with_fx(|fx| fx.on_snap_ready());
            LRESULT(0)
        }
        prefs::WM_PREFS => {
            with_fx(|fx| fx.apply_prefs());
            LRESULT(0)
        }
        WM_TIMER => {
            let id = wp.0;
            match id {
                T_HIDE | T_CAPTURE | T_RESTORE | T_SHADOW | T_OPEN_END => {
                    let _ = KillTimer(Some(hwnd), id);
                }
                _ => {}
            }
            with_fx(|fx| match id {
                T_SHADOW => {
                    let t = fx.shadow_target;
                    if t != 0 {
                        fx.update_shadow(t, true);
                    }
                }
                T_SHADOW_WATCH => fx.watch_shadow(),
                T_OPEN_POLL => fx.poll_open(),
                T_OPEN_END => fx.end_open(),
                T_CAPTURE => fx.capture_current(false),
                T_REFRESH => fx.capture_current(true),
                T_HIDE => {
                    fx.hide_overlay();
                    fx.pending_restore = None;
                }
                T_RESTORE => {
                    if let Some((t, dock)) = fx.pending_restore {
                        let ok = focus::activate(t, dock);
                        log::line("fx", &format!("restore hwnd={t} ok={ok}"));
                    }
                }
                _ => {}
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn shadow_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => LRESULT(-1),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_bitmap_is_transparent_inside_window_and_shaded_outside() {
        let (bw, bh, data) = shadow_bitmap(552, 681, 44, 10.0, 8.0, 4);
        let center = ((bh / 2) * bw + (bw / 2)) as usize * 4 + 3;
        let bottom_ring = (((681 + 44 + 8) / 4) as u32 * bw + (bw / 2)) as usize * 4 + 3;
        assert_eq!(data[center], 0);
        assert!(data[bottom_ring] > 0);
    }

    #[test]
    fn minimize_icon_hint_matches_clicked_dock_once() {
        hint_minimize_icon(999, (2731, 1014, 40, 40));
        assert_eq!(take_minimize_hint(999), Some((2731, 1014, 40, 40)));
        assert_eq!(take_minimize_hint(999), None);
    }
}
