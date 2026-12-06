use crate::popup::Popup;
use crate::prefs;
use nacre_core::display::Area;
use nacre_platform::icons::Bitmap;
use nacre_platform::notifs::NoticeItem;
use nacre_platform::text::{measure, render, render_face, Style, ICON_FACE};
use nacre_platform::{activity, launch, monitors, power, sys, time};
use nacre_ui::gfx::Gfx;
use nacre_ui::glass::{GlassPanel, GlassParams, Tier};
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
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{Interface, HSTRING};
use windows_numerics::{Vector2, Vector3};

const WM_NC_CLOSE: u32 = WM_APP + 225;
const WM_NC_UPDATE: u32 = WM_APP + 226;
const T_HIDE: usize = 1;

const COL_W_DP: f32 = 344.0;
const PAD_DP: f32 = 12.0;
const SLIDE_IN_MS: u32 = 270;
const SLIDE_OUT_MS: u32 = 185;

#[derive(Clone)]
pub struct StoredNotice {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    pub time_label: String,
    pub icon: Option<Bitmap>,
}

static HISTORY: Mutex<Vec<StoredNotice>> = Mutex::new(Vec::new());
static NC_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub fn record(item: &NoticeItem) {
    let now = time::local_now();
    let time_label = format!("{:02}:{:02}", now.hour, now.minute);
    let mut g = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|x| x.id != item.id);
    g.insert(
        0,
        StoredNotice {
            id: item.id,
            app: item.app.clone(),
            aumid: item.aumid.clone(),
            title: item.title.clone(),
            body: item.body.clone(),
            time_label,
            icon: item.icon.clone(),
        },
    );
    if g.len() > 60 {
        g.truncate(60);
    }
    drop(g);
    let h = NC_HWND.load(std::sync::atomic::Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), WM_NC_UPDATE, WPARAM(0), LPARAM(0));
        }
    }
}

#[derive(Clone)]
enum NcAct {
    ClearAll,
    ClearGroup(String),
    ToggleExpand(String),
    OpenNotice(String),
    EditWidgets,
    OpenWinNotifs,
    OpenActivityMon,
}

struct NcWin {
    popup: Popup,
    comp: Compositor,
    gfx: Gfx,
    slide_vis: ContainerVisual,
    cards: Vec<GlassPanel>,
    area: Area,
    bar_h: i32,
    dpi: f32,
    size: (f32, f32),
    scroll: f32,
    max_scroll: f32,
    closing: bool,
    expanded: HashSet<String>,
    hits: Vec<((f32, f32, f32, f32), NcAct)>,
    cache: HashMap<String, (CompositionDrawingSurface, i32, i32)>,
}

thread_local! {
    static NC: RefCell<Option<Box<NcWin>>> = const { RefCell::new(None) };
    static COMP_REF: RefCell<Option<Compositor>> = const { RefCell::new(None) };
}

pub fn init(comp: &Compositor) {
    COMP_REF.with(|c| *c.borrow_mut() = Some(comp.clone()));
}

pub fn is_open() -> bool {
    NC.with(|c| c.borrow().as_ref().is_some_and(|w| !w.closing))
}

pub fn toggle_default() {
    let Some(comp) = COMP_REF.with(|c| c.borrow().clone()) else { return };
    let mon = monitors::under_cursor();
    let bar_h = (28.0 * mon.scale()).round() as i32;
    toggle(&comp, mon.area, bar_h, mon.scale());
}

pub fn toggle(comp: &Compositor, area: Area, bar_h: i32, dpi: f32) {
    if is_open() {
        close();
    } else {
        open(comp, area, bar_h, dpi);
    }
}

pub fn close() {
    let anim_hide = NC.with(|c| {
        let mut b = c.borrow_mut();
        let Some(w) = b.as_mut() else { return None };
        if w.closing {
            return None;
        }
        w.closing = true;
        nacre_platform::input::end_dismiss();
        let _ = slide_anim(&w.comp, &w.slide_vis, 0.0, w.size.0 + 16.0 * w.dpi, SLIDE_OUT_MS, true);
        Some(w.popup.hwnd)
    });
    if let Some(hwnd) = anim_hide {
        unsafe {
            SetTimer(Some(hwnd), T_HIDE, SLIDE_OUT_MS + 25, None);
        }
    }
}

