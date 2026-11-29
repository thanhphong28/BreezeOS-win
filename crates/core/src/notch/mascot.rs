pub const INTERVALS_MIN: [u8; 5] = [1, 3, 5, 10, 15];
pub const DEFAULT_INTERVAL_MIN: u8 = 3;
pub const INITIAL_GREET_MS: u32 = 7_500;

// Hero-scale EVE eyes sized boldly for a 198 x 40 dp Breeze Notch visor.
pub const EYE_CANVAS_W_DP: f32 = 40.0;
pub const EYE_CANVAS_H_DP: f32 = 30.0;
pub const EYE_GAP_HALF_DP: f32 = 18.0;

pub struct EyeBitmap {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EyeShape {
    Crescent,
    Heart,
    Star,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Giggle,
    Love,
    Starry,
    Curious,
    Scan,
    Wink,
    DoubleWink,
    Shy,
    Sleepy,
    Peekaboo,
    Sassy,
    Dance,
    Dizzy,
    HappyHop,
}

impl Mood {
    pub const ALL: [Mood; 14] = [
        Mood::Giggle,
        Mood::Love,
        Mood::Starry,
        Mood::Curious,
        Mood::Scan,
        Mood::Wink,
        Mood::DoubleWink,
        Mood::Shy,
        Mood::Sleepy,
        Mood::Peekaboo,
        Mood::Sassy,
        Mood::Dance,
        Mood::Dizzy,
        Mood::HappyHop,
    ];

    pub fn bit(self) -> u16 {
        let idx = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        1u16 << idx
    }
}

pub struct Routine {
    pub duration_ms: u32,
    pub alt_shape: EyeShape,
    pub offset_x: &'static [(f32, f32)],
    pub offset_y: &'static [(f32, f32)],
    pub head_tilt: &'static [(f32, f32)],
    pub left_tilt: &'static [(f32, f32)],
    pub right_tilt: &'static [(f32, f32)],
    pub left_scale: &'static [(f32, f32, f32)],
    pub right_scale: &'static [(f32, f32, f32)],
    pub left_morph: &'static [(f32, f32)],
    pub right_morph: &'static [(f32, f32)],
    pub blush: &'static [(f32, f32)],
    pub opacity: &'static [(f32, f32)],
    pub glow: &'static [(f32, f32)],
    pub scan: &'static [(f32, f32, f32)],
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

/// Shuffled-bag mood selector: guarantees all 14 expressions play before any expression repeats!
pub fn pick_mood_bag(seed: u64, seen_mask: &mut u16, last: Option<Mood>) -> Mood {
    let all_mask = (1u16 << Mood::ALL.len()) - 1;
    if (*seen_mask & all_mask) == all_mask {
        *seen_mask = 0;
    }
    let mix = mix64(seed);
    let mut candidates = [Mood::Giggle; Mood::ALL.len()];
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

/// 1. Renders EVE's large horizontal blue-cyan optical oval eye (`26.0 x 16.8 dp`) with LED scanlines.
pub fn render_eve_oval(dpi: f32) -> EyeBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let w = (EYE_CANVAS_W_DP * d).round().max(40.0) as u32;
    let h = (EYE_CANVAS_H_DP * d).round().max(30.0) as u32;
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let (rx, ry) = (13.0 * d, 8.4 * d);
    let period = (ry * 2.0 / 7.2).max(2.2);

    render_led_field(w, h, d, cy - ry, period, move |px, py| {
        let dx = px - cx;
        let raw_dy = py - cy;
        let dy = raw_dy * if raw_dy < 0.0 { 0.96 } else { 1.05 };
        let q2 = (dx / rx).powi(2) + (dy / ry).powi(2);
        let q = q2.sqrt();
        let sd = if q < 1e-4 {
            -rx.min(ry)
        } else {
            let grad = ((dx / (rx * rx)).powi(2) + (dy / (ry * ry)).powi(2)).sqrt() / q;
            (q - 1.0) / grad.max(1e-4)
        };
        let core_t = (1.0 - q.clamp(0.0, 1.0).powi(2)).clamp(0.0, 1.0);
        (sd, core_t)
    })
}

/// 2. Renders EVE's large joyful upward-curving `◠` crescent arch eye (`26.4 x 16.8 dp`) with LED scanlines.
pub fn render_eve_crescent(dpi: f32) -> EyeBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let w = (EYE_CANVAS_W_DP * d).round().max(40.0) as u32;
    let h = (EYE_CANVAS_H_DP * d).round().max(30.0) as u32;
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let (ew, eh) = (26.4 * d, 16.8 * d);
    let period = (eh / 7.2).max(2.2);

    const SAMPLES: usize = 44;
    let ax = -ew * 0.45;
    let ay = eh * 0.22;
    let bx = 0.0f32;
    let by = -eh * 0.62;
    let cx_p = ew * 0.45;
    let cy_p = eh * 0.22;
    let mut spine = [(0.0f32, 0.0f32, 1.0f32); SAMPLES + 1];
    for (i, slot) in spine.iter_mut().enumerate() {
        let t = i as f32 / SAMPLES as f32;
        let u = 1.0 - t;
        let sx = u * u * ax + 2.0 * u * t * bx + t * t * cx_p;
        let sy = u * u * ay + 2.0 * u * t * by + t * t * cy_p;
        let arch = 4.0 * t * u;
        let rad = eh * (0.11 + 0.14 * arch);
        *slot = (sx, sy, rad);
    }

    render_led_field(w, h, d, cy - eh * 0.5, period, move |px, py| {
        let (lx, ly) = (px - cx, py - cy);
        let mut best_sd = f32::MAX;
        let mut best_core = 0.0f32;
        for &(sx, sy, rad) in &spine {
            let dist = ((lx - sx).powi(2) + (ly - sy).powi(2)).sqrt();
            let sd = dist - rad;
            if sd < best_sd {
                best_sd = sd;
                best_core = (1.0 - (dist / rad).clamp(0.0, 1.0).powi(2)).clamp(0.0, 1.0);
            }
        }
        (best_sd, best_core)
    })
}

/// 3. Renders EVE's plump glowing scanline Heart `♥` eye (inspired by "Robot Biết Yêu").
pub fn render_eve_heart(dpi: f32) -> EyeBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let w = (EYE_CANVAS_W_DP * d).round().max(40.0) as u32;
    let h = (EYE_CANVAS_H_DP * d).round().max(30.0) as u32;
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let scale = 15.8 * d;
    let period = (scale * 1.1 / 7.0).max(2.2);
    let round_tip = 0.035 * scale;

