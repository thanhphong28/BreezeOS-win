use std::sync::mpsc::{channel, Receiver, Sender};
use windows::core::HSTRING;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY, SIIGBF_RESIZETOFIT};

#[derive(Clone)]
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

pub fn fit(b: Bitmap, px: u32) -> Bitmap {
    if b.w <= px && b.h <= px {
        return b;
    }
    let k = (px as f32 / b.w.max(b.h) as f32).min(1.0);
    let (ow, oh) = (((b.w as f32 * k).round() as u32).max(1), ((b.h as f32 * k).round() as u32).max(1));
    let (sx, sy) = (b.w as f32 / ow as f32, b.h as f32 / oh as f32);
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    for y in 0..oh {
        let (y0, y1) = (y as f32 * sy, (y + 1) as f32 * sy);
        for x in 0..ow {
            let (x0, x1) = (x as f32 * sx, (x + 1) as f32 * sx);
            let mut acc = [0f32; 4];
            let mut wsum = 0f32;
            let mut yy = y0.floor() as u32;
            while (yy as f32) < y1 && yy < b.h {
                let wy = ((yy + 1) as f32).min(y1) - (yy as f32).max(y0);
                let mut xx = x0.floor() as u32;
                while (xx as f32) < x1 && xx < b.w {
                    let wx = ((xx + 1) as f32).min(x1) - (xx as f32).max(x0);
                    let w = wx * wy;
                    let i = ((yy * b.w + xx) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += b.bgra[i + c] as f32 * w;
                    }
                    wsum += w;
                    xx += 1;
                }
                yy += 1;
            }
            let o = ((y * ow + x) * 4) as usize;
            for c in 0..4 {
                out[o + c] = (acc[c] / wsum.max(1e-6)).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Bitmap { w: ow, h: oh, bgra: out }
}

static OVERRIDES: std::sync::Mutex<Option<std::collections::HashMap<String, String>>> = std::sync::Mutex::new(None);

fn key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

pub fn set_override(path: &str, image: Option<String>) {
    let mut g = OVERRIDES.lock().unwrap();
    let m = g.get_or_insert_with(Default::default);
    match image {
        Some(i) => {
            m.insert(key(path), i);
        }
        None => {
            m.remove(&key(path));
        }
    }
}

pub fn override_for(path: &str) -> Option<String> {
    OVERRIDES.lock().unwrap().as_ref().and_then(|m| m.get(&key(path)).cloned())
}

pub fn is_themed(path: &str) -> bool {
    override_for(path).is_some() || crate::iconpack::lookup(path).is_some()
}

pub fn load(path: &str, px: i32) -> Option<Bitmap> {
    if let Some(img) = override_for(path) {
        if let Some(b) = crate::wic::decode_file_fit(&img, px as u32) {
            return Some(b);
        }
    }
    if let Some(img) = crate::iconpack::lookup(path) {
        if let Some(b) = crate::wic::decode_file_fit(&img, px as u32) {
            return Some(b);
        }
    }
    if let Some(icon) = builtin_icon(path, px) { return Some(icon); }
    load_shell(path, px)
}

/// Original Breeze companion icons. No third-party icon pack is embedded.
fn builtin_icon(path: &str, px: i32) -> Option<Bitmap> {
    let notes = match path { "breeze:notes" => true, "breeze:activity" => false, _ => return None };
    let size = px.clamp(16, 256) as u32;
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let (u, v) = ((x as f32 + 0.5) / size as f32, (y as f32 + 0.5) / size as f32);
            let qx = (u - 0.5).abs() - 0.28;
            let qy = (v - 0.5).abs() - 0.28;
            let distance = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - 0.16;
            let a = (0.5 - distance * size as f32).clamp(0.0, 1.0);
            let rgb: [u8; 3] = if notes {
                if v < 0.28 { [255, 204, 68] }
                else if (0.22..0.78).contains(&u) && [0.43, 0.56, 0.69].iter().any(|line| (v - line).abs() < 0.012) { [158, 147, 121] }
                else { [255, 250, 231] }
            } else {
                let wave = if u < 0.35 { 0.58 } else if u < 0.45 { 0.58 - (u - 0.35) * 3.0 } else if u < 0.54 { 0.28 + (u - 0.45) * 5.0 } else if u < 0.64 { 0.73 - (u - 0.54) * 1.5 } else { 0.58 };
                if (0.18..0.82).contains(&u) && (v - wave).abs() < 0.025 { [91, 237, 177] }
                else { [24, 44, 56] }
            };
            let i = ((y * size + x) * 4) as usize;
            bgra[i..i + 4].copy_from_slice(&[(rgb[2] as f32 * a) as u8, (rgb[1] as f32 * a) as u8, (rgb[0] as f32 * a) as u8, (255.0 * a) as u8]);
        }
    }
    Some(Bitmap { w: size, h: size, bgra })
}

pub fn thumbnail(path: &str, px: i32) -> Option<Bitmap> {
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let hbmp = factory.GetImage(SIZE { cx: px, cy: px }, SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK).ok()?;
        let mut bm = BITMAP::default();
        let got = GetObjectW(HGDIOBJ(hbmp.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _));
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            return None;
        }
        let (w, h) = (bm.bmWidth as u32, bm.bmHeight as u32);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(dc, hbmp, 0, h, Some(buf.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        if lines == 0 {
            return None;
        }
        if buf.chunks_exact(4).all(|p| p[3] == 0) {
            for p in buf.chunks_exact_mut(4) {
                p[3] = 255;
            }
        }
        Some(Bitmap { w, h, bgra: buf })
    }
}

fn load_shell(path: &str, px: i32) -> Option<Bitmap> {
    let path = path.split('?').next().unwrap_or(path);
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let req = (px * 2).clamp(128, 256);
        let hbmp = factory.GetImage(SIZE { cx: req, cy: req }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;

        let mut bm = BITMAP::default();
        let got = GetObjectW(HGDIOBJ(hbmp.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _));
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            return None;
        }
        let (w, h) = (bm.bmWidth as u32, bm.bmHeight as u32);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(dc, hbmp, 0, h, Some(buf.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        if lines == 0 {
            return None;
        }
        Some(fit(Bitmap { w, h, bgra: buf }, px.max(1) as u32))
    }
}

pub struct Worker {
    pub requests: Sender<String>,
    pub results: Receiver<(String, Option<Bitmap>)>,
}

pub fn spawn_worker(px: i32, notify: impl Fn() + Send + 'static) -> Worker {
    spawn_worker_with(px, false, notify)
}

pub fn spawn_workers(px: i32, count: usize, notify: impl Fn() + Send + Sync + 'static) -> Worker {
    let (req_tx, req_rx) = channel::<String>();
    let (res_tx, res_rx) = channel();
    let shared_rx = std::sync::Arc::new(std::sync::Mutex::new(req_rx));
    let notify = std::sync::Arc::new(notify);
    for _ in 0..count.clamp(1, 4) {
        let rx = shared_rx.clone();
        let tx = res_tx.clone();
        let nf = notify.clone();
        std::thread::spawn(move || {
            crate::sys::set_thread_eco_qos();
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
            loop {
                let next = { rx.lock().unwrap_or_else(|e| e.into_inner()).recv() };
                let Ok(path) = next else { break };
                let bmp = load(&path, px);
                if tx.send((path, bmp)).is_err() {
                    break;
                }
                nf();
            }
            if com {
                unsafe { CoUninitialize() };
            }
        });
    }
    Worker { requests: req_tx, results: res_rx }
}

pub fn spawn_thumb_worker(px: i32, notify: impl Fn() + Send + 'static) -> Worker {
    spawn_worker_with(px, true, notify)
}

fn spawn_worker_with(px: i32, thumbs: bool, notify: impl Fn() + Send + 'static) -> Worker {
    let (req_tx, req_rx) = channel::<String>();
    let (res_tx, res_rx) = channel();
    std::thread::spawn(move || {
        crate::sys::set_thread_eco_qos();
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        while let Ok(path) = req_rx.recv() {
            let bmp = if thumbs { thumbnail(&path, px).or_else(|| load(&path, px)) } else { load(&path, px) };
            if res_tx.send((path, bmp)).is_err() {
                break;
            }
            notify();
        }
        if com {
            unsafe { CoUninitialize() };
        }
    });
    Worker { requests: req_tx, results: res_rx }
}
