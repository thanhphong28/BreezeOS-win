use crate::{paths, prefs};
use nacre_platform::activity::{self, ActivitySnapshot, ProcEntry};
use nacre_platform::icons::{self, Bitmap, Worker};
use nacre_platform::text::{measure, render, render_face, Style, ICON_FACE};
use nacre_platform::{log, sys};
use nacre_ui::gfx::Gfx;
use nacre_ui::glass::{GlassPanel, Tier};
use nacre_ui::host::{Host, Surface};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{w, HSTRING};
use windows::UI::Color;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, Compositor, ContainerVisual};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Com::StructuredStorage::InitPropVariantFromStringVector;
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN,
    VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::{Vector2, Vector3};

pub fn open_notes() {
    unsafe {
        if let Ok(h) = FindWindowW(w!("BreezeOSNotes"), None) {
            if !h.0.is_null() {
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                }
                let _ = SetForegroundWindow(h);
                return;
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--notes").spawn();
    }
}

pub fn open_activity_monitor() {
    unsafe {
        if let Ok(h) = FindWindowW(w!("BreezeOSActivityMonitor"), None) {
            if !h.0.is_null() {
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                }
                let _ = SetForegroundWindow(h);
                return;
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--activity-monitor").spawn();
    }
}

fn stamp_aumid(hwnd: HWND, aumid: &str) {
    unsafe {
        if let Ok(store) = SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd) {
            let wide: Vec<u16> = aumid.encode_utf16().chain(std::iter::once(0)).collect();
            let ptrs = [windows::core::PCWSTR(wide.as_ptr())];
            if let Ok(pv) = InitPropVariantFromStringVector(Some(&ptrs)) {
                let _ = store.SetValue(&PKEY_AppUserModel_ID, &pv);
                let _ = store.Commit();
            }
        }
    }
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

fn xy(lp: LPARAM) -> (f32, f32) {
    ((lp.0 as i16) as f32, ((lp.0 >> 16) as i16) as f32)
}

fn ctrl_down() -> bool {
    unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 }
}

fn shift_down() -> bool {
    unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 }
}

fn clipboard_text() -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let mut res = None;
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT) {
            let ptr = GlobalLock(windows::Win32::Foundation::HGLOBAL(h.0)) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 65536 {
                    len += 1;
                }
                res = Some(String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len)).replace("\r\n", "\n"));
                let _ = GlobalUnlock(windows::Win32::Foundation::HGLOBAL(h.0));
            }
        }
        let _ = CloseClipboard();
        res
    }
}

// ============================================================================
// 1. NOTES APP (WacOS 3-Pane Glass Notes: Folders, Searchable List, Rich Editor)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteDoc {
    pub id: String,
    pub pinned: bool,
    pub trashed: bool,
    pub updated_secs: u64,
    pub content: String,
}

impl NoteDoc {
    pub fn title(&self) -> String {
        for line in self.content.lines() {
            let clean = line
                .trim()
                .trim_start_matches("# ")
                .trim_start_matches("## ")
                .trim_start_matches("- [ ] ")
                .trim_start_matches("- [x] ")
                .trim_start_matches("• ")
                .trim();
            if !clean.is_empty() {
                return clean.chars().take(48).collect();
            }
        }
        prefs::tr("New Note").to_string()
    }

    pub fn preview(&self) -> String {
        let mut skipped_title = false;
        for line in self.content.lines() {
            let clean = line
                .trim()
                .trim_start_matches("# ")
                .trim_start_matches("## ")
                .trim_start_matches("- [ ] ")
                .trim_start_matches("- [x] ")
                .trim();
            if clean.is_empty() {
                continue;
            }
            if !skipped_title {
                skipped_title = true;
                continue;
            }
            return clean.chars().take(54).collect();
        }
        prefs::tr("No additional text").to_string()
    }

    pub fn has_checklist(&self) -> bool {
        self.content.lines().any(|l| {
            let t = l.trim_start();
            t.starts_with("- [ ]") || t.starts_with("- [x]")
        })
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn notes_dir() -> PathBuf {
    let d = paths::config_dir().join("notes");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn serialize_note(n: &NoteDoc) -> String {
    format!(
        "<!-- breeze-note: pinned={} trashed={} updated={} -->\n{}",
        u8::from(n.pinned),
        u8::from(n.trashed),
        n.updated_secs,
        n.content
    )
}

pub fn parse_note(id: String, raw: &str) -> NoteDoc {
    let raw = raw.trim_start_matches('\u{feff}');
    if let Some((first, rest)) = raw.split_once('\n') {
        if let Some(meta) = first.trim().strip_prefix("<!-- breeze-note:").and_then(|s| s.strip_suffix("-->")) {
            let mut pinned = false;
            let mut trashed = false;
            let mut updated_secs = 0u64;
            for tok in meta.split_whitespace() {
                if let Some((k, v)) = tok.split_once('=') {
                    match k {
                        "pinned" => pinned = v == "1" || v == "true",
                        "trashed" => trashed = v == "1" || v == "true",
                        "updated" => updated_secs = v.parse().unwrap_or(0),
                        _ => {}
                    }
                }
            }
            return NoteDoc { id, pinned, trashed, updated_secs, content: rest.to_string() };
        }
    }
    NoteDoc { id, pinned: false, trashed: false, updated_secs: now_secs(), content: raw.to_string() }
}

pub fn save_note_atomic(dir: &Path, n: &NoteDoc) -> std::io::Result<()> {
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join(format!("{}.md", n.id));
    let tmp = dir.join(format!("{}.md.tmp", n.id));
    std::fs::write(&tmp, serialize_note(n))?;
    std::fs::rename(&tmp, &path)
}

pub fn load_all_notes(dir: &Path) -> Vec<NoteDoc> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md")) {
                if let (Some(stem), Ok(raw)) = (p.file_stem().and_then(|s| s.to_str()), std::fs::read_to_string(&p)) {
                    out.push(parse_note(stem.to_string(), &raw));
                }
            }
        }
    }
    if out.is_empty() {
        let welcome = NoteDoc {
            id: format!("note-{}", now_secs()),
            pinned: true,
            trashed: false,
            updated_secs: now_secs(),
            content: "# Welcome to BreezeOS Notes\nQuickly capture thoughts, checklists, and ideas.\n\n## Getting Started\n- [x] Real Liquid Glass 3-pane interface\n- [ ] Click any checkbox to complete tasks\n- [ ] Press Ctrl+N to create a new note".to_string(),
        };
        let _ = save_note_atomic(dir, &welcome);
        out.push(welcome);
    }
    sort_notes(&mut out);
    out
}

fn sort_notes(v: &mut [NoteDoc]) {
    v.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.updated_secs.cmp(&a.updated_secs)));
}

pub fn toggle_checklist_at_line(text: &str, line_idx: usize) -> String {
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    if lines.is_empty() {
        lines.push("- [ ] ".to_string());
        return lines.join("\n");
    }
    let idx = line_idx.min(lines.len() - 1);
    let l = lines[idx].clone();
    if let Some(rest) = l.strip_prefix("- [ ] ") {
        lines[idx] = format!("- [x] {rest}");
    } else if let Some(rest) = l.strip_prefix("- [x] ") {
        lines[idx] = format!("- [ ] {rest}");
    } else {
        let clean = l.trim_start_matches("# ").trim_start_matches("## ").trim_start_matches("• ");
        lines[idx] = format!("- [ ] {clean}");
    }
    lines.join("\n")
}

#[derive(Clone, Copy)]
enum NoteAct {
    Close,
    Minimize,
    Zoom,
    Folder(u8),
    NewNote,
    SearchFocus,
    SelectNote(usize),
    FmtHeading,
    FmtSubheading,
    FmtCheck,
    FmtBullet,
    TogglePin,
    DeleteOrRestore,
    CheckLine(usize),
    EditorLine(usize),
}

struct NotesApp {
    hwnd: HWND,
    comp: Compositor,
    gfx: Gfx,
    surface: Surface,
    panel: GlassPanel,
    dpi: f32,
    size: (f32, f32),
    folder: u8, // 0 All, 1 Pinned, 2 Checklists, 3 Trash
    notes: Vec<NoteDoc>,
    selected_id: String,
    search: String,
    focus: u8, // 0 editor, 1 search
    caret_line: usize,
    caret_col: usize,
    list_scroll: f32,
    ed_scroll: f32,
    hits: Vec<((f32, f32, f32, f32), NoteAct)>,
    cache: HashMap<String, (CompositionDrawingSurface, i32, i32)>,
}

thread_local! {
    static NOTES: RefCell<Option<Box<NotesApp>>> = const { RefCell::new(None) };
}

