//! Zephyr — The Liquid-Glass Wind Spirit ("Tinh Linh Gió Pha Lê") for Breeze Notch.
//! Pure-Rust supersampled Signed Distance Field (SDF) artwork + 12 multi-channel GPU routines.

pub const INTERVALS_MIN: [u8; 5] = [1, 3, 5, 10, 15];
pub const DEFAULT_INTERVAL_MIN: u8 = 3;
pub const INITIAL_GREET_MS: u32 = 6_500;

pub const BODY_CANVAS_W_DP: f32 = 44.0;
pub const BODY_CANVAS_H_DP: f32 = 36.0;
pub const WING_CANVAS_W_DP: f32 = 26.0;
pub const WING_CANVAS_H_DP: f32 = 22.0;
pub const CROWN_CANVAS_DP: f32 = 20.0;
pub const EYE_CANVAS_DP: f32 = 18.0;
pub const RIBBON_CANVAS_W_DP: f32 = 148.0;
pub const RIBBON_CANVAS_H_DP: f32 = 26.0;

pub const EYE_GAP_HALF_DP: f32 = 6.2;
pub const EYE_Y_DP: f32 = 1.4;
pub const WING_ANCHOR_X_DP: f32 = 12.6;
pub const WING_ANCHOR_Y_DP: f32 = 1.2;
pub const CROWN_BASE_Y_DP: f32 = -16.8;

pub struct MascotBitmap {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EyeShape {
    Dewdrop = 0,
    HappyArc = 1,
    Starlight = 2,
    Heart = 3,
    Cozy = 4,
}

impl EyeShape {
    pub const ALL: [EyeShape; 5] = [
        EyeShape::Dewdrop,
        EyeShape::HappyArc,
        EyeShape::Starlight,
        EyeShape::Heart,
        EyeShape::Cozy,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    BreezeGlide,
    WhirlwindSpin,
    StarlightWish,
    SereneFloat,
    PlayfulPeek,
    HeartFlutter,
    CuriousTilt,
    WinkSpark,
    SleepyBob,
    WindDance,
    GustDash,
    JoyfulBounce,
}

impl Mood {
    pub const ALL: [Mood; 12] = [
        Mood::BreezeGlide,
        Mood::WhirlwindSpin,
        Mood::StarlightWish,
        Mood::SereneFloat,
        Mood::PlayfulPeek,
        Mood::HeartFlutter,
        Mood::CuriousTilt,
        Mood::WinkSpark,
        Mood::SleepyBob,
        Mood::WindDance,
        Mood::GustDash,
        Mood::JoyfulBounce,
    ];

    pub fn bit(self) -> u16 {
        let idx = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        1u16 << idx
    }
}

pub struct Routine {
    pub duration_ms: u32,
    pub wind_dir: f32,
    pub offset_x: &'static [(f32, f32)],
    pub offset_y: &'static [(f32, f32)],
    pub head_tilt: &'static [(f32, f32)],
    pub body_scale: &'static [(f32, f32, f32)],
    pub gaze_x: &'static [(f32, f32)],
    pub gaze_y: &'static [(f32, f32)],
    pub wing_l_deg: &'static [(f32, f32)],
    pub wing_r_deg: &'static [(f32, f32)],
    pub crown_x: &'static [(f32, f32)],
    pub crown_y: &'static [(f32, f32)],
    pub crown_spin: &'static [(f32, f32)],
    pub crown_scale: &'static [(f32, f32)],
    pub left_tilt: &'static [(f32, f32)],
    pub right_tilt: &'static [(f32, f32)],
    pub left_scale: &'static [(f32, f32, f32)],
    pub right_scale: &'static [(f32, f32, f32)],
    pub left_swaps: &'static [(f32, EyeShape)],
    pub right_swaps: &'static [(f32, EyeShape)],
    pub blush: &'static [(f32, f32)],
    pub opacity: &'static [(f32, f32)],
    pub glow: &'static [(f32, f32)],
    pub ribbon_flow: &'static [(f32, f32, f32)],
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
    let mut candidates = [Mood::BreezeGlide; Mood::ALL.len()];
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
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let k = k.max(1e-4);
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b * (1.0 - h) + a * h - k * h * (1.0 - h)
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
fn sd_ellipse_approx(dx: f32, dy: f32, rx: f32, ry: f32) -> f32 {
    let q2 = (dx / rx).powi(2) + (dy / ry).powi(2);
    let q = q2.sqrt();
    if q < 1e-4 {
        -rx.min(ry)
    } else {
        let grad = ((dx / (rx * rx)).powi(2) + (dy / (ry * ry)).powi(2)).sqrt() / q;
        (q - 1.0) / grad.max(1e-4)
    }
}

#[inline]
fn sd_astroid_4pt(dx: f32, dy: f32, rx: f32, ry: f32, tip_r: f32) -> f32 {
    let qx = dx.abs();
    let qy = dy.abs();
    const STEPS: usize = 20;
    let mut min_dist = f32::MAX;
    let mut prev = (rx, 0.0f32);
    for i in 1..=STEPS {
        let ang = (i as f32 / STEPS as f32) * core::f32::consts::FRAC_PI_2;
        let cur = (rx * ang.cos().powf(2.35), ry * ang.sin().powf(2.35));
        let (vx, vy) = (cur.0 - prev.0, cur.1 - prev.1);
        let len2 = (vx * vx + vy * vy).max(1e-6);
        let t = (((qx - prev.0) * vx + (qy - prev.1) * vy) / len2).clamp(0.0, 1.0);
        let d = ((qx - (prev.0 + t * vx)).powi(2) + (qy - (prev.1 + t * vy)).powi(2)).sqrt();
        if d < min_dist {
            min_dist = d;
        }
        prev = cur;
    }
    let inside = (qx / rx).max(0.0).powf(1.0 / 2.35) + (qy / ry).max(0.0).powf(1.0 / 2.35) <= 1.0;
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

/// Sculpted Liquid-Glass Wind Spirit body ("Giọt Gió Pha Lê") with Nacre Fresnel rim & dome specular.
pub fn render_spirit_body(dpi: f32) -> MascotBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let w = (BODY_CANVAS_W_DP * d).round().max(44.0) as u32;
    let h = (BODY_CANVAS_H_DP * d).round().max(36.0) as u32;
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.52);

    let dome_rx = 13.6 * d;
    let dome_ry = 11.4 * d;
    let cheek_x = 5.4 * d;
    let cheek_y = 2.6 * d;
    let cheek_rx = 10.2 * d;
    let cheek_ry = 8.6 * d;
    let tuft_y = -9.6 * d;
    let tuft_r = 4.6 * d;

    supersample_rgba(w, h, |px, py| {
        let (dx, dy) = (px - cx, py - cy);
        let d_dome = sd_ellipse_approx(dx, dy + 0.6 * d, dome_rx, dome_ry);
        let d_cheek_l = sd_ellipse_approx(dx + cheek_x, dy - cheek_y, cheek_rx, cheek_ry);
        let d_cheek_r = sd_ellipse_approx(dx - cheek_x, dy - cheek_y, cheek_rx, cheek_ry);
        let d_cheeks = d_cheek_l.min(d_cheek_r);
        let d_base = smin(d_dome, d_cheeks, 4.2 * d);
        // Subtle aerodynamic breeze crest at the top of the spirit head
        let d_tuft = ((dx - 0.8 * d).powi(2) + (dy - tuft_y).powi(2)).sqrt() - tuft_r;
        let sd = smin(d_base, d_tuft, 3.2 * d);

        let max_glow = 4.5 * d;
        if sd >= max_glow {
            return [0.0; 4];
        }

        // Soft outer aqua-cyan luminescence
        let glow_a = if sd <= 0.0 {
            0.38
        } else {
            let f = 1.0 - sd / max_glow;
            (-sd / (1.9 * d)).exp() * f * f * 0.42
        };

        let body_cov = (0.55 - sd).clamp(0.0, 1.0);
        if body_cov <= 0.001 {
            return [56.0, 214.0, 248.0, glow_a];
        }

        // Normalized interior coordinates for optical glass shading
        let nx = (dx / (15.5 * d)).clamp(-1.0, 1.0);
        let ny = (dy / (12.5 * d)).clamp(-1.0, 1.0);
        let rad_t = (nx * nx + ny * ny).sqrt().clamp(0.0, 1.0);

        // Deep smoked-sapphire velvet interior so luminous eyes pop cleanly
        let core_dark = [7.0, 14.0, 28.0];
        let core_mid = [13.0, 31.0, 56.0];
        let mut rgb = lerp3(core_dark, core_mid, rad_t.powf(1.35));

        // Subsurface mint-aqua bounce light along the lower belly
        let belly_t = smoothstep(0.10, 0.95, ny) * smoothstep(-6.5 * d, 0.0, sd);
        rgb = lerp3(rgb, [64.0, 228.0, 214.0], belly_t * 0.34);

        // Iridescent Nacre Fresnel rim (Ice Pearl top -> Cyan left -> Soft Iris right -> Mint base)
        let rim_band = smoothstep(-2.4 * d, -0.15 * d, sd);
        let rim_sharp = smoothstep(-1.15 * d, 0.0, sd);
        let top_w = (-ny).clamp(0.0, 1.0);
        let right_w = (nx * 0.5 + 0.5).clamp(0.0, 1.0);
        let rim_lr = lerp3([86.0, 226.0, 255.0], [198.0, 182.0, 255.0], right_w);
        let rim_col = lerp3(rim_lr, [242.0, 251.0, 255.0], top_w * 0.72);
        rgb = lerp3(rgb, rim_col, rim_band * 0.52 + rim_sharp * 0.44);

        // Upper-left 3D blown-glass crescent dome specular highlight
        let spec_d = sd_ellipse_approx(dx + 4.8 * d, dy + 5.6 * d, 5.8 * d, 2.3 * d);
        let spec_cut = sd_ellipse_approx(dx + 3.8 * d, dy + 4.3 * d, 5.6 * d, 2.4 * d);
        let crescent_spec = smoothstep(0.8 * d, -0.5 * d, spec_d.max(-spec_cut));
        rgb = lerp3(rgb, [248.0, 253.0, 255.0], crescent_spec * 0.54);

        let inv = 1.0 - body_cov;
        let out_a = (body_cov * 0.95 + glow_a * inv).clamp(0.0, 1.0);
        let out_r = (rgb[0] * body_cov * 0.95 + 56.0 * glow_a * inv) / out_a.max(1e-4);
        let out_g = (rgb[1] * body_cov * 0.95 + 214.0 * glow_a * inv) / out_a.max(1e-4);
        let out_b = (rgb[2] * body_cov * 0.95 + 248.0 * glow_a * inv) / out_a.max(1e-4);
        [out_r, out_g, out_b, out_a]
    })
}

/// Translucent Aero-Glass Wind Wing ("Đôi Cánh Lụa Gió") with double-plume Bezier silhouette.
pub fn render_wind_wing(dpi: f32, left: bool) -> MascotBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let w = (WING_CANVAS_W_DP * d).round().max(26.0) as u32;
    let h = (WING_CANVAS_H_DP * d).round().max(22.0) as u32;