fn destroy_now() {
    NC_HWND.store(0, std::sync::atomic::Ordering::Relaxed);
    if let Some(w) = NC.with(|c| c.borrow_mut().take()) {
        nacre_platform::input::end_dismiss();
        let hwnd = w.popup.hwnd;
        drop(w);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        sys::trim_later(2500);
    }
}

fn slide_anim(comp: &Compositor, v: &ContainerVisual, from_x: f32, to_x: f32, ms: u32, closing: bool) -> windows_core::Result<()> {
    if prefs::get().reduce_motion {
        v.SetOffset(Vector3 { X: to_x, Y: 0.0, Z: 0.0 })?;
        return Ok(());
    }
    let ease: CompositionEasingFunction = if closing {
        comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.9, Y: 0.6 })?.cast()?
    } else {
        comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.3, Y: 1.0 })?.cast()?
    };
    let a = comp.CreateVector3KeyFrameAnimation()?;
    a.InsertKeyFrame(0.0, Vector3 { X: from_x, Y: 0.0, Z: 0.0 })?;
    a.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: to_x, Y: 0.0, Z: 0.0 }, &ease)?;
    a.SetDuration(TimeSpan { Duration: ms as i64 * 10_000 })?;
    v.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from("Offset"), &a)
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

fn col(rgb: [u8; 3], a: u8) -> Color {
    Color { A: a, R: rgb[0], G: rgb[1], B: rgb[2] }
}

