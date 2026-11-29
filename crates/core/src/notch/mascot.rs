pub const INTERVALS_MIN: [u8; 5] = [1, 3, 5, 10, 15];
pub const DEFAULT_INTERVAL_MIN: u8 = 3;
pub const INITIAL_GREET_MS: u32 = 7_500;

pub const EYE_CANVAS_W_DP: f32 = 28.0;
pub const EYE_CANVAS_H_DP: f32 = 20.0;
pub const EYE_GAP_HALF_DP: f32 = 13.0;

pub struct EyeBitmap {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Giggle,
    Curious,
    Scan,
    Wink,
    Sleepy,
    Amazed,
}

impl Mood {
    pub const ALL: [Mood; 6] = [
        Mood::Giggle,
        Mood::Curious,
        Mood::Scan,
        Mood::Wink,
        Mood::Sleepy,
        Mood::Amazed,
    ];
}

pub struct Routine {
    pub duration_ms: u32,
    pub offset_x: &'static [(f32, f32)],
    pub offset_y: &'static [(f32, f32)],
    pub head_tilt: &'static [(f32, f32)],
    pub left_tilt: &'static [(f32, f32)],
    pub right_tilt: &'static [(f32, f32)],
    pub left_scale: &'static [(f32, f32, f32)],
    pub right_scale: &'static [(f32, f32, f32)],
    pub left_happy: &'static [(f32, f32)],
    pub right_happy: &'static [(f32, f32)],
    pub opacity: &'static [(f32, f32)],
    pub glow: &'static [(f32, f32)],
    /// `(t, normalized_x_offset_fraction_of_w, beam_opacity)` for EVE's optical scanner sweep.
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

pub fn pick_mood(seed: u64, last: Option<Mood>) -> Mood {
    let mix = mix64(seed);
    let mut idx = (mix as usize) % Mood::ALL.len();
    if Some(Mood::ALL[idx]) == last {
        idx = (idx + 1 + ((mix >> 16) as usize % (Mood::ALL.len() - 1))) % Mood::ALL.len();
    }
    Mood::ALL[idx]
}

fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Renders EVE's signature horizontal blue-cyan optical oval eye with subtle horizontal LED scanlines.
pub fn render_eve_oval(dpi: f32) -> EyeBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let w = (EYE_CANVAS_W_DP * d).round().max(28.0) as u32;
    let h = (EYE_CANVAS_H_DP * d).round().max(20.0) as u32;
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let (rx, ry) = (8.2 * d, 5.0 * d);
    let period = (ry * 2.0 / 5.5).max(2.15);