    // Precompute upper & lower plume spines in canonical right-wing coordinates (root near left side)
    let root_x = 4.5 * d;
    let root_y = h as f32 * 0.58;
    const N1: usize = 24;
    const N2: usize = 16;
    let mut upper = [(0.0f32, 0.0f32, 1.0f32); N1 + 1];
    for (i, s) in upper.iter_mut().enumerate() {
        let t = i as f32 / N1 as f32;
        let u = 1.0 - t;
        let x = u * u * root_x + 2.0 * u * t * (12.8 * d) + t * t * (21.8 * d);
        let y = u * u * root_y + 2.0 * u * t * (root_y - 6.8 * d) + t * t * (root_y - 5.2 * d);
        let r = (3.6 * (1.0 - 0.76 * t.powf(1.25)) + 0.55 * (t * core::f32::consts::PI).sin()) * d;
        *s = (x, y, r.max(0.65 * d));
    }
    let mut lower = [(0.0f32, 0.0f32, 1.0f32); N2 + 1];
    for (i, s) in lower.iter_mut().enumerate() {
        let t = i as f32 / N2 as f32;
        let u = 1.0 - t;
        let x = u * u * (root_x + 1.0 * d) + 2.0 * u * t * (10.5 * d) + t * t * (16.8 * d);
        let y = u * u * (root_y + 1.8 * d) + 2.0 * u * t * (root_y + 2.6 * d) + t * t * (root_y + 0.4 * d);
        let r = (2.6 * (1.0 - 0.78 * t)) * d;
        *s = (x, y, r.max(0.55 * d));
    }

    supersample_rgba(w, h, |px, py| {
        let x = if left { w as f32 - px } else { px };
        let mut d1 = f32::MAX;
        let mut tip_t = 0.0f32;
        for (i, &(sx, sy, sr)) in upper.iter().enumerate() {
            let dist = ((x - sx).powi(2) + (py - sy).powi(2)).sqrt() - sr;
            if dist < d1 {
                d1 = dist;
                tip_t = i as f32 / N1 as f32;
            }
        }
        let mut d2 = f32::MAX;
        for &(sx, sy, sr) in &lower {
            let dist = ((x - sx).powi(2) + (py - sy).powi(2)).sqrt() - sr;
            if dist < d2 {
                d2 = dist;
            }
        }
        let sd = smin(d1, d2, 2.0 * d);
        let max_glow = 3.2 * d;
        if sd >= max_glow {
            return [0.0; 4];
        }
        let cov = (0.55 - sd).clamp(0.0, 1.0);
        let glow = if sd <= 0.0 {
            0.25
        } else {
            let f = 1.0 - sd / max_glow;
            (-sd / (1.5 * d)).exp() * f * f * 0.30
        };
        if cov <= 0.001 {
            return [102.0, 236.0, 255.0, glow];
        }
        let rim = smoothstep(-1.5 * d, 0.0, sd);
        let base_col = lerp3([72.0, 214.0, 246.0], [156.0, 250.0, 236.0], tip_t);
        let col = lerp3(base_col, [244.0, 252.0, 255.0], rim * 0.72 + tip_t * 0.22);
        let fill_a = (0.44 + 0.44 * rim + 0.10 * tip_t).clamp(0.0, 0.94);
        let out_a = (cov * fill_a + glow * (1.0 - cov)).clamp(0.0, 1.0);
        [col[0], col[1], col[2], out_a]
    })
}

/// Floating Celestial 4-Point BreezeOS Starlight Crown (`✦` inspired directly by `assets/logo.png`).
pub fn render_star_crown(dpi: f32) -> MascotBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let side = (CROWN_CANVAS_DP * d).round().max(20.0) as u32;
    let c = side as f32 * 0.5;
    let rx = 5.2 * d;
    let ry = 6.6 * d;
    let tip = 0.45 * d;

    supersample_rgba(side, side, |px, py| {
        let sd = sd_astroid_4pt(px - c, py - c, rx, ry, tip);
        let max_glow = 4.2 * d;
        if sd >= max_glow {
            return [0.0; 4];
        }
        let cov = (0.55 - sd).clamp(0.0, 1.0);
        let bloom = if sd <= 0.0 {
            0.55
        } else {
            let f = 1.0 - sd / max_glow;
            (-sd / (1.7 * d)).exp() * f * f * 0.58
        };
        let core_t = (-sd / (1.8 * d)).clamp(0.0, 1.0);
        let star_rgb = lerp3([118.0, 234.0, 255.0], [255.0, 255.0, 255.0], core_t * 0.85 + 0.15);
        let inv = 1.0 - cov;
        let out_a = (cov + bloom * inv).clamp(0.0, 1.0);
        if out_a <= 0.002 {
            return [0.0; 4];
        }
        let r = (star_rgb[0] * cov + 110.0 * bloom * inv) / out_a;
        let g = (star_rgb[1] * cov + 228.0 * bloom * inv) / out_a;
        let b = (star_rgb[2] * cov + 255.0 * bloom * inv) / out_a;
        [r, g, b, out_a]
    })
}

/// Gossamer S-curve Wind Streamline Ribbon + twinkling 4-point starlight motes.
pub fn render_wind_ribbon(dpi: f32, secondary: bool) -> MascotBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let w = (RIBBON_CANVAS_W_DP * d).round().max(148.0) as u32;
    let h = (RIBBON_CANVAS_H_DP * d).round().max(26.0) as u32;
    let wf = w as f32;
    let cy = h as f32 * 0.5;
    let amp = if secondary { -4.4 * d } else { 5.2 * d };
    let freq = if secondary { 1.65 } else { 1.35 };
    let phase = if secondary { 0.8 } else { -0.4 };

    let mote1 = (wf * if secondary { 0.28 } else { 0.34 }, cy + if secondary { 4.2 * d } else { -4.8 * d }, 2.6 * d);
    let mote2 = (wf * if secondary { 0.74 } else { 0.68 }, cy + if secondary { -3.8 * d } else { 4.4 * d }, 2.1 * d);

    supersample_rgba(w, h, |px, py| {
        let u = (px / wf).clamp(0.0, 1.0);
        let env = (u * core::f32::consts::PI).sin().powf(1.45);
        let angle = u * freq * core::f32::consts::TAU + phase;
        let curve_y = cy + amp * angle.sin() * env;
        let slope = amp * freq * core::f32::consts::TAU / wf * angle.cos() * env;
        let perp_dist = (py - curve_y).abs() / (1.0 + slope * slope).sqrt();
        let half_thick = (0.35 + 1.05 * env) * d;
        let sd_line = perp_dist - half_thick;

        // Second fainter harmonic wisp for layered silk look
        let curve_y2 = cy - amp * 0.55 * (angle * 0.85 + 1.1).sin() * env;
        let sd_line2 = (py - curve_y2).abs() - (0.25 + 0.55 * env) * d;

        let mut a = 0.0f32;
        let mut rgb = lerp3([84.0, 234.0, 224.0], [224.0, 247.0, 255.0], env);

        if sd_line < 2.4 * d {
            let core = (0.55 - sd_line).clamp(0.0, 1.0);
            let glow = (-sd_line.max(0.0) / (1.1 * d)).exp() * (1.0 - (sd_line.max(0.0) / (2.4 * d)).min(1.0));
            a += (core * 0.68 + glow * 0.26) * env;
        }
        if sd_line2 < 1.8 * d {
            let core2 = (0.55 - sd_line2).clamp(0.0, 1.0);
            a += core2 * 0.28 * env;
        }

        for &(mx, my, mr) in &[mote1, mote2] {
            if (px - mx).abs() < mr * 2.2 && (py - my).abs() < mr * 2.2 {
                let sd_m = sd_astroid_4pt(px - mx, py - my, mr * 0.85, mr * 1.15, 0.22 * d);
                if sd_m < 2.2 * d {
                    let mc = (0.55 - sd_m).clamp(0.0, 1.0);
                    let mg = (-sd_m.max(0.0) / (0.9 * d)).exp() * 0.45;
                    let ma = (mc * 0.92 + mg * (1.0 - mc)).clamp(0.0, 1.0);
                    rgb = lerp3(rgb, [250.0, 253.0, 255.0], ma * 0.85);
                    a = (a + ma * (1.0 - a)).clamp(0.0, 1.0);
                }
            }
        }
        [rgb[0], rgb[1], rgb[2], a.clamp(0.0, 1.0)]
    })
}

