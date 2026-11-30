//! Breeze Mascot — "The Notch IS the Face" ("Gương Mặt Sống Breeze").
//! Full-scale silk-white & rose-coral SDF facial expressions (Eyes + Mouth + Breeze Star Spark)
//! rendered directly on the pure native black Breeze Notch with zero background tint.

pub const INTERVALS_MIN: [u8; 5] = [1, 3, 5, 10, 15];
pub const DEFAULT_INTERVAL_MIN: u8 = 3;
pub const INITIAL_GREET_MS: u32 = 6_000;

// Hero full-face proportions sized so the 208 x 46 dp Notch ITSELF is the Mascot's face.
pub const EYE_CANVAS_W_DP: f32 = 34.0;
pub const EYE_CANVAS_H_DP: f32 = 30.0;
pub const MOUTH_CANVAS_W_DP: f32 = 24.0;
pub const MOUTH_CANVAS_H_DP: f32 = 16.0;
pub const SPARK_CANVAS_DP: f32 = 16.0;

pub const EYE_X_DP: f32 = 32.0;
pub const EYE_Y_DP: f32 = -1.2;
pub const MOUTH_Y_DP: f32 = 7.4;
pub const BLUSH_X_DP: f32 = 53.0;
pub const BLUSH_Y_DP: f32 = 7.2;
pub const SPARK_X_DP: f32 = 52.0;
pub const SPARK_Y_DP: f32 = -9.5;

pub struct MascotBitmap {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EyeShape {
    Squircle = 0,
    HappyArch = 1,
    BreezeStar = 2,
    WarmHeart = 3,
    SassySlant = 4,
    SleepyCurve = 5,
}

impl EyeShape {
    pub const ALL: [EyeShape; 6] = [
        EyeShape::Squircle,
        EyeShape::HappyArch,
        EyeShape::BreezeStar,
        EyeShape::WarmHeart,
        EyeShape::SassySlant,
        EyeShape::SleepyCurve,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouthShape {
    Smile = 0,
    CatW = 1,
    LaughD = 2,
    WowO = 3,
    CozyWave = 4,
}

impl MouthShape {
    pub const ALL: [MouthShape; 5] = [
        MouthShape::Smile,
        MouthShape::CatW,
        MouthShape::LaughD,
        MouthShape::WowO,
        MouthShape::CozyWave,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    HappyLaugh,
    CatSmug,
    LovePulse,
    StarryWow,
    PlayfulWink,
    CuriousLook,
    BreezeSigh,
    GrooveDance,
    SleepyNod,
    PeekLeftRight,
    DoubleWink,
    ExcitedBounce,
}

impl Mood {
    pub const ALL: [Mood; 12] = [
        Mood::HappyLaugh,
        Mood::CatSmug,
        Mood::LovePulse,
        Mood::StarryWow,
        Mood::PlayfulWink,
        Mood::CuriousLook,
        Mood::BreezeSigh,
        Mood::GrooveDance,
        Mood::SleepyNod,
        Mood::PeekLeftRight,
        Mood::DoubleWink,
        Mood::ExcitedBounce,
    ];

    pub fn bit(self) -> u16 {
        let idx = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        1u16 << idx
    }
}

pub struct Routine {
    pub duration_ms: u32,
    pub face_x: &'static [(f32, f32)],
    pub face_y: &'static [(f32, f32)],
    pub face_tilt: &'static [(f32, f32)],
    pub mouth_parallax_x: &'static [(f32, f32)],
    pub mouth_scale: &'static [(f32, f32, f32)],
    pub mouth_swaps: &'static [(f32, MouthShape)],
    pub left_tilt: &'static [(f32, f32)],
    pub right_tilt: &'static [(f32, f32)],
    pub left_scale: &'static [(f32, f32, f32)],
    pub right_scale: &'static [(f32, f32, f32)],
    pub left_swaps: &'static [(f32, EyeShape)],
    pub right_swaps: &'static [(f32, EyeShape)],
    pub blush: &'static [(f32, f32)],
    pub spark_scale: &'static [(f32, f32)],
    pub spark_spin: &'static [(f32, f32)],
    pub opacity: &'static [(f32, f32)],
}

pub fn snap_interval(mins: u8) -> u8 {
    let mut best = DEFAULT_INTERVAL_MIN;
    let mut best_diff = u8::MAX;
    for candidate in INTERVALS_MIN {
        let diff = candidate.abs_diff(mins);
        if diff < best_diff {
            best = candidate;
            best_diff = diff;
        }
    }
    best
}

pub fn interval_index(mins: u8) -> usize {
    let snapped = snap_interval(mins);
    INTERVALS_MIN.iter().position(|&m| m == snapped).unwrap_or(1)
}

pub fn next_delay_ms(mins: u8, seed: u64) -> u32 {
    let base_ms = snap_interval(mins) as u64 * 60_000;
    let mix = mix64(seed);
    let permille = 920 + (mix % 161);
    ((base_ms * permille) / 1_000).clamp(15_000, 3_600_000) as u32
}

pub fn pick_mood_bag(seed: u64, seen_mask: &mut u16, last: Option<Mood>) -> Mood {
    let all_mask = (1u16 << Mood::ALL.len()) - 1;
    if (*seen_mask & all_mask) == all_mask {
        *seen_mask = 0;
    }
    let mix = mix64(seed);
    let mut candidates = [Mood::HappyLaugh; Mood::ALL.len()];
    let mut count = 0usize;
    for m in Mood::ALL {
        if (*seen_mask & m.bit()) == 0 && Some(m) != last {
            candidates[count] = m;
            count += 1;
        }
    }
    if count == 0 {
        for m in Mood::ALL {
            if Some(m) != last {
                candidates[count] = m;
                count += 1;
            }
        }
    }
    let chosen = candidates[(mix as usize) % count];
    *seen_mask |= chosen.bit();
    chosen
}

pub fn pick_mood(seed: u64, last: Option<Mood>) -> Mood {
    let mut mask = last.map_or(0, Mood::bit);
    pick_mood_bag(seed, &mut mask, last)
}

fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn sd_round_box(dx: f32, dy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let r = r.min(hw).min(hh);
    let qx = dx.abs() - (hw - r);
    let qy = dy.abs() - (hh - r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn sd_astroid_4pt(dx: f32, dy: f32, rx: f32, ry: f32, tip_r: f32) -> f32 {
    let qx = dx.abs();
    let qy = dy.abs();
    const STEPS: usize = 24;
    let mut min_dist = f32::MAX;
    let mut prev = (rx, 0.0f32);
    for i in 1..=STEPS {
        let ang = (i as f32 / STEPS as f32) * core::f32::consts::FRAC_PI_2;
        let cur = (rx * ang.cos().powf(2.25), ry * ang.sin().powf(2.25));
        let (vx, vy) = (cur.0 - prev.0, cur.1 - prev.1);
        let len2 = (vx * vx + vy * vy).max(1e-6);
        let t = (((qx - prev.0) * vx + (qy - prev.1) * vy) / len2).clamp(0.0, 1.0);
        let d = ((qx - (prev.0 + t * vx)).powi(2) + (qy - (prev.1 + t * vy)).powi(2)).sqrt();
        if d < min_dist {
            min_dist = d;
        }
        prev = cur;
    }
    let inside = (qx / rx).max(0.0).powf(1.0 / 2.25) + (qy / ry).max(0.0).powf(1.0 / 2.25) <= 1.0;
    (if inside { -min_dist } else { min_dist }) - tip_r
}

fn supersample_rgba(w: u32, h: u32, sample: impl Fn(f32, f32) -> [f32; 4]) -> MascotBitmap {
    const RGSS: [(f32, f32); 4] = [(-0.375, -0.125), (0.125, -0.375), (-0.125, 0.375), (0.375, 0.125)];
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f32; 4];
            for &(ox, oy) in &RGSS {
                let c = sample(x as f32 + 0.5 + ox, y as f32 + 0.5 + oy);
                let a = c[3].clamp(0.0, 1.0);
                acc[0] += c[0] * a;
                acc[1] += c[1] * a;
                acc[2] += c[2] * a;
                acc[3] += a;
            }
            let out_a = (acc[3] * 0.25).clamp(0.0, 1.0);
            if out_a <= 0.002 {
                continue;
            }
            let pr = (acc[0] * 0.25).clamp(0.0, 255.0);
            let pg = (acc[1] * 0.25).clamp(0.0, 255.0);
            let pb = (acc[2] * 0.25).clamp(0.0, 255.0);
            let i = ((y * w + x) * 4) as usize;
            bgra[i] = pb.round() as u8;
            bgra[i + 1] = pg.round() as u8;
            bgra[i + 2] = pr.round() as u8;
            bgra[i + 3] = (out_a * 255.0).round() as u8;
        }
    }
    MascotBitmap { w, h, bgra }
}

/// Renders a crisp, silk-white pearl SDF shape with a delicate 1.8dp soft bloom (no muddy blue background!).
fn silk_pearl_pixel(sd: f32, d: f32, warm_tint: Option<([f32; 3], [f32; 3])>) -> [f32; 4] {
    let max_halo = 2.6 * d;
    if sd >= max_halo {
        return [0.0; 4];
    }
    let cov = (0.55 - sd).clamp(0.0, 1.0);
    let halo = if sd <= 0.0 {
        0.26
    } else {
        let f = 1.0 - sd / max_halo;
        (-sd / (1.05 * d)).exp() * f * f * 0.28
    };
    let core_t = (-sd / (3.2 * d)).clamp(0.0, 1.0);
    let (edge_col, core_col) = warm_tint.unwrap_or(([222.0, 244.0, 255.0], [255.0, 255.0, 255.0]));
    let body_rgb = lerp3(edge_col, core_col, core_t * 0.72 + 0.28);
    let inv = 1.0 - cov;
    let out_a = (cov + halo * inv).clamp(0.0, 1.0);
    if out_a <= 0.002 {
        return [0.0; 4];
    }
    let r = (body_rgb[0] * cov + edge_col[0] * halo * inv) / out_a;
    let g = (body_rgb[1] * cov + edge_col[1] * halo * inv) / out_a;
    let b = (body_rgb[2] * cov + edge_col[2] * halo * inv) / out_a;
    [r, g, b, out_a]
}

/// Renders one of the 6 Hero Full-Face Eye Shapes (`34 x 30 dp` canvas, `~22 x 21 dp` bold ink).
pub fn render_face_eye(dpi: f32, shape: EyeShape, is_left: bool) -> MascotBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let w = (EYE_CANVAS_W_DP * d).round().max(34.0) as u32;
    let h = (EYE_CANVAS_H_DP * d).round().max(30.0) as u32;
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);