    render_led_field(w, h, d, cy - scale * 0.55, period, move |px, py| {
        let x = ((px - cx) / (scale * 1.08)).abs();
        let y = 0.57 - (py - cy) / scale;
        let sd_norm = if y + x > 1.0 {
            let dx = x - 0.25;
            let dy = y - 0.75;
            (dx * dx + dy * dy).sqrt() - std::f32::consts::FRAC_1_SQRT_2 * 0.5
        } else {
            let d1 = x * x + (y - 1.0) * (y - 1.0);
            let m = 0.5 * (x + y).max(0.0);
            let d2 = (x - m) * (x - m) + (y - m) * (y - m);
            let dist = d1.min(d2).sqrt();
            if x < y { -dist } else { dist }
        };
        let sd = sd_norm * scale - round_tip;
        let core_t = (-sd / (0.34 * scale)).clamp(0.0, 1.0);
        (sd, core_t)
    })
}

/// 4. Renders EVE's sparkling 4-point Pixar star `✦` eye with LED scanlines.
pub fn render_eve_star(dpi: f32) -> EyeBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let w = (EYE_CANVAS_W_DP * d).round().max(40.0) as u32;
    let h = (EYE_CANVAS_H_DP * d).round().max(30.0) as u32;
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let rx = 11.2 * d;
    let ry = 8.8 * d;
    let tip_r = 1.15 * d;
    let period = (ry * 2.0 / 7.0).max(2.2);

    const STEPS: usize = 28;
    let mut boundary = [(0.0f32, 0.0f32); STEPS + 1];
    for (i, pt) in boundary.iter_mut().enumerate() {
        let ang = (i as f32 / STEPS as f32) * std::f32::consts::FRAC_PI_2;
        let c = ang.cos();
        let s = ang.sin();
        // Concave astroid curve (exponent 2.15 gives a crisp, graceful 4-point star waist)
        *pt = (rx * c.powf(2.15), ry * s.powf(2.15));
    }

    render_led_field(w, h, d, cy - ry, period, move |px, py| {
        let qx = (px - cx).abs();
        let qy = (py - cy).abs();
        let mut min_dist = f32::MAX;
        for seg in boundary.windows(2) {
            let (ax, ay) = seg[0];
            let (bx, by) = seg[1];
            let (vx, vy) = (bx - ax, by - ay);
            let len2 = (vx * vx + vy * vy).max(1e-6);
            let t = (((qx - ax) * vx + (qy - ay) * vy) / len2).clamp(0.0, 1.0);
            let dx = qx - (ax + t * vx);
            let dy = qy - (ay + t * vy);
            let d_seg = (dx * dx + dy * dy).sqrt();
            if d_seg < min_dist {
                min_dist = d_seg;
            }
        }
        // Inside test for astroid `(qx / rx)^(1/2.15) + (qy / ry)^(1/2.15) <= 1.0`
        let inside = (qx / rx).max(0.0).powf(1.0 / 2.15) + (qy / ry).max(0.0).powf(1.0 / 2.15) <= 1.0;
        let signed = if inside { -min_dist } else { min_dist };
        let sd = signed - tip_r;
        let core_t = (-sd / (0.45 * ry)).clamp(0.0, 1.0);
        (sd, core_t)
    })
}

fn render_led_field(
    w: u32,
    h: u32,
    dpi: f32,
    scan_origin_y: f32,
    period: f32,
    sdf: impl Fn(f32, f32) -> (f32, f32),
) -> EyeBitmap {
    const RGSS: [(f32, f32); 4] = [(-0.375, -0.125), (0.125, -0.375), (-0.125, 0.375), (0.375, 0.125)];
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    let bloom_falloff = (2.5 * dpi).max(1.9);
    let max_bloom = 5.2 * dpi;

    for y in 0..h {
        let row_y = y as f32 + 0.5;
        let wave = 0.5 + 0.5 * ((row_y - scan_origin_y) * std::f32::consts::TAU / period).cos();
        let scan = 0.68 + 0.32 * wave;

        for x in 0..w {
            let mut cov_sum = 0.0f32;
            let mut core_sum = 0.0f32;
            let mut min_sd = f32::MAX;

            for &(ox, oy) in &RGSS {
                let (sd, core_t) = sdf(x as f32 + 0.5 + ox, y as f32 + 0.5 + oy);
                cov_sum += (0.55 - sd).clamp(0.0, 1.0);
                core_sum += core_t;
                if sd < min_sd {
                    min_sd = sd;
                }
            }

            let cov = cov_sum * 0.25;
            let core_t = core_sum * 0.25;
            let bloom_a = if min_sd <= 0.0 {
                0.50
            } else if min_sd >= max_bloom {
                0.0
            } else {
                let edge_fade = 1.0 - min_sd / max_bloom;
                (-min_sd / bloom_falloff).exp() * edge_fade * edge_fade * 0.50
            };
            if cov <= 0.002 && bloom_a <= 0.004 {
                continue;
            }

            let (r_core, g_core, b_core) = if core_t < 0.55 {
                let k = core_t / 0.55;
                (12.0 + 36.0 * k, 128.0 + 74.0 * k, 250.0 + 5.0 * k)
            } else {
                let k = (core_t - 0.55) / 0.45;
                (48.0 + 146.0 * k, 202.0 + 46.0 * k, 255.0)
            };
            let lr = r_core * scan;
            let lg = g_core * scan;
            let lb = (b_core * (0.78 + 0.22 * wave)).min(255.0);

            let inv = 1.0 - cov;
            let out_a = (cov + bloom_a * inv).clamp(0.0, 1.0);
            let pr = (lr * cov + 12.0 * bloom_a * inv).clamp(0.0, 255.0);
            let pg = (lg * cov + 142.0 * bloom_a * inv).clamp(0.0, 255.0);
            let pb = (lb * cov + 255.0 * bloom_a * inv).clamp(0.0, 255.0);

            let idx = ((y * w + x) * 4) as usize;
            bgra[idx] = pb.round() as u8;
            bgra[idx + 1] = pg.round() as u8;
            bgra[idx + 2] = pr.round() as u8;
            bgra[idx + 3] = (out_a * 255.0).round() as u8;
        }
    }
    EyeBitmap { w, h, bgra }
}