/// 1. Dewdrop Eye: Crisp scanline-free luminous spirit eye with upper-left catchlight & cyan-pearl iris pool.
pub fn render_eye_dewdrop(dpi: f32) -> MascotBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let side = (EYE_CANVAS_DP * d).round().max(18.0) as u32;
    let (cx, cy) = (side as f32 * 0.5, side as f32 * 0.5);
    let (rx, ry) = (3.45 * d, 4.25 * d);

    supersample_rgba(side, side, |px, py| {
        let (dx, dy) = (px - cx, py - cy);
        let asym_dy = dy * if dy < 0.0 { 0.95 } else { 1.05 };
        let sd = sd_ellipse_approx(dx, asym_dy, rx, ry);
        let max_glow = 3.2 * d;
        if sd >= max_glow {
            return [0.0; 4];
        }
        let cov = (0.55 - sd).clamp(0.0, 1.0);
        let bloom = if sd <= 0.0 {
            0.46
        } else {
            let f = 1.0 - sd / max_glow;
            (-sd / (1.4 * d)).exp() * f * f * 0.48
        };
        if cov <= 0.001 {
            return [72.0, 218.0, 255.0, bloom];
        }

        // Rich vertical iris gradient: deep cyan-azure top -> luminous ice-aqua bottom crescent
        let v_t = ((dy / ry) * 0.5 + 0.5).clamp(0.0, 1.0);
        let mut rgb = lerp3([44.0, 178.0, 252.0], [186.0, 248.0, 255.0], v_t.powf(1.25));

        // Subtle crisp bright outer ring
        let rim = smoothstep(-0.95 * d, 0.0, sd);
        rgb = lerp3(rgb, [232.0, 252.0, 255.0], rim * 0.55);

        // Primary upper-left pure-white specular catchlight dot
        let catch1 = ((dx + 1.05 * d).powi(2) + (dy + 1.45 * d).powi(2)).sqrt() - 1.18 * d;
        let c1_a = smoothstep(0.45 * d, -0.25 * d, catch1);
        rgb = lerp3(rgb, [255.0, 255.0, 255.0], c1_a * 0.98);

        // Secondary tiny lower-right jewel sparkle
        let catch2 = ((dx - 1.10 * d).powi(2) + (dy - 1.55 * d).powi(2)).sqrt() - 0.58 * d;
        let c2_a = smoothstep(0.40 * d, -0.20 * d, catch2);
        rgb = lerp3(rgb, [255.0, 255.0, 255.0], c2_a * 0.85);

        let inv = 1.0 - cov;
        let out_a = (cov + bloom * inv).clamp(0.0, 1.0);
        let r = (rgb[0] * cov + 72.0 * bloom * inv) / out_a;
        let g = (rgb[1] * cov + 218.0 * bloom * inv) / out_a;
        let b = (rgb[2] * cov + 255.0 * bloom * inv) / out_a;
        [r, g, b, out_a]
    })
}

/// 2. HappyArc (`◠`): Calligraphic tapered smiling eye arch (thick crest, delicate rounded tips).
pub fn render_eye_happy(dpi: f32) -> MascotBitmap {
    render_arch_eye(dpi, true)
}

/// 3. Cozy (`︶`): Serene downward-curved sleeping / breeze-enjoying eye arch.
pub fn render_eye_cozy(dpi: f32) -> MascotBitmap {
    render_arch_eye(dpi, false)
}

fn render_arch_eye(dpi: f32, smile_up: bool) -> MascotBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let side = (EYE_CANVAS_DP * d).round().max(18.0) as u32;
    let (cx, cy) = (side as f32 * 0.5, side as f32 * 0.5);
    let sign = if smile_up { 1.0 } else { -1.0 };

    const SAMPLES: usize = 32;
    let ax = -4.1 * d;
    let ay = sign * 1.4 * d;
    let bx = 0.0f32;
    let by = -sign * 3.6 * d;
    let cx_p = 4.1 * d;
    let cy_p = sign * 1.4 * d;

    let mut spine = [(0.0f32, 0.0f32, 1.0f32); SAMPLES + 1];
    for (i, slot) in spine.iter_mut().enumerate() {
        let t = i as f32 / SAMPLES as f32;
        let u = 1.0 - t;
        let sx = u * u * ax + 2.0 * u * t * bx + t * t * cx_p;
        let sy = u * u * ay + 2.0 * u * t * by + t * t * cy_p;
        let mid = 4.0 * t * u;
        let rad = (0.58 + 0.62 * mid) * d;
        *slot = (sx, sy, rad);
    }

    supersample_rgba(side, side, |px, py| {
        let (lx, ly) = (px - cx, py - cy);
        let mut sd = f32::MAX;
        let mut core_t = 0.0f32;
        for &(sx, sy, rad) in &spine {
            let dist = ((lx - sx).powi(2) + (ly - sy).powi(2)).sqrt();
            let d_s = dist - rad;
            if d_s < sd {
                sd = d_s;
                core_t = (1.0 - (dist / rad).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            }
        }
        let max_glow = 3.0 * d;
        if sd >= max_glow {
            return [0.0; 4];
        }
        let cov = (0.55 - sd).clamp(0.0, 1.0);
        let bloom = if sd <= 0.0 {
            0.44
        } else {
            let f = 1.0 - sd / max_glow;
            (-sd / (1.35 * d)).exp() * f * f * 0.46
        };
        let stroke_rgb = lerp3([120.0, 236.0, 255.0], [248.0, 254.0, 255.0], core_t * 0.78 + 0.22);
        let inv = 1.0 - cov;
        let out_a = (cov + bloom * inv).clamp(0.0, 1.0);
        if out_a <= 0.002 {
            return [0.0; 4];
        }
        let r = (stroke_rgb[0] * cov + 76.0 * bloom * inv) / out_a;
        let g = (stroke_rgb[1] * cov + 224.0 * bloom * inv) / out_a;
        let b = (stroke_rgb[2] * cov + 255.0 * bloom * inv) / out_a;
        [r, g, b, out_a]
    })
}

/// 4. Starlight (`✦`): Gleaming 4-point BreezeOS star eye.
pub fn render_eye_star(dpi: f32) -> MascotBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let side = (EYE_CANVAS_DP * d).round().max(18.0) as u32;
    let c = side as f32 * 0.5;
    let rx = 4.4 * d;
    let ry = 4.8 * d;
    let tip = 0.48 * d;

    supersample_rgba(side, side, |px, py| {
        let sd = sd_astroid_4pt(px - c, py - c, rx, ry, tip);
        let max_glow = 3.2 * d;
        if sd >= max_glow {
            return [0.0; 4];
        }
        let cov = (0.55 - sd).clamp(0.0, 1.0);
        let bloom = if sd <= 0.0 {
            0.50
        } else {
            let f = 1.0 - sd / max_glow;
            (-sd / (1.45 * d)).exp() * f * f * 0.52
        };
        let core_t = (-sd / (1.6 * d)).clamp(0.0, 1.0);
        let rgb = lerp3([96.0, 232.0, 255.0], [255.0, 255.0, 255.0], core_t * 0.82 + 0.18);
        let inv = 1.0 - cov;
        let out_a = (cov + bloom * inv).clamp(0.0, 1.0);
        if out_a <= 0.002 {
            return [0.0; 4];
        }
        let r = (rgb[0] * cov + 84.0 * bloom * inv) / out_a;
        let g = (rgb[1] * cov + 228.0 * bloom * inv) / out_a;
        let b = (rgb[2] * cov + 255.0 * bloom * inv) / out_a;
        [r, g, b, out_a]
    })
}

/// 5. Heart (`♥`): Warm rose-coral & pearl crystal heart eye with specular dot.
pub fn render_eye_heart(dpi: f32) -> MascotBitmap {
    let d = dpi.clamp(0.75, 4.0);
    let side = (EYE_CANVAS_DP * d).round().max(18.0) as u32;
    let (cx, cy) = (side as f32 * 0.5, side as f32 * 0.52);
    let scale = 6.8 * d;
    let round_tip = 0.05 * scale;

    supersample_rgba(side, side, |px, py| {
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
        let max_glow = 3.1 * d;
        if sd >= max_glow {
            return [0.0; 4];
        }
        let cov = (0.55 - sd).clamp(0.0, 1.0);
        let bloom = if sd <= 0.0 {
            0.48
        } else {
            let f = 1.0 - sd / max_glow;
            (-sd / (1.4 * d)).exp() * f * f * 0.50
        };
        if cov <= 0.001 {
            return [255.0, 118.0, 168.0, bloom];
        }
        let core_t = (-sd / (0.36 * scale)).clamp(0.0, 1.0);
        let mut rgb = lerp3([255.0, 102.0, 158.0], [255.0, 226.0, 238.0], core_t * 0.76);
        let catch = ((dx + 1.25 * d).powi(2) + (dy + 1.25 * d).powi(2)).sqrt() - 0.78 * d;
        let c_a = smoothstep(0.35 * d, -0.20 * d, catch);
        rgb = lerp3(rgb, [255.0, 255.0, 255.0], c_a * 0.90);

        let inv = 1.0 - cov;
        let out_a = (cov + bloom * inv).clamp(0.0, 1.0);
        let r = (rgb[0] * cov + 255.0 * bloom * inv) / out_a;
        let g = (rgb[1] * cov + 118.0 * bloom * inv) / out_a;
        let b = (rgb[2] * cov + 168.0 * bloom * inv) / out_a;
        [r, g, b, out_a]
    })
}

pub fn routine(mood: Mood, reduce_motion: bool) -> Routine {
    if reduce_motion {
        return CALM_ROUTINE;
    }
    match mood {
        Mood::BreezeGlide => BREEZE_GLIDE,
        Mood::WhirlwindSpin => WHIRLWIND_SPIN,
        Mood::StarlightWish => STARLIGHT_WISH,
        Mood::SereneFloat => SERENE_FLOAT,
        Mood::PlayfulPeek => PLAYFUL_PEEK,
        Mood::HeartFlutter => HEART_FLUTTER,
        Mood::CuriousTilt => CURIOUS_TILT,
        Mood::WinkSpark => WINK_SPARK,
        Mood::SleepyBob => SLEEPY_BOB,
        Mood::WindDance => WIND_DANCE,
        Mood::GustDash => GUST_DASH,
        Mood::JoyfulBounce => JOYFUL_BOUNCE,
    }
}

const ZERO_1D: &[(f32, f32)] = &[(0.0, 0.0), (1.0, 0.0)];
const ONE_1D: &[(f32, f32)] = &[(0.0, 1.0), (1.0, 1.0)];
const UNIT_2D: &[(f32, f32, f32)] = &[(0.0, 1.0, 1.0), (1.0, 1.0, 1.0)];
const GENTLE_FLOW: &[(f32, f32, f32)] = &[
    (0.0, -0.45, 0.0),
    (0.14, -0.25, 0.85),
    (0.86, 0.28, 0.85),
    (1.0, 0.45, 0.0),
];
const GENTLE_BOB: &[(f32, f32)] = &[
    (0.0, -2.0),
    (0.25, 0.8),
    (0.50, -1.2),
    (0.75, 0.8),
    (1.0, -2.0),
];
const SOFT_FLAP_L: &[(f32, f32)] = &[
    (0.0, -14.0),
    (0.16, 10.0),
    (0.32, -8.0),
    (0.48, 11.0),
    (0.64, -8.0),
    (0.80, 10.0),
    (1.0, -14.0),
];
const SOFT_FLAP_R: &[(f32, f32)] = &[
    (0.0, 14.0),
    (0.16, -10.0),
    (0.32, 8.0),
    (0.48, -11.0),
    (0.64, 8.0),
    (0.80, -10.0),
    (1.0, 14.0),
];