fn open(comp: &Compositor, area: Area, bar_h: i32, dpi: f32) {
    destroy_now();
    crate::controlcenter::close();
    crate::traymenu::close();

    let ww = (COL_W_DP * dpi).round() as i32;
    let top = area.y + bar_h + (6.0 * dpi).round() as i32;
    let wh = (area.bottom() - top - (12.0 * dpi).round() as i32).max((360.0 * dpi) as i32);
    let wx = area.right() - ww - (8.0 * dpi).round() as i32;

    // Transparent host container so each notification group & widget card has its own true Liquid Glass panel (like WacOS!)
    let mut host_gp = GlassParams::dark((ww as f32, wh as f32), 20.0 * dpi);
    host_gp.tint = Color { A: 0, R: 0, G: 0, B: 0 };
    host_gp.solid = Color { A: 0, R: 0, G: 0, B: 0 };
    host_gp.rim = Color { A: 0, R: 0, G: 0, B: 0 };
    host_gp.highlight = 0.0;
    host_gp.liquify = false;
    host_gp.wacos_liquid = false;

    let Ok(mut popup) = Popup::new_with(comp, w!("BreezeOSNotifCenter"), Some(nc_proc), WINDOW_EX_STYLE(0), host_gp, true) else {
        return;
    };
    let _ = popup.panel.set_tier(Tier::Solid);
    if popup.set_rect(wx, top, ww, wh).is_err() {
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
    let Ok(slide_vis) = comp.CreateContainerVisual() else {
        unsafe {
            let _ = DestroyWindow(popup.hwnd);
        }
        return;
    };
    let _ = slide_vis.SetSize(Vector2 { X: ww as f32, Y: wh as f32 });
    let _ = slide_vis.SetOffset(Vector3 { X: ww as f32 + 16.0 * dpi, Y: 0.0, Z: 0.0 });
    let _ = popup.content.Children().and_then(|k| k.InsertAtTop(&slide_vis));

    let hwnd = popup.hwnd;
    NC_HWND.store(hwnd.0 as isize, std::sync::atomic::Ordering::Relaxed);

    let mut nc = Box::new(NcWin {
        popup,
        comp: comp.clone(),
        gfx,
        slide_vis: slide_vis.clone(),
        cards: Vec::new(),
        area,
        bar_h,
        dpi,
        size: (ww as f32, wh as f32),
        scroll: 0.0,
        max_scroll: 0.0,
        closing: false,
        expanded: HashSet::new(),
        hits: Vec::new(),
        cache: HashMap::new(),
    });
    nc.render();
    NC.with(|c| *c.borrow_mut() = Some(nc));

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    let _ = slide_anim(comp, &slide_vis, ww as f32 + 16.0 * dpi, 0.0, SLIDE_IN_MS, false);
    nacre_platform::input::begin_dismiss((wx, top, wx + ww, top + wh), hwnd.0 as isize, WM_NC_CLOSE);
}

impl NcWin {
    fn add_glass_card(&mut self, parent: &ContainerVisual, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let gp = prefs::glass((w, h), r, prefs::Role::Themed);
        let Ok(card) = GlassPanel::new(&self.comp, parent, gp) else { return };
        let cond = sys::conditions();
        let _ = card.set_tier(if !cond.transparency || cond.battery_saver || cond.remote_session { Tier::Solid } else { Tier::Full });
        let _ = card.set_rect(x, y, w, h);
        let _ = card.set_radius(r);
        self.cards.push(card);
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

    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, parent: &ContainerVisual, s: &str, x: f32, y: f32, pt: f32, weight: i32, rgb: [u8; 3], op: f32, anchor: u8) {
        if s.is_empty() {
            return;
        }
        let px = (pt * self.dpi).round() as i32;
        let key = format!("{px}|{weight}|{rgb:?}|{s}");
        let entry = self.cache.get(&key).cloned().or_else(|| {
            if self.cache.len() > 220 {
                self.cache.clear();
            }
            let st = Style { px, weight };
            let (tw, th) = measure(s, &st);
            let bmp = render(s, &st, (tw + 2).max(2), th.max(2))?;
            let sf = self.gfx.surface_from_bgra(bmp.w, bmp.h, &recolor(&bmp, rgb)).ok()?;
            let v = (sf, tw + 2, th);
            self.cache.insert(key, v.clone());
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
        if let Ok(k) = self.slide_vis.Children() {
            let _ = k.RemoveAll();
        }
        self.cards.clear();
        self.hits.clear();

        let d = self.dpi;
        let (ww, wh) = self.size;
        let cw = ww - PAD_DP * 2.0 * d;
        let cx0 = PAD_DP * d;
        let look = prefs::look(prefs::Role::Themed);
        let fg = look.fg;
        let accent = prefs::accent();
        let s = prefs::get();

        let Ok(body) = self.comp.CreateContainerVisual() else { return };
        let _ = body.SetOffset(Vector3 { X: 0.0, Y: -self.scroll, Z: 0.0 });
        let _ = self.slide_vis.Children().and_then(|k| k.InsertAtTop(&body));

        let mut y = 6.0 * d;

        // 1. Date & Clock Header Card
        let now = time::local_now();
        let wdays = nacre_core::i18n::weekday_labels(s.lang, false, ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]);
        let wday = wdays[(nacre_core::island::calendar::weekday(now.year, now.month, now.day) as usize) % 7];
        let month = nacre_core::i18n::month_name(s.lang, now.month, "");
        let date_str = format!("{wday}, {} {month}", now.day);
        let date_h = 62.0 * d;
        self.add_glass_card(&body, cx0, y, cw, date_h, 18.0 * d);
        self.text(&body, &date_str, cx0 + 16.0 * d, y + 10.0 * d, 13.0, 600, accent, 0.95, 0);
        let time_str = if s.clock_24h {
            format!("{:02}:{:02}", now.hour, now.minute)
        } else {
            let h12 = match now.hour % 12 {
                0 => 12,
                h => h,
            };
            format!("{h12}:{:02} {}", now.minute, nacre_core::i18n::day_period(s.lang, now.hour))
        };
        self.text(&body, &time_str, cx0 + 16.0 * d, y + 29.0 * d, 21.0, 700, fg, 0.98, 0);
        y += date_h + 12.0 * d;

        // 2. Grouped Notifications Section (WacOS style)
        let notices = HISTORY.lock().map(|g| g.clone()).unwrap_or_default();
        self.text(&body, prefs::tr("Notification Center"), cx0 + 6.0 * d, y + 2.0 * d, 12.5, 700, fg, 0.72, 0);
        if !notices.is_empty() {
            let clr_w = 72.0 * d;
            let clr_x = cx0 + cw - clr_w;
            self.rect(&body, clr_x, y, clr_w, 22.0 * d, 11.0 * d, col(fg, 24));
            self.text(&body, prefs::tr("Clear All"), clr_x + clr_w * 0.5, y + 3.5 * d, 11.0, 600, fg, 0.88, 1);
            self.hits.push(((clr_x, y, clr_w, 22.0 * d), NcAct::ClearAll));
        }
        y += 28.0 * d;

        if notices.is_empty() {
            let eh = 56.0 * d;
            self.add_glass_card(&body, cx0, y, cw, eh, 16.0 * d);
            self.text(&body, prefs::tr("No new notifications"), cx0 + cw * 0.5, y + (eh - 16.0 * d) * 0.5, 13.0, 500, fg, 0.55, 1);
            y += eh + 12.0 * d;
        } else {
            // Group by app preserving newest-first group order
            let mut order: Vec<String> = Vec::new();
            let mut groups: HashMap<String, Vec<StoredNotice>> = HashMap::new();
            for n in notices {
                let key = n.app.clone();
                if !groups.contains_key(&key) {
                    order.push(key.clone());
                }
                groups.entry(key).or_default().push(n);
            }

            for app_key in order {
                let Some(items) = groups.get(&app_key) else { continue };
                let is_exp = self.expanded.contains(&app_key) || items.len() == 1;
                if is_exp {
                    if items.len() > 1 {
                        self.text(&body, &app_key, cx0 + 8.0 * d, y, 12.0, 700, fg, 0.85, 0);
                        let cx_btn = cx0 + cw - 56.0 * d;
                        self.rect(&body, cx_btn, y - 2.0 * d, 56.0 * d, 20.0 * d, 10.0 * d, col(fg, 22));
                        self.text(&body, prefs::tr("Collapse"), cx_btn + 28.0 * d, y + 1.0 * d, 10.5, 600, fg, 0.82, 1);
                        self.hits.push(((cx_btn, y - 2.0 * d, 56.0 * d, 20.0 * d), NcAct::ToggleExpand(app_key.clone())));
                        y += 22.0 * d;
                    }
                    for it in items {
                        let ch = if it.body.is_empty() { 58.0 * d } else { 74.0 * d };
                        self.add_glass_card(&body, cx0, y, cw, ch, 16.0 * d);
                        if let Some(bmp) = &it.icon {
                            if let Ok(sf) = self.gfx.surface_from_bgra(bmp.w, bmp.h, &bmp.bgra) {
                                if let (Ok(br), Ok(sp)) = (self.comp.CreateSurfaceBrushWithSurface(&sf), self.comp.CreateSpriteVisual()) {
                                    let _ = br.SetStretch(CompositionStretch::Fill);
                                    let _ = sp.SetBrush(&br);
                                    let _ = sp.SetSize(Vector2 { X: 26.0 * d, Y: 26.0 * d });
                                    let _ = sp.SetOffset(Vector3 { X: cx0 + 12.0 * d, Y: y + 12.0 * d, Z: 0.0 });
                                    let _ = body.Children().and_then(|k| k.InsertAtTop(&sp));
                                }
                            }
                        } else {
                            self.rect(&body, cx0 + 12.0 * d, y + 12.0 * d, 26.0 * d, 26.0 * d, 7.0 * d, col(accent, 210));
                            self.glyph(&body, "\u{EA8F}", cx0 + 25.0 * d, y + 25.0 * d, 12.0, [255, 255, 255], 1.0);
                        }
                        self.text(&body, &it.app, cx0 + 46.0 * d, y + 10.0 * d, 11.2, 600, fg, 0.60, 0);
                        self.text(&body, &it.time_label, cx0 + cw - 34.0 * d, y + 10.0 * d, 10.8, 400, fg, 0.48, 2);
                        // Dismiss group button
                        self.glyph(&body, "\u{E711}", cx0 + cw - 16.0 * d, y + 17.0 * d, 9.5, fg, 0.55);
                        self.hits.push(((cx0 + cw - 28.0 * d, y + 4.0 * d, 24.0 * d, 24.0 * d), NcAct::ClearGroup(app_key.clone())));

                        let t_trim: String = it.title.chars().take(38).collect();
                        self.text(&body, &t_trim, cx0 + 46.0 * d, y + 26.0 * d, 12.8, 600, fg, 0.96, 0);
                        if !it.body.is_empty() {
                            let b_trim: String = it.body.chars().take(44).collect();
                            self.text(&body, &b_trim, cx0 + 46.0 * d, y + 45.0 * d, 11.8, 400, fg, 0.72, 0);
                        }
                        self.hits.push(((cx0, y, cw - 30.0 * d, ch), NcAct::OpenNotice(it.aumid.clone())));
                        y += ch + 8.0 * d;
                    }
                } else {
                    // Collapsed WacOS stacked group card (shows deck lip underneath + count badge)
                    let top_it = &items[0];
                    let ch = 76.0 * d;
                    self.rect(&body, cx0 + 10.0 * d, y + ch - 2.0 * d, cw - 20.0 * d, 8.0 * d, 6.0 * d, col(fg, 22));
                    self.add_glass_card(&body, cx0, y, cw, ch, 16.0 * d);
                    self.rect(&body, cx0 + 12.0 * d, y + 12.0 * d, 26.0 * d, 26.0 * d, 7.0 * d, col(accent, 215));
                    self.glyph(&body, "\u{EA8F}", cx0 + 25.0 * d, y + 25.0 * d, 12.0, [255, 255, 255], 1.0);
                    self.text(&body, &top_it.app, cx0 + 46.0 * d, y + 10.0 * d, 11.5, 700, fg, 0.78, 0);
                    let badge = format!("+{}", items.len() - 1);
                    self.rect(&body, cx0 + cw - 42.0 * d, y + 9.0 * d, 30.0 * d, 18.0 * d, 9.0 * d, col(accent, 210));
                    self.text(&body, &badge, cx0 + cw - 27.0 * d, y + 10.5 * d, 10.8, 700, [255, 255, 255], 1.0, 1);

                    let t_trim: String = top_it.title.chars().take(38).collect();
                    self.text(&body, &t_trim, cx0 + 46.0 * d, y + 28.0 * d, 12.8, 600, fg, 0.96, 0);
                    let b_trim: String = top_it.body.chars().take(44).collect();
                    self.text(&body, &b_trim, cx0 + 46.0 * d, y + 47.0 * d, 11.8, 400, fg, 0.70, 0);
                    self.hits.push(((cx0, y, cw, ch + 6.0 * d), NcAct::ToggleExpand(app_key.clone())));
                    y += ch + 14.0 * d;
                }
            }
        }

        // 3. Integrated WacOS System & Activity Widget Card
        let sys_snap = activity::sample();
        let wh_card = 108.0 * d;
        self.add_glass_card(&body, cx0, y, cw, wh_card, 18.0 * d);
        self.text(&body, prefs::tr("SYSTEM MONITOR"), cx0 + 16.0 * d, y + 11.0 * d, 10.5, 700, fg, 0.55, 0);

        let cpu_total = (sys_snap.cpu_user + sys_snap.cpu_sys).clamp(0.0, 100.0);
        let mem_pct = ((sys_snap.mem_used as f32 / sys_snap.mem_total.max(1) as f32) * 100.0).clamp(0.0, 100.0);
        let bat_opt = power::battery_status();

        let metrics: [(&str, f32, [u8; 3]); 3] = [
            ("CPU", cpu_total, [10, 132, 255]),
            (prefs::tr("Memory"), mem_pct, [48, 209, 88]),
            (
                prefs::tr("Battery"),
                bat_opt.map(|(p, _)| p as f32).unwrap_or(100.0),
                [255, 159, 10],
            ),
        ];
        for (mi, (lbl, pct, bar_c)) in metrics.iter().enumerate() {
            let ry = y + 32.0 * d + mi as f32 * 23.0 * d;
            self.text(&body, lbl, cx0 + 16.0 * d, ry, 12.0, 500, fg, 0.88, 0);
            let bx = cx0 + 92.0 * d;
            let bw = cw - 152.0 * d;
            self.rect(&body, bx, ry + 5.0 * d, bw, 6.0 * d, 3.0 * d, col(fg, 28));
            self.rect(&body, bx, ry + 5.0 * d, (bw * (*pct / 100.0)).max(6.0 * d), 6.0 * d, 3.0 * d, col(*bar_c, 240));
            let val_s = if mi == 2 && bat_opt.is_none() {
                "AC".to_string()
            } else {
                format!("{:.0}%", pct)
            };
            self.text(&body, &val_s, cx0 + cw - 14.0 * d, ry, 11.5, 600, fg, 0.80, 2);
        }
        self.hits.push(((cx0, y, cw, wh_card), NcAct::OpenActivityMon));
        y += wh_card + 14.0 * d;

        // 4. Bottom Action Pills: Edit Widgets… & Windows Notifications…
        let btn_h = 32.0 * d;
        let half_w = (cw - 8.0 * d) * 0.5;
        self.add_glass_card(&body, cx0, y, half_w, btn_h, 16.0 * d);
        self.text(&body, prefs::tr("Edit Widgets…"), cx0 + half_w * 0.5, y + 8.0 * d, 12.0, 600, fg, 0.90, 1);
        self.hits.push(((cx0, y, half_w, btn_h), NcAct::EditWidgets));

        let rx2 = cx0 + half_w + 8.0 * d;
        self.add_glass_card(&body, rx2, y, half_w, btn_h, 16.0 * d);
        self.text(&body, prefs::tr("Windows Center…"), rx2 + half_w * 0.5, y + 8.0 * d, 12.0, 600, fg, 0.90, 1);
        self.hits.push(((rx2, y, half_w, btn_h), NcAct::OpenWinNotifs));
        y += btn_h + 14.0 * d;

        self.max_scroll = (y - wh).max(0.0);
    }
}

unsafe extern "system" fn nc_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER if wp.0 == T_HIDE => {
            let _ = KillTimer(Some(hwnd), T_HIDE);
            destroy_now();
            LRESULT(0)
        }
        WM_NC_CLOSE => {
            close();
            LRESULT(0)
        }
        WM_NC_UPDATE => {
            NC.with(|c| {
                if let Some(w) = c.borrow_mut().as_mut() {
                    if !w.closing {
                        w.render();
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) as i16) as f32;
            NC.with(|c| {
                if let Some(w) = c.borrow_mut().as_mut() {
                    let next = (w.scroll - delta / 120.0 * 42.0 * w.dpi).clamp(0.0, w.max_scroll);
                    if (next - w.scroll).abs() > 0.2 {
                        w.scroll = next;
                        w.render();
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32);
            let act = NC.with(|c| {
                let b = c.borrow();
                let w = b.as_ref()?;
                let sy = y + w.scroll;
                w.hits
                    .iter()
                    .rev()
                    .find(|(r, _)| x >= r.0 && x < r.0 + r.2 && sy >= r.1 && sy < r.1 + r.3)
                    .map(|(_, a)| (a.clone(), w.area, w.bar_h))
            });
            if let Some((act, area, bar_h)) = act {
                match act {
                    NcAct::ClearAll => {
                        if let Ok(mut g) = HISTORY.lock() {
                            g.clear();
                        }
                        NC.with(|c| {
                            if let Some(w) = c.borrow_mut().as_mut() {
                                w.scroll = 0.0;
                                w.render();
                            }
                        });
                    }
                    NcAct::ClearGroup(app_key) => {
                        if let Ok(mut g) = HISTORY.lock() {
                            g.retain(|n| n.app != app_key);
                        }
                        NC.with(|c| {
                            if let Some(w) = c.borrow_mut().as_mut() {
                                w.render();
                            }
                        });
                    }
                    NcAct::ToggleExpand(app_key) => {
                        NC.with(|c| {
                            if let Some(w) = c.borrow_mut().as_mut() {
                                if !w.expanded.remove(&app_key) {
                                    w.expanded.insert(app_key);
                                }
                                w.render();
                            }
                        });
                    }
                    NcAct::OpenNotice(aumid) => {
                        close();
                        if !aumid.is_empty() {
                            if aumid.contains('!') || aumid.contains('.') {
                                launch::open(&format!("shell:AppsFolder\\{aumid}"));
                            } else if let Some(exe) = nacre_platform::wins::enumerate::exe_path_of_running(&aumid) {
                                launch::open(&exe);
                            }
                        }
                    }
                    NcAct::EditWidgets => {
                        close();
                        crate::widgets::open_gallery();
                    }
                    NcAct::OpenWinNotifs => {
                        close();
                        nacre_platform::notifs::open_notification_center_on(area, bar_h);
                    }
                    NcAct::OpenActivityMon => {
                        close();
                        crate::builtin_apps::open_activity_monitor();
                    }
                }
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