pub fn routine(mood: Mood, reduce_motion: bool) -> Routine {
    if reduce_motion {
        return CALM_ROUTINE;
    }
    match mood {
        Mood::Giggle => GIGGLE,
        Mood::Love => LOVE,
        Mood::Starry => STARRY,
        Mood::Curious => CURIOUS,
        Mood::Scan => SCAN,
        Mood::Wink => WINK,
        Mood::DoubleWink => DOUBLE_WINK,
        Mood::Shy => SHY,
        Mood::Sleepy => SLEEPY,
        Mood::Peekaboo => PEEKABOO,
        Mood::Sassy => SASSY,
        Mood::Dance => DANCE,
        Mood::Dizzy => DIZZY,
        Mood::HappyHop => HAPPY_HOP,
    }
}

const ZERO_1D: &[(f32, f32)] = &[(0.0, 0.0), (1.0, 0.0)];
const NEUTRAL_L_TILT: &[(f32, f32)] = &[(0.0, -3.5), (1.0, -3.5)];
const NEUTRAL_R_TILT: &[(f32, f32)] = &[(0.0, 3.5), (1.0, 3.5)];
const NO_SCAN: &[(f32, f32, f32)] = &[(0.0, 0.0, 0.0), (1.0, 0.0, 0.0)];