const CALM_ROUTINE: Routine = Routine {
    duration_ms: 4_600,
    wind_dir: 1.0,
    offset_x: ZERO_1D,
    offset_y: &[(0.0, -6.0), (0.14, 0.0), (0.50, -1.2), (0.86, 0.0), (1.0, -6.0)],
    head_tilt: ZERO_1D,
    body_scale: &[(0.0, 0.88, 0.88), (0.14, 1.0, 1.0), (0.86, 1.0, 1.0), (1.0, 0.88, 0.88)],
    gaze_x: ZERO_1D,
    gaze_y: ZERO_1D,
    wing_l_deg: &[(0.0, -6.0), (0.50, 6.0), (1.0, -6.0)],
    wing_r_deg: &[(0.0, 6.0), (0.50, -6.0), (1.0, 6.0)],
    crown_x: ZERO_1D,
    crown_y: &[(0.0, 0.0), (0.50, -1.4), (1.0, 0.0)],
    crown_spin: ZERO_1D,
    crown_scale: ONE_1D,
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.38, 1.0, 1.0),
        (0.41, 1.14, 0.06),
        (0.45, 1.0, 1.04),
        (0.76, 1.0, 1.04),
        (0.79, 1.14, 0.06),
        (0.83, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.38, 1.0, 1.0),
        (0.41, 1.14, 0.06),
        (0.45, 1.0, 1.04),
        (0.76, 1.0, 1.04),
        (0.79, 1.14, 0.06),
        (0.83, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[(0.0, EyeShape::Dewdrop), (0.41, EyeShape::HappyArc), (0.79, EyeShape::Dewdrop)],
    right_swaps: &[(0.0, EyeShape::Dewdrop), (0.41, EyeShape::HappyArc), (0.79, EyeShape::Dewdrop)],
    blush: &[(0.0, 0.0), (0.38, 0.0), (0.45, 0.65), (0.76, 0.65), (0.84, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.12, 1.0), (0.88, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.14, 0.90), (0.86, 0.90), (1.0, 0.0)],
    ribbon_flow: &[(0.0, -0.20, 0.0), (0.16, -0.08, 0.55), (0.84, 0.08, 0.55), (1.0, 0.20, 0.0)],
};