pub fn run_notes() {
    unsafe {
        if let Ok(existing) = FindWindowW(w!("BreezeOSNotes"), None) {
            if !existing.0.is_null() {
                if IsIconic(existing).as_bool() {
                    let _ = ShowWindow(existing, SW_RESTORE);
                }
                let _ = SetForegroundWindow(existing);
                return;
            }
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    prefs::init();
    nacre_platform::text::prefer(prefs::get().font.faces());
    let s0 = prefs::get();
    nacre_platform::iconpack::configure_pack(&paths::config_dir().join("iconpack"), s0.icon_pack, s0.icon_pack_set != 2);

    let Ok(host) = Host::new() else { return };
    let Ok(gfx) = Gfx::shared(&host.compositor) else { return };
    let mon = nacre_platform::monitors::under_cursor();
    let dpi = mon.scale();
    let (ww, wh) = (((940.0 * dpi) as i32).min(mon.area.w - 32), ((620.0 * dpi) as i32).min(mon.area.h - 40));
    let (wx, wy) = (mon.area.x + (mon.area.w - ww) / 2, mon.area.y + (mon.area.h - wh) / 2);

    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class = w!("BreezeOSNotes");
        let _ = RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(notes_proc),
            hInstance: hi,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW,
            class,
            &HSTRING::from(prefs::tr("Notes")),
            WS_POPUP | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU,
            wx,
            wy,
            ww,
            wh,
            None,
            None,
            Some(hi),
            None,
        ) else {
            return;
        };
        stamp_aumid(hwnd, "BreezeOS.Notes");
        let Ok(surface) = host.attach(hwnd, (ww as f32, wh as f32)) else { return };
        let gp = prefs::glass((ww as f32, wh as f32), 20.0 * dpi, prefs::Role::Themed);
        let Ok(panel) = GlassPanel::new(&host.compositor, &surface.root, gp) else { return };
        let c = sys::conditions();
        let _ = panel.set_tier(if !c.transparency || c.battery_saver || c.remote_session { Tier::Solid } else { Tier::Full });

        let notes = load_all_notes(&notes_dir());
        let selected_id = notes.first().map(|n| n.id.clone()).unwrap_or_default();
        let mut app = Box::new(NotesApp {
            hwnd,
            comp: host.compositor.clone(),
            gfx,
            surface,
            panel,
            dpi,
            size: (ww as f32, wh as f32),
            folder: 0,
            notes,
            selected_id,
            search: String::new(),
            focus: 0,
            caret_line: 0,
            caret_col: 0,
            list_scroll: 0.0,
            ed_scroll: 0.0,
            hits: Vec::new(),
            cache: HashMap::new(),
        });
        app.sync_caret_end();
        app.render();
        NOTES.with(|cell| *cell.borrow_mut() = Some(app));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

impl NotesApp {
    fn filtered_indices(&self) -> Vec<usize> {
        let q = self.search.trim().to_lowercase();
        self.notes
            .iter()
            .enumerate()
            .filter(|(_, n)| match self.folder {
                0 => !n.trashed,
                1 => !n.trashed && n.pinned,
                2 => !n.trashed && n.has_checklist(),
                _ => n.trashed,
            })
            .filter(|(_, n)| q.is_empty() || n.content.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    }

    fn current_mut(&mut self) -> Option<&mut NoteDoc> {
        let id = self.selected_id.clone();
        self.notes.iter_mut().find(|n| n.id == id)
    }

    fn current(&self) -> Option<&NoteDoc> {
        self.notes.iter().find(|n| n.id == self.selected_id)
    }

    fn sync_caret_end(&mut self) {
        let pos = self.current().map(|n| {
            let lines: Vec<&str> = n.content.split('\n').collect();
            (lines.len().saturating_sub(1), lines.last().map(|l| l.chars().count()).unwrap_or(0))
        });
        let (l, c) = pos.unwrap_or((0, 0));
        self.caret_line = l;
        self.caret_col = c;
    }

    fn clamp_caret(&mut self) {
        let lens: Option<Vec<usize>> = self.current().map(|n| n.content.split('\n').map(|l| l.chars().count()).collect());
        if let Some(lens) = lens {
            if lens.is_empty() {
                self.caret_line = 0;
                self.caret_col = 0;
            } else {
                self.caret_line = self.caret_line.min(lens.len() - 1);
                self.caret_col = self.caret_col.min(lens[self.caret_line]);
            }
        }
    }

    fn save_current(&mut self) {
        if let Some(n) = self.current().cloned() {
            let _ = save_note_atomic(&notes_dir(), &n);
        }
    }

    fn insert_text(&mut self, ins: &str) {
        self.clamp_caret();
        let (cl, cc) = (self.caret_line, self.caret_col);
        let Some(n) = self.current_mut() else { return };
        if n.trashed {
            return;
        }
        let mut lines: Vec<String> = n.content.split('\n').map(String::from).collect();
        if lines.is_empty() {
            lines.push(String::new());
        }
        let line = &lines[cl];
        let byte_idx = line.char_indices().nth(cc).map(|(b, _)| b).unwrap_or(line.len());
        let (before, after) = (&line[..byte_idx], &line[byte_idx..]);
        let combined = format!("{before}{ins}{after}");
        let parts: Vec<&str> = combined.split('\n').collect();
        if parts.len() == 1 {
            lines[cl] = combined;
            n.content = lines.join("\n");
            n.updated_secs = now_secs();
            self.caret_col += ins.chars().count();
        } else {
            let last_cols = parts.last().map(|s| s.chars().count()).unwrap_or(0);
            let new_lines: Vec<String> = parts.iter().map(|s| (*s).to_string()).collect();
            let added = new_lines.len() - 1;
            lines.splice(cl..=cl, new_lines);
            n.content = lines.join("\n");
            n.updated_secs = now_secs();
            self.caret_line = cl + added;
            self.caret_col = last_cols;
        }
        self.save_current();
    }

    fn handle_enter(&mut self) {
        self.clamp_caret();
        let prefix = self
            .current()
            .and_then(|n| n.content.split('\n').nth(self.caret_line))
            .map(|l| {
                if l.starts_with("- [ ] ") || l.starts_with("- [x] ") {
                    "- [ ] "
                } else if l.starts_with("• ") {
                    "• "
                } else {
                    ""
                }
            })
            .unwrap_or("");
        self.insert_text(&format!("\n{prefix}"));
    }

    fn handle_backspace(&mut self) {
        self.clamp_caret();
        let (cl, cc) = (self.caret_line, self.caret_col);
        let Some(n) = self.current_mut() else { return };
        if n.trashed {
            return;
        }
        let mut lines: Vec<String> = n.content.split('\n').map(String::from).collect();
        if cc > 0 {
            let mut chars: Vec<char> = lines[cl].chars().collect();
            chars.remove(cc - 1);
            lines[cl] = chars.into_iter().collect();
            n.content = lines.join("\n");
            n.updated_secs = now_secs();
            self.caret_col -= 1;
            self.save_current();
        } else if cl > 0 {
            let prev_len = lines[cl - 1].chars().count();
            let cur = lines.remove(cl);
            lines[cl - 1].push_str(&cur);
            n.content = lines.join("\n");
            n.updated_secs = now_secs();
            self.caret_line = cl - 1;
            self.caret_col = prev_len;
            self.save_current();
        }
    }

    fn format_line_prefix(&mut self, prefix: &str) {
        self.clamp_caret();
        let cl = self.caret_line;
        let Some(n) = self.current_mut() else { return };
        if n.trashed {
            return;
        }
        let mut lines: Vec<String> = n.content.split('\n').map(String::from).collect();
        if lines.is_empty() {
            lines.push(prefix.to_string());
        } else {
            let cur = &lines[cl];
            if let Some(stripped) = cur.strip_prefix(prefix) {
                lines[cl] = stripped.to_string();
            } else {
                let clean = cur
                    .trim_start_matches("# ")
                    .trim_start_matches("## ")
                    .trim_start_matches("- [ ] ")
                    .trim_start_matches("- [x] ")
                    .trim_start_matches("• ");
                lines[cl] = format!("{prefix}{clean}");
            }
        }
        let new_len = lines[cl].chars().count();
        n.content = lines.join("\n");
        n.updated_secs = now_secs();
        self.caret_col = new_len;
        self.save_current();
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

    fn surface_txt(&mut self, s: &str, px: i32, weight: i32, rgb: [u8; 3]) -> Option<(CompositionDrawingSurface, i32, i32)> {
        let key = format!("t|{px}|{weight}|{rgb:?}|{s}");
        if let Some(v) = self.cache.get(&key) {
            return Some(v.clone());
        }
        if self.cache.len() > 260 {
            self.cache.clear();
        }
        let st = Style { px, weight };
        let (tw, th) = measure(s, &st);
        let bmp = render(s, &st, (tw + 2).max(2), th.max(2))?;
        let surf = self.gfx.surface_from_bgra(bmp.w, bmp.h, &recolor(&bmp, rgb)).ok()?;
        let out = (surf, tw + 2, th);
        self.cache.insert(key, out.clone());
        Some(out)
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, parent: &ContainerVisual, s: &str, x: f32, y: f32, pt: f32, weight: i32, rgb: [u8; 3], alpha: f32, anchor: u8) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        let px = (pt * self.dpi).round() as i32;
        let Some((surf, tw, th)) = self.surface_txt(s, px, weight, rgb) else { return 0.0 };
        let lx = match anchor {
            1 => x - tw as f32 * 0.5,
            2 => x - tw as f32,
            _ => x,
        };
        let _ = (|| -> windows_core::Result<()> {
            let br = self.comp.CreateSurfaceBrushWithSurface(&surf)?;
            br.SetStretch(CompositionStretch::None)?;
            let v = self.comp.CreateSpriteVisual()?;
            v.SetBrush(&br)?;
            v.SetSize(Vector2 { X: tw as f32, Y: th as f32 })?;
            v.SetOffset(Vector3 { X: lx, Y: y, Z: 0.0 })?;
            v.SetOpacity(alpha)?;
            parent.Children()?.InsertAtTop(&v)
        })();
        tw as f32
    }

    fn glyph(&mut self, parent: &ContainerVisual, g: &str, cx: f32, cy: f32, pt: f32, rgb: [u8; 3], alpha: f32) {
        let px = (pt * self.dpi).round() as i32;
        let b = (pt * 1.8 * self.dpi).round() as i32;
        let key = format!("g|{px}|{rgb:?}|{g}");
        let entry = self.cache.get(&key).cloned().or_else(|| {
            let bmp = render_face(g, &Style { px, weight: 400 }, ICON_FACE, b, b)?;
            let (cd, cw, ch) = nacre_core::symbols::crop_ink(&recolor(&bmp, rgb), bmp.w, bmp.h)?;
            let sf = self.gfx.surface_from_bgra(cw, ch, &cd).ok()?;
            let v = (sf, cw as i32, ch as i32);
            self.cache.insert(key, v.clone());
            Some(v)
        });
        let Some((surf, w, h)) = entry else { return };
        let _ = (|| -> windows_core::Result<()> {
            let br = self.comp.CreateSurfaceBrushWithSurface(&surf)?;
            br.SetStretch(CompositionStretch::None)?;
            let v = self.comp.CreateSpriteVisual()?;
            v.SetBrush(&br)?;
            v.SetSize(Vector2 { X: w as f32, Y: h as f32 })?;
            v.SetOffset(Vector3 { X: cx - w as f32 * 0.5, Y: cy - h as f32 * 0.5, Z: 0.0 })?;
            v.SetOpacity(alpha)?;
            parent.Children()?.InsertAtTop(&v)
        })();
    }

    fn render(&mut self) {
        let d = self.dpi;
        let (ww, wh) = self.size;
        let look = prefs::look(prefs::Role::Themed);
        let dark = look.dark;
        let fg = look.fg;
        let gold: [u8; 3] = if dark { [255, 214, 10] } else { [230, 162, 0] };

        let _ = self.panel.set_rect(0.0, 0.0, ww, wh);
        let _ = self.panel.set_radius(if unsafe { IsZoomed(self.hwnd).as_bool() } { 0.0 } else { 20.0 * d });

        let Ok(root) = self.comp.CreateContainerVisual() else { return };
        if let Ok(kids) = self.surface.root.Children() {
            // Keep GlassPanel visuals (bottom 6) and replace content container on top
            if let Ok(it) = kids.First() {
                let all: Vec<windows::UI::Composition::Visual> = it.collect();
                for v in all.iter().skip(6) {
                    let _ = kids.Remove(v);
                }
            }
            let _ = kids.InsertAtTop(&root);
        }
        self.hits.clear();

        let side_w = 188.0 * d;
        let list_w = 244.0 * d;
        let ed_x = side_w + list_w;
        let ed_w = (ww - ed_x).max(200.0 * d);

        // Middle list translucent column & Right warm paper / dark sheet editor
        self.rect(&root, side_w, 0.0, list_w, wh, 0.0, col(if dark { [28, 28, 32] } else { [244, 243, 240] }, if dark { 215 } else { 232 }));
        self.rect(&root, ed_x, 0.0, ed_w, wh, 0.0, col(if dark { [22, 22, 25] } else { [253, 252, 249] }, if dark { 238 } else { 248 }));
        self.rect(&root, side_w, 0.0, 1.0, wh, 0.0, col(fg, 24));
        self.rect(&root, ed_x, 0.0, 1.0, wh, 0.0, col(fg, 24));

        // Traffic lights
        for (i, (rgb, act)) in [
            ([255u8, 95, 87], NoteAct::Close),
            ([254, 188, 46], NoteAct::Minimize),
            ([40, 200, 64], NoteAct::Zoom),
        ]
        .into_iter()
        .enumerate()
        {
            let (cx, cy) = ((22.0 + i as f32 * 20.0) * d, 22.0 * d);
            self.rect(&root, cx - 6.0 * d, cy - 6.0 * d, 12.0 * d, 12.0 * d, 6.0 * d, col(rgb, 255));
            self.hits.push(((cx - 9.0 * d, cy - 9.0 * d, 18.0 * d, 18.0 * d), act));
        }

        // Sidebar folders
        self.text(&root, prefs::tr("Folders"), 18.0 * d, 50.0 * d, 11.5, 600, fg, 0.50, 0);
        let counts = [
            self.notes.iter().filter(|n| !n.trashed).count(),
            self.notes.iter().filter(|n| !n.trashed && n.pinned).count(),
            self.notes.iter().filter(|n| !n.trashed && n.has_checklist()).count(),
            self.notes.iter().filter(|n| n.trashed).count(),
        ];
        let folders = [
            (0u8, "\u{E8B7}", prefs::tr("All Notes")),
            (1, "\u{E718}", prefs::tr("Pinned")),
            (2, "\u{E73A}", prefs::tr("Checklists")),
            (3, "\u{E74D}", prefs::tr("Recently Deleted")),
        ];
        let mut fy = 74.0 * d;
        for (id, gl, name) in folders {
            let sel = self.folder == id;
            let (rx, rw, rh) = (10.0 * d, side_w - 20.0 * d, 32.0 * d);
            if sel {
                self.rect(&root, rx, fy, rw, rh, 8.0 * d, col(gold, if dark { 56 } else { 44 }));
            }
            let ic_col = if sel { gold } else { fg };
            self.glyph(&root, gl, rx + 16.0 * d, fy + rh * 0.5, 12.5, ic_col, 0.95);
            self.text(&root, name, rx + 32.0 * d, fy + (rh - 16.0 * d) * 0.5, 13.0, if sel { 600 } else { 400 }, fg, 0.95, 0);
            self.text(&root, &counts[id as usize].to_string(), rx + rw - 10.0 * d, fy + (rh - 15.0 * d) * 0.5, 12.0, 500, fg, 0.50, 2);
            self.hits.push(((rx, fy, rw, rh), NoteAct::Folder(id)));
            fy += 35.0 * d;
        }

        // Middle column header: Search + New Note button
        let (sx, sy, sw, sh) = (side_w + 12.0 * d, 12.0 * d, list_w - 54.0 * d, 28.0 * d);
        self.rect(&root, sx, sy, sw, sh, 8.0 * d, col(fg, if self.focus == 1 { 32 } else { 18 }));
        self.glyph(&root, "\u{E721}", sx + 13.0 * d, sy + sh * 0.5, 11.0, fg, 0.65);
        let s_txt = if self.search.is_empty() && self.focus != 1 {
            (prefs::tr("Search").to_string(), 0.45)
        } else {
            (format!("{}{}", self.search, if self.focus == 1 { "|" } else { "" }), 0.95)
        };
        self.text(&root, &s_txt.0, sx + 26.0 * d, sy + (sh - 15.0 * d) * 0.5, 12.5, 400, fg, s_txt.1, 0);
        self.hits.push(((sx, sy, sw, sh), NoteAct::SearchFocus));

        let (nx, ny, ns) = (side_w + list_w - 36.0 * d, 12.0 * d, 28.0 * d);
        self.rect(&root, nx, ny, ns, ns, 8.0 * d, col(gold, 235));
        self.glyph(&root, "\u{E70F}", nx + ns * 0.5, ny + ns * 0.5, 12.5, [24, 24, 28], 1.0);
        self.hits.push(((nx, ny, ns, ns), NoteAct::NewNote));

        // Note cards list
        let idxs = self.filtered_indices();
        let mut ly = 50.0 * d - self.list_scroll;
        for idx in idxs {
            let n = self.notes[idx].clone();
            let card_h = 62.0 * d;
            if ly + card_h >= 48.0 * d && ly <= wh {
                let sel = n.id == self.selected_id;
                let (cx, cw) = (side_w + 10.0 * d, list_w - 20.0 * d);
                if sel {
                    self.rect(&root, cx, ly, cw, card_h, 9.0 * d, col(gold, if dark { 68 } else { 54 }));
                } else {
                    self.rect(&root, cx + 8.0 * d, ly + card_h - 1.0, cw - 16.0 * d, 1.0, 0.0, col(fg, 16));
                }
                if n.pinned {
                    self.glyph(&root, "\u{E718}", cx + cw - 14.0 * d, ly + 17.0 * d, 10.5, gold, 0.95);
                }
                self.text(&root, &n.title(), cx + 12.0 * d, ly + 9.0 * d, 13.5, 600, fg, 0.96, 0);
                self.text(&root, &n.preview(), cx + 12.0 * d, ly + 31.0 * d, 11.8, 400, fg, 0.58, 0);
                self.hits.push(((cx, ly.max(48.0 * d), cw, card_h), NoteAct::SelectNote(idx)));
            }
            ly += card_h + 2.0 * d;
        }

        // Editor toolbar
        let tools = [
            ("H1", NoteAct::FmtHeading),
            ("H2", NoteAct::FmtSubheading),
            ("\u{2611}", NoteAct::FmtCheck),
            ("\u{2022}", NoteAct::FmtBullet),
        ];
        let mut tx = ed_x + 16.0 * d;
        let ty = 12.0 * d;
        for (lbl, act) in tools {
            let bw = 34.0 * d;
            let bh = 28.0 * d;
            self.rect(&root, tx, ty, bw, bh, 7.0 * d, col(fg, 18));
            self.text(&root, lbl, tx + bw * 0.5, ty + (bh - 15.0 * d) * 0.5, 12.0, 600, fg, 0.90, 1);
            self.hits.push(((tx, ty, bw, bh), act));
            tx += bw + 6.0 * d;
        }
        // Right-aligned Pin & Trash buttons + Word count
        if let Some(cur) = self.current().cloned() {
            let words = cur.content.split_whitespace().count();
            let stat = format!("{words} {}", prefs::tr("words"));
            self.text(&root, &stat, ww - 92.0 * d, ty + 6.0 * d, 11.5, 500, fg, 0.45, 2);

            let (px, py, bs) = (ww - 80.0 * d, ty, 28.0 * d);
            self.rect(&root, px, py, bs, bs, 7.0 * d, col(if cur.pinned { gold } else { fg }, if cur.pinned { 64 } else { 18 }));
            self.glyph(&root, "\u{E718}", px + bs * 0.5, py + bs * 0.5, 11.5, if cur.pinned { gold } else { fg }, 0.95);
            self.hits.push(((px, py, bs, bs), NoteAct::TogglePin));

            let dx = ww - 44.0 * d;
            self.rect(&root, dx, py, bs, bs, 7.0 * d, col([255, 69, 58], 28));
            self.glyph(&root, if cur.trashed { "\u{E777}" } else { "\u{E74D}" }, dx + bs * 0.5, py + bs * 0.5, 11.5, [255, 69, 58], 0.95);
            self.hits.push(((dx, py, bs, bs), NoteAct::DeleteOrRestore));

            self.rect(&root, ed_x + 16.0 * d, 48.0 * d, ed_w - 32.0 * d, 1.0, 0.0, col(fg, 18));

            // Render note lines
            let mut ey = 62.0 * d - self.ed_scroll;
            let lines: Vec<String> = cur.content.split('\n').map(String::from).collect();
            for (li, line) in lines.iter().enumerate() {
                let (pt, weight, indent, text_slice, check_state) = if let Some(r) = line.strip_prefix("# ") {
                    (20.0, 700, 0.0, r, None)
                } else if let Some(r) = line.strip_prefix("## ") {
                    (15.5, 600, 0.0, r, None)
                } else if let Some(r) = line.strip_prefix("- [ ] ") {
                    (13.8, 400, 24.0 * d, r, Some(false))
                } else if let Some(r) = line.strip_prefix("- [x] ") {
                    (13.8, 400, 24.0 * d, r, Some(true))
                } else if let Some(r) = line.strip_prefix("• ") {
                    (13.8, 400, 18.0 * d, r, None)
                } else {
                    (13.8, 400, 0.0, line.as_str(), None)
                };
                let lh = (pt * 1.55) * d;
                if ey + lh >= 52.0 * d && ey <= wh - 12.0 * d {
                    let lx = ed_x + 24.0 * d;
                    if let Some(done) = check_state {
                        let csz = 16.0 * d;
                        let cy = ey + (lh - csz) * 0.5;
                        self.rect(&root, lx, cy, csz, csz, csz * 0.5, if done { col(gold, 245) } else { col(fg, 36) });
                        if done {
                            self.glyph(&root, "\u{E73E}", lx + csz * 0.5, cy + csz * 0.5, 9.5, [24, 24, 28], 1.0);
                        }
                        self.hits.push(((lx - 4.0 * d, ey, csz + 8.0 * d, lh), NoteAct::CheckLine(li)));
                    } else if line.starts_with("• ") {
                        self.rect(&root, lx + 4.0 * d, ey + lh * 0.44, 5.0 * d, 5.0 * d, 2.5 * d, col(gold, 220));
                    }
                    let op = if check_state == Some(true) { 0.48 } else { 0.94 };
                    let shown = if self.focus == 0 && !cur.trashed && li == self.caret_line {
                        let prefix_chars = line.chars().count().saturating_sub(text_slice.chars().count());
                        let rel = self.caret_col.saturating_sub(prefix_chars).min(text_slice.chars().count());
                        let b_pos = text_slice.char_indices().nth(rel).map(|(b, _)| b).unwrap_or(text_slice.len());
                        format!("{}|{}", &text_slice[..b_pos], &text_slice[b_pos..])
                    } else {
                        text_slice.to_string()
                    };
                    self.text(&root, &shown, lx + indent, ey + (lh - pt * 1.15 * d) * 0.5, pt, weight, fg, op, 0);
                    self.hits.push(((lx + indent, ey, ed_w - indent - 32.0 * d, lh), NoteAct::EditorLine(li)));
                }
                ey += lh;
            }
        }
    }
}

unsafe extern "system" fn notes_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => {
            let mut r = RECT::default();
            let _ = GetWindowRect(hwnd, &mut r);
            let (px, py) = ((lp.0 as i16) as i32 - r.left, (lp.0 >> 16) as i16 as i32 - r.top);
            let on_hit = NOTES.with(|c| {
                c.borrow().as_ref().is_some_and(|a| {
                    let (fx, fy) = (px as f32, py as f32);
                    a.hits.iter().any(|(hr, _)| fx >= hr.0 && fx < hr.0 + hr.2 && fy >= hr.1 && fy < hr.1 + hr.3)
                })
            });
            let dpi = NOTES.with(|c| c.borrow().as_ref().map(|a| a.dpi).unwrap_or(1.0));
            if !on_hit && py < (44.0 * dpi) as i32 {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_SIZE => {
            let (nw, nh) = ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32);
            if nw > 80 && nh > 80 {
                NOTES.with(|c| {
                    if let Some(a) = c.borrow_mut().as_mut() {
                        a.size = (nw as f32, nh as f32);
                        let _ = a.surface.root.SetSize(Vector2 { X: nw as f32, Y: nh as f32 });
                        a.render();
                    }
                });
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) as i16) as f32;
            let mut pt = windows::Win32::Foundation::POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mut wr = RECT::default();
            let _ = GetWindowRect(hwnd, &mut wr);
            let lx = (pt.x - wr.left) as f32;
            NOTES.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    let step = -delta / 120.0 * 38.0 * a.dpi;
                    if lx < (188.0 + 244.0) * a.dpi {
                        a.list_scroll = (a.list_scroll + step).max(0.0);
                    } else {
                        a.ed_scroll = (a.ed_scroll + step).max(0.0);
                    }
                    a.render();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = SetFocus(Some(hwnd));
            let (x, y) = xy(lp);
            NOTES.with(|c| {
                let mut guard = c.borrow_mut();
                let Some(a) = guard.as_mut() else { return };
                let act = a.hits.iter().rev().find(|(r, _)| x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3).map(|x| x.1);
                match act {
                    Some(NoteAct::Close) => {
                        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                        return;
                    }
                    Some(NoteAct::Minimize) => {
                        let _ = ShowWindow(hwnd, SW_MINIMIZE);
                        return;
                    }
                    Some(NoteAct::Zoom) => {
                        let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                        return;
                    }
                    Some(NoteAct::Folder(f)) => {
                        a.folder = f;
                        a.list_scroll = 0.0;
                        let idxs = a.filtered_indices();
                        if !idxs.iter().any(|&i| a.notes[i].id == a.selected_id) {
                            a.selected_id = idxs.first().map(|&i| a.notes[i].id.clone()).unwrap_or_default();
                            a.sync_caret_end();
                        }
                    }
                    Some(NoteAct::NewNote) => {
                        a.folder = 0;
                        let n = NoteDoc {
                            id: format!("note-{}-{}", now_secs(), a.notes.len()),
                            pinned: false,
                            trashed: false,
                            updated_secs: now_secs(),
                            content: "# ".to_string(),
                        };
                        let _ = save_note_atomic(&notes_dir(), &n);
                        a.selected_id = n.id.clone();
                        a.notes.insert(0, n);
                        sort_notes(&mut a.notes);
                        a.focus = 0;
                        a.caret_line = 0;
                        a.caret_col = 2;
                    }
                    Some(NoteAct::SearchFocus) => a.focus = 1,
                    Some(NoteAct::SelectNote(idx)) => {
                        if let Some(n) = a.notes.get(idx) {
                            a.selected_id = n.id.clone();
                            a.ed_scroll = 0.0;
                            a.focus = 0;
                            a.sync_caret_end();
                        }
                    }
                    Some(NoteAct::FmtHeading) => a.format_line_prefix("# "),
                    Some(NoteAct::FmtSubheading) => a.format_line_prefix("## "),
                    Some(NoteAct::FmtCheck) => a.format_line_prefix("- [ ] "),
                    Some(NoteAct::FmtBullet) => a.format_line_prefix("• "),
                    Some(NoteAct::TogglePin) => {
                        if let Some(n) = a.current_mut() {
                            n.pinned = !n.pinned;
                            n.updated_secs = now_secs();
                        }
                        a.save_current();
                        sort_notes(&mut a.notes);
                    }
                    Some(NoteAct::DeleteOrRestore) => {
                        let id = a.selected_id.clone();
                        if let Some(pos) = a.notes.iter().position(|n| n.id == id) {
                            if a.notes[pos].trashed {
                                let _ = std::fs::remove_file(notes_dir().join(format!("{id}.md")));
                                a.notes.remove(pos);
                            } else {
                                a.notes[pos].trashed = true;
                                a.notes[pos].pinned = false;
                                let _ = save_note_atomic(&notes_dir(), &a.notes[pos]);
                            }
                            let idxs = a.filtered_indices();
                            a.selected_id = idxs.first().map(|&i| a.notes[i].id.clone()).unwrap_or_default();
                            a.sync_caret_end();
                        }
                    }
                    Some(NoteAct::CheckLine(li)) => {
                        if let Some(n) = a.current_mut() {
                            n.content = toggle_checklist_at_line(&n.content, li);
                            n.updated_secs = now_secs();
                        }
                        a.save_current();
                    }
                    Some(NoteAct::EditorLine(li)) => {
                        a.focus = 0;
                        a.caret_line = li;
                        if let Some(n) = a.current() {
                            a.caret_col = n.content.split('\n').nth(li).map(|l| l.chars().count()).unwrap_or(0);
                        }
                    }
                    None => {
                        if x >= (188.0 + 244.0) * a.dpi {
                            a.focus = 0;
                        }
                    }
                }
                a.render();
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wp.0 as u16;
            NOTES.with(|c| {
                let mut guard = c.borrow_mut();
                let Some(a) = guard.as_mut() else { return };
                if ctrl_down() {
                    match vk {
                        0x4E => {
                            let n = NoteDoc {
                                id: format!("note-{}-{}", now_secs(), a.notes.len()),
                                pinned: false,
                                trashed: false,
                                updated_secs: now_secs(),
                                content: "# ".to_string(),
                            };
                            let _ = save_note_atomic(&notes_dir(), &n);
                            a.selected_id = n.id.clone();
                            a.notes.insert(0, n);
                            a.focus = 0;
                            a.caret_line = 0;
                            a.caret_col = 2;
                            a.render();
                            return;
                        }
                        0x46 => {
                            a.focus = 1;
                            a.render();
                            return;
                        }
                        0x53 => {
                            a.save_current();
                            return;
                        }
                        0x4C if shift_down() => {
                            a.format_line_prefix("- [ ] ");
                            a.render();
                            return;
                        }
                        0x56 => {
                            if let Some(txt) = clipboard_text() {
                                if a.focus == 1 {
                                    a.search.push_str(txt.lines().next().unwrap_or(""));
                                } else {
                                    a.insert_text(&txt);
                                }
                                a.render();
                            }
                            return;
                        }
                        _ => {}
                    }
                }
                if a.focus == 1 {
                    match vk {
                        x if x == VK_BACK.0 => {
                            a.search.pop();
                        }
                        x if x == VK_ESCAPE.0 => {
                            a.search.clear();
                            a.focus = 0;
                        }
                        x if x == VK_RETURN.0 => a.focus = 0,
                        _ => return,
                    }
                    a.render();
                    return;
                }
                a.clamp_caret();
                match vk {
                    x if x == VK_BACK.0 => a.handle_backspace(),
                    x if x == VK_DELETE.0 => {
                        let (cl, cc) = (a.caret_line, a.caret_col);
                        if let Some(n) = a.current() {
                            let len = n.content.split('\n').nth(cl).map(|l| l.chars().count()).unwrap_or(0);
                            if cc < len {
                                a.caret_col += 1;
                                a.handle_backspace();
                            }
                        }
                    }
                    x if x == VK_RETURN.0 => a.handle_enter(),
                    x if x == VK_LEFT.0 => {
                        if a.caret_col > 0 {
                            a.caret_col -= 1;
                        } else if a.caret_line > 0 {
                            a.caret_line -= 1;
                            a.caret_col = usize::MAX;
                            a.clamp_caret();
                        }
                    }
                    x if x == VK_RIGHT.0 => {
                        let len = a.current().and_then(|n| n.content.split('\n').nth(a.caret_line)).map(|l| l.chars().count()).unwrap_or(0);
                        if a.caret_col < len {
                            a.caret_col += 1;
                        } else {
                            a.caret_line += 1;
                            a.caret_col = 0;
                            a.clamp_caret();
                        }
                    }
                    x if x == VK_UP.0 => {
                        a.caret_line = a.caret_line.saturating_sub(1);
                        a.clamp_caret();
                    }
                    x if x == VK_DOWN.0 => {
                        a.caret_line += 1;
                        a.clamp_caret();
                    }
                    x if x == VK_HOME.0 => a.caret_col = 0,
                    x if x == VK_END.0 => {
                        a.caret_col = usize::MAX;
                        a.clamp_caret();
                    }
                    _ => return,
                }
                a.render();
            });
            LRESULT(0)
        }
        WM_CHAR => {
            let ch = wp.0 as u32;
            if ctrl_down() || ch < 32 || ch == 127 {
                return LRESULT(0);
            }
            if let Some(c) = char::from_u32(ch) {
                NOTES.with(|cell| {
                    if let Some(a) = cell.borrow_mut().as_mut() {
                        if a.focus == 1 {
                            a.search.push(c);
                        } else {
                            let mut buf = [0u8; 4];
                            a.insert_text(c.encode_utf8(&mut buf));
                        }
                        a.render();
                    }
                });
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            NOTES.with(|c| {
                if let Some(mut a) = c.borrow_mut().take() {
                    a.save_current();
                }
            });
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ============================================================================
// 2. ACTIVITY MONITOR (WacOS 5-Tab Monitor: CPU, Memory, Energy, Disk, Network)
// ============================================================================

const WM_ACT_DATA: u32 = WM_APP + 250;
const WM_ACT_ICON: u32 = WM_APP + 251;

static LATEST_SNAP: Mutex<Option<ActivitySnapshot>> = Mutex::new(None);

fn fmt_bytes(b: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let bf = b as f64;
    if bf >= GB {
        format!("{:.2} GB", bf / GB)
    } else if bf >= MB {
        format!("{:.1} MB", bf / MB)
    } else if bf >= KB {
        format!("{:.0} KB", bf / KB)
    } else {
        format!("{b} B")
    }
}

#[derive(Clone, Copy)]
enum MonAct {
    Close,
    Minimize,
    Zoom,
    Tab(u8),
    Sort(u8),
    AppsOnly,
    SearchFocus,
    SelectPid(u32),
    QuitSelected(bool),
}

struct MonitorApp {
    hwnd: HWND,
    comp: Compositor,
    gfx: Gfx,
    surface: Surface,
    panel: GlassPanel,
    dpi: f32,
    size: (f32, f32),
    tab: u8, // 0 CPU, 1 Memory, 2 Energy, 3 Disk, 4 Network
    sort_col: u8,
    sort_asc: bool,
    apps_only: bool,
    search: String,
    search_focus: bool,
    selected_pid: u32,
    scroll: f32,
    snap: ActivitySnapshot,
    worker: Worker,
    requested: HashSet<String>,
    icons: HashMap<String, Option<CompositionDrawingSurface>>,
    cache: HashMap<String, (CompositionDrawingSurface, i32, i32)>,
    hits: Vec<((f32, f32, f32, f32), MonAct)>,
}

thread_local! {
    static MONITOR: RefCell<Option<Box<MonitorApp>>> = const { RefCell::new(None) };
}

pub fn run_activity_monitor() {
    unsafe {
        if let Ok(existing) = FindWindowW(w!("BreezeOSActivityMonitor"), None) {
            if !existing.0.is_null() {
                if IsIconic(existing).as_bool() {
                    let _ = ShowWindow(existing, SW_RESTORE);
                }
                let _ = SetForegroundWindow(existing);
                return;
            }
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    prefs::init();
    nacre_platform::text::prefer(prefs::get().font.faces());
    let s0 = prefs::get();
    nacre_platform::iconpack::configure_pack(&paths::config_dir().join("iconpack"), s0.icon_pack, s0.icon_pack_set != 2);

    let Ok(host) = Host::new() else { return };
    let Ok(gfx) = Gfx::shared(&host.compositor) else { return };
    let mon = nacre_platform::monitors::under_cursor();
    let dpi = mon.scale();
    let (ww, wh) = (((940.0 * dpi) as i32).min(mon.area.w - 32), ((630.0 * dpi) as i32).min(mon.area.h - 40));
    let (wx, wy) = (mon.area.x + (mon.area.w - ww) / 2, mon.area.y + (mon.area.h - wh) / 2);

    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class = w!("BreezeOSActivityMonitor");
        let _ = RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(mon_proc),
            hInstance: hi,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW,
            class,
            &HSTRING::from(prefs::tr("Activity Monitor")),
            WS_POPUP | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU,
            wx,
            wy,
            ww,
            wh,
            None,
            None,
            Some(hi),
            None,
        ) else {
            return;
        };
        stamp_aumid(hwnd, "BreezeOS.ActivityMonitor");
        let Ok(surface) = host.attach(hwnd, (ww as f32, wh as f32)) else { return };
        let gp = prefs::glass((ww as f32, wh as f32), 20.0 * dpi, prefs::Role::Themed);
        let Ok(panel) = GlassPanel::new(&host.compositor, &surface.root, gp) else { return };
        let c = sys::conditions();
        let _ = panel.set_tier(if !c.transparency || c.battery_saver || c.remote_session { Tier::Solid } else { Tier::Full });

        let hwnd_raw = hwnd.0 as isize;
        let icon_px = ((18.0 * dpi * 1.5).round() as i32).clamp(20, 48);
        let worker = icons::spawn_workers(icon_px, 2, move || {
            let _ = PostMessageW(Some(HWND(hwnd_raw as *mut _)), WM_ACT_ICON, WPARAM(0), LPARAM(0));
        });

        let initial = activity::sample();
        let mut app = Box::new(MonitorApp {
            hwnd,
            comp: host.compositor.clone(),
            gfx,
            surface,
            panel,
            dpi,
            size: (ww as f32, wh as f32),
            tab: 0,
            sort_col: 1,
            sort_asc: false,
            apps_only: false,
            search: String::new(),
            search_focus: false,
            selected_pid: 0,
            scroll: 0.0,
            snap: initial,
            worker,
            requested: HashSet::new(),
            icons: HashMap::new(),
            cache: HashMap::new(),
            hits: Vec::new(),
        });
        app.render();
        MONITOR.with(|cell| *cell.borrow_mut() = Some(app));

        // Background sampler thread (every 2s off UI thread)
        let _ = std::thread::Builder::new().name("breezeos-actmon".into()).spawn(move || {
            sys::set_thread_eco_qos();
            // Quick second sample after 450ms so initial CPU delta populates fast, then 2s cadence
            std::thread::sleep(std::time::Duration::from_millis(450));
            loop {
                let target = HWND(hwnd_raw as *mut _);
                if !IsWindow(Some(target)).as_bool() {
                    break;
                }
                let snap = activity::sample();
                if let Ok(mut g) = LATEST_SNAP.lock() {
                    *g = Some(snap);
                }
                let _ = PostMessageW(Some(target), WM_ACT_DATA, WPARAM(0), LPARAM(0));
                std::thread::sleep(std::time::Duration::from_millis(2000));
            }
        });

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

impl MonitorApp {
    fn drain_icons(&mut self) -> bool {
        let mut any = false;
        while let Ok((exe, bmp)) = self.worker.results.try_recv() {
            let sf = bmp.and_then(|b| self.gfx.surface_from_bgra(b.w, b.h, &b.bgra).ok());
            self.icons.insert(exe, sf);
            any = true;
        }
        any
    }

    fn icon_for(&mut self, exe: &str) -> Option<CompositionDrawingSurface> {
        if exe.is_empty() {
            return None;
        }
        if let Some(c) = self.icons.get(exe) {
            return c.clone();
        }
        if self.requested.insert(exe.to_string()) {
            let _ = self.worker.requests.send(exe.to_string());
        }
        None
    }

    fn sorted_rows(&self) -> Vec<ProcEntry> {
        let q = self.search.trim().to_lowercase();
        let mut list: Vec<ProcEntry> = self
            .snap
            .procs
            .iter()
            .filter(|p| (!self.apps_only || p.is_app) && (q.is_empty() || p.name.to_lowercase().contains(&q) || p.pid.to_string().contains(&q)))
            .cloned()
            .collect();
        list.sort_by(|a, b| {
            let ord = match (self.tab, self.sort_col) {
                (_, 0) => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                (_, 4) => a.pid.cmp(&b.pid),
                (1, 1) => a.mem_bytes.cmp(&b.mem_bytes),
                (1, 2) => a.threads.cmp(&b.threads),
                (1, 3) => a.cpu_pct.total_cmp(&b.cpu_pct),
                (2, 1) => a.energy_impact.total_cmp(&b.energy_impact),
                (2, 2) => a.cpu_pct.total_cmp(&b.cpu_pct),
                (2, 3) => a.is_app.cmp(&b.is_app),
                (3, 1) => a.read_bps.cmp(&b.read_bps),
                (3, 2) => a.write_bps.cmp(&b.write_bps),
                (3, 3) => a.read_total.cmp(&b.read_total),
                (4, 1) => (a.read_bps + a.write_bps).cmp(&(b.read_bps + b.write_bps)),
                (4, 2) => a.threads.cmp(&b.threads),
                (4, 3) => a.cpu_pct.total_cmp(&b.cpu_pct),
                (_, 1) => a.cpu_pct.total_cmp(&b.cpu_pct),
                (_, 2) => a.threads.cmp(&b.threads),
                _ => a.mem_bytes.cmp(&b.mem_bytes),
            };
            if self.sort_asc { ord } else { ord.reverse() }
        });
        list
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

    fn sprite(&self, parent: &ContainerVisual, s: &CompositionDrawingSurface, x: f32, y: f32, w: f32, h: f32) {
        let _ = (|| -> windows_core::Result<()> {
            let br = self.comp.CreateSurfaceBrushWithSurface(s)?;
            br.SetStretch(CompositionStretch::Fill)?;
            let v = self.comp.CreateSpriteVisual()?;
            v.SetBrush(&br)?;
            v.SetSize(Vector2 { X: w, Y: h })?;
            v.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            parent.Children()?.InsertAtTop(&v)
        })();
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, parent: &ContainerVisual, s: &str, x: f32, y: f32, pt: f32, weight: i32, rgb: [u8; 3], alpha: f32, anchor: u8) {
        if s.is_empty() {
            return;
        }
        let px = (pt * self.dpi).round() as i32;
        let key = format!("t|{px}|{weight}|{rgb:?}|{s}");
        let entry = self.cache.get(&key).cloned().or_else(|| {
            if self.cache.len() > 380 {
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
            let br = self.comp.CreateSurfaceBrushWithSurface(&surf)?;
            br.SetStretch(CompositionStretch::None)?;
            let v = self.comp.CreateSpriteVisual()?;
            v.SetBrush(&br)?;
            v.SetSize(Vector2 { X: tw as f32, Y: th as f32 })?;
            v.SetOffset(Vector3 { X: lx, Y: y, Z: 0.0 })?;
            v.SetOpacity(alpha)?;
            parent.Children()?.InsertAtTop(&v)
        })();
    }

    fn render(&mut self) {
        let d = self.dpi;
        let (ww, wh) = self.size;
        let look = prefs::look(prefs::Role::Themed);
        let dark = look.dark;
        let fg = look.fg;
        let accent = prefs::accent();

        let _ = self.panel.set_rect(0.0, 0.0, ww, wh);
        let _ = self.panel.set_radius(if unsafe { IsZoomed(self.hwnd).as_bool() } { 0.0 } else { 20.0 * d });

        let Ok(root) = self.comp.CreateContainerVisual() else { return };
        if let Ok(kids) = self.surface.root.Children() {
            if let Ok(it) = kids.First() {
                let all: Vec<windows::UI::Composition::Visual> = it.collect();
                for v in all.iter().skip(6) {
                    let _ = kids.Remove(v);
                }
            }
            let _ = kids.InsertAtTop(&root);
        }
        self.hits.clear();

        let top_h = 52.0 * d;
        let head_h = 28.0 * d;
        let bot_h = 118.0 * d;
        let table_top = top_h + head_h;
        let table_bot = wh - bot_h;

        // Traffic lights
        for (i, (rgb, act)) in [
            ([255u8, 95, 87], MonAct::Close),
            ([254, 188, 46], MonAct::Minimize),
            ([40, 200, 64], MonAct::Zoom),
        ]
        .into_iter()
        .enumerate()
        {
            let (cx, cy) = ((22.0 + i as f32 * 20.0) * d, top_h * 0.5);
            self.rect(&root, cx - 6.0 * d, cy - 6.0 * d, 12.0 * d, 12.0 * d, 6.0 * d, col(rgb, 255));
            self.hits.push(((cx - 9.0 * d, cy - 9.0 * d, 18.0 * d, 18.0 * d), act));
        }

        // Quit & Force Quit buttons
        let has_sel = self.selected_pid != 0;
        let (qx, qy, qw, qh) = (88.0 * d, 12.0 * d, 58.0 * d, 28.0 * d);
        self.rect(&root, qx, qy, qw, qh, 8.0 * d, col(fg, if has_sel { 24 } else { 12 }));
        self.text(&root, prefs::tr("Quit"), qx + qw * 0.5, qy + (qh - 15.0 * d) * 0.5, 12.0, 500, fg, if has_sel { 0.92 } else { 0.35 }, 1);
        if has_sel {
            self.hits.push(((qx, qy, qw, qh), MonAct::QuitSelected(false)));
        }
        let fx = qx + qw + 6.0 * d;
        let fw = 84.0 * d;
        self.rect(&root, fx, qy, fw, qh, 8.0 * d, col([255, 69, 58], if has_sel { 38 } else { 12 }));
        self.text(&root, prefs::tr("Force Quit"), fx + fw * 0.5, qy + (qh - 15.0 * d) * 0.5, 12.0, 600, if has_sel { [255, 69, 58] } else { fg }, if has_sel { 0.95 } else { 0.35 }, 1);
        if has_sel {
            self.hits.push(((fx, qy, fw, qh), MonAct::QuitSelected(true)));
        }

        // Center 5-Tab Segmented Control (CPU, Memory, Energy, Disk, Network)
        let tabs = [
            prefs::tr("CPU"),
            prefs::tr("Memory"),
            prefs::tr("Energy"),
            prefs::tr("Disk"),
            prefs::tr("Network"),
        ];
        let seg_w = 340.0 * d;
        let seg_x = (ww - seg_w) * 0.5;
        let seg_h = 28.0 * d;
        let seg_y = 12.0 * d;
        self.rect(&root, seg_x, seg_y, seg_w, seg_h, 9.0 * d, col(fg, 22));
        let tw = (seg_w - 6.0 * d) / 5.0;
        for (i, t) in tabs.iter().enumerate() {
            let on = self.tab == i as u8;
            let tx = seg_x + 3.0 * d + i as f32 * tw;
            if on {
                self.rect(&root, tx, seg_y + 2.5 * d, tw, seg_h - 5.0 * d, 7.0 * d, col(if dark { [72, 72, 78] } else { [255, 255, 255] }, 245));
            }
            self.text(&root, t, tx + tw * 0.5, seg_y + (seg_h - 15.0 * d) * 0.5, 12.2, if on { 600 } else { 500 }, fg, if on { 1.0 } else { 0.72 }, 1);
            self.hits.push(((tx, seg_y, tw, seg_h), MonAct::Tab(i as u8)));
        }

        // Right filter (Apps / All) + Search box
        let sx = ww - 186.0 * d;
        let sw = 172.0 * d;
        self.rect(&root, sx, seg_y, sw, seg_h, 8.0 * d, col(fg, if self.search_focus { 34 } else { 18 }));
        let s_txt = if self.search.is_empty() && !self.search_focus {
            (prefs::tr("Search").to_string(), 0.45)
        } else {
            (format!("{}{}", self.search, if self.search_focus { "|" } else { "" }), 0.95)
        };
        self.text(&root, &s_txt.0, sx + 12.0 * d, seg_y + (seg_h - 15.0 * d) * 0.5, 12.0, 400, fg, s_txt.1, 0);
        self.hits.push(((sx, seg_y, sw, seg_h), MonAct::SearchFocus));

        let ax = sx - 74.0 * d;
        let aw = 66.0 * d;
        self.rect(&root, ax, seg_y, aw, seg_h, 8.0 * d, col(if self.apps_only { accent } else { fg }, if self.apps_only { 210 } else { 18 }));
        self.text(&root, prefs::tr(if self.apps_only { "Apps" } else { "All" }), ax + aw * 0.5, seg_y + (seg_h - 15.0 * d) * 0.5, 11.8, 600, if self.apps_only { [255, 255, 255] } else { fg }, 0.92, 1);
        self.hits.push(((ax, seg_y, aw, seg_h), MonAct::AppsOnly));

        // Column headers
        self.rect(&root, 0.0, top_h, ww, head_h, 0.0, col(fg, if dark { 18 } else { 12 }));
        self.rect(&root, 0.0, table_top - 1.0, ww, 1.0, 0.0, col(fg, 24));
        let cols: [&str; 5] = match self.tab {
            1 => [prefs::tr("Process Name"), prefs::tr("Memory"), prefs::tr("Threads"), "% CPU", "PID"],
            2 => [prefs::tr("Process Name"), prefs::tr("Energy Impact"), "% CPU", prefs::tr("Kind"), "PID"],
            3 => [prefs::tr("Process Name"), prefs::tr("Read/s"), prefs::tr("Write/s"), prefs::tr("Total Read"), "PID"],
            4 => [prefs::tr("Process Name"), prefs::tr("IO Rate"), prefs::tr("Threads"), "% CPU", "PID"],
            _ => [prefs::tr("Process Name"), "% CPU", prefs::tr("Threads"), prefs::tr("Memory"), "PID"],
        };
        let c_xs = [18.0 * d, ww - 420.0 * d, ww - 295.0 * d, ww - 175.0 * d, ww - 68.0 * d];
        for (ci, name) in cols.iter().enumerate() {
            let active = self.sort_col == ci as u8;
            let arrow = if active { if self.sort_asc { " \u{25B4}" } else { " \u{25BE}" } } else { "" };
            let anchor = if ci == 0 { 0 } else { 2 };
            let tx = if ci == 0 { c_xs[0] } else { c_xs[ci] + 46.0 * d };
            self.text(&root, &format!("{name}{arrow}"), tx, top_h + 6.0 * d, 11.5, if active { 700 } else { 600 }, fg, if active { 0.95 } else { 0.62 }, anchor);
            let hx = if ci == 0 { 0.0 } else { c_xs[ci] - 40.0 * d };
            let hw = if ci == 0 { ww - 460.0 * d } else { 96.0 * d };
            self.hits.push(((hx, top_h, hw, head_h), MonAct::Sort(ci as u8)));
        }

        // Process table body
        self.rect(&root, 0.0, table_top, ww, table_bot - table_top, 0.0, col(if dark { [18, 18, 22] } else { [250, 250, 252] }, if dark { 195 } else { 225 }));
        let rows = self.sorted_rows();
        let row_h = 26.0 * d;
        let vis_rows = ((table_bot - table_top) / row_h).ceil() as usize + 1;
        let max_scroll = ((rows.len() as f32 * row_h) - (table_bot - table_top)).max(0.0);
        self.scroll = self.scroll.clamp(0.0, max_scroll);
        let first = (self.scroll / row_h).floor() as usize;

        for (ri, p) in rows.iter().enumerate().skip(first).take(vis_rows) {
            let ry = table_top + ri as f32 * row_h - self.scroll;
            if ry + row_h < table_top || ry > table_bot - 4.0 * d {
                continue;
            }
            let sel = p.pid == self.selected_pid;
            if sel {
                self.rect(&root, 6.0 * d, ry, ww - 12.0 * d, row_h, 6.0 * d, col(accent, 215));
            } else if ri % 2 == 1 {
                self.rect(&root, 0.0, ry, ww, row_h, 0.0, col(fg, if dark { 8 } else { 6 }));
            }
            let r_fg = if sel { [255, 255, 255] } else { fg };
            if let Some(ic) = self.icon_for(&p.exe) {
                self.sprite(&root, &ic, 16.0 * d, ry + (row_h - 17.0 * d) * 0.5, 17.0 * d, 17.0 * d);
            } else {
                self.rect(&root, 16.0 * d, ry + (row_h - 15.0 * d) * 0.5, 15.0 * d, 15.0 * d, 4.0 * d, col(r_fg, 36));
            }
            let nm: String = p.name.chars().take(42).collect();
            self.text(&root, &nm, 40.0 * d, ry + (row_h - 15.0 * d) * 0.5, 12.5, if sel { 600 } else { 400 }, r_fg, 0.95, 0);

            let (v1, v2, v3) = match self.tab {
                1 => (fmt_bytes(p.mem_bytes), p.threads.to_string(), format!("{:.1}", p.cpu_pct)),
                2 => (
                    format!("{:.1}", p.energy_impact),
                    format!("{:.1}", p.cpu_pct),
                    prefs::tr(if p.is_app { "App" } else { "Background" }).to_string(),
                ),
                3 => (
                    format!("{}/s", fmt_bytes(p.read_bps)),
                    format!("{}/s", fmt_bytes(p.write_bps)),
                    fmt_bytes(p.read_total),
                ),
                4 => (
                    format!("{}/s", fmt_bytes(p.read_bps + p.write_bps)),
                    p.threads.to_string(),
                    format!("{:.1}", p.cpu_pct),
                ),
                _ => (format!("{:.1}", p.cpu_pct), p.threads.to_string(), fmt_bytes(p.mem_bytes)),
            };
            self.text(&root, &v1, c_xs[1] + 46.0 * d, ry + (row_h - 15.0 * d) * 0.5, 12.0, 500, r_fg, 0.90, 2);
            self.text(&root, &v2, c_xs[2] + 46.0 * d, ry + (row_h - 15.0 * d) * 0.5, 12.0, 400, r_fg, 0.80, 2);
            self.text(&root, &v3, c_xs[3] + 46.0 * d, ry + (row_h - 15.0 * d) * 0.5, 12.0, 400, r_fg, 0.80, 2);
            self.text(&root, &p.pid.to_string(), c_xs[4] + 46.0 * d, ry + (row_h - 15.0 * d) * 0.5, 12.0, 400, r_fg, 0.65, 2);
            self.hits.push(((0.0, ry.max(table_top), ww, row_h), MonAct::SelectPid(p.pid)));
        }

        // Bottom WacOS Telemetry Deck + Real-time Sparkline Graph
        self.rect(&root, 0.0, table_bot, ww, 1.0, 0.0, col(fg, 28));
        let (gx, gy, gw, gh) = (250.0 * d, table_bot + 14.0 * d, ww - 500.0 * d, bot_h - 28.0 * d);
        self.rect(&root, gx, gy, gw, gh, 10.0 * d, col(if dark { [12, 12, 16] } else { [236, 238, 242] }, 235));

        let (series, bar_rgb, graph_label) = if self.tab == 1 {
            let p = self.snap.mem_pressure;
            let rgb = if p >= 82.0 {
                [255, 69, 58]
            } else if p >= 60.0 {
                [255, 159, 10]
            } else {
                [48, 209, 88]
            };
            (self.snap.mem_history.clone(), rgb, prefs::tr("MEMORY PRESSURE"))
        } else {
            (self.snap.cpu_history.clone(), [10, 132, 255], prefs::tr("CPU LOAD"))
        };
        self.text(&root, graph_label, gx + 12.0 * d, gy + 8.0 * d, 10.2, 700, fg, 0.52, 0);
        let n_bars = series.len().max(1);
        let slot_w = (gw - 20.0 * d) / n_bars as f32;
        let max_bh = gh - 30.0 * d;
        for (bi, &val) in series.iter().enumerate() {
            let bh = ((val.clamp(2.0, 100.0) / 100.0) * max_bh).max(2.0 * d);
            let bx = gx + 10.0 * d + bi as f32 * slot_w;
            self.rect(&root, bx, gy + gh - 6.0 * d - bh, (slot_w - 1.5 * d).max(1.5), bh, 1.5 * d, col(bar_rgb, 220));
        }

        // Left & Right summary metrics
        let ly0 = table_bot + 18.0 * d;
        if self.tab == 1 {
            self.text(&root, &format!("{}: {}", prefs::tr("Physical Memory"), fmt_bytes(self.snap.mem_total)), 18.0 * d, ly0, 12.2, 600, fg, 0.90, 0);
            self.text(&root, &format!("{}: {}", prefs::tr("Memory Used"), fmt_bytes(self.snap.mem_used)), 18.0 * d, ly0 + 26.0 * d, 12.2, 500, [10, 132, 255], 0.95, 0);
            self.text(&root, &format!("{}: {}", prefs::tr("Cached / Free"), fmt_bytes(self.snap.mem_avail)), 18.0 * d, ly0 + 52.0 * d, 12.2, 400, fg, 0.72, 0);

            let rx0 = gx + gw + 18.0 * d;
            self.text(&root, &format!("{}: {:.0}%", prefs::tr("Pressure"), self.snap.mem_pressure), rx0, ly0, 12.2, 600, bar_rgb, 0.98, 0);
            self.text(&root, &format!("{}: {}", prefs::tr("Swap Used"), fmt_bytes(self.snap.swap_used)), rx0, ly0 + 26.0 * d, 12.2, 400, fg, 0.80, 0);
            self.text(&root, &format!("{}: {}", prefs::tr("Processes"), self.snap.proc_count), rx0, ly0 + 52.0 * d, 12.2, 400, fg, 0.72, 0);
        } else {
            self.text(&root, &format!("{}: {:.1}%", prefs::tr("System"), self.snap.cpu_sys), 18.0 * d, ly0, 12.2, 600, [255, 69, 58], 0.95, 0);
            self.text(&root, &format!("{}: {:.1}%", prefs::tr("User"), self.snap.cpu_user), 18.0 * d, ly0 + 26.0 * d, 12.2, 600, [10, 132, 255], 0.95, 0);
            self.text(&root, &format!("{}: {:.1}%", prefs::tr("Idle"), self.snap.cpu_idle), 18.0 * d, ly0 + 52.0 * d, 12.2, 400, fg, 0.72, 0);

            let rx0 = gx + gw + 18.0 * d;
            self.text(&root, &format!("{}: {}", prefs::tr("Threads"), self.snap.thread_count), rx0, ly0, 12.2, 500, fg, 0.88, 0);
            self.text(&root, &format!("{}: {}", prefs::tr("Processes"), self.snap.proc_count), rx0, ly0 + 26.0 * d, 12.2, 500, fg, 0.88, 0);
            self.text(
                &root,
                &format!("IO: {}/s", fmt_bytes(self.snap.total_read_bps + self.snap.total_write_bps)),
                rx0,
                ly0 + 52.0 * d,
                12.0,
                400,
                fg,
                0.70,
                0,
            );
        }
    }
}

unsafe extern "system" fn mon_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ACT_DATA => {
            let next = LATEST_SNAP.lock().ok().and_then(|mut g| g.take());
            if let Some(snap) = next {
                MONITOR.with(|c| {
                    if let Some(a) = c.borrow_mut().as_mut() {
                        a.snap = snap;
                        a.render();
                    }
                });
            }
            LRESULT(0)
        }
        WM_ACT_ICON => {
            MONITOR.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    if a.drain_icons() {
                        a.render();
                    }
                }
            });
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let mut r = RECT::default();
            let _ = GetWindowRect(hwnd, &mut r);
            let (px, py) = ((lp.0 as i16) as i32 - r.left, (lp.0 >> 16) as i16 as i32 - r.top);
            let on_hit = MONITOR.with(|c| {
                c.borrow().as_ref().is_some_and(|a| {
                    let (fx, fy) = (px as f32, py as f32);
                    a.hits.iter().any(|(hr, _)| fx >= hr.0 && fx < hr.0 + hr.2 && fy >= hr.1 && fy < hr.1 + hr.3)
                })
            });
            let dpi = MONITOR.with(|c| c.borrow().as_ref().map(|a| a.dpi).unwrap_or(1.0));
            if !on_hit && py < (52.0 * dpi) as i32 {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_SIZE => {
            let (nw, nh) = ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32);
            if nw > 80 && nh > 80 {
                MONITOR.with(|c| {
                    if let Some(a) = c.borrow_mut().as_mut() {
                        a.size = (nw as f32, nh as f32);
                        let _ = a.surface.root.SetSize(Vector2 { X: nw as f32, Y: nh as f32 });
                        a.render();
                    }
                });
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) as i16) as f32;
            MONITOR.with(|c| {
                if let Some(a) = c.borrow_mut().as_mut() {
                    a.scroll = (a.scroll - delta / 120.0 * 42.0 * a.dpi).max(0.0);
                    a.render();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = SetFocus(Some(hwnd));
            let (x, y) = xy(lp);
            MONITOR.with(|c| {
                let mut guard = c.borrow_mut();
                let Some(a) = guard.as_mut() else { return };
                let act = a.hits.iter().rev().find(|(r, _)| x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3).map(|x| x.1);
                a.search_focus = matches!(act, Some(MonAct::SearchFocus));
                match act {
                    Some(MonAct::Close) => {
                        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                        return;
                    }
                    Some(MonAct::Minimize) => {
                        let _ = ShowWindow(hwnd, SW_MINIMIZE);
                        return;
                    }
                    Some(MonAct::Zoom) => {
                        let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                        return;
                    }
                    Some(MonAct::Tab(t)) => {
                        a.tab = t;
                        a.sort_col = 1;
                        a.sort_asc = false;
                        a.scroll = 0.0;
                    }
                    Some(MonAct::Sort(col)) => {
                        if a.sort_col == col {
                            a.sort_asc = !a.sort_asc;
                        } else {
                            a.sort_col = col;
                            a.sort_asc = col == 0;
                        }
                    }
                    Some(MonAct::AppsOnly) => {
                        a.apps_only = !a.apps_only;
                        a.scroll = 0.0;
                    }
                    Some(MonAct::SelectPid(pid)) => a.selected_pid = pid,
                    Some(MonAct::QuitSelected(force)) => {
                        let pid = a.selected_pid;
                        if pid != 0 {
                            if force {
                                let _ = activity::force_quit(pid);
                            } else {
                                let _ = activity::quit_graceful(pid);
                            }
                            a.selected_pid = 0;
                        }
                    }
                    _ => {}
                }
                log::line("monitor", &format!("tab={} pid={}", a.tab, a.selected_pid));
                a.render();
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wp.0 as u16;
            MONITOR.with(|c| {
                let mut guard = c.borrow_mut();
                let Some(a) = guard.as_mut() else { return };
                if ctrl_down() && vk == 0x46 {
                    a.search_focus = true;
                    a.render();
                    return;
                }
                if a.search_focus {
                    if vk == VK_BACK.0 {
                        a.search.pop();
                        a.render();
                    } else if vk == VK_ESCAPE.0 {
                        a.search.clear();
                        a.search_focus = false;
                        a.render();
                    }
                }
            });
            LRESULT(0)
        }
        WM_CHAR => {
            let ch = wp.0 as u32;
            if !ctrl_down() && ch >= 32 && ch != 127 {
                if let Some(c) = char::from_u32(ch) {
                    MONITOR.with(|cell| {
                        if let Some(a) = cell.borrow_mut().as_mut() {
                            if a.search_focus {
                                a.search.push(c);
                                a.scroll = 0.0;
                                a.render();
                            }
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            MONITOR.with(|c| *c.borrow_mut() = None);
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_roundtrip_and_checklist_toggle_work() {
        let doc = NoteDoc {
            id: "test-1".into(),
            pinned: true,
            trashed: false,
            updated_secs: 1700000000,
            content: "# Shopping\n- [ ] Milk\n- [x] Coffee".into(),
        };
        let raw = serialize_note(&doc);
        let parsed = parse_note("test-1".into(), &raw);
        assert_eq!(parsed, doc);
        assert_eq!(parsed.title(), "Shopping");
        assert!(parsed.has_checklist());

        let toggled = toggle_checklist_at_line(&parsed.content, 1);
        assert!(toggled.contains("- [x] Milk"));
        let toggled_back = toggle_checklist_at_line(&toggled, 1);
        assert!(toggled_back.contains("- [ ] Milk"));
    }
}
