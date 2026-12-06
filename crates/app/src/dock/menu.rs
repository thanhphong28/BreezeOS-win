use crate::popup::Popup;
use nacre_platform::text::{measure, render, Style};
use nacre_ui::gfx::Gfx;
use nacre_ui::glass::{GlassParams, Tier};
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::core::w;
use windows::UI::Color;
use windows::UI::Composition::{CompositionStretch, Compositor, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;
const WM_MOUSELEAVE: u32 = 0x02A3;
use windows_core::Result;
use windows_numerics::{Vector2, Vector3};

pub const MENU_PICK: u32 = WM_APP + 12;
pub const MENU_CLOSE: u32 = WM_APP + 13;

static TARGET: AtomicIsize = AtomicIsize::new(0);
static PARENT_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone)]
pub struct Item {
    pub id: usize,
    pub label: String,
    pub enabled: bool,
    pub separator: bool,
    pub accel: String,
    pub sym: Option<nacre_core::symbols::Sym>,
    pub checked: bool,
    pub sub: Vec<Item>,
    pub toggle: Option<bool>,
    pub heading: bool,
    pub title: bool,
    pub lead: Option<(nacre_core::symbols::Sym, bool)>,
    pub trail: Vec<nacre_core::symbols::Sym>,
    pub keep_open: bool,
}