    match shape {
        EyeShape::Squircle => {
            // Bold, plump Mochi squircle eye (`20.4 x 21.6 dp`) with a subtle upper-right dark pupil notch
            // & lively pearl-white sheen — ultra-clean, expressive, and instantly readable!
            let hw = 10.2 * d;
            let hh = 10.8 * d;
            let rad = 8.6 * d;
            supersample_rgba(w, h, |px, py| {
                let (dx, dy) = (px - cx, py - cy);
                let sd = sd_round_box(dx, dy, hw, hh, rad);
                let mut pix = silk_pearl_pixel(sd, d, None);
                if pix[3] > 0.01 && sd < 0.0 {
                    // Subtle sky-pearl lower depth gradient so the eye looks like polished porcelain, not flat paper
                    let vt = ((dy / hh) * 0.5 + 0.5).clamp(0.0, 1.0);
                    let base = lerp3([255.0, 255.0, 255.0], [220.0, 243.0, 255.0], vt.powf(1.6) * 0.55);
                    pix[0] = base[0];
                    pix[1] = base[1];
                    pix[2] = base[2];
                }
                pix
            })
        }
        EyeShape::HappyArch => render_face_arch(w, h, cx, cy, d, true),
        EyeShape::SleepyCurve => render_face_arch(w, h, cx, cy, d, false),
        EyeShape::BreezeStar => {
            let rx = 11.4 * d;
            let ry = 11.8 * d;
            let tip = 1.05 * d;
            supersample_rgba(w, h, |px, py| {
                let sd = sd_astroid_4pt(px - cx, py - cy, rx, ry, tip);
                silk_pearl_pixel(sd, d, Some(([170.0, 238.0, 255.0], [255.0, 255.0, 255.0])))
            })
        }
        EyeShape::WarmHeart => {
            let scale = 14.6 * d;
            let round_tip = 0.045 * scale;
            supersample_rgba(w, h, |px, py| {
                let dx = px - cx;
                let dy = py - cy;
                let x = (dx / (scale * 1.06)).abs();
                let y = 0.56 - dy / scale;
                let sd_norm = if y + x > 1.0 {
                    let qx = x - 0.25;
                    let qy = y - 0.75;
                    (qx * qx + qy * qy).sqrt() - core::f32::consts::FRAC_1_SQRT_2 * 0.5
                } else {
                    let d1 = x * x + (y - 1.0) * (y - 1.0);
                    let m = 0.5 * (x + y).max(0.0);
                    let d2 = (x - m) * (x - m) + (y - m) * (y - m);
                    let dist = d1.min(d2).sqrt();
                    if x < y { -dist } else { dist }
                };
                let sd = sd_norm * scale - round_tip;
                silk_pearl_pixel(sd, d, Some(([255.0, 105.0, 158.0], [255.0, 224.0, 238.0])))
            })
        }
        EyeShape::SassySlant => {
            // Iconic half-lidded angled expression (`◣` on left, `◢` on right): squircle sliced cleanly by an angled upper lid!
            let hw = 10.6 * d;
            let hh = 9.8 * d;
            let rad = 7.8 * d;
            let dir = if is_left { 1.0 } else { -1.0 };
            let nx = -0.24 * dir;
            let ny = -0.97f32;
            let len = (nx * nx + ny * ny).sqrt();
            let (nx, ny) = (nx / len, ny / len);

            supersample_rgba(w, h, |px, py| {
                let (dx, dy) = (px - cx, py - cy - 1.2 * d);
                let d_box = sd_round_box(dx, dy, hw, hh, rad);
                // Smoothly rounded upper eyelid plane cut
                let d_plane = (dx * nx + (dy + 1.8 * d) * ny) - 0.0;
                let sd = d_box.max(d_plane - 0.8 * d) + 0.4 * d;
                silk_pearl_pixel(sd, d, None)
            })
        }
    }
}

fn render_face_arch(w: u32, h: u32, cx: f32, cy: f32, d: f32, smile_up: bool) -> MascotBitmap {
    let sign = if smile_up { 1.0 } else { -1.0 };
    const SAMPLES: usize = 40;
    let ax = -10.2 * d;
    let ay = sign * 3.8 * d;
    let bx = 0.0f32;
    let by = -sign * 9.2 * d;
    let cx_p = 10.2 * d;
    let cy_p = sign * 3.8 * d;

    let mut spine = [(0.0f32, 0.0f32, 1.0f32); SAMPLES + 1];
    for (i, slot) in spine.iter_mut().enumerate() {
        let t = i as f32 / SAMPLES as f32;
        let u = 1.0 - t;
        let sx = u * u * ax + 2.0 * u * t * bx + t * t * cx_p;
        let sy = u * u * ay + 2.0 * u * t * by + t * t * cy_p;
        let arch = 4.0 * t * u;
        let rad = (1.55 + 1.35 * arch) * d;
        *slot = (sx, sy, rad);
    }

    supersample_rgba(w, h, |px, py| {
        let (lx, ly) = (px - cx, py - cy);
        let mut sd = f32::MAX;
        for &(sx, sy, rad) in &spine {
            let dist = ((lx - sx).powi(2) + (ly - sy).powi(2)).sqrt() - rad;
            if dist < sd {
                sd = dist;
            }
        }
        silk_pearl_pixel(sd, d, None)
    })
}

/// Renders one of the 5 Expressive Center Mouth Shapes (`24 x 16 dp` canvas).
pub fn render_face_mouth(dpi: f32, shape: MouthShape) -> MascotBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let w = (MOUTH_CANVAS_W_DP * d).round().max(24.0) as u32;
    let h = (MOUTH_CANVAS_H_DP * d).round().max(16.0) as u32;
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.46);

    match shape {
        MouthShape::Smile => {
            const N: usize = 28;
            let mut spine = [(0.0f32, 0.0f32, 1.0f32); N + 1];
            for (i, slot) in spine.iter_mut().enumerate() {
                let t = i as f32 / N as f32;
                let u = 1.0 - t;
                let sx = u * u * (-5.6 * d) + t * t * (5.6 * d);
                let sy = u * u * (-1.6 * d) + 2.0 * u * t * (3.8 * d) + t * t * (-1.6 * d);
                let rad = (0.95 + 0.35 * (4.0 * t * u)) * d;
                *slot = (sx, sy, rad);
            }
            supersample_rgba(w, h, |px, py| {
                let (lx, ly) = (px - cx, py - cy);
                let mut sd = f32::MAX;
                for &(sx, sy, rad) in &spine {
                    sd = sd.min(((lx - sx).powi(2) + (ly - sy).powi(2)).sqrt() - rad);
                }
                silk_pearl_pixel(sd, d, None)
            })
        }
        MouthShape::CatW => {
            // Cute twin-lobe `ω` breeze-cat mouth!
            const N: usize = 22;
            let mut lobes = [(0.0f32, 0.0f32, 1.0f32); (N + 1) * 2];
            for side in 0..2 {
                let sgn = if side == 0 { -1.0 } else { 1.0 };
                let x0 = 0.0f32;
                let y0 = -1.2 * d;
                let xm = sgn * 3.2 * d;
                let ym = 3.6 * d;
                let x1 = sgn * 6.4 * d;
                let y1 = -0.8 * d;
                for i in 0..=N {
                    let t = i as f32 / N as f32;
                    let u = 1.0 - t;
                    let sx = u * u * x0 + 2.0 * u * t * xm + t * t * x1;
                    let sy = u * u * y0 + 2.0 * u * t * ym + t * t * y1;
                    let rad = (0.92 + 0.25 * (4.0 * t * u)) * d;
                    lobes[side * (N + 1) + i] = (sx, sy, rad);
                }
            }
            supersample_rgba(w, h, |px, py| {
                let (lx, ly) = (px - cx, py - cy);
                let mut sd = f32::MAX;
                for &(sx, sy, rad) in &lobes {
                    sd = sd.min(((lx - sx).powi(2) + (ly - sy).powi(2)).sqrt() - rad);
                }
                silk_pearl_pixel(sd, d, None)
            })
        }
        MouthShape::LaughD => {
            // Joyful open `D`-smile mouth with silk-white rim + warm coral-pink inner tongue!
            let hw = 6.2 * d;
            let hh = 4.6 * d;
            supersample_rgba(w, h, |px, py| {
                let (dx, dy) = (px - cx, py - cy);
                // Semi-ellipse open laugh shape (flat-ish top lip, round lower bowl)
                let bowl_r = ((dx / hw).powi(2) + ((dy.max(0.0)) / hh).powi(2)).sqrt();
                let d_top = -dy - 1.2 * d;
                let d_bowl = (bowl_r - 1.0) * hw.min(hh);
                let sd = d_bowl.max(d_top) - 0.8 * d;
                let max_halo = 2.2 * d;
                if sd >= max_halo {
                    return [0.0; 4];
                }
                let cov = (0.55 - sd).clamp(0.0, 1.0);
                if cov <= 0.002 {
                    let f = (1.0 - sd / max_halo).clamp(0.0, 1.0);
                    return [255.0, 170.0, 195.0, f * f * 0.20];
                }
                // White outer lip border (`1.25 dp`) + warm coral-rose interior + lighter pink tongue at bottom!
                let border = smoothstep(-1.55 * d, -0.35 * d, sd);
                let tongue_d = ((dx / (4.2 * d)).powi(2) + ((dy - 2.8 * d) / (2.5 * d)).powi(2)).sqrt() - 1.0;
                let tongue = smoothstep(0.25, -0.25, tongue_d);
                let inner = lerp3([185.0, 52.0, 92.0], [255.0, 132.0, 168.0], tongue);
                let rgb = lerp3(inner, [255.0, 255.0, 255.0], border);
                [rgb[0], rgb[1], rgb[2], cov]
            })
        }
        MouthShape::WowO => {
            // Cute little surprised hollow/solid oval `o` mouth
            let rx = 2.8 * d;
            let ry = 3.4 * d;
            supersample_rgba(w, h, |px, py| {
                let (dx, dy) = (px - cx, py - cy);
                let d_outer = sd_round_box(dx, dy, rx, ry, rx);
                let sd = (d_outer + 0.95 * d).abs() - 0.95 * d;
                silk_pearl_pixel(sd, d, None)
            })
        }
        MouthShape::CozyWave => {
            // Gentle sleepy/breeze `～` wave mouth
            const N: usize = 26;
            let mut spine = [(0.0f32, 0.0f32); N + 1];
            for (i, slot) in spine.iter_mut().enumerate() {
                let t = i as f32 / N as f32;
                let sx = (t - 0.5) * 9.6 * d;
                let sy = ((t * core::f32::consts::TAU) - 0.4).sin() * 1.15 * d;
                *slot = (sx, sy);
            }
            supersample_rgba(w, h, |px, py| {
                let (lx, ly) = (px - cx, py - cy);
                let mut sd = f32::MAX;
                for &(sx, sy) in &spine {
                    sd = sd.min(((lx - sx).powi(2) + (ly - sy).powi(2)).sqrt() - 0.92 * d);
                }
                silk_pearl_pixel(sd, d, None)
            })
        }
    }
}