    render_led_field(w, h, d, cy - ry, period, move |px, py| {
        let dx = px - cx;
        let raw_dy = py - cy;
        // Slightly fuller upper contour & sleeker lower contour like EVE's optical display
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

/// Renders EVE's signature joyful upward-curving `◠` crescent arch eye with horizontal LED scanlines.
pub fn render_eve_crescent(dpi: f32) -> EyeBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let w = (EYE_CANVAS_W_DP * d).round().max(28.0) as u32;
    let h = (EYE_CANVAS_H_DP * d).round().max(20.0) as u32;
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let (ew, eh) = (16.4 * d, 10.0 * d);
    let period = (eh / 5.5).max(2.15);

    // Precompute dense samples along the quadratic Bezier arch spine for fast exact SDF evaluation.
    const SAMPLES: usize = 40;
    let ax = -ew * 0.45;
    let ay = eh * 0.21;
    let bx = 0.0f32;
    let by = -eh * 0.62;
    let cx_p = ew * 0.45;
    let cy_p = eh * 0.21;
    let mut spine = [(0.0f32, 0.0f32, 1.0f32); SAMPLES + 1];
    for (i, slot) in spine.iter_mut().enumerate() {
        let t = i as f32 / SAMPLES as f32;
        let u = 1.0 - t;
        let sx = u * u * ax + 2.0 * u * t * bx + t * t * cx_p;
        let sy = u * u * ay + 2.0 * u * t * by + t * t * cy_p;
        let arch = 4.0 * t * u;
        let rad = eh * (0.105 + 0.135 * arch);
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
    let bloom_falloff = (2.35 * dpi).max(1.8);

    for y in 0..h {
        let row_y = y as f32 + 0.5;
        // Horizontal EVE optical scanline raster locked cleanly to pixel rows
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
            let max_bloom = 4.6 * dpi;
            let bloom_a = if min_sd <= 0.0 {
                0.48
            } else if min_sd >= max_bloom {
                0.0
            } else {
                let edge_fade = 1.0 - min_sd / max_bloom;
                (-min_sd / bloom_falloff).exp() * edge_fade * edge_fade * 0.48
            };
            if cov <= 0.002 && bloom_a <= 0.004 {
                continue;
            }

            // EVE optical blue-cyan color ramp: cobalt rim -> electric EVE cyan -> ice-cyan center
            let (r_core, g_core, b_core) = if core_t < 0.55 {
                let k = core_t / 0.55;
                (12.0 + 32.0 * k, 126.0 + 72.0 * k, 250.0 + 5.0 * k)
            } else {
                let k = (core_t - 0.55) / 0.45;
                (44.0 + 144.0 * k, 198.0 + 48.0 * k, 255.0)
            };
            let lr = r_core * scan;
            let lg = g_core * scan;
            let lb = (b_core * (0.78 + 0.22 * wave)).min(255.0);

            // Composite crisp scanline LED core over tight sapphire optical bloom (premultiplied)
            let inv = 1.0 - cov;
            let out_a = (cov + bloom_a * inv).clamp(0.0, 1.0);
            let pr = (lr * cov + 10.0 * bloom_a * inv).clamp(0.0, 255.0);
            let pg = (lg * cov + 136.0 * bloom_a * inv).clamp(0.0, 255.0);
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
        Mood::Curious => CURIOUS,
        Mood::Scan => SCAN,
        Mood::Wink => WINK,
        Mood::Sleepy => SLEEPY,
        Mood::Amazed => AMAZED,
    }
}

const ZERO_1D: &[(f32, f32)] = &[(0.0, 0.0), (1.0, 0.0)];
const NEUTRAL_L_TILT: &[(f32, f32)] = &[(0.0, -3.5), (1.0, -3.5)];
const NEUTRAL_R_TILT: &[(f32, f32)] = &[(0.0, 3.5), (1.0, 3.5)];
const NO_SCAN: &[(f32, f32, f32)] = &[(0.0, 0.0, 0.0), (1.0, 0.0, 0.0)];

const CALM_ROUTINE: Routine = Routine {
    duration_ms: 4_400,
    offset_x: ZERO_1D,
    offset_y: &[(0.0, -3.0), (0.14, 0.0), (0.86, 0.0), (1.0, -3.0)],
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
    left_happy: &[(0.0, 0.0), (0.42, 0.0), (0.49, 1.0), (0.75, 1.0), (0.83, 0.0), (1.0, 0.0)],
    right_happy: &[(0.0, 0.0), (0.42, 0.0), (0.49, 1.0), (0.75, 1.0), (0.83, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.14, 1.0), (0.86, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.16, 0.90), (0.84, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 1. EVE Giggle: Warm oval power-on -> crisp blink -> morphs into `◠ ◠` crescent eyes with EVE's floating laugh!
const GIGGLE: Routine = Routine {
    duration_ms: 4_900,
    offset_x: &[
        (0.0, 0.0),
        (0.25, 0.0),
        (0.35, -1.8),
        (0.47, 1.8),
        (0.59, -1.5),
        (0.71, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -9.5),
        (0.09, 1.2),
        (0.14, 0.0),
        (0.26, 0.4),
        (0.33, -2.9),
        (0.40, 0.5),
        (0.47, -2.7),
        (0.54, 0.5),
        (0.61, -2.3),
        (0.68, 0.4),
        (0.75, -1.6),
        (0.82, 0.0),
        (0.89, 0.0),
        (1.0, -9.5),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.26, 0.0),
        (0.36, -3.4),
        (0.48, 3.4),
        (0.60, -2.6),
        (0.72, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: &[
        (0.0, -3.5),
        (0.26, -3.5),
        (0.32, -2.0),
        (0.74, -2.0),
        (0.82, -3.5),
        (1.0, -3.5),
    ],
    right_tilt: &[
        (0.0, 3.5),
        (0.26, 3.5),
        (0.32, 2.0),
        (0.74, 2.0),
        (0.82, 3.5),
        (1.0, 3.5),
    ],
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
    left_happy: &[(0.0, 0.0), (0.25, 0.0), (0.30, 1.0), (0.73, 1.0), (0.79, 0.0), (1.0, 0.0)],
    right_happy: &[(0.0, 0.0), (0.25, 0.0), (0.30, 1.0), (0.73, 1.0), (0.79, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.50, 1.0), (0.88, 0.88), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 2. EVE Curious: Asymmetric Pixar inspection (one eye dilated round, one squinted) left & right -> happy `◠ ◠`!
const CURIOUS: Routine = Routine {
    duration_ms: 5_400,
    offset_x: &[
        (0.0, 0.0),
        (0.20, 0.0),
        (0.32, -13.0),
        (0.45, -13.0),
        (0.58, 13.0),
        (0.70, 13.0),
        (0.78, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -9.5),
        (0.09, 1.2),
        (0.14, 0.0),
        (0.32, 0.9),
        (0.58, 0.6),
        (0.78, -2.2),
        (0.85, 0.0),
        (0.90, 0.0),
        (1.0, -9.5),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.20, 0.0),
        (0.32, -6.5),
        (0.45, -5.5),
        (0.58, 6.5),
        (0.70, 5.5),
        (0.78, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: &[
        (0.0, -3.5),
        (0.20, -3.5),
        (0.32, -1.0),
        (0.45, -1.0),
        (0.58, 8.0),
        (0.70, 8.0),
        (0.78, -2.5),
        (1.0, -3.5),
    ],
    right_tilt: &[
        (0.0, 3.5),
        (0.20, 3.5),
        (0.32, -8.0),
        (0.45, -8.0),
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
        (0.32, 1.08, 1.24),
        (0.45, 1.08, 1.24),
        (0.58, 0.95, 0.48),
        (0.70, 0.95, 0.48),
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
        (0.32, 0.95, 0.48),
        (0.45, 0.95, 0.48),
        (0.58, 1.08, 1.24),
        (0.70, 1.08, 1.24),
        (0.78, 1.05, 1.05),
        (0.88, 1.05, 1.05),
        (1.0, 0.72, 0.30),
    ],
    left_happy: &[(0.0, 0.0), (0.73, 0.0), (0.78, 1.0), (0.88, 1.0), (0.93, 0.0), (1.0, 0.0)],
    right_happy: &[(0.0, 0.0), (0.73, 0.0), (0.78, 1.0), (0.88, 1.0), (0.93, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.78, 1.0), (0.89, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 3. EVE Directive Scan: Focused `\ /` narrowed eyes + sweeping cyan optical scanner beam -> happy `◠ ◠`!
const SCAN: Routine = Routine {
    duration_ms: 5_200,
    offset_x: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.28, -9.5),
        (0.48, 9.5),
        (0.64, -5.0),
        (0.72, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -9.5),
        (0.09, 1.0),
        (0.14, 0.0),
        (0.22, 0.8),
        (0.68, 0.8),
        (0.75, -2.5),
        (0.83, 0.0),
        (0.89, 0.0),
        (1.0, -9.5),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.28, -2.0),
        (0.48, 2.0),
        (0.72, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: &[
        (0.0, -3.5),
        (0.16, -3.5),
        (0.23, 7.5),
        (0.66, 7.5),
        (0.73, -2.5),
        (1.0, -3.5),
    ],
    right_tilt: &[
        (0.0, 3.5),
        (0.16, 3.5),
        (0.23, -7.5),
        (0.66, -7.5),
        (0.73, 2.5),
        (1.0, 3.5),
    ],
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.04, 1.05),
        (0.15, 1.0, 1.0),
        (0.23, 1.06, 0.56),
        (0.66, 1.06, 0.56),
        (0.73, 1.08, 1.12),
        (0.78, 1.05, 1.04),
        (0.89, 1.05, 1.04),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.04, 1.05),
        (0.15, 1.0, 1.0),
        (0.23, 1.06, 0.56),
        (0.66, 1.06, 0.56),
        (0.73, 1.08, 1.12),
        (0.78, 1.05, 1.04),
        (0.89, 1.05, 1.04),
        (1.0, 0.72, 0.30),
    ],
    left_happy: &[(0.0, 0.0), (0.71, 0.0), (0.76, 1.0), (0.88, 1.0), (0.93, 0.0), (1.0, 0.0)],
    right_happy: &[(0.0, 0.0), (0.71, 0.0), (0.76, 1.0), (0.88, 1.0), (0.93, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.48, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: &[
        (0.0, -0.38, 0.0),
        (0.19, -0.38, 0.0),
        (0.25, -0.36, 0.92),
        (0.48, 0.36, 0.92),
        (0.64, -0.22, 0.85),
        (0.70, 0.0, 0.0),
        (1.0, 0.0, 0.0),
    ],
};

// 4. EVE Playful Wink: Right eye morphs into `◠` happy crescent wink while left stays round, then both smile!
const WINK: Routine = Routine {
    duration_ms: 4_700,
    offset_x: &[
        (0.0, 0.0),
        (0.26, 0.0),
        (0.36, 2.6),
        (0.56, 2.6),
        (0.68, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -9.5),
        (0.10, 1.2),
        (0.15, 0.0),
        (0.28, 0.8),
        (0.36, -1.2),
        (0.56, -1.0),
        (0.66, -2.8),
        (0.75, 0.0),
        (0.89, 0.0),
        (1.0, -9.5),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.26, 0.0),
        (0.36, 7.2),
        (0.56, 7.2),
        (0.68, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: NEUTRAL_L_TILT,
    right_tilt: NEUTRAL_R_TILT,
    left_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.05, 1.08),
        (0.15, 1.0, 1.0),
        (0.28, 1.04, 1.05),
        (0.36, 1.08, 1.12),
        (0.56, 1.08, 1.12),
        (0.66, 1.05, 1.05),
        (0.88, 1.05, 1.05),
        (1.0, 0.72, 0.30),
    ],
    right_scale: &[
        (0.0, 0.72, 0.30),
        (0.10, 1.05, 1.08),
        (0.15, 1.0, 1.0),
        (0.28, 1.04, 1.05),
        (0.36, 1.06, 1.04),
        (0.88, 1.05, 1.05),
        (1.0, 0.72, 0.30),
    ],
    left_happy: &[(0.0, 0.0), (0.58, 0.0), (0.64, 1.0), (0.84, 1.0), (0.90, 0.0), (1.0, 0.0)],
    right_happy: &[(0.0, 0.0), (0.30, 0.0), (0.35, 1.0), (0.84, 1.0), (0.90, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.50, 1.0), (0.88, 0.90), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 5. EVE Sleepy Standby: Tender `/ \` droopy eyes -> slow nod -> startles awake -> shy `◠ ◠` smile!
const SLEEPY: Routine = Routine {
    duration_ms: 5_600,
    offset_x: &[
        (0.0, 0.0),
        (0.32, 0.0),
        (0.56, -1.8),
        (0.64, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -8.5),
        (0.14, 0.0),
        (0.32, 0.8),
        (0.56, 3.8),
        (0.62, -1.8),
        (0.69, 0.0),
        (0.88, 0.0),
        (1.0, -9.0),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.32, 0.0),
        (0.56, -4.5),
        (0.63, 1.5),
        (0.70, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: &[
        (0.0, -6.0),
        (0.24, -8.5),
        (0.56, -9.5),
        (0.62, -2.5),
        (1.0, -3.5),
    ],
    right_tilt: &[
        (0.0, 6.0),
        (0.24, 8.5),
        (0.56, 9.5),
        (0.62, 2.5),
        (1.0, 3.5),
    ],
    left_scale: &[
        (0.0, 0.78, 0.35),
        (0.14, 1.0, 0.78),
        (0.24, 1.04, 0.20),
        (0.34, 1.02, 0.52),
        (0.56, 1.08, 0.14),
        (0.62, 1.08, 1.24),
        (0.69, 1.0, 1.0),
        (0.76, 1.04, 1.04),
        (0.88, 1.02, 1.0),
        (1.0, 0.75, 0.30),
    ],
    right_scale: &[
        (0.0, 0.78, 0.35),
        (0.14, 1.0, 0.78),
        (0.24, 1.04, 0.20),
        (0.34, 1.02, 0.52),
        (0.56, 1.08, 0.14),
        (0.62, 1.08, 1.24),
        (0.69, 1.0, 1.0),
        (0.76, 1.04, 1.04),
        (0.88, 1.02, 1.0),
        (1.0, 0.75, 0.30),
    ],
    left_happy: &[(0.0, 0.0), (0.71, 0.0), (0.76, 1.0), (0.86, 1.0), (0.91, 0.0), (1.0, 0.0)],
    right_happy: &[(0.0, 0.0), (0.71, 0.0), (0.76, 1.0), (0.86, 1.0), (0.91, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.12, 1.0), (0.88, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.15, 0.80), (0.56, 0.62), (0.64, 0.98), (0.86, 0.85), (1.0, 0.0)],
    scan: NO_SCAN,
};

// 6. EVE Amazed: Dilated luminous ovals marveling at the screen -> warm affectionate `◠ ◠` crescents!
const AMAZED: Routine = Routine {
    duration_ms: 4_900,
    offset_x: &[
        (0.0, 0.0),
        (0.18, 0.0),
        (0.32, -8.5),
        (0.48, 8.5),
        (0.60, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -9.5),
        (0.09, 1.5),
        (0.16, 1.2),
        (0.54, 1.4),
        (0.64, -2.6),
        (0.73, 0.0),
        (0.89, 0.0),
        (1.0, -9.5),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.32, -3.5),
        (0.48, 3.5),
        (0.60, 0.0),
        (1.0, 0.0),
    ],
    left_tilt: &[
        (0.0, -3.5),
        (0.20, -1.5),
        (0.56, -1.5),
        (0.66, -2.5),
        (1.0, -3.5),
    ],
    right_tilt: &[
        (0.0, 3.5),
        (0.20, 1.5),
        (0.56, 1.5),
        (0.66, 2.5),
        (1.0, 3.5),
    ],
    left_scale: &[
        (0.0, 0.65, 0.30),
        (0.09, 1.06, 1.12),
        (0.18, 1.08, 1.28),
        (0.54, 1.08, 1.28),
        (0.64, 1.06, 1.06),
        (0.88, 1.04, 1.02),
        (1.0, 0.70, 0.30),
    ],
    right_scale: &[
        (0.0, 0.65, 0.30),
        (0.09, 1.06, 1.12),
        (0.18, 1.08, 1.28),
        (0.54, 1.08, 1.28),
        (0.64, 1.06, 1.06),
        (0.88, 1.04, 1.02),
        (1.0, 0.70, 0.30),
    ],
    left_happy: &[(0.0, 0.0), (0.58, 0.0), (0.64, 1.0), (0.86, 1.0), (0.91, 0.0), (1.0, 0.0)],
    right_happy: &[(0.0, 0.0), (0.58, 0.0), (0.64, 1.0), (0.86, 1.0), (0.91, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.10, 0.96), (0.50, 1.0), (0.88, 0.90), (1.0, 0.0)],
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
    fn all_routines_have_valid_monotonic_keyframes_and_clean_fades() {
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
                check_1d("left_happy", r.left_happy);
                check_1d("right_happy", r.right_happy);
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
                    .chain(r.left_happy.iter())
                    .chain(r.right_happy.iter())
                {
                    assert!((0.0..=1.0).contains(&v));
                }
            }
        }
    }

    #[test]
    fn eve_oval_and_crescent_bitmaps_have_authentic_cyan_scanline_geometry() {
        let oval = render_eve_oval(2.0);
        assert!(oval.w > oval.h);
        let px = |bmp: &EyeBitmap, x: u32, y: u32| -> [u8; 4] {
            let i = ((y * bmp.w + x) * 4) as usize;
            [bmp.bgra[i], bmp.bgra[i + 1], bmp.bgra[i + 2], bmp.bgra[i + 3]]
        };
        // Center of EVE oval is bright opaque cyan-blue (B > G > R, A == 255), corners are transparent
        let c = px(&oval, oval.w / 2, oval.h / 2);
        assert_eq!(c[3], 255);
        assert!(c[0] >= 200 && c[1] > c[2], "expected EVE cyan-blueBGRA, got {c:?}");
        assert_eq!(px(&oval, 0, 0)[3], 0);

        // EVE happy crescent `◠`: crest above center is lit opaque, hollow underneath is dim/transparent, side tips are lit!
        let cres = render_eve_crescent(2.0);
        let crest = px(&cres, cres.w / 2, (cres.h as f32 * 0.39) as u32);
        let hollow = px(&cres, cres.w / 2, (cres.h as f32 * 0.72) as u32);
        let left_tip = px(&cres, (cres.w as f32 * 0.24) as u32, (cres.h as f32 * 0.60) as u32);
        let right_tip = px(&cres, (cres.w as f32 * 0.76) as u32, (cres.h as f32 * 0.60) as u32);
        assert!(crest[3] > 230, "crescent crest should be bright: {crest:?}");
        assert!(hollow[3] < 80, "underneath crescent arch should be hollow: {hollow:?}");
        assert!(left_tip[3] > 180 && right_tip[3] > 180, "crescent tips should be lit: {left_tip:?} {right_tip:?}");
    }

    #[test]
    fn mood_picker_never_repeats_immediately_and_covers_all_moods() {
        let mut last = None;
        let mut seen = [false; Mood::ALL.len()];
        for seed in 1..=64 {
            let next = pick_mood(seed * 7919, last);
            assert_ne!(Some(next), last);
            let idx = Mood::ALL.iter().position(|&m| m == next).unwrap();
            seen[idx] = true;
            last = Some(next);
        }
        assert!(seen.into_iter().all(|b| b));
    }

    #[test]
    fn intervals_snap_and_apply_natural_jitter() {
        assert_eq!(snap_interval(0), 1);
        assert_eq!(snap_interval(3), 3);
        assert_eq!(snap_interval(8), 10);
        assert_eq!(snap_interval(99), 15);
        for (i, &m) in INTERVALS_MIN.iter().enumerate() {
            assert_eq!(interval_index(m), i);
            let ms = next_delay_ms(m, 42);
            let exact = m as u32 * 60_000;
            assert!(ms >= exact * 92 / 100 && ms <= exact * 108 / 100);
        }
    }
}