impl Item {
    pub fn action(id: usize, label: &str, enabled: bool) -> Item {
        Item {
            id,
            label: label.to_string(),
            enabled,
            separator: false,
            accel: String::new(),
            sym: None,
            checked: false,
            sub: Vec::new(),
            toggle: None,
            heading: false,
            title: false,
            lead: None,
            trail: Vec::new(),
            keep_open: false,
        }
    }
    pub fn separator() -> Item {
        Item { separator: true, ..Item::action(0, "", false) }
    }
    pub fn heading(label: &str) -> Item {
        Item { heading: true, ..Item::action(0, label, false) }
    }
    pub fn submenu(label: &str, sub: Vec<Item>) -> Item {
        let mut it = Item::action(0, label, !sub.is_empty());
        it.sub = sub;
        it.keep_open = true;
        it
    }
    pub fn checked(mut self, on: bool) -> Item {
        self.checked = on;
        self
    }
    pub fn switch(id: usize, label: &str, on: bool) -> Item {
        Item { title: true, toggle: Some(on), keep_open: true, ..Item::action(id, label, true) }
    }
    pub fn with_lead(mut self, s: nacre_core::symbols::Sym, on: bool) -> Item {
        self.lead = Some((s, on));
        self
    }
    pub fn with_trail(mut self, s: Vec<nacre_core::symbols::Sym>) -> Item {
        self.trail = s;
        self
    }
    pub fn keep_open(mut self) -> Item {
        self.keep_open = true;
        self
    }
    pub fn with_sym(mut self, s: Option<nacre_core::symbols::Sym>) -> Item {
        self.sym = s;
        self
    }
    pub fn with_accel(mut self, a: &str) -> Item {
        self.accel = a.to_string();
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Card {
    pub radius: f32,
    pub pad: f32,
    pub min_w: f32,
}

const T_HIDE: usize = 77;

struct Live {
    rows: Vec<(f32, f32, Item)>,
    size: (f32, f32),
    hover: Option<usize>,
    highlight: SpriteVisual,
    boxes: Vec<windows::UI::Composition::ContainerVisual>,
    pad: f32,
    hl_max: Option<f32>,
    owner_hides: bool,
    win_rect: (i32, i32, i32, i32),
    dpi: f32,
    gfx: Gfx,
    tier: Tier,
}

struct SubMenu {
    popup: Popup,
    content: windows::UI::Composition::ContainerVisual,
    highlight: SpriteVisual,
    rect: (i32, i32, i32, i32),
    parent_row: Option<usize>,
}

thread_local! {
    static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
    static SUBLIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
    static SUB: RefCell<Option<SubMenu>> = const { RefCell::new(None) };
}

fn close_submenu() {
    nacre_platform::input::set_extra_rect(None);
    SUBLIVE.with(|c| *c.borrow_mut() = None);
    SUB.with(|c| {
        if let Some(sub) = c.borrow_mut().as_mut() {
            sub.parent_row = None;
            sub.rect = (0, 0, 0, 0);
            sub.popup.hide();
        }
    });
}

fn cursor_in_sub() -> bool {
    SUB.with(|c| {
        let b = c.borrow();
        let Some(sub) = b.as_ref() else { return false };
        if !sub.popup.is_visible() {
            return false;
        }
        let mut pt = windows::Win32::Foundation::POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let (l, t, r, bt) = sub.rect;
        pt.x >= l && pt.x < r && pt.y >= t && pt.y < bt
    })
}

fn tint(src: &[u8], rgb: [u8; 3]) -> Vec<u8> {
    let mut out = src.to_vec();
    for px in out.chunks_exact_mut(4) {
        let a = px[3] as u32;
        px[0] = (rgb[2] as u32 * a / 255) as u8;
        px[1] = (rgb[1] as u32 * a / 255) as u8;
        px[2] = (rgb[0] as u32 * a / 255) as u8;
    }
    out
}

fn row_at(l: &Live, x: f32, y: f32) -> Option<usize> {
    if x < 0.0 || y < 0.0 || x >= l.size.0 || y >= l.size.1 {
        return None;
    }
    l.rows.iter().position(|(ry, rh, it)| y >= *ry && y < ry + rh && !it.separator && it.enabled)
}

fn set_hover(live: &mut Live, hit: Option<usize>) {
    let comp = live.highlight.Compositor().ok();
    let row_center = |i: usize| Vector3 { X: live.size.0 / 2.0, Y: live.rows[i].0 + live.rows[i].1 / 2.0, Z: 0.0 };
    if let (Some(comp), Some(old)) = (&comp, live.hover) {
        if let Some(b) = live.boxes.get(old) {
            let _ = crate::motion::hover_pop(comp, b, row_center(old), 1.0);
        }
    }
    if let (Some(comp), Some(new)) = (&comp, hit) {
        let k = crate::motion::fit_pop(crate::motion::HOVER_ROW, live.size.0 / 2.0 - live.pad, live.pad);
        if let Some(b) = live.boxes.get(new) {
            let _ = crate::motion::hover_pop(comp, b, row_center(new), k);
        }
        let _ = live.highlight.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
        let hc = Vector3 { X: live.size.0 / 2.0 - live.pad, Y: live.rows[new].1 / 2.0, Z: 0.0 };
        let _ = crate::motion::hover_pop(comp, &live.highlight, hc, k);
    }
    live.hover = hit;
    match hit {
        Some(i) => {
            let (ry, rh, _) = &live.rows[i];
            let _ = live.highlight.SetOffset(Vector3 { X: live.pad, Y: *ry, Z: 0.0 });
            let _ = live.highlight.SetSize(Vector2 { X: live.size.0 - 2.0 * live.pad, Y: *rh });
            if let Ok(comp) = live.highlight.Compositor() {
                if let (Ok(g), Ok(clip)) = (comp.CreateRoundedRectangleGeometry(), comp.CreateGeometricClip()) {
                    let r = match live.hl_max {
                        Some(m) => (*rh / 2.0).min(m),
                        None => (*rh / 3.0).clamp(6.0, 9.0),
                    };
                    let _ = g.SetSize(Vector2 { X: live.size.0 - 2.0 * live.pad, Y: *rh });
                    let _ = g.SetCornerRadius(Vector2 { X: r, Y: r });
                    let _ = clip.SetGeometry(&g);
                    let _ = live.highlight.SetClip(&clip);
                }
            }
            let _ = live.highlight.SetOpacity(1.0);
        }
        None => {
            let _ = live.highlight.SetOpacity(0.0);
        }
    }
}

fn rounded(comp: &Compositor, r: (f32, f32, f32, f32), radius: f32, c: Color) -> Result<SpriteVisual> {
    let v = comp.CreateSpriteVisual()?;
    v.SetBrush(&comp.CreateColorBrushWithColor(c)?)?;
    v.SetSize(Vector2 { X: r.2, Y: r.3 })?;
    v.SetOffset(Vector3 { X: r.0, Y: r.1, Z: 0.0 })?;
    let g = comp.CreateRoundedRectangleGeometry()?;
    g.SetSize(Vector2 { X: r.2, Y: r.3 })?;
    g.SetCornerRadius(Vector2 { X: radius, Y: radius })?;
    let clip = comp.CreateGeometricClip()?;
    clip.SetGeometry(&g)?;
    v.SetClip(&clip)?;
    Ok(v)
}

fn xy(lp: LPARAM) -> (f32, f32) {
    ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32)
}

unsafe extern "system" fn sub_proc(h: HWND, m: u32, _w: WPARAM, l: LPARAM) -> LRESULT {
    let target = HWND(TARGET.load(Ordering::Relaxed) as *mut _);
    let parent = HWND(PARENT_HWND.load(Ordering::Relaxed) as *mut _);
    match m {
        x if x == nacre_platform::touch::WM_TABLET_GESTURE_STATUS => LRESULT(nacre_platform::touch::TABLET_DISABLE_FLAGS),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            let (x, y) = xy(l);
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            SUBLIVE.with(|c| {
                if let Some(live) = c.borrow_mut().as_mut() {
                    let hit = row_at(live, x, y).filter(|i| live.rows[*i].2.toggle.is_none());
                    if hit != live.hover {
                        set_hover(live, hit);
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            SUBLIVE.with(|c| {
                if let Some(live) = c.borrow_mut().as_mut() {
                    if live.hover.is_some() {
                        set_hover(live, None);
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let (x, y) = xy(l);
            let picked = SUBLIVE.with(|c| {
                c.borrow().as_ref().and_then(|live| {
                    row_at(live, x, y).and_then(|i| {
                        let it = &live.rows[i].2;
                        (it.sub.is_empty() && it.id != 0).then_some((it.id, it.keep_open || live.owner_hides))
                    })
                })
            });
            if let Some((id, keep)) = picked {
                if !keep {
                    close_submenu();
                    nacre_platform::input::end_dismiss();
                    let _ = ShowWindow(parent, SW_HIDE);
                }
                let _ = PostMessageW(Some(target), MENU_PICK, WPARAM(id), LPARAM(0));
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, _w, l),
    }
}

fn sync_submenu_for_hover(live: &Live, hit: Option<usize>) {
    let Some(i) = hit else {
        close_submenu();
        return;
    };
    let (ry, _, ref it) = live.rows[i];
    if it.sub.is_empty() {
        close_submenu();
        return;
    }
    let already = SUB.with(|c| c.borrow().as_ref().is_some_and(|s| s.popup.is_visible() && s.parent_row == Some(i)));
    if already {
        return;
    }
    let Ok(comp) = live.highlight.Compositor() else { return };
    let d = live.dpi;
    let items = it.sub.clone();
    let _ = SUB.with(|c| -> Result<()> {
        let mut guard = c.borrow_mut();
        if guard.is_none() {
            let mut popup = Popup::new(&comp, w!("NacreSubMenu"), Some(sub_proc), WINDOW_EX_STYLE(0), crate::prefs::glass((10.0, 10.0), 12.0 * d, crate::prefs::Role::Dark))?;
            let _ = popup.panel.set_tier(live.tier);
            let highlight = comp.CreateSpriteVisual()?;
            highlight.SetBrush(&comp.CreateColorBrushWithColor(crate::prefs::accent_c(235))?)?;
            highlight.SetOpacity(0.0)?;
            let content = comp.CreateContainerVisual()?;
            popup.content.Children()?.InsertAtTop(&highlight)?;
            popup.content.Children()?.InsertAtTop(&content)?;
            *guard = Some(SubMenu { popup, content, highlight, rect: (0, 0, 0, 0), parent_row: None });
        }
        let sub = guard.as_mut().unwrap();
        let _ = sub.popup.panel.set_tier(live.tier);
        let radius = 13.0 * d;
        let look = crate::prefs::look(crate::prefs::Role::Themed);
        let base = GlassParams::dark((10.0, 10.0), radius);
        let _ = sub.popup.panel.set_params(crate::prefs::apply(base, &look));
        let ink: [u8; 3] = if look.dark { [255, 255, 255] } else { [24, 24, 28] };
        let pad = 6.0 * d;
        let (row_h, sep_h, text_px) = (24.0 * d, 11.0 * d, (14.0 * d).round() as i32);
        let style = Style { px: text_px, weight: 400 };
        let has_sym = items.iter().any(|x| x.sym.is_some() || x.checked);
        let sym_w = if has_sym { 22.0 * d } else { 0.0 };
        let label_x = pad + 12.0 * d + sym_w;
        let widest = items
            .iter()
            .filter(|x| !x.separator)
            .map(|x| {
                let mut r = label_x + measure(&x.label, &style).0 as f32;
                if !x.accel.is_empty() {
                    r += measure(&x.accel, &style).0 as f32 + 24.0 * d;
                }
                r
            })
            .fold(110.0f32, f32::max);
        let w = (widest + pad + 14.0 * d).max(168.0 * d);
        let mut rows = Vec::new();
        let mut cy = pad;
        for item in items {
            let h = if item.separator { sep_h } else { row_h };
            rows.push((cy, h, item));
            cy += h;
        }
        let h = cy + pad;
        if let Ok(kids) = sub.content.Children() {
            let _ = kids.RemoveAll();
        }
        let mut boxes = Vec::new();
        for (sry, srh, sit) in &rows {
            let rb = comp.CreateContainerVisual()?;
            sub.content.Children()?.InsertAtTop(&rb)?;
            boxes.push(rb.clone());
            if sit.separator {
                let line = comp.CreateSpriteVisual()?;
                line.SetSize(Vector2 { X: w - 2.0 * pad - 8.0 * d, Y: 1.0 })?;
                line.SetOffset(Vector3 { X: pad + 4.0 * d, Y: sry + srh / 2.0, Z: 0.0 })?;
                line.SetBrush(&comp.CreateColorBrushWithColor(Color { A: if look.dark { 36 } else { 46 }, R: ink[0], G: ink[1], B: ink[2] })?)?;
                rb.Children()?.InsertAtTop(&line)?;
                continue;
            }
            let (tw, th) = measure(&sit.label, &style);
            if let Some(bmp) = render(&sit.label, &style, tw + 2, th) {
                let surface = live.gfx.surface_from_bgra(bmp.w, bmp.h, &tint(&bmp.bgra, ink))?;
                let brush = comp.CreateSurfaceBrushWithSurface(&surface)?;
                brush.SetStretch(CompositionStretch::None)?;
                let s = comp.CreateSpriteVisual()?;
                s.SetBrush(&brush)?;
                s.SetSize(Vector2 { X: (tw + 2) as f32, Y: th as f32 })?;
                s.SetOffset(Vector3 { X: label_x, Y: sry + (srh - th as f32) / 2.0, Z: 0.0 })?;
                s.SetOpacity(if sit.enabled { 1.0 } else { 0.38 })?;
                rb.Children()?.InsertAtTop(&s)?;
            }
            let left_sym = sit.sym.or(sit.checked.then_some(nacre_core::symbols::Sym::Check));
            if let Some(sym) = left_sym {
                let n = (13.0 * d).round() as u32;
                let data = nacre_core::symbols::render(sym, n, ink);
                let surface = live.gfx.surface_from_bgra(n, n, &data)?;
                let brush = comp.CreateSurfaceBrushWithSurface(&surface)?;
                brush.SetStretch(CompositionStretch::None)?;
                let s = comp.CreateSpriteVisual()?;
                s.SetBrush(&brush)?;
                s.SetSize(Vector2 { X: n as f32, Y: n as f32 })?;
                s.SetOffset(Vector3 { X: pad + 10.0 * d, Y: sry + (srh - n as f32) / 2.0, Z: 0.0 })?;
                s.SetOpacity(if sit.enabled { 0.92 } else { 0.38 })?;
                rb.Children()?.InsertAtTop(&s)?;
            }
        }
        let (wi, hi) = (w.ceil() as i32, h.ceil() as i32);
        let (pl, pt_y, pr, _) = live.win_rect;
        let mon = nacre_platform::monitors::at(pl, pt_y).area;
        let sx = if pr + 3 + wi <= mon.right() - 4 { pr + 3 } else { (pl - wi - 3).max(mon.x + 4) };
        let sy = (pt_y + (ry - pad).round() as i32).clamp(mon.y + 4, (mon.bottom() - hi - 4).max(mon.y + 4));
        sub.popup.set_rect(sx, sy, wi, hi)?;
        sub.popup.panel.set_radius(radius)?;
        sub.highlight.SetOpacity(0.0)?;
        sub.highlight.SetBrush(&comp.CreateColorBrushWithColor(crate::prefs::accent_c(235))?)?;
        sub.rect = (sx, sy, sx + wi, sy + hi);
        sub.parent_row = Some(i);
        SUBLIVE.with(|sc| {
            *sc.borrow_mut() = Some(Live {
                rows,
                size: (w, h),
                hover: None,
                highlight: sub.highlight.clone(),
                boxes,
                pad,
                hl_max: None,
                owner_hides: live.owner_hides,
                win_rect: sub.rect,
                dpi: d,
                gfx: live.gfx.clone(),
                tier: live.tier,
            });
        });
        nacre_platform::input::set_extra_rect(Some(sub.rect));
        sub.popup.show();
        sub.popup.fade_in(&comp, true);
        Ok(())
    });
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let target = HWND(TARGET.load(Ordering::Relaxed) as *mut _);
    match m {
        x if x == nacre_platform::touch::WM_TABLET_GESTURE_STATUS => LRESULT(nacre_platform::touch::TABLET_DISABLE_FLAGS),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            let (x, y) = xy(l);
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            LIVE.with(|c| {
                if let Some(live) = c.borrow_mut().as_mut() {
                    let hit = row_at(live, x, y).filter(|i| live.rows[*i].2.toggle.is_none());
                    if hit != live.hover {
                        set_hover(live, hit);
                        sync_submenu_for_hover(live, hit);
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if !cursor_in_sub() {
                LIVE.with(|c| {
                    if let Some(live) = c.borrow_mut().as_mut() {
                        if live.hover.is_some() {
                            set_hover(live, None);
                            close_submenu();
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let (x, y) = xy(l);
            let picked = LIVE.with(|c| {
                c.borrow().as_ref().and_then(|live| {
                    row_at(live, x, y).and_then(|i| {
                        let it = &live.rows[i].2;
                        it.sub.is_empty().then_some((it.id, it.keep_open || live.owner_hides))
                    })
                })
            });
            if let Some((id, keep)) = picked {
                if !keep {
                    close_submenu();
                    nacre_platform::input::end_dismiss();
                    let _ = ShowWindow(h, SW_HIDE);
                }
                if id != 0 {
                    let _ = PostMessageW(Some(target), MENU_PICK, WPARAM(id), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        WM_TIMER if w.0 == T_HIDE => {
            let _ = KillTimer(Some(h), T_HIDE);
            let _ = ShowWindow(h, SW_HIDE);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

pub struct Menu {
    target: HWND,
    popup: Popup,
    content: windows::UI::Composition::ContainerVisual,
    highlight: SpriteVisual,
    dpi: f32,
    tier: Tier,
    card: Option<Card>,
    closing: bool,
    pop_at: Vector3,
}

impl Menu {
    pub fn new(comp: &Compositor, dock_hwnd: HWND, dpi: f32, tier: Tier) -> Result<Menu> {
        let mut popup = Popup::new(comp, w!("NacreMenu"), Some(proc), WINDOW_EX_STYLE(0), crate::prefs::glass((10.0, 10.0), 12.0 * dpi, crate::prefs::Role::Dark))?;
        let _ = popup.panel.set_tier(tier);
        let highlight = comp.CreateSpriteVisual()?;
        highlight.SetBrush(&comp.CreateColorBrushWithColor(crate::prefs::accent_c(235))?)?;
        highlight.SetOpacity(0.0)?;
        let clip = comp.CreateRoundedRectangleGeometry()?;
        clip.SetCornerRadius(Vector2 { X: 7.0 * dpi, Y: 7.0 * dpi })?;
        let _ = &mut popup;
        let content = comp.CreateContainerVisual()?;
        popup.content.Children()?.InsertAtTop(&highlight)?;
        popup.content.Children()?.InsertAtTop(&content)?;
        Ok(Menu { target: dock_hwnd, popup, content, highlight, dpi, tier, card: None, closing: false, pop_at: Vector3 { X: 0.0, Y: 0.0, Z: 0.0 } })
    }

    pub fn set_card(&mut self, card: Option<Card>) {
        self.card = card;
    }

    pub fn set_dpi(&mut self, dpi: f32) {
        self.dpi = dpi;
    }

    pub fn show_card(&mut self, comp: &Compositor, gfx: &Gfx, items: Vec<Item>, x: i32, top: i32, right_aligned: bool) -> Result<()> {
        self.show_impl(comp, gfx, items, x, top, false, right_aligned)
    }

    pub fn hide_animated(&mut self, comp: &Compositor) {
        if !self.popup.is_visible() || self.closing {
            return;
        }
        close_submenu();
        nacre_platform::input::end_dismiss();
        LIVE.with(|c| *c.borrow_mut() = None);
        if crate::motion::pop_out(comp, self.popup.root(), self.pop_at, 0.92, crate::motion::CC_CLOSE_MS).is_ok() {
            self.closing = true;
            unsafe {
                SetTimer(Some(self.popup.hwnd), T_HIDE, crate::motion::CC_CLOSE_MS + 20, None);
            }
        } else {
            self.popup.hide();
        }
    }

    pub fn apply_look(&mut self, p: GlassParams) {
        let _ = self.popup.panel.set_params(p);
    }

    pub fn set_tier(&mut self, t: Tier) {
        self.tier = t;
        let _ = self.popup.panel.set_tier(t);
    }

    pub fn destroy(&mut self) {
        close_submenu();
        nacre_platform::input::end_dismiss();
        LIVE.with(|c| *c.borrow_mut() = None);
        unsafe {
            let _ = DestroyWindow(self.popup.hwnd);
        }
    }

    pub fn show(&mut self, comp: &Compositor, gfx: &Gfx, items: Vec<Item>, x: i32, y: i32) -> Result<()> {
        self.show_impl(comp, gfx, items, x, y, true, false)
    }

    pub fn show_below(&mut self, comp: &Compositor, gfx: &Gfx, items: Vec<Item>, x: i32, top: i32) -> Result<()> {
        self.show_impl(comp, gfx, items, x, top, false, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn show_impl(&mut self, comp: &Compositor, gfx: &Gfx, items: Vec<Item>, x: i32, y: i32, above: bool, right_aligned: bool) -> Result<()> {
        close_submenu();
        TARGET.store(self.target.0 as isize, Ordering::Relaxed);
        PARENT_HWND.store(self.popup.hwnd.0 as isize, Ordering::Relaxed);
        let d = self.dpi;
        if self.closing {
            self.closing = false;
            unsafe {
                let _ = KillTimer(Some(self.popup.hwnd), T_HIDE);
            }
            self.popup.hide();
        }
        let refresh = self.popup.is_visible();
        let card = self.card;
        let radius = card.map_or(13.0, |c| c.radius) * d;
        let look = crate::prefs::look(crate::prefs::Role::Themed);
        let base = GlassParams::dark((10.0, 10.0), radius);
        let _ = self.popup.panel.set_params(crate::prefs::apply(base, &look));
        let ink: [u8; 3] = if look.dark { [255, 255, 255] } else { [24, 24, 28] };
        let pad = card.map_or(6.0, |c| c.pad) * d;
        let (row_h, sep_h, text_px) = (24.0 * d, 11.0 * d, (14.0 * d).round() as i32);
        let style = Style { px: text_px, weight: 400 };
        let head_px = (12.0 * d).round() as i32;
        let style_of = |it: &Item| Style { px: if it.heading { head_px } else { text_px }, weight: if it.title { 700 } else if it.heading { 600 } else { 400 } };
        let has_sym = items.iter().any(|i| i.sym.is_some() || i.checked);
        let sym_w = if has_sym { 24.0 * d } else { 0.0 };
        let lead_d = 26.0 * d;
        let sw = (32.0 * d, 19.0 * d);
        let trail_px = 14.0 * d;
        let label_x = |it: &Item| if it.lead.is_some() { pad + 8.0 * d + lead_d + 10.0 * d } else { pad + 12.0 * d + sym_w };
        let rich = items.iter().any(|i| i.lead.is_some() || i.toggle.is_some());
        let widest = items
            .iter()
            .filter(|i| !i.separator)
            .map(|i| {
                let mut r = label_x(i) + measure(&i.label, &style_of(i)).0 as f32;
                if !i.accel.is_empty() {
                    r += measure(&i.accel, &style).0 as f32 + 28.0 * d;
                }
                if i.toggle.is_some() {
                    r += sw.0 + 20.0 * d;
                }
                let trails = i.trail.len() + usize::from(!i.sub.is_empty());
                if trails > 0 {
                    r += trails as f32 * (trail_px + 6.0 * d) + 14.0 * d;
                }
                r
            })
            .fold(80.0f32, f32::max);
        let w = (widest + pad + 12.0 * d).max(card.map_or(if rich { 270.0 } else { 170.0 }, |c| c.min_w) * d);
        let mut rows = Vec::new();
        let mut cy = pad;
        for it in items {
            let h = if it.separator {
                sep_h
            } else if it.title {
                34.0 * d
            } else if it.lead.is_some() {
                lead_d + 8.0 * d
            } else if it.heading {
                26.0 * d
            } else {
                row_h
            };
            rows.push((cy, h, it));
            cy += h;
        }
        let h = cy + pad;

        if let Ok(kids) = self.content.Children() {
            let _ = kids.RemoveAll();
        }
        let tex = |label: &str, st: &Style| -> Result<Option<(SpriteVisual, f32, f32)>> {
            let (tw, th) = measure(label, st);
            let tw = tw + 2;
            let Some(bmp) = render(label, st, tw, th) else { return Ok(None) };
            let surface = gfx.surface_from_bgra(bmp.w, bmp.h, &tint(&bmp.bgra, ink))?;
            let brush = comp.CreateSurfaceBrushWithSurface(&surface)?;
            brush.SetStretch(CompositionStretch::None)?;
            let s = comp.CreateSpriteVisual()?;
            s.SetBrush(&brush)?;
            s.SetSize(Vector2 { X: tw as f32, Y: th as f32 })?;
            Ok(Some((s, tw as f32, th as f32)))
        };
        let symbol = |sym: nacre_core::symbols::Sym, n: u32, rgb: [u8; 3]| -> Result<SpriteVisual> {
            let data = nacre_core::symbols::render(sym, n, rgb);
            let surface = gfx.surface_from_bgra(n, n, &data)?;
            let brush = comp.CreateSurfaceBrushWithSurface(&surface)?;
            brush.SetStretch(CompositionStretch::None)?;
            let s = comp.CreateSpriteVisual()?;
            s.SetBrush(&brush)?;
            s.SetSize(Vector2 { X: n as f32, Y: n as f32 })?;
            Ok(s)
        };
        let gray = Color { A: if look.dark { 46 } else { 30 }, R: ink[0], G: ink[1], B: ink[2] };
        let mut boxes: Vec<(windows::UI::Composition::ContainerVisual, f32)> = Vec::new();
        for (ry, rh, it) in &rows {
            let rb = comp.CreateContainerVisual()?;
            self.content.Children()?.InsertAtTop(&rb)?;
            boxes.push((rb.clone(), ry + rh / 2.0));
            if it.separator {
                let line = comp.CreateSpriteVisual()?;
                line.SetSize(Vector2 { X: w - 2.0 * pad - 8.0 * d, Y: 1.0 })?;
                line.SetOffset(Vector3 { X: pad + 4.0 * d, Y: ry + rh / 2.0, Z: 0.0 })?;
                line.SetBrush(&comp.CreateColorBrushWithColor(Color { A: if look.dark { 36 } else { 46 }, R: ink[0], G: ink[1], B: ink[2] })?)?;
                rb.Children()?.InsertAtTop(&line)?;
                continue;
            }
            if let Some((s, _, th)) = tex(&it.label, &style_of(it))? {
                let dy = if it.heading { 3.0 * d } else { 0.0 };
                s.SetOffset(Vector3 { X: label_x(it), Y: ry + (rh - th) / 2.0 + dy, Z: 0.0 })?;
                s.SetOpacity(if it.heading { 0.5 } else if it.enabled { 1.0 } else { 0.38 })?;
                rb.Children()?.InsertAtTop(&s)?;
            }
            let left_sym = it.sym.or(it.checked.then_some(nacre_core::symbols::Sym::Check));
            if let Some(sym) = left_sym {
                let n = (14.0 * d).round() as u32;
                let s = symbol(sym, n, ink)?;
                s.SetOffset(Vector3 { X: pad + 11.0 * d, Y: ry + (rh - n as f32) / 2.0, Z: 0.0 })?;
                s.SetOpacity(if it.enabled { 0.92 } else { 0.38 })?;
                rb.Children()?.InsertAtTop(&s)?;
            }
            if let Some((sym, on)) = it.lead {
                let (cx, cy) = (pad + 8.0 * d, ry + (rh - lead_d) / 2.0);
                let disc = rounded(comp, (cx, cy, lead_d, lead_d), lead_d / 2.0, if on { crate::prefs::accent_c(255) } else { gray })?;
                rb.Children()?.InsertAtTop(&disc)?;
                let n = (15.0 * d).round() as u32;
                let s = symbol(sym, n, if on { [255, 255, 255] } else { ink })?;
                s.SetOffset(Vector3 { X: (cx + (lead_d - n as f32) / 2.0).round(), Y: (cy + (lead_d - n as f32) / 2.0).round(), Z: 0.0 })?;
                s.SetOpacity(if on { 1.0 } else { 0.85 })?;
                rb.Children()?.InsertAtTop(&s)?;
            }
            if let Some(on) = it.toggle {
                let (tx, ty) = (w - pad - 10.0 * d - sw.0, ry + (rh - sw.1) / 2.0);
                let off = Color { A: if look.dark { 70 } else { 50 }, ..gray };
                let track = rounded(comp, (tx, ty, sw.0, sw.1), sw.1 / 2.0, if on { crate::prefs::accent_c(255) } else { off })?;
                rb.Children()?.InsertAtTop(&track)?;
                let k = sw.1 - 4.0 * d;
                let kx = if on { tx + sw.0 - 2.0 * d - k } else { tx + 2.0 * d };
                let knob = rounded(comp, (kx, ty + 2.0 * d, k, k), k / 2.0, Color { A: 255, R: 255, G: 255, B: 255 })?;
                rb.Children()?.InsertAtTop(&knob)?;
            }
            let mut rx = w - pad - 12.0 * d;
            if !it.sub.is_empty() {
                let n = (13.0 * d).round() as u32;
                let s = symbol(nacre_core::symbols::Sym::ChevronRight, n, ink)?;
                rx -= n as f32;
                s.SetOffset(Vector3 { X: rx.round(), Y: (ry + (rh - n as f32) / 2.0).round(), Z: 0.0 })?;
                s.SetOpacity(if it.enabled { 0.72 } else { 0.35 })?;
                rb.Children()?.InsertAtTop(&s)?;
                rx -= 6.0 * d;
            }
            for sym in it.trail.iter().rev() {
                let n = trail_px.round() as u32;
                let s = symbol(*sym, n, ink)?;
                rx -= n as f32;
                s.SetOffset(Vector3 { X: rx.round(), Y: (ry + (rh - n as f32) / 2.0).round(), Z: 0.0 })?;
                s.SetOpacity(0.7)?;
                rb.Children()?.InsertAtTop(&s)?;
                rx -= 6.0 * d;
            }
            if !it.accel.is_empty() {
                if let Some((s, aw, ah)) = tex(&it.accel, &style)? {
                    s.SetOffset(Vector3 { X: w - pad - 12.0 * d - aw, Y: ry + (rh - ah) / 2.0, Z: 0.0 })?;
                    s.SetOpacity(if it.enabled { 0.55 } else { 0.3 })?;
                    rb.Children()?.InsertAtTop(&s)?;
                }
            }
        }
        let (wi, hi) = (w.ceil() as i32, h.ceil() as i32);
        let anchor = x;
        let x = if right_aligned { x - wi } else { x };
        let mon = nacre_platform::monitors::at(anchor, if above { y - 1 } else { y }).area;
        let px = mon.clamp_x(x, wi, 4);
        let py = if above { mon.clamp_y(y - hi, hi, 4) } else { y.clamp(mon.y, (mon.bottom() - hi - 4).max(mon.y)) };
        self.popup.set_rect(px, py, wi, hi)?;
        self.popup.panel.set_radius(radius)?;
        self.highlight.SetOpacity(0.0)?;
        self.highlight.SetBrush(&comp.CreateColorBrushWithColor(crate::prefs::accent_c(235))?)?;
        LIVE.with(|c| {
            *c.borrow_mut() = Some(Live {
                rows,
                size: (w, h),
                hover: None,
                highlight: self.highlight.clone(),
                boxes: boxes.iter().map(|b| b.0.clone()).collect(),
                pad,
                hl_max: card.map(|_| (radius - pad).max(6.0 * d)),
                owner_hides: card.is_some(),
                win_rect: (px, py, px + wi, py + hi),
                dpi: d,
                gfx: gfx.clone(),
                tier: self.tier,
            });
        });
        if refresh {
            let mut pt = windows::Win32::Foundation::POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
            }
            let (cx, cy) = ((pt.x - px) as f32, (pt.y - py) as f32);
            LIVE.with(|c| {
                if let Some(live) = c.borrow_mut().as_mut() {
                    let hit = row_at(live, cx, cy).filter(|i| live.rows[*i].2.toggle.is_none());
                    set_hover(live, hit);
                }
            });
        } else if card.is_some() {
            let ax = if right_aligned { wi as f32 - 24.0 * d } else { ((anchor - px) as f32 + 12.0 * d).clamp(0.0, wi as f32) };
            self.pop_at = Vector3 { X: ax, Y: 0.0, Z: 0.0 };
            self.popup.show();
            let _ = crate::motion::pop_in(comp, self.popup.root(), self.pop_at, 0.95, 1.0, 0, crate::motion::CC_OPEN_MS);
            for (i, (rb, cy)) in boxes.iter().enumerate() {
                let _ = crate::motion::pop_in(comp, rb, Vector3 { X: w / 2.0, Y: *cy, Z: 0.0 }, 0.96, 1.0, 20 + i as u32 * 8, 220);
            }
        } else {
            self.popup.show();
            self.popup.fade_in(comp, !above);
        }
        nacre_platform::input::begin_dismiss((px, py, px + wi, py + hi), self.target.0 as isize, MENU_CLOSE);
        Ok(())
    }

    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(self.popup.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    pub fn hide(&self) {
        close_submenu();
        nacre_platform::input::end_dismiss();
        unsafe {
            let _ = KillTimer(Some(self.popup.hwnd), T_HIDE);
        }
        self.popup.hide();
    }

    pub fn is_open(&self) -> bool {
        self.popup.is_visible() && !self.closing
    }
}