/// Crisp 4-point BreezeOS Starlight Spark (`✦`) that pops at the temple on winks, laughs, and starry wonder.
pub fn render_spark_star(dpi: f32) -> MascotBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let side = (SPARK_CANVAS_DP * d).round().max(16.0) as u32;
    let c = side as f32 * 0.5;
    supersample_rgba(side, side, |px, py| {
        let sd = sd_astroid_4pt(px - c, py - c, 5.4 * d, 6.2 * d, 0.42 * d);
        silk_pearl_pixel(sd, d, Some(([175.0, 240.0, 255.0], [255.0, 255.0, 255.0])))
    })
}

pub fn routine(mood: Mood, reduce_motion: bool) -> Routine {
    if reduce_motion {
        return CALM_ROUTINE;
    }
    match mood {
        Mood::HappyLaugh => HAPPY_LAUGH,
        Mood::CatSmug => CAT_SMUG,
        Mood::LovePulse => LOVE_PULSE,
        Mood::StarryWow => STARRY_WOW,
        Mood::PlayfulWink => PLAYFUL_WINK,
        Mood::CuriousLook => CURIOUS_LOOK,
        Mood::BreezeSigh => BREEZE_SIGH,
        Mood::GrooveDance => GROOVE_DANCE,
        Mood::SleepyNod => SLEEPY_NOD,
        Mood::PeekLeftRight => PEEK_LEFT_RIGHT,
        Mood::DoubleWink => DOUBLE_WINK,
        Mood::ExcitedBounce => EXCITED_BOUNCE,
    }
}

const ZERO_1D: &[(f32, f32)] = &[(0.0, 0.0), (1.0, 0.0)];
const UNIT_2D: &[(f32, f32, f32)] = &[(0.0, 1.0, 1.0), (1.0, 1.0, 1.0)];

const CALM_ROUTINE: Routine = Routine {
    duration_ms: 4_500,
    face_x: ZERO_1D,
    face_y: &[(0.0, -4.0), (0.14, 0.0), (0.86, 0.0), (1.0, -4.0)],
    face_tilt: ZERO_1D,
    mouth_parallax_x: ZERO_1D,
    mouth_scale: UNIT_2D,
    mouth_swaps: &[(0.0, MouthShape::Smile)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 0.90, 0.70),
        (0.14, 1.0, 1.0),
        (0.40, 1.0, 1.0),
        (0.43, 1.16, 0.06),
        (0.47, 1.02, 1.04),
        (0.78, 1.02, 1.04),
        (0.81, 1.16, 0.06),
        (0.85, 1.0, 1.0),
        (1.0, 0.90, 0.70),
    ],
    right_scale: &[
        (0.0, 0.90, 0.70),
        (0.14, 1.0, 1.0),
        (0.40, 1.0, 1.0),
        (0.43, 1.16, 0.06),
        (0.47, 1.02, 1.04),
        (0.78, 1.02, 1.04),
        (0.81, 1.16, 0.06),
        (0.85, 1.0, 1.0),
        (1.0, 0.90, 0.70),
    ],
    left_swaps: &[(0.0, EyeShape::Squircle), (0.43, EyeShape::HappyArch), (0.81, EyeShape::Squircle)],
    right_swaps: &[(0.0, EyeShape::Squircle), (0.43, EyeShape::HappyArch), (0.81, EyeShape::Squircle)],
    blush: &[(0.0, 0.0), (0.40, 0.0), (0.48, 0.65), (0.78, 0.65), (0.86, 0.0), (1.0, 0.0)],
    spark_scale: ZERO_1D,
    spark_spin: ZERO_1D,
    opacity: &[(0.0, 0.0), (0.12, 1.0), (0.88, 1.0), (1.0, 0.0)],
};