// 1. BreezeGlide: Rides a silky S-wave breeze across the Notch, wings billowing -> `◠ ◠` smile!
const BREEZE_GLIDE: Routine = Routine {
    duration_ms: 5_400,
    wind_dir: 1.0,
    offset_x: &[
        (0.0, -34.0),
        (0.14, -18.0),
        (0.34, 18.0),
        (0.56, -8.0),
        (0.74, 0.0),
        (1.0, 26.0),
    ],
    offset_y: &[
        (0.0, -9.5),
        (0.12, 1.8),
        (0.24, -2.6),
        (0.38, 2.0),
        (0.54, -2.2),
        (0.70, 0.6),
        (0.86, -0.8),
        (1.0, -10.5),
    ],
    head_tilt: &[
        (0.0, -8.0),
        (0.18, 7.5),
        (0.38, -5.5),
        (0.56, 3.5),
        (0.74, 0.0),
        (1.0, 7.0),
    ],
    body_scale: &[
        (0.0, 0.84, 0.84),
        (0.12, 1.05, 0.96),
        (0.34, 1.04, 0.97),
        (0.56, 0.98, 1.03),
        (0.74, 1.0, 1.0),
        (0.90, 1.02, 0.98),
        (1.0, 0.84, 0.84),
    ],
    gaze_x: &[(0.0, 2.5), (0.34, 3.0), (0.56, -2.0), (0.72, 0.0), (1.0, 2.5)],
    gaze_y: &[(0.0, 0.0), (0.28, -0.8), (0.60, 0.4), (1.0, 0.0)],
    wing_l_deg: SOFT_FLAP_L,
    wing_r_deg: SOFT_FLAP_R,
    crown_x: &[(0.0, 3.5), (0.20, -3.5), (0.42, 2.8), (0.62, -1.5), (0.78, 0.0), (1.0, -3.0)],
    crown_y: GENTLE_BOB,
    crown_spin: &[(0.0, -12.0), (0.50, 12.0), (1.0, 24.0)],
    crown_scale: &[(0.0, 0.80), (0.14, 1.0), (0.55, 1.12), (0.88, 1.0), (1.0, 0.75)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.22, 1.0, 1.0),
        (0.25, 1.15, 0.06),
        (0.29, 1.0, 1.05),
        (0.46, 1.0, 1.05),
        (0.49, 1.16, 0.06),
        (0.54, 1.04, 1.08),
        (0.84, 1.02, 1.04),
        (0.87, 1.14, 0.06),
        (0.91, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.22, 1.0, 1.0),
        (0.25, 1.15, 0.06),
        (0.29, 1.0, 1.05),
        (0.46, 1.0, 1.05),
        (0.49, 1.16, 0.06),
        (0.54, 1.04, 1.08),
        (0.84, 1.02, 1.04),
        (0.87, 1.14, 0.06),
        (0.91, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[(0.0, EyeShape::Dewdrop), (0.49, EyeShape::HappyArc), (0.87, EyeShape::Dewdrop)],
    right_swaps: &[(0.0, EyeShape::Dewdrop), (0.49, EyeShape::HappyArc), (0.87, EyeShape::Dewdrop)],
    blush: &[(0.0, 0.0), (0.48, 0.0), (0.55, 0.82), (0.84, 0.82), (0.92, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.09, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.55, 1.0), (0.88, 0.90), (1.0, 0.0)],
    ribbon_flow: &[
        (0.0, -0.52, 0.0),
        (0.10, -0.35, 0.95),
        (0.90, 0.38, 0.92),
        (1.0, 0.52, 0.0),
    ],
};

// 2. WhirlwindSpin: Elastic aerial 360°-illusion spin + 360° starlight crown -> `✦ ✦` eyes!
const WHIRLWIND_SPIN: Routine = Routine {
    duration_ms: 5_200,
    wind_dir: -1.0,
    offset_x: &[(0.0, 0.0), (0.24, -6.0), (0.38, 6.0), (0.52, 0.0), (1.0, 0.0)],
    offset_y: &[
        (0.0, -10.0),
        (0.10, 1.2),
        (0.16, 0.0),
        (0.26, 3.2),
        (0.38, -4.6),
        (0.50, 1.8),
        (0.58, -0.8),
        (0.66, 0.0),
        (0.89, 0.0),
        (1.0, -10.5),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.26, -9.0),
        (0.38, 10.0),
        (0.50, -4.0),
        (0.60, 0.0),
        (1.0, 0.0),
    ],
    body_scale: &[
        (0.0, 0.82, 0.82),
        (0.12, 1.04, 0.97),
        (0.26, 1.16, 0.86),
        // 3D pirouette horizontal flip illusion (`Scale.X` narrows to 0.16 at apex then expands!)
        (0.34, 0.18, 1.16),
        (0.42, 1.12, 0.92),
        (0.50, 0.96, 1.04),
        (0.58, 1.0, 1.0),
        (0.89, 1.0, 1.0),
        (1.0, 0.82, 0.82),
    ],
    gaze_x: &[(0.0, 0.0), (0.26, -3.5), (0.34, 0.0), (0.42, 3.5), (0.54, 0.0), (1.0, 0.0)],
    gaze_y: &[(0.0, 0.0), (0.38, -1.5), (0.56, 0.0), (1.0, 0.0)],
    wing_l_deg: &[
        (0.0, -16.0),
        (0.26, 20.0),
        (0.38, -24.0),
        (0.50, 16.0),
        (0.66, -8.0),
        (0.82, 8.0),
        (1.0, -16.0),
    ],
    wing_r_deg: &[
        (0.0, 16.0),
        (0.26, -20.0),
        (0.38, 24.0),
        (0.50, -16.0),
        (0.66, 8.0),
        (0.82, -8.0),
        (1.0, 16.0),
    ],
    crown_x: &[(0.0, 0.0), (0.28, 3.0), (0.42, -3.0), (0.56, 0.0), (1.0, 0.0)],
    crown_y: &[(0.0, -2.0), (0.26, 1.5), (0.38, -3.8), (0.54, 0.5), (0.75, -1.0), (1.0, -2.0)],
    crown_spin: &[(0.0, 0.0), (0.24, 0.0), (0.54, 360.0), (1.0, 360.0)],
    crown_scale: &[(0.0, 0.8), (0.26, 1.0), (0.40, 1.35), (0.58, 1.08), (0.88, 1.0), (1.0, 0.8)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.31, 1.0, 1.0),
        (0.34, 1.14, 0.06),
        (0.41, 1.12, 1.12),
        (0.56, 1.04, 1.04),
        (0.82, 1.04, 1.04),
        (0.85, 1.14, 0.06),
        (0.89, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.31, 1.0, 1.0),
        (0.34, 1.14, 0.06),
        (0.41, 1.12, 1.12),
        (0.56, 1.04, 1.04),
        (0.82, 1.04, 1.04),
        (0.85, 1.14, 0.06),
        (0.89, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[(0.0, EyeShape::Dewdrop), (0.34, EyeShape::Starlight), (0.85, EyeShape::Dewdrop)],
    right_swaps: &[(0.0, EyeShape::Dewdrop), (0.34, EyeShape::Starlight), (0.85, EyeShape::Dewdrop)],
    blush: &[(0.0, 0.0), (0.36, 0.0), (0.44, 0.78), (0.82, 0.78), (0.90, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.40, 1.0), (0.88, 0.90), (1.0, 0.0)],
    ribbon_flow: &[
        (0.0, 0.50, 0.0),
        (0.14, 0.30, 0.95),
        (0.86, -0.34, 0.95),
        (1.0, -0.50, 0.0),
    ],
};

// 3. StarlightWish: Looks up in awe at its glowing BreezeOS 4-point crown -> twin `✦ ✦` eyes!
const STARLIGHT_WISH: Routine = Routine {
    duration_ms: 5_200,
    wind_dir: 1.0,
    offset_x: &[(0.0, 0.0), (0.36, -4.5), (0.62, 4.5), (0.80, 0.0), (1.0, 0.0)],
    offset_y: &[
        (0.0, -9.5),
        (0.11, 1.0),
        (0.18, 0.4),
        (0.32, -2.4),
        (0.50, -1.2),
        (0.68, -2.6),
        (0.84, 0.0),
        (1.0, -9.5),
    ],
    head_tilt: &[(0.0, 0.0), (0.26, 0.0), (0.42, -5.5), (0.64, 5.5), (0.82, 0.0), (1.0, 0.0)],
    body_scale: &[
        (0.0, 0.85, 0.85),
        (0.12, 1.02, 0.98),
        (0.28, 0.96, 1.06),
        (0.76, 1.0, 1.0),
        (1.0, 0.85, 0.85),
    ],
    gaze_x: &[(0.0, 0.0), (0.36, -1.8), (0.62, 1.8), (0.80, 0.0), (1.0, 0.0)],
    gaze_y: &[(0.0, 0.0), (0.18, -2.6), (0.72, -1.8), (0.84, 0.0), (1.0, 0.0)],
    wing_l_deg: SOFT_FLAP_L,
    wing_r_deg: SOFT_FLAP_R,
    crown_x: &[(0.0, 0.0), (0.38, 1.6), (0.64, -1.6), (0.82, 0.0), (1.0, 0.0)],
    crown_y: &[(0.0, -1.0), (0.24, -4.2), (0.50, -2.5), (0.72, -3.8), (0.88, -0.5), (1.0, -1.5)],
    crown_spin: &[(0.0, 0.0), (0.20, 0.0), (0.55, 180.0), (0.85, 180.0), (1.0, 180.0)],
    crown_scale: &[(0.0, 0.85), (0.24, 1.42), (0.46, 1.12), (0.66, 1.36), (0.86, 1.0), (1.0, 0.80)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.22, 1.06, 1.12),
        (0.25, 1.16, 0.06),
        (0.30, 1.14, 1.14),
        (0.48, 0.98, 0.98),
        (0.66, 1.14, 1.14),
        (0.81, 1.02, 1.02),
        (0.84, 1.14, 0.06),
        (0.88, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.22, 1.06, 1.12),
        (0.25, 1.16, 0.06),
        (0.30, 1.14, 1.14),
        (0.48, 0.98, 0.98),
        (0.66, 1.14, 1.14),
        (0.81, 1.02, 1.02),
        (0.84, 1.14, 0.06),
        (0.88, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[(0.0, EyeShape::Dewdrop), (0.25, EyeShape::Starlight), (0.84, EyeShape::Dewdrop)],
    right_swaps: &[(0.0, EyeShape::Dewdrop), (0.25, EyeShape::Starlight), (0.84, EyeShape::Dewdrop)],
    blush: &[(0.0, 0.0), (0.25, 0.0), (0.33, 0.72), (0.80, 0.72), (0.89, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.45, 1.0), (0.88, 0.90), (1.0, 0.0)],
    ribbon_flow: GENTLE_FLOW,
};

// 4. SereneFloat: Savoring a cool gentle breeze with `︶ ︶` cozy closed eyes -> refreshed smile!
const SERENE_FLOAT: Routine = Routine {
    duration_ms: 5_500,
    wind_dir: -1.0,
    offset_x: &[(0.0, 14.0), (0.22, 6.0), (0.54, -10.0), (0.78, 0.0), (1.0, -12.0)],
    offset_y: &[
        (0.0, -8.5),
        (0.14, 0.5),
        (0.36, -2.0),
        (0.58, 1.2),
        (0.76, -1.4),
        (0.88, 0.0),
        (1.0, -9.0),
    ],
    head_tilt: &[(0.0, 4.0), (0.32, -8.5), (0.60, -6.5), (0.78, 2.5), (1.0, 0.0)],
    body_scale: &[
        (0.0, 0.86, 0.86),
        (0.14, 1.0, 1.0),
        (0.45, 1.04, 0.97),
        (0.76, 1.0, 1.0),
        (1.0, 0.86, 0.86),
    ],
    gaze_x: &[(0.0, 0.0), (0.36, -2.2), (0.64, -1.8), (0.78, 0.0), (1.0, 0.0)],
    gaze_y: &[(0.0, 0.0), (0.36, 0.8), (0.72, 0.0), (1.0, 0.0)],
    wing_l_deg: &[(0.0, -8.0), (0.28, 12.0), (0.54, -4.0), (0.78, 10.0), (1.0, -8.0)],
    wing_r_deg: &[(0.0, 8.0), (0.28, -14.0), (0.54, -2.0), (0.78, -10.0), (1.0, 8.0)],
    crown_x: &[(0.0, -1.5), (0.38, 2.5), (0.68, 1.5), (0.84, 0.0), (1.0, 1.5)],
    crown_y: GENTLE_BOB,
    crown_spin: &[(0.0, 0.0), (0.55, -20.0), (1.0, 0.0)],
    crown_scale: ONE_1D,
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.18, 1.0, 1.0),
        (0.21, 1.14, 0.06),
        (0.26, 1.02, 1.0),
        (0.64, 1.02, 1.0),
        (0.67, 1.14, 0.06),
        (0.72, 1.04, 1.06),
        (0.86, 1.02, 1.02),
        (0.89, 1.14, 0.06),
        (0.93, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.18, 1.0, 1.0),
        (0.21, 1.14, 0.06),
        (0.26, 1.02, 1.0),
        (0.64, 1.02, 1.0),
        (0.67, 1.14, 0.06),
        (0.72, 1.04, 1.06),
        (0.86, 1.02, 1.02),
        (0.89, 1.14, 0.06),
        (0.93, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[
        (0.0, EyeShape::Dewdrop),
        (0.21, EyeShape::Cozy),
        (0.67, EyeShape::HappyArc),
        (0.89, EyeShape::Dewdrop),
    ],
    right_swaps: &[
        (0.0, EyeShape::Dewdrop),
        (0.21, EyeShape::Cozy),
        (0.67, EyeShape::HappyArc),
        (0.89, EyeShape::Dewdrop),
    ],
    blush: &[(0.0, 0.0), (0.22, 0.0), (0.34, 0.85), (0.84, 0.85), (0.93, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.10, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.14, 0.88), (0.55, 0.98), (0.88, 0.86), (1.0, 0.0)],
    ribbon_flow: &[
        (0.0, 0.48, 0.0),
        (0.12, 0.30, 0.92),
        (0.88, -0.32, 0.92),
        (1.0, -0.48, 0.0),
    ],
};

// 5. PlayfulPeek: Peeks from left edge -> wind-streaks to right edge -> hops to center smiling!
const PLAYFUL_PEEK: Routine = Routine {
    duration_ms: 5_300,
    wind_dir: 1.0,
    offset_x: &[
        (0.0, -44.0),
        (0.14, -36.0),
        (0.30, -36.0),
        (0.44, 36.0),
        (0.58, 36.0),
        (0.70, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -10.0),
        (0.14, 1.5),
        (0.30, 1.0),
        (0.37, -2.6),
        (0.44, 1.2),
        (0.58, 1.0),
        (0.65, -3.6),
        (0.72, 0.0),
        (0.89, 0.0),
        (1.0, -10.5),
    ],
    head_tilt: &[
        (0.0, 9.0),
        (0.30, 9.0),
        (0.44, -9.0),
        (0.58, -9.0),
        (0.70, 0.0),
        (1.0, 0.0),
    ],
    body_scale: &[
        (0.0, 0.84, 0.84),
        (0.14, 1.0, 1.0),
        (0.30, 1.0, 1.0),
        (0.37, 1.22, 0.82),
        (0.44, 0.96, 1.04),
        (0.58, 1.0, 1.0),
        (0.65, 0.92, 1.10),
        (0.72, 1.04, 0.97),
        (0.80, 1.0, 1.0),
        (1.0, 0.84, 0.84),
    ],
    gaze_x: &[
        (0.0, 3.2),
        (0.30, 3.2),
        (0.44, -3.2),
        (0.58, -3.2),
        (0.70, 0.0),
        (1.0, 0.0),
    ],
    gaze_y: ZERO_1D,
    wing_l_deg: SOFT_FLAP_L,
    wing_r_deg: SOFT_FLAP_R,
    crown_x: &[
        (0.0, -2.0),
        (0.30, -1.5),
        (0.38, -5.5),
        (0.46, 1.5),
        (0.58, 1.5),
        (0.66, 4.0),
        (0.74, 0.0),
        (1.0, 0.0),
    ],
    crown_y: GENTLE_BOB,
    crown_spin: &[(0.0, 0.0), (0.64, 0.0), (0.78, 180.0), (1.0, 180.0)],
    crown_scale: &[(0.0, 0.85), (0.16, 1.0), (0.72, 1.24), (0.88, 1.0), (1.0, 0.80)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.20, 1.14, 0.06),
        (0.24, 1.0, 1.0),
        (0.64, 1.0, 1.0),
        (0.67, 1.15, 0.06),
        (0.72, 1.06, 1.06),
        (0.85, 1.02, 1.02),
        (0.88, 1.14, 0.06),
        (0.92, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.20, 1.14, 0.06),
        (0.24, 1.0, 1.0),
        (0.64, 1.0, 1.0),
        (0.67, 1.15, 0.06),
        (0.72, 1.06, 1.06),
        (0.85, 1.02, 1.02),
        (0.88, 1.14, 0.06),
        (0.92, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[(0.0, EyeShape::Dewdrop), (0.67, EyeShape::HappyArc), (0.88, EyeShape::Dewdrop)],
    right_swaps: &[(0.0, EyeShape::Dewdrop), (0.67, EyeShape::HappyArc), (0.88, EyeShape::Dewdrop)],
    blush: &[(0.0, 0.0), (0.66, 0.0), (0.73, 0.82), (0.86, 0.82), (0.93, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.72, 1.0), (0.88, 0.90), (1.0, 0.0)],
    ribbon_flow: GENTLE_FLOW,
};

// 6. HeartFlutter: Rapid hummingbird wing-flutter + warm rose-pearl `♥ ♥` heartbeat!
const HEART_FLUTTER: Routine = Routine {
    duration_ms: 5_200,
    wind_dir: 1.0,
    offset_x: &[(0.0, 0.0), (0.36, -4.0), (0.62, 4.0), (0.80, 0.0), (1.0, 0.0)],
    offset_y: &[
        (0.0, -10.0),
        (0.10, 1.2),
        (0.16, 0.0),
        (0.32, -2.6),
        (0.42, 0.4),
        (0.54, -2.8),
        (0.64, 0.4),
        (0.76, -1.5),
        (0.88, 0.0),
        (1.0, -10.0),
    ],
    head_tilt: &[(0.0, 0.0), (0.24, 0.0), (0.38, -6.5), (0.62, 6.5), (0.80, 0.0), (1.0, 0.0)],
    body_scale: &[
        (0.0, 0.84, 0.84),
        (0.12, 1.04, 0.97),
        (0.32, 1.06, 1.04),
        (0.42, 0.98, 0.98),
        (0.54, 1.06, 1.04),
        (0.76, 1.0, 1.0),
        (1.0, 0.84, 0.84),
    ],
    gaze_x: ZERO_1D,
    gaze_y: &[(0.0, 0.0), (0.32, -0.8), (0.76, 0.0), (1.0, 0.0)],
    wing_l_deg: &[
        (0.0, -14.0),
        (0.12, 12.0),
        (0.22, -14.0),
        (0.30, 18.0),
        (0.38, -16.0),
        (0.46, 18.0),
        (0.54, -16.0),
        (0.62, 18.0),
        (0.72, -12.0),
        (0.84, 10.0),
        (1.0, -14.0),
    ],
    wing_r_deg: &[
        (0.0, 14.0),
        (0.12, -12.0),
        (0.22, 14.0),
        (0.30, -18.0),
        (0.38, 16.0),
        (0.46, -18.0),
        (0.54, 16.0),
        (0.62, -18.0),
        (0.72, 12.0),
        (0.84, -10.0),
        (1.0, 14.0),
    ],
    crown_x: &[(0.0, 0.0), (0.40, 1.8), (0.64, -1.8), (0.82, 0.0), (1.0, 0.0)],
    crown_y: &[(0.0, -1.5), (0.32, -3.2), (0.46, -1.0), (0.56, -3.2), (0.80, -0.8), (1.0, -1.5)],
    crown_spin: ZERO_1D,
    crown_scale: &[(0.0, 0.85), (0.32, 1.25), (0.44, 0.98), (0.56, 1.25), (0.86, 1.0), (1.0, 0.80)],
    left_tilt: &[(0.0, 0.0), (0.30, -5.0), (0.76, -5.0), (0.84, 0.0), (1.0, 0.0)],
    right_tilt: &[(0.0, 0.0), (0.30, 5.0), (0.76, 5.0), (0.84, 0.0), (1.0, 0.0)],
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.21, 1.0, 1.0),
        (0.24, 1.16, 0.06),
        (0.31, 1.22, 1.22),
        (0.38, 0.96, 0.96),
        (0.45, 1.18, 1.18),
        (0.52, 0.98, 0.98),
        (0.59, 1.20, 1.20),
        (0.76, 1.02, 1.02),
        (0.80, 1.14, 0.06),
        (0.85, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.21, 1.0, 1.0),
        (0.24, 1.16, 0.06),
        (0.31, 1.22, 1.22),
        (0.38, 0.96, 0.96),
        (0.45, 1.18, 1.18),
        (0.52, 0.98, 0.98),
        (0.59, 1.20, 1.20),
        (0.76, 1.02, 1.02),
        (0.80, 1.14, 0.06),
        (0.85, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[(0.0, EyeShape::Dewdrop), (0.24, EyeShape::Heart), (0.80, EyeShape::Dewdrop)],
    right_swaps: &[(0.0, EyeShape::Dewdrop), (0.24, EyeShape::Heart), (0.80, EyeShape::Dewdrop)],
    blush: &[(0.0, 0.0), (0.23, 0.0), (0.31, 0.95), (0.78, 0.95), (0.88, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.48, 1.0), (0.88, 0.90), (1.0, 0.0)],
    ribbon_flow: GENTLE_FLOW,
};

// 7. CuriousTilt: 2.5D head turn + asymmetric inquisitive eyes inspecting the desktop!
const CURIOUS_TILT: Routine = Routine {
    duration_ms: 5_400,
    wind_dir: -1.0,
    offset_x: &[
        (0.0, 0.0),
        (0.20, 0.0),
        (0.34, -15.0),
        (0.48, -15.0),
        (0.62, 15.0),
        (0.74, 15.0),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -10.0),
        (0.10, 1.2),
        (0.16, 0.0),
        (0.34, 1.4),
        (0.62, 1.2),
        (0.79, -2.4),
        (0.86, 0.0),
        (1.0, -10.0),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.20, 0.0),
        (0.34, -11.5),
        (0.48, -10.5),
        (0.62, 11.5),
        (0.74, 10.5),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    body_scale: &[
        (0.0, 0.84, 0.84),
        (0.12, 1.02, 1.0),
        (0.34, 1.05, 0.98),
        (0.78, 1.0, 1.0),
        (1.0, 0.84, 0.84),
    ],
    gaze_x: &[
        (0.0, 0.0),
        (0.20, 0.0),
        (0.34, -3.8),
        (0.48, -3.8),
        (0.62, 3.8),
        (0.74, 3.8),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    gaze_y: &[(0.0, 0.0), (0.34, 1.6), (0.74, 1.6), (0.82, 0.0), (1.0, 0.0)],
    wing_l_deg: SOFT_FLAP_L,
    wing_r_deg: SOFT_FLAP_R,
    crown_x: &[
        (0.0, 0.0),
        (0.36, 2.8),
        (0.48, 2.2),
        (0.64, -2.8),
        (0.74, -2.2),
        (0.84, 0.0),
        (1.0, 0.0),
    ],
    crown_y: GENTLE_BOB,
    crown_spin: ZERO_1D,
    crown_scale: ONE_1D,
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.16, 1.14, 0.06),
        (0.20, 1.0, 1.0),
        (0.34, 1.12, 1.18),
        (0.48, 1.12, 1.18),
        (0.62, 0.95, 0.62),
        (0.74, 0.95, 0.62),
        (0.77, 1.15, 0.06),
        (0.82, 1.05, 1.05),
        (0.90, 1.02, 1.02),
        (0.93, 1.14, 0.06),
        (0.97, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.16, 1.14, 0.06),
        (0.20, 1.0, 1.0),
        (0.34, 0.95, 0.62),
        (0.48, 0.95, 0.62),
        (0.62, 1.12, 1.18),
        (0.74, 1.12, 1.18),
        (0.77, 1.15, 0.06),
        (0.82, 1.05, 1.05),
        (0.90, 1.02, 1.02),
        (0.93, 1.14, 0.06),
        (0.97, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[(0.0, EyeShape::Dewdrop), (0.77, EyeShape::HappyArc), (0.93, EyeShape::Dewdrop)],
    right_swaps: &[(0.0, EyeShape::Dewdrop), (0.77, EyeShape::HappyArc), (0.93, EyeShape::Dewdrop)],
    blush: &[(0.0, 0.0), (0.76, 0.0), (0.82, 0.75), (0.91, 0.75), (0.96, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.91, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.80, 1.0), (0.90, 0.88), (1.0, 0.0)],
    ribbon_flow: GENTLE_FLOW,
};

// 8. WinkSpark: Playful single-eye wink `● ◠` + star crown pop -> joyful double smile!
const WINK_SPARK: Routine = Routine {
    duration_ms: 4_800,
    wind_dir: 1.0,
    offset_x: &[(0.0, 0.0), (0.26, 0.0), (0.36, 4.0), (0.58, 4.0), (0.70, 0.0), (1.0, 0.0)],
    offset_y: &[
        (0.0, -9.5),
        (0.10, 1.2),
        (0.16, 0.0),
        (0.36, -1.8),
        (0.58, -1.4),
        (0.68, -2.8),
        (0.78, 0.0),
        (0.89, 0.0),
        (1.0, -9.5),
    ],
    head_tilt: &[(0.0, 0.0), (0.26, 0.0), (0.36, 8.5), (0.58, 8.5), (0.70, 0.0), (1.0, 0.0)],
    body_scale: &[
        (0.0, 0.84, 0.84),
        (0.12, 1.04, 0.97),
        (0.36, 1.03, 1.02),
        (0.78, 1.0, 1.0),
        (1.0, 0.84, 0.84),
    ],
    gaze_x: &[(0.0, 0.0), (0.36, 1.6), (0.58, 1.6), (0.70, 0.0), (1.0, 0.0)],
    gaze_y: ZERO_1D,
    wing_l_deg: SOFT_FLAP_L,
    wing_r_deg: SOFT_FLAP_R,
    crown_x: &[(0.0, 0.0), (0.38, -2.0), (0.60, -2.0), (0.72, 0.0), (1.0, 0.0)],
    crown_y: &[(0.0, -1.5), (0.36, -3.6), (0.58, -2.0), (0.78, -0.8), (1.0, -1.5)],
    crown_spin: &[(0.0, 0.0), (0.32, 0.0), (0.52, 90.0), (1.0, 90.0)],
    crown_scale: &[(0.0, 0.85), (0.36, 1.32), (0.60, 1.05), (1.0, 0.80)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.36, 1.08, 1.12),
        (0.60, 1.08, 1.12),
        (0.63, 1.15, 0.06),
        (0.68, 1.04, 1.04),
        (0.84, 1.04, 1.04),
        (0.87, 1.14, 0.06),
        (0.91, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.28, 1.0, 1.0),
        (0.31, 1.16, 0.06),
        (0.36, 1.06, 1.06),
        (0.84, 1.04, 1.04),
        (0.87, 1.14, 0.06),
        (0.91, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[(0.0, EyeShape::Dewdrop), (0.63, EyeShape::HappyArc), (0.87, EyeShape::Dewdrop)],
    right_swaps: &[(0.0, EyeShape::Dewdrop), (0.31, EyeShape::HappyArc), (0.87, EyeShape::Dewdrop)],
    blush: &[(0.0, 0.0), (0.30, 0.0), (0.38, 0.85), (0.84, 0.85), (0.92, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.50, 1.0), (0.88, 0.90), (1.0, 0.0)],
    ribbon_flow: GENTLE_FLOW,
};

// 9. SleepyBob: Nods off drifting down with `︶ ︶` eyes -> startles awake -> sheepish smile!
const SLEEPY_BOB: Routine = Routine {
    duration_ms: 5_600,
    wind_dir: 1.0,
    offset_x: &[(0.0, 0.0), (0.56, -2.5), (0.64, 0.0), (1.0, 0.0)],
    offset_y: &[
        (0.0, -9.0),
        (0.14, 0.0),
        (0.32, 2.2),
        (0.40, 0.8),
        (0.58, 4.8),
        (0.63, -3.0),
        (0.70, 0.0),
        (0.88, 0.0),
        (1.0, -9.5),
    ],
    head_tilt: &[(0.0, 0.0), (0.32, -3.5), (0.58, -7.5), (0.63, 3.0), (0.70, 0.0), (1.0, 0.0)],
    body_scale: &[
        (0.0, 0.86, 0.86),
        (0.14, 1.0, 1.0),
        (0.58, 1.08, 0.92),
        (0.63, 0.92, 1.12),
        (0.70, 1.0, 1.0),
        (1.0, 0.86, 0.86),
    ],
    gaze_x: ZERO_1D,
    gaze_y: &[(0.0, 0.0), (0.58, 2.2), (0.63, -1.2), (0.72, 0.0), (1.0, 0.0)],
    wing_l_deg: &[
        (0.0, -6.0),
        (0.32, -14.0),
        (0.58, -18.0),
        (0.63, 18.0),
        (0.70, -10.0),
        (0.80, 10.0),
        (1.0, -6.0),
    ],
    wing_r_deg: &[
        (0.0, 6.0),
        (0.32, 14.0),
        (0.58, 18.0),
        (0.63, -18.0),
        (0.70, 10.0),
        (0.80, -10.0),
        (1.0, 6.0),
    ],
    crown_x: ZERO_1D,
    crown_y: &[(0.0, -1.0), (0.58, 2.2), (0.64, -3.8), (0.74, -0.8), (1.0, -1.0)],
    crown_spin: ZERO_1D,
    crown_scale: &[(0.0, 0.85), (0.58, 0.78), (0.64, 1.24), (0.86, 1.0), (1.0, 0.80)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 1.0, 0.85),
        (0.18, 1.12, 0.06),
        (0.22, 1.0, 1.0),
        (0.58, 1.02, 1.0),
        (0.60, 1.16, 0.06),
        (0.64, 1.12, 1.22),
        (0.72, 1.0, 1.0),
        (0.75, 1.14, 0.06),
        (0.79, 1.04, 1.04),
        (0.88, 1.02, 1.02),
        (0.91, 1.14, 0.06),
        (0.95, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 0.85),
        (0.18, 1.12, 0.06),
        (0.22, 1.0, 1.0),
        (0.58, 1.02, 1.0),
        (0.60, 1.16, 0.06),
        (0.64, 1.12, 1.22),
        (0.72, 1.0, 1.0),
        (0.75, 1.14, 0.06),
        (0.79, 1.04, 1.04),
        (0.88, 1.02, 1.02),
        (0.91, 1.14, 0.06),
        (0.95, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[
        (0.0, EyeShape::Dewdrop),
        (0.18, EyeShape::Cozy),
        (0.60, EyeShape::Dewdrop),
        (0.75, EyeShape::HappyArc),
        (0.91, EyeShape::Dewdrop),
    ],
    right_swaps: &[
        (0.0, EyeShape::Dewdrop),
        (0.18, EyeShape::Cozy),
        (0.60, EyeShape::Dewdrop),
        (0.75, EyeShape::HappyArc),
        (0.91, EyeShape::Dewdrop),
    ],
    blush: &[(0.0, 0.0), (0.64, 0.0), (0.76, 0.80), (0.89, 0.80), (0.95, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.10, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.14, 0.80), (0.58, 0.62), (0.65, 1.0), (0.88, 0.88), (1.0, 0.0)],
    ribbon_flow: &[(0.0, -0.30, 0.0), (0.18, -0.15, 0.60), (0.86, 0.20, 0.72), (1.0, 0.35, 0.0)],
};

// 10. WindDance: Rhythmic 4-beat figure-8 breeze dance with alternating wing beats!
const WIND_DANCE: Routine = Routine {
    duration_ms: 5_200,
    wind_dir: -1.0,
    offset_x: &[
        (0.0, 0.0),
        (0.16, 0.0),
        (0.28, -14.0),
        (0.42, 14.0),
        (0.56, -14.0),
        (0.70, 14.0),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -10.0),
        (0.10, 1.2),
        (0.16, 0.8),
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
        (1.0, -10.0),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.16, 0.0),
        (0.28, -9.5),
        (0.42, 9.5),
        (0.56, -9.5),
        (0.70, 9.5),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    body_scale: &[
        (0.0, 0.84, 0.84),
        (0.16, 1.06, 0.94),
        (0.22, 0.95, 1.06),
        (0.28, 1.06, 0.94),
        (0.35, 0.95, 1.06),
        (0.42, 1.06, 0.94),
        (0.49, 0.95, 1.06),
        (0.56, 1.06, 0.94),
        (0.63, 0.95, 1.06),
        (0.70, 1.06, 0.94),
        (0.82, 1.0, 1.0),
        (1.0, 0.84, 0.84),
    ],
    gaze_x: &[
        (0.0, 0.0),
        (0.28, -2.0),
        (0.42, 2.0),
        (0.56, -2.0),
        (0.70, 2.0),
        (0.82, 0.0),
        (1.0, 0.0),
    ],
    gaze_y: ZERO_1D,
    wing_l_deg: &[
        (0.0, -12.0),
        (0.22, 16.0),
        (0.28, -12.0),
        (0.35, 16.0),
        (0.42, -12.0),
        (0.49, 16.0),
        (0.56, -12.0),
        (0.63, 16.0),
        (0.70, -12.0),
        (0.82, 6.0),
        (1.0, -12.0),
    ],
    wing_r_deg: &[
        (0.0, 12.0),
        (0.22, -16.0),
        (0.28, 12.0),
        (0.35, -16.0),
        (0.42, 12.0),
        (0.49, -16.0),
        (0.56, 12.0),
        (0.63, -16.0),
        (0.70, 12.0),
        (0.82, -6.0),
        (1.0, 12.0),
    ],
    crown_x: &[
        (0.0, 0.0),
        (0.30, 3.2),
        (0.44, -3.2),
        (0.58, 3.2),
        (0.72, -3.2),
        (0.84, 0.0),
        (1.0, 0.0),
    ],
    crown_y: GENTLE_BOB,
    crown_spin: &[(0.0, 0.0), (0.28, -20.0), (0.42, 20.0), (0.56, -20.0), (0.70, 20.0), (0.84, 0.0), (1.0, 0.0)],
    crown_scale: ONE_1D,
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.15, 1.0, 1.0),
        (0.18, 1.15, 0.06),
        (0.22, 1.04, 1.04),
        (0.80, 1.04, 1.04),
        (0.83, 1.14, 0.06),
        (0.87, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.15, 1.0, 1.0),
        (0.18, 1.15, 0.06),
        (0.22, 1.04, 1.04),
        (0.80, 1.04, 1.04),
        (0.83, 1.14, 0.06),
        (0.87, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[(0.0, EyeShape::Dewdrop), (0.18, EyeShape::HappyArc), (0.83, EyeShape::Dewdrop)],
    right_swaps: &[(0.0, EyeShape::Dewdrop), (0.18, EyeShape::HappyArc), (0.83, EyeShape::Dewdrop)],
    blush: &[(0.0, 0.0), (0.18, 0.0), (0.25, 0.85), (0.80, 0.85), (0.88, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.50, 1.0), (0.88, 0.90), (1.0, 0.0)],
    ribbon_flow: &[
        (0.0, 0.45, 0.0),
        (0.14, 0.25, 0.90),
        (0.86, -0.28, 0.90),
        (1.0, -0.45, 0.0),
    ],
};

// 11. GustDash: Aerodynamic wind-streak sprint across the Notch -> elastic brake -> proud `✦ ✦`!
const GUST_DASH: Routine = Routine {
    duration_ms: 4_900,
    wind_dir: 1.0,
    offset_x: &[
        (0.0, -28.0),
        (0.14, -26.0),
        // Wind-up crouch slightly backward before dashing!
        (0.26, -34.0),
        // High-speed gust dash + elastic overshoot brake!
        (0.38, 32.0),
        (0.45, 22.0),
        (0.58, 0.0),
        (1.0, 0.0),
    ],
    offset_y: &[
        (0.0, -9.5),
        (0.14, 0.5),
        (0.26, 2.4),
        (0.32, -2.0),
        (0.38, 0.8),
        (0.58, -1.6),
        (0.70, 0.0),
        (0.89, 0.0),
        (1.0, -10.0),
    ],
    head_tilt: &[
        (0.0, 0.0),
        (0.26, -8.0),
        (0.34, 12.0),
        (0.42, -7.0),
        (0.52, 0.0),
        (1.0, 0.0),
    ],
    body_scale: &[
        (0.0, 0.84, 0.84),
        (0.14, 1.0, 1.0),
        (0.26, 1.14, 0.88),
        (0.33, 1.28, 0.78),
        (0.40, 0.88, 1.12),
        (0.48, 1.02, 0.98),
        (0.58, 1.0, 1.0),
        (1.0, 0.84, 0.84),
    ],
    gaze_x: &[(0.0, 2.0), (0.26, 3.6), (0.42, 2.0), (0.58, 0.0), (1.0, 0.0)],
    gaze_y: ZERO_1D,
    wing_l_deg: &[
        (0.0, -12.0),
        (0.26, 16.0),
        (0.34, -24.0),
        (0.44, 18.0),
        (0.60, -8.0),
        (0.78, 8.0),
        (1.0, -12.0),
    ],
    wing_r_deg: &[
        (0.0, 12.0),
        (0.26, -16.0),
        (0.34, 24.0),
        (0.44, -18.0),
        (0.60, 8.0),
        (0.78, -8.0),
        (1.0, 12.0),
    ],
    crown_x: &[
        (0.0, 0.0),
        (0.26, 2.0),
        (0.36, -7.5),
        (0.46, 2.5),
        (0.56, 0.0),
        (1.0, 0.0),
    ],
    crown_y: GENTLE_BOB,
    crown_spin: &[(0.0, 0.0), (0.34, 0.0), (0.56, 180.0), (1.0, 180.0)],
    crown_scale: &[(0.0, 0.85), (0.44, 1.30), (0.86, 1.0), (1.0, 0.80)],
    left_tilt: &[(0.0, 0.0), (0.26, 7.0), (0.42, 0.0), (1.0, 0.0)],
    right_tilt: &[(0.0, 0.0), (0.26, -7.0), (0.42, 0.0), (1.0, 0.0)],
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.26, 1.06, 0.68),
        (0.40, 1.0, 1.0),
        (0.43, 1.15, 0.06),
        (0.48, 1.12, 1.12),
        (0.82, 1.04, 1.04),
        (0.85, 1.14, 0.06),
        (0.89, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.26, 1.06, 0.68),
        (0.40, 1.0, 1.0),
        (0.43, 1.15, 0.06),
        (0.48, 1.12, 1.12),
        (0.82, 1.04, 1.04),
        (0.85, 1.14, 0.06),
        (0.89, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[(0.0, EyeShape::Dewdrop), (0.43, EyeShape::Starlight), (0.85, EyeShape::Dewdrop)],
    right_swaps: &[(0.0, EyeShape::Dewdrop), (0.43, EyeShape::Starlight), (0.85, EyeShape::Dewdrop)],
    blush: &[(0.0, 0.0), (0.44, 0.0), (0.52, 0.78), (0.84, 0.78), (0.91, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.90), (0.38, 1.0), (0.88, 0.90), (1.0, 0.0)],
    ribbon_flow: &[
        (0.0, -0.58, 0.0),
        (0.22, -0.42, 0.85),
        (0.48, 0.35, 1.0),
        (0.88, 0.48, 0.75),
        (1.0, 0.58, 0.0),
    ],
};

// 12. JoyfulBounce: Classic volume-preserving squash & stretch double hop with delayed wing & crown follow-through!
const JOYFUL_BOUNCE: Routine = Routine {
    duration_ms: 4_900,
    wind_dir: 1.0,
    offset_x: ZERO_1D,
    offset_y: &[
        (0.0, -10.0),
        (0.10, 1.2),
        (0.16, 0.0),
        (0.25, 3.0),
        (0.36, -5.0),
        (0.47, 2.4),
        (0.58, -4.6),
        (0.69, 1.6),
        (0.77, -1.0),
        (0.84, 0.0),
        (0.90, 0.0),
        (1.0, -10.0),
    ],
    head_tilt: ZERO_1D,
    body_scale: &[
        (0.0, 0.84, 0.84),
        (0.10, 1.06, 0.95),
        (0.16, 1.0, 1.0),
        (0.25, 1.16, 0.86),
        (0.36, 0.90, 1.12),
        (0.47, 1.14, 0.88),
        (0.58, 0.91, 1.11),
        (0.69, 1.08, 0.93),
        (0.78, 1.0, 1.0),
        (0.90, 1.0, 1.0),
        (1.0, 0.84, 0.84),
    ],
    gaze_x: ZERO_1D,
    gaze_y: &[(0.0, 0.0), (0.36, -1.2), (0.47, 0.6), (0.58, -1.2), (0.76, 0.0), (1.0, 0.0)],
    wing_l_deg: &[
        (0.0, -14.0),
        (0.25, -18.0),
        (0.36, 20.0),
        (0.47, -16.0),
        (0.58, 20.0),
        (0.69, -12.0),
        (0.82, 6.0),
        (1.0, -14.0),
    ],
    wing_r_deg: &[
        (0.0, 14.0),
        (0.25, 18.0),
        (0.36, -20.0),
        (0.47, 16.0),
        (0.58, -20.0),
        (0.69, 12.0),
        (0.82, -6.0),
        (1.0, 14.0),
    ],
    crown_x: ZERO_1D,
    crown_y: &[
        (0.0, -1.5),
        (0.27, 1.6),
        (0.39, -3.8),
        (0.50, 1.2),
        (0.61, -3.5),
        (0.73, 0.6),
        (0.84, -0.8),
        (1.0, -1.5),
    ],
    crown_spin: &[(0.0, 0.0), (0.36, 90.0), (0.58, 180.0), (1.0, 180.0)],
    crown_scale: &[(0.0, 0.85), (0.36, 1.24), (0.48, 1.0), (0.58, 1.22), (0.86, 1.0), (1.0, 0.80)],
    left_tilt: ZERO_1D,
    right_tilt: ZERO_1D,
    left_scale: &[
        (0.0, 1.0, 1.0),
        (0.27, 1.0, 1.0),
        (0.30, 1.15, 0.06),
        (0.36, 1.06, 1.08),
        (0.80, 1.04, 1.04),
        (0.83, 1.14, 0.06),
        (0.88, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    right_scale: &[
        (0.0, 1.0, 1.0),
        (0.27, 1.0, 1.0),
        (0.30, 1.15, 0.06),
        (0.36, 1.06, 1.08),
        (0.80, 1.04, 1.04),
        (0.83, 1.14, 0.06),
        (0.88, 1.0, 1.0),
        (1.0, 1.0, 1.0),
    ],
    left_swaps: &[(0.0, EyeShape::Dewdrop), (0.30, EyeShape::HappyArc), (0.83, EyeShape::Dewdrop)],
    right_swaps: &[(0.0, EyeShape::Dewdrop), (0.30, EyeShape::HappyArc), (0.83, EyeShape::Dewdrop)],
    blush: &[(0.0, 0.0), (0.30, 0.0), (0.38, 0.88), (0.80, 0.88), (0.89, 0.0), (1.0, 0.0)],
    opacity: &[(0.0, 0.0), (0.08, 1.0), (0.90, 1.0), (1.0, 0.0)],
    glow: &[(0.0, 0.0), (0.12, 0.92), (0.50, 1.0), (0.88, 0.90), (1.0, 0.0)],
    ribbon_flow: GENTLE_FLOW,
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
                assert!(sx > 0.04 && sy > 0.04, "{name}: invalid scale ({sx}, {sy})");
            }
        }
    }

    fn check_swaps(name: &str, swaps: &[(f32, EyeShape)]) {
        assert!(!swaps.is_empty(), "{name}: swaps cannot be empty");
        assert!((swaps[0].0 - 0.0).abs() < 1e-6, "{name}: first swap must be at 0.0");
        for pair in swaps.windows(2) {
            assert!(pair[1].0 > pair[0].0 + 0.01 && pair[1].0 < 0.99, "{name}: invalid swap timing");
        }
    }

    #[test]
    fn all_12_zephyr_routines_have_valid_keyframes_and_clean_fades() {
        assert_eq!(Mood::ALL.len(), 12);
        let _ = UNIT_2D;
        for reduce in [false, true] {
            for m in Mood::ALL {
                let r = routine(m, reduce);
                assert!((4_000..=6_500).contains(&r.duration_ms));
                check_1d("offset_x", r.offset_x);
                check_1d("offset_y", r.offset_y);
                check_1d("head_tilt", r.head_tilt);
                check_2d("body_scale", r.body_scale, true);
                check_1d("gaze_x", r.gaze_x);
                check_1d("gaze_y", r.gaze_y);
                check_1d("wing_l_deg", r.wing_l_deg);
                check_1d("wing_r_deg", r.wing_r_deg);
                check_1d("crown_x", r.crown_x);
                check_1d("crown_y", r.crown_y);
                check_1d("crown_spin", r.crown_spin);
                check_1d("crown_scale", r.crown_scale);
                check_1d("left_tilt", r.left_tilt);
                check_1d("right_tilt", r.right_tilt);
                check_2d("left_scale", r.left_scale, true);
                check_2d("right_scale", r.right_scale, true);
                check_swaps("left_swaps", r.left_swaps);
                check_swaps("right_swaps", r.right_swaps);
                check_1d("blush", r.blush);
                check_1d("opacity", r.opacity);
                check_1d("glow", r.glow);
                check_2d("ribbon_flow", r.ribbon_flow, false);
                assert_eq!(r.opacity[0].1, 0.0);
                assert_eq!(r.opacity.last().unwrap().1, 0.0);
                assert_eq!(r.glow[0].1, 0.0);
                assert_eq!(r.glow.last().unwrap().1, 0.0);
            }
        }
    }

    #[test]
    fn zephyr_sdf_textures_render_clean_alpha_and_crisp_shapes() {
        let alpha = |b: &MascotBitmap, x: u32, y: u32| b.bgra[((y * b.w + x) * 4 + 3) as usize];

        let body = render_spirit_body(2.0);
        assert_eq!((body.w, body.h), (88, 72));
        assert!(alpha(&body, body.w / 2, body.h / 2) > 220);
        assert_eq!(alpha(&body, 0, 0), 0);

        let wl = render_wind_wing(2.0, true);
        let wr = render_wind_wing(2.0, false);
        assert_eq!((wl.w, wl.h), (52, 44));
        assert_eq!((wr.w, wr.h), (52, 44));
        assert_eq!(alpha(&wl, 0, 0), 0);
        assert!(alpha(&wr, 22, 22) > 90);

        let crown = render_star_crown(2.0);
        assert!(alpha(&crown, crown.w / 2, crown.h / 2) == 255);
        assert_eq!(alpha(&crown, 0, 0), 0);

        let rib = render_wind_ribbon(1.0, false);
        assert_eq!(alpha(&rib, 0, 0), 0);
        let col_peak = (0..rib.h).map(|y| alpha(&rib, rib.w / 2, y)).max().unwrap_or(0);
        assert!(col_peak > 140, "ribbon column peak alpha={col_peak}");

        for eye in [
            render_eye_dewdrop(2.0),
            render_eye_happy(2.0),
            render_eye_star(2.0),
            render_eye_heart(2.0),
            render_eye_cozy(2.0),
        ] {
            assert_eq!((eye.w, eye.h), (36, 36));
            assert_eq!(alpha(&eye, 0, 0), 0);
        }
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
            assert!(!seen[idx], "mood {m:?} repeated early");
            seen[idx] = true;
            last = Some(m);
        }
        assert!(seen.into_iter().all(|b| b));
        let next = pick_mood_bag(123456, &mut mask, last);
        assert_ne!(Some(next), last);
    }
}