const CALM_ROUTINE: Routine = Routine {
    duration_ms: 4_400,
    alt_shape: EyeShape::Crescent,
    offset_x: ZERO_1D,
    offset_y: &[(0.0, -3.5), (0.14, 0.0), (0.86, 0.0), (1.0, -3.5)],
    head_tilt: ZERO_1D,
    left_tilt: NEUTRAL_L_TILT,
    right_tilt: NEUTRAL_R_TILT,
    left_scale: &[
        (0.0, 0.90, 0.70),
        (0.14, 1.0, 1.0),
        (0.42, 1.0, 1.0),
        (0.48, 1.04, 1.02),
        (0.76, 1.04, 1.02),
        (0.84, 1.0, 1.0),
        (1.0, 0.90, 0.70),
    ],
    right_scale: &[
        (0.0, 0.90, 0.70),
        (0.14, 1.0, 1.0),
        (0.42, 1.0, 1.0),
        (0.48, 1.04, 1.02),
        (0.76, 1.04, 1.02),
        (0.84, 1.0, 1.0),
        (1.0, 0.90, 0.70),
    ],
    left_morph: &[(0.0, 0.0), (0.42, 0.0), (0.49, 1.0), (0.75, 1.0), (0.83, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.42, 0.0), (0.49, 1.0), (0.75, 1.0), (0.83, 0.0), (1.0, 0.0)],
    blush: ZERO_1D,
    opacity: &[(0.0, 0.0), (0.14, 1.0), (0.86, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.16, 0.90), (0.84, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 1. Giggle: Classic EVE floating laugh with `◠ ◠` crescent eyes + rosy blush!
const GIGGLE: Routine = Routine {
    duration_ms: 4_900,
    alt_shape: EyeShape::Crescent,
    offset_x: &[
        (0.0, 0.0),
        (0.25, 0.0),
        (0.35, -2.2),
        (0.47, 2.2),
        (0.59, -1.8),
        (0.71, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -11.0),
        (0.09, 1.4),
        (0.14, 0.0),
        (0.26, 0.5),
        (0.33, -3.4),
        (0.40, 0.6),
        (0.47, -3.2),
        (0.54, 0.6),
        (0.61, -2.7),
        (0.68, 0.5),
        (0.75, -1.9),
        (0.82, 0.0),
        (0.89, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.26, 0.0),
        (0.36, -3.6),
        (0.48, 3.6),
        (0.60, -2.8),
        (0.72, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: &[(0.0, -3.5), (0.30, -2.0), (0.75, -2.0), (1.0, -3.5)],
    right_tilt: &[(0.0, 3.5), (0.30, 2.0), (0.75, 2.0), (1.0, 3.5)],
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.09, 1.05, 1.08),
        (0.14, 1.0, 1.0),
        (0.17, 1.0, 1.0),
        (0.195, 1.12, 0.10),
        (0.23, 1.0, 1.0),
        (0.29, 1.06, 1.05),
        (0.73, 1.06, 1.05),
        (0.80, 1.0, 1.0),
        (0.84, 1.10, 0.10),
        (0.88, 1.0, 1.0),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.09, 1.05, 1.08),
        (0.14, 1.0, 1.0),
        (0.17, 1.0, 1.0),
        (0.195, 1.12, 0.10),
        (0.23, 1.0, 1.0),
        (0.29, 1.06, 1.05),
        (0.73, 1.06, 1.05),
        (0.80, 1.0, 1.0),
        (0.84, 1.10, 0.10),
        (0.88, 1.0, 1.0),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.25, 0.0), (0.30, 1.0), (0.73, 1.0), (0.79, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.25, 0.0), (0.30, 1.0), (0.73, 1.0), (0.79, 0.0), (1.0, 0.0)],
    blush: &[(0.0, 0.0), (0.25, 0.0), (0.33, 0.80), (0.72, 0.80), (0.82, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.50, 1.0), (0.88, 0.88), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 2. Love ("Robot Biết Yêu"): Eyes morph into glowing scanline Hearts `♥ ♥` pulsing with a heartbeat!
const LOVE: Routine = Routine {
    duration_ms: 5_100,
    alt_shape: EyeShape::Heart,
    offset_x: &[
        (0.0, 0.0),
        (0.28, 0.0),
        (0.45, -2.5),
        (0.65, 2.5),
        (0.80, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -11.0),
        (0.10, 1.2),
        (0.15, 0.0),
        (0.32, -2.2),
        (0.42, 0.4),
        (0.52, -2.8),
        (0.62, 0.4),
        (0.72, -2.0),
        (0.82, 0.0),
        (0.89, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.24, 0.0),
        (0.40, -5.0),
        (0.62, 5.0),
        (0.78, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: &[(0.0, -3.5), (0.26, -5.0), (0.76, -5.0), (1.0, -3.5)],
    right_tilt: &[(0.0, 3.5), (0.26, 5.0), (0.76, 5.0), (1.0, 3.5)],
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.05, 1.08),
        (0.15, 1.0, 1.0),
        (0.20, 1.12, 0.10),
        (0.24, 1.0, 1.0),
        // Heartbeat 1: ba-dump!
        (0.32, 1.20, 1.20),
        (0.38, 0.96, 0.96),
        (0.44, 1.16, 1.16),
        (0.50, 1.0, 1.0),
        // Heartbeat 2: ba-dump!
        (0.57, 1.20, 1.20),
        (0.63, 0.96, 0.96),
        (0.69, 1.15, 1.15),
        (0.76, 1.0, 1.0),
        (0.89, 1.0, 1.0),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.05, 1.08),
        (0.15, 1.0, 1.0),
        (0.20, 1.12, 0.10),
        (0.24, 1.0, 1.0),
        (0.32, 1.20, 1.20),
        (0.38, 0.96, 0.96),
        (0.44, 1.16, 1.16),
        (0.50, 1.0, 1.0),
        (0.57, 1.20, 1.20),
        (0.63, 0.96, 0.96),
        (0.69, 1.15, 1.15),
        (0.76, 1.0, 1.0),
        (0.89, 1.0, 1.0),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.24, 0.0), (0.29, 1.0), (0.76, 1.0), (0.83, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.24, 0.0), (0.29, 1.0), (0.76, 1.0), (0.83, 0.0), (1.0, 0.0)],
    blush: &[(0.0, 0.0), (0.24, 0.0), (0.31, 0.95), (0.76, 0.95), (0.86, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.50, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 3. Starry: Gasps in wonder, then morphs into sparkling 4-point scanline stars `✦ ✦`!
const STARRY: Routine = Routine {
    duration_ms: 4_900,
    alt_shape: EyeShape::Star,
    offset_x: &[
        (0.0, 0.0),
        (0.22, 0.0),
        (0.38, -6.5),
        (0.56, 6.5),
        (0.70, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -11.0),
        (0.09, 1.4),
        (0.18, 1.2),
        (0.28, -3.5),
        (0.38, 0.4),
        (0.48, -3.2),
        (0.58, 0.4),
        (0.68, -2.5),
        (0.78, 0.0),
        (0.89, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.38, -4.5),
        (0.56, 4.5),
        (0.70, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: &[(0.0, -3.5), (0.28, 6.0), (0.50, -6.0), (0.72, 0.0), (1.0, -3.5)],
    right_tilt: &[(0.0, 3.5), (0.28, -6.0), (0.50, 6.0), (0.72, 0.0), (1.0, 3.5)],
    left_scale: &[
        (0.0, 0.70, 0.30),
        (0.10, 1.08, 1.24),
        (0.22, 1.12, 1.28),
        (0.30, 1.18, 1.18),
        (0.42, 0.96, 0.96),
        (0.54, 1.18, 1.18),
        (0.66, 1.02, 1.02),
        (0.84, 1.0, 1.0),
        (0.89, 1.0, 1.0),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.70, 0.30),
        (0.10, 1.08, 1.24),
        (0.22, 1.12, 1.28),
        (0.30, 1.18, 1.18),
        (0.42, 0.96, 0.96),
        (0.54, 1.18, 1.18),
        (0.66, 1.02, 1.02),
        (0.84, 1.0, 1.0),
        (0.89, 1.0, 1.0),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.22, 0.0), (0.27, 1.0), (0.76, 1.0), (0.83, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.22, 0.0), (0.27, 1.0), (0.76, 1.0), (0.83, 0.0), (1.0, 0.0)],
    blush: &[(0.0, 0.0), (0.25, 0.0), (0.32, 0.65), (0.72, 0.65), (0.82, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.10, 0.95), (0.48, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 4. Curious: Pixar asymmetric inspection (one eye big & round, one squinted) left & right!
const CURIOUS: Routine = Routine {
    duration_ms: 5_400,
    alt_shape: EyeShape::Crescent,
    offset_x: &[
        (0.0, 0.0),
        (0.20, 0.0),
        (0.32, -16.5),
        (0.45, -16.5),
        (0.58, 16.5),
        (0.70, 16.5),
        (0.78, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -11.0),
        (0.09, 1.2),
        (0.14, 0.0),
        (0.32, 1.0),
        (0.58, 0.8),
        (0.78, -2.5),
        (0.85, 0.0),
        (0.90, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.20, 0.0),
        (0.32, -7.0),
        (0.45, -6.0),
        (0.58, 7.0),
        (0.70, 6.0),
        (0.78, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: &[
        (0.0, -3.5),
        (0.20, -3.5),
        (0.32, -1.0),
        (0.45, -1.0),
        (0.58, 8.5),
        (0.70, 8.5),
        (0.78, -2.5),
        (1.0, -3.5),
    ],
    right_tilt: &[
        (0.0, 3.5),
        (0.20, 3.5),
        (0.32, -8.5),
        (0.45, -8.5),
        (0.58, 1.0),
        (0.70, 1.0),
        (0.78, 2.5),
        (1.0, 3.5),
    ],
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.09, 1.04, 1.06),
        (0.14, 1.0, 1.0),
        (0.17, 1.12, 0.10),
        (0.20, 1.0, 1.0),
        (0.32, 1.10, 1.24),
        (0.45, 1.10, 1.24),
        (0.58, 0.94, 0.44),
        (0.70, 0.94, 0.44),
        (0.78, 1.05, 1.05),
        (0.88, 1.05, 1.05),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.09, 1.04, 1.06),
        (0.14, 1.0, 1.0),
        (0.17, 1.12, 0.10),
        (0.20, 1.0, 1.0),
        (0.32, 0.94, 0.44),
        (0.45, 0.94, 0.44),
        (0.58, 1.10, 1.24),
        (0.70, 1.10, 1.24),
        (0.78, 1.05, 1.05),
        (0.88, 1.05, 1.05),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.73, 0.0), (0.78, 1.0), (0.88, 1.0), (0.93, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.73, 0.0), (0.78, 1.0), (0.88, 1.0), (0.93, 0.0), (1.0, 0.0)],
    blush: ZERO_1D,
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.78, 1.0), (0.89, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 5. Scan: Focused `\ /` narrowed eyes + sweeping cyan optical scanner beam -> happy `◠ ◠`!
const SCAN: Routine = Routine {
    duration_ms: 5_200,
    alt_shape: EyeShape::Crescent,
    offset_x: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.28, -13.0),
        (0.48, 13.0),
        (0.64, -7.0),
        (0.72, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -11.0),
        (0.09, 1.0),
        (0.14, 0.0),
        (0.22, 0.8),
        (0.68, 0.8),
        (0.75, -2.8),
        (0.83, 0.0),
        (0.89, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[(0.0, 0.0), (0.28, -2.5), (0.48, 2.5), (0.72, 0.0), (1.0, 0.0)],
    left_tilt: &[(0.0, -3.5), (0.16, -3.5), (0.23, 8.0), (0.66, 8.0), (0.73, -2.5), (1.0, -3.5)],
    right_tilt: &[(0.0, 3.5), (0.16, 3.5), (0.23, -8.0), (0.66, -8.0), (0.73, 2.5), (1.0, 3.5)],
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.04, 1.05),
        (0.15, 1.0, 1.0),
        (0.23, 1.06, 0.52),
        (0.66, 1.06, 0.52),
        (0.73, 1.08, 1.12),
        (0.78, 1.05, 1.04),
        (0.89, 1.05, 1.04),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.04, 1.05),
        (0.15, 1.0, 1.0),
        (0.23, 1.06, 0.52),
        (0.66, 1.06, 0.52),
        (0.73, 1.08, 1.12),
        (0.78, 1.05, 1.04),
        (0.89, 1.05, 1.04),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.71, 0.0), (0.76, 1.0), (0.88, 1.0), (0.93, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.71, 0.0), (0.76, 1.0), (0.88, 1.0), (0.93, 0.0), (1.0, 0.0)],
    blush: ZERO_1D,
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.48, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: &[
        (0.0, -0.38, 0.0),
        (0.19, -0.38, 0.0),
        (0.25, -0.36, 0.95),
        (0.48, 0.36, 0.95),
        (0.64, -0.22, 0.88),
        (0.70, 0.0, 0.0),
        (1.0, 0.0, 0.0),
    ],
};

// 6. Wink: Playful single-crescent wink `● ◠` + blush -> both smile!
const WINK: Routine = Routine {
    duration_ms: 4_700,
    alt_shape: EyeShape::Crescent,
    offset_x: &[(0.0, 0.0), (0.26, 0.0), (0.36, 3.2), (0.56, 3.2), (0.68, 0.0), (1.0, 0.0)],
    offset_y: &[
        (0.0, -11.0),
        (0.10, 1.2),
        (0.15, 0.0),
        (0.28, 0.8),
        (0.36, -1.5),
        (0.56, -1.2),
        (0.66, -3.0),
        (0.75, 0.0),
        (0.89, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[(0.0, 0.0), (0.26, 0.0), (0.36, 7.5), (0.56, 7.5), (0.68, 0.0), (1.0, 0.0)],
    left_tilt: NEUTRAL_L_TILT,
    right_tilt: NEUTRAL_R_TILT,
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.05, 1.08),
        (0.15, 1.0, 1.0),
        (0.36, 1.08, 1.14),
        (0.56, 1.08, 1.14),
        (0.66, 1.05, 1.05),
        (0.88, 1.05, 1.05),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.05, 1.08),
        (0.15, 1.0, 1.0),
        (0.36, 1.06, 1.04),
        (0.88, 1.05, 1.05),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.58, 0.0), (0.64, 1.0), (0.84, 1.0), (0.90, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.30, 0.0), (0.35, 1.0), (0.84, 1.0), (0.90, 0.0), (1.0, 0.0)],
    blush: &[(0.0, 0.0), (0.30, 0.0), (0.38, 0.78), (0.82, 0.78), (0.90, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.50, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 7. DoubleWink: Left wink `◠ ●` -> hop -> Right wink `● ◠` -> joyful `◠ ◠`!
const DOUBLE_WINK: Routine = Routine {
    duration_ms: 5_100,
    alt_shape: EyeShape::Crescent,
    offset_x: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.28, -5.0),
        (0.42, -5.0),
        (0.54, 5.0),
        (0.68, 5.0),
        (0.76, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -11.0),
        (0.10, 1.2),
        (0.16, 0.0),
        (0.28, -1.8),
        (0.42, 0.0),
        (0.48, -3.0),
        (0.54, -1.8),
        (0.68, 0.0),
        (0.75, -2.5),
        (0.84, 0.0),
        (0.89, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.28, -7.5),
        (0.42, -7.5),
        (0.54, 7.5),
        (0.68, 7.5),
        (0.76, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: NEUTRAL_L_TILT,
    right_tilt: NEUTRAL_R_TILT,
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.12, 1.04, 1.06),
        (0.18, 1.0, 1.0),
        (0.54, 1.08, 1.12),
        (0.76, 1.05, 1.05),
        (0.88, 1.04, 1.04),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.12, 1.04, 1.06),
        (0.18, 1.0, 1.0),
        (0.28, 1.08, 1.12),
        (0.42, 1.08, 1.12),
        (0.54, 1.04, 1.04),
        (0.88, 1.04, 1.04),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[
        (0.0, 0.0),
        (0.20, 0.0),
        (0.25, 1.0),
        (0.42, 1.0),
        (0.47, 0.0),
        (0.70, 0.0),
        (0.75, 1.0),
        (0.86, 1.0),
        (0.91, 0.0),
        (1.0, 0.0),
    ],
    right_morph: &[
        (0.0, 0.0),
        (0.46, 0.0),
        (0.51, 1.0),
        (0.86, 1.0),
        (0.91, 0.0),
        (1.0, 0.0),
    ],
    blush: &[(0.0, 0.0), (0.24, 0.0), (0.32, 0.75), (0.84, 0.75), (0.92, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.50, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 8. Shy: Bẽn lẽn nhìn trộm `/ \` + ửng má hồng -> nụ cười `◠ ◠` dịu dàng!
const SHY: Routine = Routine {
    duration_ms: 5_300,
    alt_shape: EyeShape::Crescent,
    offset_x: &[
        (0.0, -6.0),
        (0.20, -6.0),
        (0.36, -12.0),
        (0.54, -10.0),
        (0.68, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -11.0),
        (0.16, 1.8),
        (0.36, 3.2),
        (0.52, -2.5),
        (0.66, 0.4),
        (0.74, -1.8),
        (0.84, 0.0),
        (0.90, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[
        (0.0, -4.0),
        (0.36, -8.0),
        (0.54, -5.0),
        (0.68, 2.5),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: &[(0.0, -8.5), (0.56, -9.5), (0.70, -3.5), (1.0, -3.5)],
    right_tilt: &[(0.0, 8.5), (0.56, 9.5), (0.70, 3.5), (1.0, 3.5)],
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.16, 0.94, 0.86),
        (0.26, 1.04, 0.12),
        (0.32, 0.92, 0.80),
        (0.52, 0.90, 0.74),
        (0.66, 1.04, 1.04),
        (0.88, 1.02, 1.02),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.16, 0.94, 0.86),
        (0.26, 1.04, 0.12),
        (0.32, 0.92, 0.80),
        (0.52, 0.90, 0.74),
        (0.66, 1.04, 1.04),
        (0.88, 1.02, 1.02),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.60, 0.0), (0.66, 1.0), (0.86, 1.0), (0.91, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.60, 0.0), (0.66, 1.0), (0.86, 1.0), (0.91, 0.0), (1.0, 0.0)],
    blush: &[(0.0, 0.0), (0.20, 0.0), (0.34, 0.95), (0.84, 0.95), (0.92, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.12, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.14, 0.84), (0.68, 0.96), (0.88, 0.88), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 9. Sleepy: Ngủ gật `/ \` rồi giật mình tỉnh giấc cười ngượng!
const SLEEPY: Routine = Routine {
    duration_ms: 5_600,
    alt_shape: EyeShape::Crescent,
    offset_x: &[(0.0, 0.0), (0.32, 0.0), (0.56, -2.0), (0.64, 0.0), (1.0, 0.0)],
    offset_y: &[
        (0.0, -9.5),
        (0.14, 0.0),
        (0.32, 1.0),
        (0.56, 4.4),
        (0.62, -2.2),
        (0.69, 0.0),
        (0.88, 0.0),
        (1.0, -10.0),
    ],
    head_tilt: &[(0.0, 0.0), (0.32, 0.0), (0.56, -5.0), (0.63, 1.8), (0.70, 0.0), (1.0, 0.0)],
    left_tilt: &[(0.0, -6.0), (0.24, -9.0), (0.56, -10.0), (0.62, -2.5), (1.0, -3.5)],
    right_tilt: &[(0.0, 6.0), (0.24, 9.0), (0.56, 10.0), (0.62, 2.5), (1.0, 3.5)],
    left_scale: &[
        (0.0, 0.78, 0.35),
        (0.14, 1.0, 0.74),
        (0.24, 1.04, 0.18),
        (0.34, 1.02, 0.48),
        (0.56, 1.08, 0.12),
        (0.62, 1.10, 1.26),
        (0.69, 1.0, 1.0),
        (0.76, 1.04, 1.04),
        (0.88, 1.02, 1.0),
        (1.0, 0.75, 0.30),
    ],
    right_scale: &[
        (0.0, 0.78, 0.35),
        (0.14, 1.0, 0.74),
        (0.24, 1.04, 0.18),
        (0.34, 1.02, 0.48),
        (0.56, 1.08, 0.12),
        (0.62, 1.10, 1.26),
        (0.69, 1.0, 1.0),
        (0.76, 1.04, 1.04),
        (0.88, 1.02, 1.0),
        (1.0, 0.75, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.71, 0.0), (0.76, 1.0), (0.86, 1.0), (0.91, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.71, 0.0), (0.76, 1.0), (0.86, 1.0), (0.91, 0.0), (1.0, 0.0)],
    blush: &[(0.0, 0.0), (0.62, 0.0), (0.72, 0.65), (0.86, 0.65), (0.92, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.12, 1.0), (0.88, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.15, 0.78), (0.56, 0.60), (0.64, 0.98), (0.86, 0.85), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 10. Peekaboo: Lấp ló ở góc trái -> lướt vèo sang góc phải -> bật vào giữa hóa mắt sao `✦ ✦`!
const PEEKABOO: Routine = Routine {
    duration_ms: 5_100,
    alt_shape: EyeShape::Star,
    offset_x: &[
        (0.0, -24.0),
        (0.32, -24.0),
        (0.46, 24.0),
        (0.58, 24.0),
        (0.70, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -11.5),
        (0.12, 1.6),
        (0.32, 0.8),
        (0.39, -1.8),
        (0.46, 0.8),
        (0.58, 0.8),
        (0.65, -3.5),
        (0.72, 0.0),
        (0.88, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[
        (0.0, 6.5),
        (0.32, 6.5),
        (0.46, -6.5),
        (0.58, -6.5),
        (0.70, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: NEUTRAL_L_TILT,
    right_tilt: NEUTRAL_R_TILT,
    left_scale: &[
        (0.0, 0.70, 0.30),
        (0.12, 0.94, 0.98),
        (0.22, 1.10, 0.10),
        (0.26, 0.94, 0.98),
        (0.39, 1.24, 0.78),
        (0.46, 0.96, 1.0),
        (0.58, 0.96, 1.0),
        (0.65, 0.92, 1.14),
        (0.72, 1.14, 1.14),
        (0.86, 1.04, 1.04),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.70, 0.30),
        (0.12, 1.04, 1.06),
        (0.22, 1.12, 0.10),
        (0.26, 1.04, 1.06),
        (0.39, 1.24, 0.78),
        (0.46, 1.05, 1.06),
        (0.58, 1.05, 1.06),
        (0.65, 0.92, 1.14),
        (0.72, 1.14, 1.14),
        (0.86, 1.04, 1.04),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.64, 0.0), (0.70, 1.0), (0.85, 1.0), (0.91, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.64, 0.0), (0.70, 1.0), (0.85, 1.0), (0.91, 0.0), (1.0, 0.0)],
    blush: &[(0.0, 0.0), (0.64, 0.0), (0.72, 0.72), (0.85, 0.72), (0.92, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.09, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.70, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 11. Sassy: Liếc mắt lém lỉnh nhướng một bên mày ("Đang làm gì đó nha?") -> bật cười `◠ ◠`!
const SASSY: Routine = Routine {
    duration_ms: 4_900,
    alt_shape: EyeShape::Crescent,
    offset_x: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.28, -9.0),
        (0.56, -9.0),
        (0.66, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -11.0),
        (0.10, 1.2),
        (0.16, 0.0),
        (0.28, -0.8),
        (0.56, -0.8),
        (0.64, -2.8),
        (0.73, 0.4),
        (0.80, -1.8),
        (0.88, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[(0.0, 0.0), (0.28, 4.5), (0.56, 4.5), (0.66, -2.0), (0.76, 0.0), (1.0, 0.0)],
    left_tilt: &[(0.0, -3.5), (0.28, 9.0), (0.56, 9.0), (0.66, -2.5), (1.0, -3.5)],
    right_tilt: &[(0.0, 3.5), (0.28, -2.0), (0.56, -2.0), (0.66, 2.5), (1.0, 3.5)],
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.12, 1.04, 1.05),
        (0.18, 1.0, 1.0),
        (0.28, 1.04, 0.38),
        (0.56, 1.04, 0.38),
        (0.65, 1.06, 1.06),
        (0.88, 1.04, 1.04),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.12, 1.04, 1.05),
        (0.18, 1.0, 1.0),
        (0.28, 1.08, 1.18),
        (0.56, 1.08, 1.18),
        (0.65, 1.06, 1.06),
        (0.88, 1.04, 1.04),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.58, 0.0), (0.64, 1.0), (0.86, 1.0), (0.91, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.58, 0.0), (0.64, 1.0), (0.86, 1.0), (0.91, 0.0), (1.0, 0.0)],
    blush: &[(0.0, 0.0), (0.58, 0.0), (0.66, 0.72), (0.85, 0.72), (0.92, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.65, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 12. Dance: Nhún nhảy lắc lư theo nhịp điệu 4 phách với mắt cười `◠ ◠`!
const DANCE: Routine = Routine {
    duration_ms: 5_200,
    alt_shape: EyeShape::Crescent,
    offset_x: &[
        (0.0, 0.0),
        (0.16, 0.0),
        (0.28, -10.5),
        (0.42, 10.5),
        (0.56, -10.5),
        (0.70, 10.5),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -11.0),
        (0.10, 1.2),
        (0.16, 0.8),
        (0.22, -3.2),
        (0.28, 1.0),
        (0.35, -3.2),
        (0.42, 1.0),
        (0.49, -3.2),
        (0.56, 1.0),
        (0.63, -3.2),
        (0.70, 1.0),
        (0.77, -2.4),
        (0.84, 0.0),
        (0.90, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.16, 0.0),
        (0.28, -8.0),
        (0.42, 8.0),
        (0.56, -8.0),
        (0.70, 8.0),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: NEUTRAL_L_TILT,
    right_tilt: NEUTRAL_R_TILT,
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.05, 1.08),
        (0.16, 1.08, 0.92),
        (0.22, 0.96, 1.10),
        (0.28, 1.08, 0.92),
        (0.35, 0.96, 1.10),
        (0.42, 1.08, 0.92),
        (0.49, 0.96, 1.10),
        (0.56, 1.08, 0.92),
        (0.63, 0.96, 1.10),
        (0.70, 1.08, 0.92),
        (0.82, 1.0, 1.0),
        (0.90, 1.0, 1.0),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.05, 1.08),
        (0.16, 1.08, 0.92),
        (0.22, 0.96, 1.10),
        (0.28, 1.08, 0.92),
        (0.35, 0.96, 1.10),
        (0.42, 1.08, 0.92),
        (0.49, 0.96, 1.10),
        (0.56, 1.08, 0.92),
        (0.63, 0.96, 1.10),
        (0.70, 1.08, 0.92),
        (0.82, 1.0, 1.0),
        (0.90, 1.0, 1.0),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.15, 0.0), (0.20, 1.0), (0.80, 1.0), (0.86, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.15, 0.0), (0.20, 1.0), (0.80, 1.0), (0.86, 0.0), (1.0, 0.0)],
    blush: &[(0.0, 0.0), (0.18, 0.0), (0.26, 0.80), (0.78, 0.80), (0.88, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.50, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 13. Dizzy: Mắt đảo vòng tròn chóng mặt hài hước -> lắc đầu tỉnh táo -> cười híp mắt!
const DIZZY: Routine = Routine {
    duration_ms: 5_200,
    alt_shape: EyeShape::Crescent,
    offset_x: &[
        (0.0, 0.0),
        (0.16, -9.0),
        (0.28, 9.0),
        (0.40, -9.0),
        (0.52, 9.0),
        (0.60, -4.5),
        (0.66, 4.5),
        (0.72, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -11.0),
        (0.10, 0.0),
        (0.22, -2.8),
        (0.34, 2.5),
        (0.46, -2.8),
        (0.56, 1.5),
        (0.72, 0.0),
        (0.78, -2.0),
        (0.86, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.18, -8.5),
        (0.32, 8.5),
        (0.46, -8.5),
        (0.58, 9.5),
        (0.64, -6.5),
        (0.70, 4.0),
        (0.75, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: &[(0.0, -3.5), (0.28, 10.0), (0.48, -10.0), (0.72, -3.5), (1.0, -3.5)],
    right_tilt: &[(0.0, 3.5), (0.28, 10.0), (0.48, -10.0), (0.72, 3.5), (1.0, 3.5)],
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.0, 1.0),
        (0.22, 1.16, 1.22),
        (0.36, 0.80, 0.72),
        (0.50, 1.16, 1.22),
        (0.62, 1.10, 0.12),
        (0.68, 1.04, 1.04),
        (0.88, 1.04, 1.04),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.0, 1.0),
        (0.22, 0.80, 0.72),
        (0.36, 1.16, 1.22),
        (0.50, 0.80, 0.72),
        (0.62, 1.10, 0.12),
        (0.68, 1.04, 1.04),
        (0.88, 1.04, 1.04),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.70, 0.0), (0.75, 1.0), (0.87, 1.0), (0.92, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.70, 0.0), (0.75, 1.0), (0.87, 1.0), (0.92, 0.0), (1.0, 0.0)],
    blush: ZERO_1D,
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.55, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 14. HappyHop: Nhún đà bật nhảy đàn hồi Pixar, hóa mắt trái tim `♥ ♥` trên đỉnh cú nhảy!
const HAPPY_HOP: Routine = Routine {
    duration_ms: 4_800,
    alt_shape: EyeShape::Heart,
    offset_x: ZERO_1D,
    offset_y: &[
        (0.0, -11.0),
        (0.10, 1.2),
        (0.16, 0.0),
        // Squat anticipation -> Jump 1 -> Land -> Jump 2 -> Settle
        (0.26, 2.8),
        (0.36, -4.6),
        (0.46, 2.2),
        (0.56, -4.4),
        (0.66, 1.4),
        (0.74, -1.2),
        (0.82, 0.0),
        (0.89, 0.0),
        (1.0, -11.0),
    ],
    head_tilt: ZERO_1D,
    left_tilt: NEUTRAL_L_TILT,
    right_tilt: NEUTRAL_R_TILT,
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.05, 1.08),
        (0.16, 1.0, 1.0),
        (0.26, 1.18, 0.74),
        (0.36, 0.94, 1.18),
        (0.46, 1.16, 0.78),
        (0.56, 0.94, 1.18),
        (0.66, 1.10, 0.88),
        (0.76, 1.02, 1.02),
        (0.89, 1.0, 1.0),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.05, 1.08),
        (0.16, 1.0, 1.0),
        (0.26, 1.18, 0.74),
        (0.36, 0.94, 1.18),
        (0.46, 1.16, 0.78),
        (0.56, 0.94, 1.18),
        (0.66, 1.10, 0.88),
        (0.76, 1.02, 1.02),
        (0.89, 1.0, 1.0),
        (1.0, 0.72, 0.30),
    ],
    left_morph: &[(0.0, 0.0), (0.28, 0.0), (0.34, 1.0), (0.76, 1.0), (0.84, 0.0), (1.0, 0.0)],
    right_morph: &[(0.0, 0.0), (0.28, 0.0), (0.34, 1.0), (0.76, 1.0), (0.84, 0.0), (1.0, 0.0)],
    blush: &[(0.0, 0.0), (0.28, 0.0), (0.36, 0.88), (0.76, 0.88), (0.86, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.50, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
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

    fn check_2d(name: &str, track: &[(f32, f32, f32)], positive_xy: bool) {
        assert!(track.len() >= 2, "{name}: needs at least 2 keyframes");
        assert!((track[0].0 - 0.0).abs() < 1e-6, "{name}: must start at 0.0");
        assert!((track.last().unwrap().0 - 1.0).abs() < 1e-6, "{name}: must end at 1.0");
        for pair in track.windows(2) {
            assert!(pair[1].0 > pair[0].0, "{name}: non-increasing times {} -> {}", pair[0].0, pair[1].0);
        }
        if positive_xy {
            for &(_, sx, sy) in track {
                assert!(sx > 0.05 && sy > 0.05, "{name}: invalid scale ({sx}, {sy})");
            }
        }
    }

    #[test]
    fn all_14_routines_have_valid_monotonic_keyframes_and_clean_fades() {
        assert_eq!(Mood::ALL.len(), 14);
        for reduce in [false, true] {
            for m in Mood::ALL {
                let r = routine(m, reduce);
                assert!((3_500..=7_000).contains(&r.duration_ms));
                check_1d("offset_x", r.offset_x);
                check_1d("offset_y", r.offset_y);
                check_1d("head_tilt", r.head_tilt);
                check_1d("left_tilt", r.left_tilt);
                check_1d("right_tilt", r.right_tilt);
                check_2d("left_scale", r.left_scale, true);
                check_2d("right_scale", r.right_scale, true);
                check_1d("left_morph", r.left_morph);
                check_1d("right_morph", r.right_morph);
                check_1d("blush", r.blush);
                check_1d("opacity", r.opacity);
                check_1d("glow", r.glow);
                check_2d("scan", r.scan, false);
                assert_eq!(r.opacity[0].1, 0.0);
                assert_eq!(r.opacity.last().unwrap().1, 0.0);
                assert_eq!(r.glow[0].1, 0.0);
                assert_eq!(r.glow.last().unwrap().1, 0.0);
                assert_eq!(r.scan[0].2, 0.0);
                assert_eq!(r.scan.last().unwrap().2, 0.0);
                for &(_, v) in r
                    .opacity
                    .iter()
                    .chain(r.glow.iter())
                    .chain(r.blush.iter())
                    .chain(r.left_morph.iter())
                    .chain(r.right_morph.iter())
                {
                    assert!((0.0..=1.0).contains(&v));
                }
            }
        }
    }

    #[test]
    fn eve_four_eye_shapes_have_enlarged_clean_scanline_geometry() {
        let px = |bmp: &EyeBitmap, x: u32, y: u32| -> [u8; 4] {
            let i = ((y * bmp.w + x) * 4) as usize;
            [bmp.bgra[i], bmp.bgra[i + 1], bmp.bgra[i + 2], bmp.bgra[i + 3]]
        };

        let oval = render_eve_oval(2.0);
        assert_eq!((oval.w, oval.h), (80, 60));
        let c = px(&oval, oval.w / 2, oval.h / 2);
        assert_eq!(c[3], 255);
        assert!(c[0] >= 200 && c[1] > c[2]);
        assert_eq!(px(&oval, 0, 0)[3], 0);

        let cres = render_eve_crescent(2.0);
        assert!(px(&cres, cres.w / 2, (cres.h as f32 * 0.38) as u32)[3] > 230);
        assert!(px(&cres, cres.w / 2, (cres.h as f32 * 0.74) as u32)[3] < 80);
        assert_eq!(px(&cres, 0, 0)[3], 0);

        let heart = render_eve_heart(2.0);
        assert_eq!(px(&heart, heart.w / 2, heart.h / 2)[3], 255);
        // Top cleft indent is lower alpha than the two upper lobes
        let cleft = px(&heart, heart.w / 2, (heart.h as f32 * 0.14) as u32)[3];
        let lobe = px(&heart, (heart.w as f32 * 0.38) as u32, (heart.h as f32 * 0.24) as u32)[3];
        assert!(lobe > 220 && cleft < lobe, "heart lobes/cleft: lobe={lobe} cleft={cleft}");
        assert_eq!(px(&heart, 0, 0)[3], 0);

        let star = render_eve_star(2.0);
        assert_eq!(px(&star, star.w / 2, star.h / 2)[3], 255);
        // Concave diagonal waist is dimmer/transparent compared to horizontal star point
        let arm_x = px(&star, (star.w as f32 * 0.72) as u32, star.h / 2)[3];
        let diag = px(&star, (star.w as f32 * 0.72) as u32, (star.h as f32 * 0.76) as u32)[3];
        assert!(arm_x > 200 && diag < 60, "star arm vs diagonal waist: arm={arm_x} diag={diag}");
        assert_eq!(px(&star, 0, 0)[3], 0);
    }

    #[test]
    fn shuffled_bag_plays_all_14_moods_before_repeating_any() {
        let mut mask = 0u16;
        let mut last = None;
        let mut seen_first_round = [false; Mood::ALL.len()];
        for step in 0..Mood::ALL.len() {
            let m = pick_mood_bag((step as u64 + 1) * 1337, &mut mask, last);
            assert_ne!(Some(m), last);
            let idx = Mood::ALL.iter().position(|&x| x == m).unwrap();
            assert!(!seen_first_round[idx], "mood {m:?} repeated within first 14 picks!");
            seen_first_round[idx] = true;
            last = Some(m);
        }
        assert!(seen_first_round.into_iter().all(|b| b));
        // 15th pick starts a fresh bag without repeating the 14th mood!
        let m15 = pick_mood_bag(99999, &mut mask, last);
        assert_ne!(Some(m15), last);
    }
}