// 1. HappyLaugh: Full-face bouncy laugh (`◠ ▽ ◠`) + coral tongue + rosy cheeks + temple Breeze Star pop!
const HAPPY_LAUGH: Routine = Routine {
    duration_ms: 4_900,
    face_x: &[(0.0, 0.0), (0.28, 0.0), (0.38, -2.5), (0.50, 2.5), (0.62, -2.0), (0.74, 0.0), (1.0, 0.0)],
    face_y: &[
        (0.0, -9.0),
        (0.10, 1.2),
        (0.15, 0.0),
        (0.28, 1.0),
        (0.36, -3.2),
        (0.44, 1.0),
        (0.52, -3.0),
        (0.60, 0.8),
        (0.68, -2.2),
        (0.76, 0.0),
        (0.89, 0.0),
        (1.0, -9.0),
    ],
    face_tilt: &[(0.0, 0.0), (0.28, 0.0), (0.38, -3.5), (0.50, 3.5), (0.62, -2.5), (0.74, 0.0), (1.0, 0.0)],
    mouth_parallax_x: ZERO_1D,
    mouth_scale: &[
        (0.0, 0.8, 0.8),
        (0.14, 1.0, 1.0),
        (0.28, 1.12, 0.25),
        (0.34, 1.14, 1.18),
        (0.44, 0.96, 0.90),
        (0.52, 1.14, 1.16),
        (0.60, 0.96, 0.92),
        (0.68, 1.10, 1.12),
        (0.78, 1.0, 0.25),
        (0.83, 1.0, 1.0),
        (1.0, 0.8, 0.8),
    ],
    mouth_swaps: &[(0.0, MouthShape::Smile), (0.28, MouthShape::LaughD), (0.78, MouthShape::Smile)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 0.76, 0.35),
        (0.10, 1.06, 1.08),
        (0.15, 1.0, 1.0),
        (0.25, 1.0, 1.0),
        (0.28, 1.18, 0.06),
        (0.34, 1.06, 1.10),
        (0.75, 1.04, 1.06),
        (0.78, 1.16, 0.06),
        (0.83, 1.0, 1.0),
        (0.90, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    right_scale: &[
        (0.0, 0.76, 0.35),
        (0.10, 1.06, 1.08),
        (0.15, 1.0, 1.0),
        (0.25, 1.0, 1.0),
        (0.28, 1.18, 0.06),
        (0.34, 1.06, 1.10),
        (0.75, 1.04, 1.06),
        (0.78, 1.16, 0.06),
        (0.83, 1.0, 1.0),
        (0.90, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    left_swaps: &[(0.0, EyeShape::Squircle), (0.28, EyeShape::HappyArch), (0.78, EyeShape::Squircle)],
    right_swaps: &[(0.0, EyeShape::Squircle), (0.28, EyeShape::HappyArch), (0.78, EyeShape::Squircle)],
    blush: &[(0.0, 0.0), (0.26, 0.0), (0.34, 0.90), (0.76, 0.90), (0.86, 0.0), (1.0, 0.0)],
    spark_scale: &[(0.0, 0.0), (0.28, 0.0), (0.36, 1.18), (0.54, 0.95), (0.72, 1.08), (0.82, 0.0), (1.0, 0.0)],
    spark_spin: &[(0.0, 0.0), (0.28, 0.0), (0.82, 180.0), (1.0, 180.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
};

// 2. CatSmug: Sassy half-lidded `◣ ω ◢` side-glance -> cheerful `◠ ω ◠`!
const CAT_SMUG: Routine = Routine {
    duration_ms: 5_000,
    face_x: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.30, -14.0),
        (0.54, -14.0),
        (0.66, 0.0),
        (1.0, 0.0),
    ],
    face_y: &[
        (0.0, -9.0),
        (0.10, 1.0),
        (0.16, 0.0),
        (0.30, 0.8),
        (0.54, 0.8),
        (0.64, -2.6),
        (0.74, 0.0),
        (0.89, 0.0),
        (1.0, -9.0),
    ],
    face_tilt: &[(0.0, 0.0), (0.30, 4.0), (0.54, 4.0), (0.66, -1.5), (0.76, 0.0), (1.0, 0.0)],
    mouth_parallax_x: &[(0.0, 0.0), (0.30, -3.5), (0.54, -3.5), (0.66, 0.0), (1.0, 0.0)],
    mouth_scale: &[
        (0.0, 0.85, 0.85),
        (0.16, 1.0, 1.0),
        (0.22, 1.14, 0.20),
        (0.27, 1.08, 1.08),
        (0.66, 1.14, 1.12),
        (0.84, 1.0, 1.0),
        (1.0, 0.85, 0.85),
    ],
    mouth_swaps: &[(0.0, MouthShape::Smile), (0.22, MouthShape::CatW)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 0.78, 0.35),
        (0.12, 1.04, 1.06),
        (0.19, 1.0, 1.0),
        (0.22, 1.18, 0.06),
        (0.27, 1.04, 0.96),
        (0.56, 1.04, 0.96),
        (0.59, 1.18, 0.06),
        (0.65, 1.06, 1.08),
        (0.84, 1.02, 1.02),
        (0.87, 1.15, 0.06),
        (0.91, 1.0, 1.0),
        (1.0, 0.78, 0.35),
    ],
    right_scale: &[
        (0.0, 0.78, 0.35),
        (0.12, 1.04, 1.06),
        (0.19, 1.0, 1.0),
        (0.22, 1.18, 0.06),
        (0.27, 1.04, 0.96),
        (0.56, 1.04, 0.96),
        (0.59, 1.18, 0.06),
        (0.65, 1.06, 1.08),
        (0.84, 1.02, 1.02),
        (0.87, 1.15, 0.06),
        (0.91, 1.0, 1.0),
        (1.0, 0.78, 0.35),
    ],
    left_swaps: &[
        (0.0, EyeShape::Squircle),
        (0.22, EyeShape::SassySlant),
        (0.59, EyeShape::HappyArch),
        (0.87, EyeShape::Squircle),
    ],
    right_swaps: &[
        (0.0, EyeShape::Squircle),
        (0.22, EyeShape::SassySlant),
        (0.59, EyeShape::HappyArch),
        (0.87, EyeShape::Squircle),
    ],
    blush: &[(0.0, 0.0), (0.58, 0.0), (0.66, 0.82), (0.85, 0.82), (0.92, 0.0), (1.0, 0.0)],
    spark_scale: &[(0.0, 0.0), (0.59, 0.0), (0.66, 1.12), (0.82, 0.0), (1.0, 0.0)],
    spark_spin: &[(0.0, 0.0), (0.59, 0.0), (0.82, 90.0), (1.0, 90.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
};

// 3. LovePulse: Plump coral-rose `♥ ω ♥` hearts beating twice with warm blush!
const LOVE_PULSE: Routine = Routine {
    duration_ms: 5_100,
    face_x: &[(0.0, 0.0), (0.36, -3.5), (0.62, 3.5), (0.80, 0.0), (1.0, 0.0)],
    face_y: &[
        (0.0, -9.0),
        (0.10, 1.2),
        (0.16, 0.0),
        (0.32, -2.4),
        (0.42, 0.4),
        (0.56, -2.6),
        (0.66, 0.4),
        (0.78, 0.0),
        (0.89, 0.0),
        (1.0, -9.0),
    ],
    face_tilt: &[(0.0, 0.0), (0.24, 0.0), (0.40, -5.0), (0.62, 5.0), (0.80, 0.0), (1.0, 0.0)],
    mouth_parallax_x: ZERO_1D,
    mouth_scale: &[
        (0.0, 0.85, 0.85),
        (0.20, 1.0, 1.0),
        (0.24, 1.12, 0.20),
        (0.30, 1.10, 1.10),
        (0.80, 1.05, 1.05),
        (1.0, 0.85, 0.85),
    ],
    mouth_swaps: &[(0.0, MouthShape::Smile), (0.24, MouthShape::CatW)],
    left_tilt: &[(0.0, 0.0), (0.28, -5.0), (0.78, -5.0), (0.85, 0.0), (1.0, 0.0)],
    right_tilt: &[(0.0, 0.0), (0.28, 5.0), (0.78, 5.0), (0.85, 0.0), (1.0, 0.0)],
    left_scale: &[
        (0.0, 0.76, 0.35),
        (0.10, 1.05, 1.08),
        (0.16, 1.0, 1.0),
        (0.21, 1.0, 1.0),
        (0.24, 1.18, 0.06),
        // Heartbeat 1: ba-dump!
        (0.32, 1.22, 1.22),
        (0.38, 0.96, 0.96),
        (0.44, 1.16, 1.16),
        (0.50, 1.0, 1.0),
        // Heartbeat 2: ba-dump!
        (0.57, 1.22, 1.22),
        (0.63, 0.96, 0.96),
        (0.69, 1.15, 1.15),
        (0.78, 1.02, 1.02),
        (0.81, 1.16, 0.06),
        (0.86, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    right_scale: &[
        (0.0, 0.76, 0.35),
        (0.10, 1.05, 1.08),
        (0.16, 1.0, 1.0),
        (0.21, 1.0, 1.0),
        (0.24, 1.18, 0.06),
        (0.32, 1.22, 1.22),
        (0.38, 0.96, 0.96),
        (0.44, 1.16, 1.16),
        (0.50, 1.0, 1.0),
        (0.57, 1.22, 1.22),
        (0.63, 0.96, 0.96),
        (0.69, 1.15, 1.15),
        (0.78, 1.02, 1.02),
        (0.81, 1.16, 0.06),
        (0.86, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    left_swaps: &[(0.0, EyeShape::Squircle), (0.24, EyeShape::WarmHeart), (0.81, EyeShape::Squircle)],
    right_swaps: &[(0.0, EyeShape::Squircle), (0.24, EyeShape::WarmHeart), (0.81, EyeShape::Squircle)],
    blush: &[(0.0, 0.0), (0.23, 0.0), (0.31, 0.98), (0.80, 0.98), (0.89, 0.0), (1.0, 0.0)],
    spark_scale: &[(0.0, 0.0), (0.30, 0.0), (0.36, 1.12), (0.58, 1.22), (0.78, 0.0), (1.0, 0.0)],
    spark_spin: &[(0.0, 0.0), (0.30, 0.0), (0.78, 180.0), (1.0, 180.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
};

// 4. StarryWow: Cute `o` gasp -> gleaming 4-point BreezeOS `✦ o ✦` starlight wonder -> big smile!
const STARRY_WOW: Routine = Routine {
    duration_ms: 5_000,
    face_x: &[(0.0, 0.0), (0.34, -8.0), (0.58, 8.0), (0.76, 0.0), (1.0, 0.0)],
    face_y: &[
        (0.0, -9.0),
        (0.10, 1.2),
        (0.18, 1.4),
        (0.28, -3.2),
        (0.46, -1.2),
        (0.62, -2.8),
        (0.78, 0.0),
        (0.89, 0.0),
        (1.0, -9.0),
    ],
    face_tilt: &[(0.0, 0.0), (0.34, -4.5), (0.58, 4.5), (0.76, 0.0), (1.0, 0.0)],
    mouth_parallax_x: &[(0.0, 0.0), (0.34, -2.0), (0.58, 2.0), (0.76, 0.0), (1.0, 0.0)],
    mouth_scale: &[
        (0.0, 0.85, 0.85),
        (0.16, 1.0, 1.0),
        (0.20, 0.25, 0.25),
        (0.27, 1.18, 1.24),
        (0.68, 1.12, 1.15),
        (0.72, 1.10, 0.20),
        (0.77, 1.08, 1.08),
        (1.0, 0.85, 0.85),
    ],
    mouth_swaps: &[(0.0, MouthShape::Smile), (0.20, MouthShape::WowO), (0.72, MouthShape::Smile)],
    left_tilt: &[(0.0, 0.0), (0.32, 6.0), (0.56, -6.0), (0.74, 0.0), (1.0, 0.0)],
    right_tilt: &[(0.0, 0.0), (0.32, -6.0), (0.56, 6.0), (0.74, 0.0), (1.0, 0.0)],
    left_scale: &[
        (0.0, 0.76, 0.35),
        (0.12, 1.08, 1.16),
        (0.20, 1.10, 1.20),
        (0.23, 1.18, 0.06),
        (0.29, 1.18, 1.18),
        (0.46, 0.96, 0.96),
        (0.62, 1.18, 1.18),
        (0.78, 1.02, 1.02),
        (0.82, 1.15, 0.06),
        (0.87, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    right_scale: &[
        (0.0, 0.76, 0.35),
        (0.12, 1.08, 1.16),
        (0.20, 1.10, 1.20),
        (0.23, 1.18, 0.06),
        (0.29, 1.18, 1.18),
        (0.46, 0.96, 0.96),
        (0.62, 1.18, 1.18),
        (0.78, 1.02, 1.02),
        (0.82, 1.15, 0.06),
        (0.87, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    left_swaps: &[(0.0, EyeShape::Squircle), (0.23, EyeShape::BreezeStar), (0.82, EyeShape::Squircle)],
    right_swaps: &[(0.0, EyeShape::Squircle), (0.23, EyeShape::BreezeStar), (0.82, EyeShape::Squircle)],
    blush: &[(0.0, 0.0), (0.24, 0.0), (0.32, 0.76), (0.80, 0.76), (0.88, 0.0), (1.0, 0.0)],
    spark_scale: &[(0.0, 0.0), (0.24, 0.0), (0.32, 1.30), (0.56, 1.0), (0.72, 1.22), (0.82, 0.0), (1.0, 0.0)],
    spark_spin: &[(0.0, 0.0), (0.24, 0.0), (0.82, 360.0), (1.0, 360.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
};

// 5. PlayfulWink: Bold single-eye wink `● ◡ ◠` + spinning `✦` temple spark -> double smile!
const PLAYFUL_WINK: Routine = Routine {
    duration_ms: 4_800,
    face_x: &[(0.0, 0.0), (0.24, 0.0), (0.34, 5.0), (0.58, 5.0), (0.70, 0.0), (1.0, 0.0)],
    face_y: &[
        (0.0, -9.0),
        (0.10, 1.2),
        (0.16, 0.0),
        (0.34, -2.0),
        (0.58, -1.5),
        (0.68, -2.8),
        (0.78, 0.0),
        (0.89, 0.0),
        (1.0, -9.0),
    ],
    face_tilt: &[(0.0, 0.0), (0.24, 0.0), (0.34, 6.5), (0.58, 6.5), (0.70, 0.0), (1.0, 0.0)],
    mouth_parallax_x: &[(0.0, 0.0), (0.34, 2.0), (0.58, 2.0), (0.70, 0.0), (1.0, 0.0)],
    mouth_scale: &[(0.0, 0.85, 0.85), (0.16, 1.0, 1.0), (0.34, 1.14, 1.14), (0.84, 1.04, 1.04), (1.0, 0.85, 0.85)],
    mouth_swaps: &[(0.0, MouthShape::Smile)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 0.76, 0.35),
        (0.10, 1.05, 1.08),
        (0.16, 1.0, 1.0),
        (0.34, 1.08, 1.12),
        (0.60, 1.08, 1.12),
        (0.63, 1.16, 0.06),
        (0.68, 1.05, 1.06),
        (0.84, 1.04, 1.04),
        (0.87, 1.15, 0.06),
        (0.91, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    right_scale: &[
        (0.0, 0.76, 0.35),
        (0.10, 1.05, 1.08),
        (0.16, 1.0, 1.0),
        (0.26, 1.0, 1.0),
        (0.29, 1.18, 0.06),
        (0.35, 1.08, 1.08),
        (0.84, 1.04, 1.04),
        (0.87, 1.15, 0.06),
        (0.91, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    left_swaps: &[(0.0, EyeShape::Squircle), (0.63, EyeShape::HappyArch), (0.87, EyeShape::Squircle)],
    right_swaps: &[(0.0, EyeShape::Squircle), (0.29, EyeShape::HappyArch), (0.87, EyeShape::Squircle)],
    blush: &[(0.0, 0.0), (0.29, 0.0), (0.37, 0.86), (0.84, 0.86), (0.92, 0.0), (1.0, 0.0)],
    spark_scale: &[(0.0, 0.0), (0.29, 0.0), (0.36, 1.28), (0.58, 1.0), (0.76, 0.0), (1.0, 0.0)],
    spark_spin: &[(0.0, 0.0), (0.29, 0.0), (0.76, 180.0), (1.0, 180.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
};

// 6. CuriousLook: Full 2.5D Notch look-around (big round eye + inquisitive squinted eye + `o` mouth)!
const CURIOUS_LOOK: Routine = Routine {
    duration_ms: 5_400,
    face_x: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.32, -22.0),
        (0.46, -22.0),
        (0.60, 22.0),
        (0.73, 22.0),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    face_y: &[
        (0.0, -9.0),
        (0.10, 1.0),
        (0.16, 0.0),
        (0.32, 1.2),
        (0.60, 1.2),
        (0.78, -2.4),
        (0.85, 0.0),
        (1.0, -9.0),
    ],
    face_tilt: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.32, -5.5),
        (0.46, -5.0),
        (0.60, 5.5),
        (0.73, 5.0),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    mouth_parallax_x: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.32, -5.0),
        (0.46, -5.0),
        (0.60, 5.0),
        (0.73, 5.0),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    mouth_scale: &[
        (0.0, 0.85, 0.85),
        (0.22, 1.0, 1.0),
        (0.26, 0.3, 0.3),
        (0.32, 1.05, 1.05),
        (0.74, 1.05, 1.05),
        (0.77, 1.10, 0.25),
        (0.82, 1.08, 1.08),
        (1.0, 0.85, 0.85),
    ],
    mouth_swaps: &[(0.0, MouthShape::Smile), (0.26, MouthShape::WowO), (0.77, MouthShape::CatW)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 0.76, 0.35),
        (0.12, 1.04, 1.06),
        (0.18, 1.0, 1.0),
        (0.32, 1.08, 1.16),
        (0.46, 1.08, 1.16),
        (0.50, 1.16, 0.06),
        (0.60, 0.96, 0.92),
        (0.73, 0.96, 0.92),
        (0.76, 1.16, 0.06),
        (0.82, 1.05, 1.06),
        (0.90, 1.02, 1.02),
        (0.93, 1.14, 0.06),
        (0.97, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    right_scale: &[
        (0.0, 0.76, 0.35),
        (0.12, 1.04, 1.06),
        (0.18, 1.0, 1.0),
        (0.25, 1.16, 0.06),
        (0.32, 0.96, 0.92),
        (0.46, 0.96, 0.92),
        (0.50, 1.16, 0.06),
        (0.60, 1.08, 1.16),
        (0.73, 1.08, 1.16),
        (0.76, 1.16, 0.06),
        (0.82, 1.05, 1.06),
        (0.90, 1.02, 1.02),
        (0.93, 1.14, 0.06),
        (0.97, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    left_swaps: &[
        (0.0, EyeShape::Squircle),
        (0.50, EyeShape::SassySlant),
        (0.76, EyeShape::HappyArch),
        (0.93, EyeShape::Squircle),
    ],
    right_swaps: &[
        (0.0, EyeShape::Squircle),
        (0.25, EyeShape::SassySlant),
        (0.50, EyeShape::Squircle),
        (0.76, EyeShape::HappyArch),
        (0.93, EyeShape::Squircle),
    ],
    blush: &[(0.0, 0.0), (0.76, 0.0), (0.82, 0.80), (0.92, 0.80), (0.97, 0.0), (1.0, 0.0)],
    spark_scale: ZERO_1D,
    spark_spin: ZERO_1D,
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.91, 1.0), (1.0, 0.0)],
};

// 7. BreezeSigh: Peaceful `︶ ～ ︶` gentle breeze sway -> refreshed bright smile!
const BREEZE_SIGH: Routine = Routine {
    duration_ms: 5_300,
    face_x: &[(0.0, 10.0), (0.26, -12.0), (0.58, 10.0), (0.80, 0.0), (1.0, 0.0)],
    face_y: &[
        (0.0, -8.5),
        (0.14, 0.5),
        (0.38, -1.6),
        (0.62, 1.2),
        (0.78, -1.5),
        (0.88, 0.0),
        (1.0, -8.5),
    ],
    face_tilt: &[(0.0, 3.0), (0.28, -5.5), (0.58, 4.5), (0.80, 0.0), (1.0, 0.0)],
    mouth_parallax_x: &[(0.0, 2.0), (0.26, -3.0), (0.58, 2.5), (0.80, 0.0), (1.0, 0.0)],
    mouth_scale: &[
        (0.0, 0.85, 0.85),
        (0.18, 1.0, 0.25),
        (0.24, 1.05, 1.05),
        (0.66, 1.05, 0.25),
        (0.72, 1.08, 1.08),
        (1.0, 0.85, 0.85),
    ],
    mouth_swaps: &[(0.0, MouthShape::Smile), (0.18, MouthShape::CozyWave), (0.66, MouthShape::Smile)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 0.80, 0.40),
        (0.14, 1.0, 1.0),
        (0.18, 1.16, 0.06),
        (0.24, 1.02, 1.02),
        (0.63, 1.02, 1.02),
        (0.66, 1.16, 0.06),
        (0.72, 1.05, 1.06),
        (0.86, 1.02, 1.02),
        (0.89, 1.14, 0.06),
        (0.93, 1.0, 1.0),
        (1.0, 0.80, 0.40),
    ],
    right_scale: &[
        (0.0, 0.80, 0.40),
        (0.14, 1.0, 1.0),
        (0.18, 1.16, 0.06),
        (0.24, 1.02, 1.02),
        (0.63, 1.02, 1.02),
        (0.66, 1.16, 0.06),
        (0.72, 1.05, 1.06),
        (0.86, 1.02, 1.02),
        (0.89, 1.14, 0.06),
        (0.93, 1.0, 1.0),
        (1.0, 0.80, 0.40),
    ],
    left_swaps: &[
        (0.0, EyeShape::Squircle),
        (0.18, EyeShape::SleepyCurve),
        (0.66, EyeShape::HappyArch),
        (0.89, EyeShape::Squircle),
    ],
    right_swaps: &[
        (0.0, EyeShape::Squircle),
        (0.18, EyeShape::SleepyCurve),
        (0.66, EyeShape::HappyArch),
        (0.89, EyeShape::Squircle),
    ],
    blush: &[(0.0, 0.0), (0.20, 0.0), (0.32, 0.85), (0.86, 0.85), (0.93, 0.0), (1.0, 0.0)],
    spark_scale: &[(0.0, 0.0), (0.66, 0.0), (0.73, 1.10), (0.88, 0.0), (1.0, 0.0)],
    spark_spin: &[(0.0, 0.0), (0.66, 0.0), (0.88, 120.0), (1.0, 120.0)],
    opacity: &[(0.0, 0.0), (0.09, 1.0), (0.90, 1.0), (1.0, 0.0)],
};

// 8. GrooveDance: 4-beat rhythmic head-bob (`◠ ω ◠`) with squash & stretch!
const GROOVE_DANCE: Routine = Routine {
    duration_ms: 5_200,
    face_x: &[
        (0.0, 0.0),
        (0.16, 0.0),
        (0.28, -14.0),
        (0.42, 14.0),
        (0.56, -14.0),
        (0.70, 14.0),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    face_y: &[
        (0.0, -9.0),
        (0.10, 1.2),
        (0.16, 1.0),
        (0.22, -3.2),
        (0.28, 1.2),
        (0.35, -3.2),
        (0.42, 1.2),
        (0.49, -3.2),
        (0.56, 1.2),
        (0.63, -3.2),
        (0.70, 1.2),
        (0.77, -2.0),
        (0.84, 0.0),
        (1.0, -9.0),
    ],
    face_tilt: &[
        (0.0, 0.0),
        (0.16, 0.0),
        (0.28, -6.5),
        (0.42, 6.5),
        (0.56, -6.5),
        (0.70, 6.5),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    mouth_parallax_x: &[
        (0.0, 0.0),
        (0.28, -3.2),
        (0.42, 3.2),
        (0.56, -3.2),
        (0.70, 3.2),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    mouth_scale: &[
        (0.0, 0.85, 0.85),
        (0.15, 1.10, 0.25),
        (0.20, 1.10, 1.10),
        (0.82, 1.05, 1.05),
        (1.0, 0.85, 0.85),
    ],
    mouth_swaps: &[(0.0, MouthShape::Smile), (0.15, MouthShape::CatW)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 0.76, 0.35),
        (0.12, 1.05, 1.06),
        (0.15, 1.16, 0.06),
        (0.22, 0.96, 1.10),
        (0.28, 1.08, 0.92),
        (0.35, 0.96, 1.10),
        (0.42, 1.08, 0.92),
        (0.49, 0.96, 1.10),
        (0.56, 1.08, 0.92),
        (0.63, 0.96, 1.10),
        (0.70, 1.08, 0.92),
        (0.81, 1.02, 1.02),
        (0.84, 1.15, 0.06),
        (0.89, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    right_scale: &[
        (0.0, 0.76, 0.35),
        (0.12, 1.05, 1.06),
        (0.15, 1.16, 0.06),
        (0.22, 0.96, 1.10),
        (0.28, 1.08, 0.92),
        (0.35, 0.96, 1.10),
        (0.42, 1.08, 0.92),
        (0.49, 0.96, 1.10),
        (0.56, 1.08, 0.92),
        (0.63, 0.96, 1.10),
        (0.70, 1.08, 0.92),
        (0.81, 1.02, 1.02),
        (0.84, 1.15, 0.06),
        (0.89, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    left_swaps: &[(0.0, EyeShape::Squircle), (0.15, EyeShape::HappyArch), (0.84, EyeShape::Squircle)],
    right_swaps: &[(0.0, EyeShape::Squircle), (0.15, EyeShape::HappyArch), (0.84, EyeShape::Squircle)],
    blush: &[(0.0, 0.0), (0.16, 0.0), (0.24, 0.86), (0.80, 0.86), (0.89, 0.0), (1.0, 0.0)],
    spark_scale: &[(0.0, 0.0), (0.20, 0.0), (0.28, 1.15), (0.42, 0.6), (0.56, 1.15), (0.70, 0.6), (0.80, 0.0), (1.0, 0.0)],
    spark_spin: &[(0.0, 0.0), (0.20, 0.0), (0.80, 270.0), (1.0, 270.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
};

// 9. SleepyNod: Droops down nodding off (`︶ ～ ︶`) -> startles wide awake (`● o ●`) -> sheepish grin!
const SLEEPY_NOD: Routine = Routine {
    duration_ms: 5_600,
    face_x: &[(0.0, 0.0), (0.56, -2.5), (0.63, 0.0), (1.0, 0.0)],
    face_y: &[
        (0.0, -8.5),
        (0.14, 0.0),
        (0.32, 2.2),
        (0.40, 0.8),
        (0.58, 5.2),
        (0.63, -2.8),
        (0.70, 0.0),
        (0.88, 0.0),
        (1.0, -9.0),
    ],
    face_tilt: &[(0.0, 0.0), (0.32, -3.0), (0.58, -6.5), (0.63, 2.5), (0.70, 0.0), (1.0, 0.0)],
    mouth_parallax_x: ZERO_1D,
    mouth_scale: &[
        (0.0, 0.85, 0.85),
        (0.18, 1.0, 0.25),
        (0.24, 1.0, 1.0),
        (0.60, 0.3, 0.3),
        (0.64, 1.20, 1.24),
        (0.74, 1.10, 0.25),
        (0.79, 1.06, 1.06),
        (1.0, 0.85, 0.85),
    ],
    mouth_swaps: &[
        (0.0, MouthShape::Smile),
        (0.18, MouthShape::CozyWave),
        (0.60, MouthShape::WowO),
        (0.74, MouthShape::Smile),
    ],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 0.80, 0.45),
        (0.14, 1.0, 0.82),
        (0.18, 1.14, 0.06),
        (0.24, 1.02, 1.0),
        (0.58, 1.04, 1.0),
        (0.60, 1.18, 0.06),
        (0.64, 1.16, 1.24),
        (0.71, 1.0, 1.0),
        (0.74, 1.15, 0.06),
        (0.79, 1.04, 1.06),
        (0.88, 1.02, 1.02),
        (0.91, 1.14, 0.06),
        (0.95, 1.0, 1.0),
        (1.0, 0.80, 0.40),
    ],
    right_scale: &[
        (0.0, 0.80, 0.45),
        (0.14, 1.0, 0.82),
        (0.18, 1.14, 0.06),
        (0.24, 1.02, 1.0),
        (0.58, 1.04, 1.0),
        (0.60, 1.18, 0.06),
        (0.64, 1.16, 1.24),
        (0.71, 1.0, 1.0),
        (0.74, 1.15, 0.06),
        (0.79, 1.04, 1.06),
        (0.88, 1.02, 1.02),
        (0.91, 1.14, 0.06),
        (0.95, 1.0, 1.0),
        (1.0, 0.80, 0.40),
    ],
    left_swaps: &[
        (0.0, EyeShape::Squircle),
        (0.18, EyeShape::SleepyCurve),
        (0.60, EyeShape::Squircle),
        (0.74, EyeShape::HappyArch),
        (0.91, EyeShape::Squircle),
    ],
    right_swaps: &[
        (0.0, EyeShape::Squircle),
        (0.18, EyeShape::SleepyCurve),
        (0.60, EyeShape::Squircle),
        (0.74, EyeShape::HappyArch),
        (0.91, EyeShape::Squircle),
    ],
    blush: &[(0.0, 0.0), (0.72, 0.0), (0.79, 0.82), (0.90, 0.82), (0.95, 0.0), (1.0, 0.0)],
    spark_scale: ZERO_1D,
    spark_spin: ZERO_1D,
    opacity: &[(0.0, 0.0), (0.10, 1.0), (0.90, 1.0), (1.0, 0.0)],
};

// 10. PeekLeftRight: Peeks at far left of the Notch -> streaks to far right -> centers laughing!
const PEEK_LEFT_RIGHT: Routine = Routine {
    duration_ms: 5_200,
    face_x: &[
        (0.0, -32.0),
        (0.30, -30.0),
        (0.44, 30.0),
        (0.58, 30.0),
        (0.70, 0.0),
        (1.0, 0.0),
    ],
    face_y: &[
        (0.0, -9.0),
        (0.12, 1.4),
        (0.30, 0.8),
        (0.37, -2.0),
        (0.44, 1.0),
        (0.58, 0.8),
        (0.65, -3.4),
        (0.72, 0.0),
        (0.89, 0.0),
        (1.0, -9.0),
    ],
    face_tilt: &[
        (0.0, 5.5),
        (0.30, 5.5),
        (0.44, -5.5),
        (0.58, -5.5),
        (0.70, 0.0),
        (1.0, 0.0),
    ],
    mouth_parallax_x: &[
        (0.0, -4.5),
        (0.30, -4.5),
        (0.44, 4.5),
        (0.58, 4.5),
        (0.70, 0.0),
        (1.0, 0.0),
    ],
    mouth_scale: &[
        (0.0, 0.85, 0.85),
        (0.14, 1.0, 1.0),
        (0.64, 1.10, 0.25),
        (0.70, 1.15, 1.18),
        (0.86, 1.0, 0.25),
        (0.90, 1.0, 1.0),
        (1.0, 0.85, 0.85),
    ],
    mouth_swaps: &[(0.0, MouthShape::CatW), (0.64, MouthShape::LaughD), (0.86, MouthShape::Smile)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 0.76, 0.35),
        (0.12, 0.95, 1.0),
        (0.20, 1.14, 0.06),
        (0.24, 0.95, 1.0),
        (0.37, 1.24, 0.76),
        (0.44, 1.06, 1.06),
        (0.58, 1.06, 1.06),
        (0.64, 1.16, 0.06),
        (0.70, 1.08, 1.08),
        (0.85, 1.04, 1.04),
        (0.88, 1.15, 0.06),
        (0.92, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    right_scale: &[
        (0.0, 0.76, 0.35),
        (0.12, 1.06, 1.06),
        (0.20, 1.16, 0.06),
        (0.24, 1.06, 1.06),
        (0.37, 1.24, 0.76),
        (0.44, 0.95, 1.0),
        (0.58, 0.95, 1.0),
        (0.64, 1.16, 0.06),
        (0.70, 1.08, 1.08),
        (0.85, 1.04, 1.04),
        (0.88, 1.15, 0.06),
        (0.92, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    left_swaps: &[(0.0, EyeShape::Squircle), (0.64, EyeShape::HappyArch), (0.88, EyeShape::Squircle)],
    right_swaps: &[(0.0, EyeShape::Squircle), (0.64, EyeShape::HappyArch), (0.88, EyeShape::Squircle)],
    blush: &[(0.0, 0.0), (0.64, 0.0), (0.71, 0.86), (0.86, 0.86), (0.93, 0.0), (1.0, 0.0)],
    spark_scale: &[(0.0, 0.0), (0.65, 0.0), (0.72, 1.22), (0.86, 0.0), (1.0, 0.0)],
    spark_spin: &[(0.0, 0.0), (0.65, 0.0), (0.86, 180.0), (1.0, 180.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
};

// 11. DoubleWink: Left wink `◠ ω ●` -> hop -> Right wink `● ω ◠` -> full `◠ ▽ ◠` smile!
const DOUBLE_WINK: Routine = Routine {
    duration_ms: 5_100,
    face_x: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.28, -6.5),
        (0.42, -6.5),
        (0.54, 6.5),
        (0.68, 6.5),
        (0.76, 0.0),
        (1.0, 0.0),
    ],
    face_y: &[
        (0.0, -9.0),
        (0.10, 1.2),
        (0.16, 0.0),
        (0.28, -1.8),
        (0.42, 0.0),
        (0.48, -3.0),
        (0.54, -1.8),
        (0.68, 0.0),
        (0.75, -2.5),
        (0.84, 0.0),
        (0.90, 0.0),
        (1.0, -9.0),
    ],
    face_tilt: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.28, -6.5),
        (0.42, -6.5),
        (0.54, 6.5),
        (0.68, 6.5),
        (0.76, 0.0),
        (1.0, 0.0),
    ],
    mouth_parallax_x: &[
        (0.0, 0.0),
        (0.28, -2.0),
        (0.42, -2.0),
        (0.54, 2.0),
        (0.68, 2.0),
        (0.76, 0.0),
        (1.0, 0.0),
    ],
    mouth_scale: &[
        (0.0, 0.85, 0.85),
        (0.16, 1.05, 1.05),
        (0.72, 1.10, 0.25),
        (0.76, 1.14, 1.14),
        (0.87, 1.0, 0.25),
        (0.91, 1.0, 1.0),
        (1.0, 0.85, 0.85),
    ],
    mouth_swaps: &[(0.0, MouthShape::CatW), (0.72, MouthShape::LaughD), (0.87, MouthShape::Smile)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 0.76, 0.35),
        (0.12, 1.04, 1.06),
        (0.18, 1.0, 1.0),
        (0.21, 1.18, 0.06),
        (0.26, 1.08, 1.08),
        (0.42, 1.08, 1.08),
        (0.45, 1.16, 0.06),
        (0.50, 1.06, 1.10),
        (0.70, 1.06, 1.10),
        (0.73, 1.16, 0.06),
        (0.78, 1.06, 1.06),
        (0.86, 1.04, 1.04),
        (0.89, 1.15, 0.06),
        (0.93, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    right_scale: &[
        (0.0, 0.76, 0.35),
        (0.12, 1.04, 1.06),
        (0.18, 1.0, 1.0),
        (0.28, 1.08, 1.12),
        (0.45, 1.08, 1.12),
        (0.48, 1.18, 0.06),
        (0.54, 1.08, 1.08),
        (0.86, 1.04, 1.04),
        (0.89, 1.15, 0.06),
        (0.93, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    left_swaps: &[
        (0.0, EyeShape::Squircle),
        (0.21, EyeShape::HappyArch),
        (0.45, EyeShape::Squircle),
        (0.73, EyeShape::HappyArch),
        (0.89, EyeShape::Squircle),
    ],
    right_swaps: &[
        (0.0, EyeShape::Squircle),
        (0.48, EyeShape::HappyArch),
        (0.89, EyeShape::Squircle),
    ],
    blush: &[(0.0, 0.0), (0.22, 0.0), (0.30, 0.85), (0.86, 0.85), (0.93, 0.0), (1.0, 0.0)],
    spark_scale: &[(0.0, 0.0), (0.48, 0.0), (0.55, 1.25), (0.85, 0.0), (1.0, 0.0)],
    spark_spin: &[(0.0, 0.0), (0.48, 0.0), (0.85, 180.0), (1.0, 180.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
};

// 12. ExcitedBounce: Squash anticipation -> elastic double bounce into `✦ ▽ ✦` starlight joy!
const EXCITED_BOUNCE: Routine = Routine {
    duration_ms: 4_900,
    face_x: ZERO_1D,
    face_y: &[
        (0.0, -9.0),
        (0.10, 1.2),
        (0.16, 0.0),
        (0.26, 3.2),
        (0.36, -5.0),
        (0.46, 2.4),
        (0.56, -4.6),
        (0.66, 1.6),
        (0.75, -1.0),
        (0.83, 0.0),
        (0.90, 0.0),
        (1.0, -9.0),
    ],
    face_tilt: ZERO_1D,
    mouth_parallax_x: ZERO_1D,
    mouth_scale: &[
        (0.0, 0.85, 0.85),
        (0.16, 1.0, 1.0),
        (0.26, 1.18, 0.25),
        (0.36, 1.14, 1.22),
        (0.46, 1.14, 0.88),
        (0.56, 1.14, 1.20),
        (0.78, 1.0, 0.25),
        (0.83, 1.0, 1.0),
        (1.0, 0.85, 0.85),
    ],
    mouth_swaps: &[(0.0, MouthShape::Smile), (0.26, MouthShape::LaughD), (0.78, MouthShape::Smile)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 0.76, 0.35),
        (0.10, 1.05, 1.08),
        (0.16, 1.0, 1.0),
        (0.26, 1.20, 0.72),
        (0.29, 1.22, 0.06),
        (0.36, 0.94, 1.18),
        (0.46, 1.16, 0.80),
        (0.56, 0.94, 1.18),
        (0.66, 1.08, 0.92),
        (0.77, 1.02, 1.02),
        (0.80, 1.15, 0.06),
        (0.86, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    right_scale: &[
        (0.0, 0.76, 0.35),
        (0.10, 1.05, 1.08),
        (0.16, 1.0, 1.0),
        (0.26, 1.20, 0.72),
        (0.29, 1.22, 0.06),
        (0.36, 0.94, 1.18),
        (0.46, 1.16, 0.80),
        (0.56, 0.94, 1.18),
        (0.66, 1.08, 0.92),
        (0.77, 1.02, 1.02),
        (0.80, 1.15, 0.06),
        (0.86, 1.0, 1.0),
        (1.0, 0.76, 0.35),
    ],
    left_swaps: &[(0.0, EyeShape::Squircle), (0.29, EyeShape::BreezeStar), (0.80, EyeShape::Squircle)],
    right_swaps: &[(0.0, EyeShape::Squircle), (0.29, EyeShape::BreezeStar), (0.80, EyeShape::Squircle)],
    blush: &[(0.0, 0.0), (0.28, 0.0), (0.36, 0.90), (0.78, 0.90), (0.88, 0.0), (1.0, 0.0)],
    spark_scale: &[(0.0, 0.0), (0.30, 0.0), (0.36, 1.26), (0.56, 1.18), (0.78, 0.0), (1.0, 0.0)],
    spark_spin: &[(0.0, 0.0), (0.30, 0.0), (0.78, 270.0), (1.0, 270.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
};

#[cfg(test)]
mod tests {
    use super::*;

    fn check_1d(name: &str, track: &[(f32, f32)]) {
        assert!(track.len() >= 2, "{name}: needs at least 2 keyframes");
        assert!((track[0].0 - 0.0).abs() < 1e-6, "{name}: must start at 0.0");
        assert!((track.last().unwrap().0 - 1.0).abs() < 1e-6, "{name}: must end at 1.0");
        for pair in track.windows(2) {
            assert!(pair[1].0 > pair[0].0, "{name}: non-increasing times {} -> {}", pair[0].0, pair[1].0);
        }
    }

    fn check_2d(name: &str, track: &[(f32, f32, f32)]) {
        assert!(track.len() >= 2, "{name}: needs at least 2 keyframes");
        assert!((track[0].0 - 0.0).abs() < 1e-6, "{name}: must start at 0.0");
        assert!((track.last().unwrap().0 - 1.0).abs() < 1e-6, "{name}: must end at 1.0");
        for pair in track.windows(2) {
            assert!(pair[1].0 > pair[0].0, "{name}: non-increasing times {} -> {}", pair[0].0, pair[1].0);
        }
        for &(_, sx, sy) in track {
            assert!(sx > 0.04 && sy > 0.04, "{name}: invalid scale ({sx}, {sy})");
        }
    }

    #[test]
    fn all_12_face_routines_have_valid_monotonic_keyframes() {
        assert_eq!(Mood::ALL.len(), 12);
        for reduce in [false, true] {
            for m in Mood::ALL {
                let r = routine(m, reduce);
                assert!((4_000..=6_500).contains(&r.duration_ms));
                check_1d("face_x", r.face_x);
                check_1d("face_y", r.face_y);
                check_1d("face_tilt", r.face_tilt);
                check_1d("mouth_parallax_x", r.mouth_parallax_x);
                check_2d("mouth_scale", r.mouth_scale);
                check_1d("left_tilt", r.left_tilt);
                check_1d("right_tilt", r.right_tilt);
                check_2d("left_scale", r.left_scale);
                check_2d("right_scale", r.right_scale);
                check_1d("blush", r.blush);
                check_1d("spark_scale", r.spark_scale);
                check_1d("spark_spin", r.spark_spin);
                check_1d("opacity", r.opacity);
                assert_eq!(r.opacity[0].1, 0.0);
                assert_eq!(r.opacity.last().unwrap().1, 0.0);
            }
        }
    }

    #[test]
    fn hero_face_eyes_mouths_and_spark_render_clean_silk_shapes() {
        let alpha = |b: &MascotBitmap, x: u32, y: u32| b.bgra[((y * b.w + x) * 4 + 3) as usize];

        for sh in EyeShape::ALL {
            let e = render_face_eye(2.0, sh, true);
            assert_eq!((e.w, e.h), (68, 60));
            assert_eq!(alpha(&e, 0, 0), 0);
            let max_a = e.bgra.chunks_exact(4).map(|p| p[3]).max().unwrap_or(0);
            assert!(max_a > 240, "eye {sh:?} peak alpha={max_a}");
        }

        for m in MouthShape::ALL {
            let bmp = render_face_mouth(2.0, m);
            assert_eq!((bmp.w, bmp.h), (48, 32));
            assert_eq!(alpha(&bmp, 0, 0), 0);
            let max_a = bmp.bgra.chunks_exact(4).map(|p| p[3]).max().unwrap_or(0);
            assert!(max_a > 230, "mouth {m:?} peak alpha={max_a}");
        }

        let sp = render_spark_star(2.0);
        assert_eq!((sp.w, sp.h), (32, 32));
        assert_eq!(alpha(&sp, sp.w / 2, sp.h / 2), 255);
        assert_eq!(alpha(&sp, 0, 0), 0);
    }

    #[test]
    fn shuffled_bag_plays_all_12_moods_before_repeating() {
        let mut mask = 0u16;
        let mut last = None;
        let mut seen = [false; Mood::ALL.len()];
        for step in 0..Mood::ALL.len() {
            let m = pick_mood_bag((step as u64 + 1) * 7919, &mut mask, last);
            assert_ne!(Some(m), last);
            let idx = Mood::ALL.iter().position(|&x| x == m).unwrap();
            assert!(!seen[idx]);
            seen[idx] = true;
            last = Some(m);
        }
        assert!(seen.into_iter().all(|b| b));
    }
}
