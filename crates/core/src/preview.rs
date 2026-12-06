use crate::iconplate;
use crate::settings::IconStyle;

type P = (f32, f32);

fn rrect(p: P, c: P, h: P, r: f32) -> f32 {
    let (qx, qy) = ((p.0 - c.0).abs() - (h.0 - r), (p.1 - c.1).abs() - (h.1 - r));
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

fn cov(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

fn mix(dst: [f32; 3], top: [f32; 3], a: f32) -> [f32; 3] {
    [dst[0] + (top[0] - dst[0]) * a, dst[1] + (top[1] - dst[1]) * a, dst[2] + (top[2] - dst[2]) * a]
}

fn wallpaper(x: f32, y: f32, w: f32, h: f32, dark: bool) -> [f32; 3] {
    let (u, v) = (x / w, y / h);
    let t = (u * 0.55 + v * 0.45).clamp(0.0, 1.0);
    let (a, b) = if dark { ([18.0, 34.0, 92.0], [40.0, 96.0, 168.0]) } else { ([46.0, 110.0, 225.0], [130.0, 200.0, 245.0]) };
    let mut c = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let wave = (v - (0.62 - 0.35 * u + 0.08 * (u * 9.0).sin())).abs();
    let glow = (1.0 - wave / 0.10).clamp(0.0, 1.0);
    c = mix(c, if dark { [90.0, 150.0, 220.0] } else { [235.0, 245.0, 255.0] }, glow * 0.55);
    c
}

pub fn appearance(kind: u8, w: u32, h: u32) -> Vec<u8> {
    let (wf, hf) = (w as f32, h as f32);
    let mut out = vec![0u8; (w * h * 4) as usize];
    const SS: u32 = 2;
    for py in 0..h {
        for px in 0..w {
            let mut acc = [0.0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let (x, y) = (px as f32 + (sx as f32 + 0.5) / SS as f32, py as f32 + (sy as f32 + 0.5) / SS as f32);
                    let dark = match kind {
                        1 => false,
                        2 => true,
                        _ => x > wf * (0.5 + (y / hf - 0.5) * 0.35),
                    };
                    let outer = cov(rrect((x, y), (wf / 2.0, hf / 2.0), (wf / 2.0, hf / 2.0), hf * 0.14));
                    if outer <= 0.0 {
                        continue;
                    }
                    let mut c = wallpaper(x, y, wf, hf, dark);
                    if y < hf * 0.11 {
                        c = mix(c, if dark { [0.0, 0.0, 0.0] } else { [255.0, 255.0, 255.0] }, 0.45);
                    }
                    let (wx0, wy0, ww, wh) = (wf * 0.20, hf * 0.26, wf * 0.66, hf * 0.62);
                    let wc = (wx0 + ww / 2.0, wy0 + wh / 2.0);
                    let wcov = cov(rrect((x, y), wc, (ww / 2.0, wh / 2.0), hf * 0.07));
                    if wcov > 0.0 {
                        let side = x < wx0 + ww * 0.30;
                        let fill = match (dark, side) {
                            (false, false) => [248.0, 248.0, 250.0],
                            (false, true) => [228.0, 230.0, 236.0],
                            (true, false) => [40.0, 40.0, 44.0],
                            (true, true) => [56.0, 56.0, 62.0],
                        };
                        let mut wcol = fill;
                        for (i, l) in [[255.0, 95.0, 87.0], [254.0, 188.0, 46.0], [40.0, 200.0, 64.0]].iter().enumerate() {
                            let lc = (wx0 + ww * 0.07 + i as f32 * hf * 0.075, wy0 + wh * 0.13);
                            let dl = ((x - lc.0).powi(2) + (y - lc.1).powi(2)).sqrt() - hf * 0.028;
                            wcol = mix(wcol, *l, cov(dl));
                        }
                        for (k, len) in [(0.40, 0.42), (0.58, 0.30)] {
                            let ly = wy0 + wh * k;
                            let lx0 = wx0 + ww * 0.38;
                            let d = rrect((x, y), (lx0 + ww * len / 2.0, ly), (ww * len / 2.0, hf * 0.018), hf * 0.018);
                            wcol = mix(wcol, if dark { [110.0, 110.0, 118.0] } else { [196.0, 198.0, 206.0] }, cov(d));
                        }
                        c = mix(c, wcol, wcov);
                    }
                    acc[0] += c[0] * outer;
                    acc[1] += c[1] * outer;
                    acc[2] += c[2] * outer;
                    acc[3] += outer;
                }
            }
            let n = (SS * SS) as f32;
            let i = ((py * w + px) * 4) as usize;
            out[i] = (acc[2] / n).round().clamp(0.0, 255.0) as u8;
            out[i + 1] = (acc[1] / n).round().clamp(0.0, 255.0) as u8;
            out[i + 2] = (acc[0] / n).round().clamp(0.0, 255.0) as u8;
            out[i + 3] = (acc[3] / n * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

pub fn icon_tile(style: IconStyle, tint: u8, dark: bool, n: u32) -> Vec<u8> {
    let nf = n as f32;
    let mut out = vec![0u8; (n * n * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let a = cov(rrect((fx, fy), (nf / 2.0, nf / 2.0), (nf / 2.0, nf / 2.0), nf * 0.22));
            if a <= 0.0 {
                continue;
            }
            let c = wallpaper(fx, fy, nf, nf, dark);
            let i = ((y * n + x) * 4) as usize;
            out[i] = (c[2] * a) as u8;
            out[i + 1] = (c[1] * a) as u8;
            out[i + 2] = (c[0] * a) as u8;
            out[i + 3] = (a * 255.0) as u8;
        }
    }
    let m = ((nf * 0.64).round() as u32).max(8);
    let icon = iconplate::style_icon_v(&iconplate::launchpad_icon(m), style, tint, dark);
    let o = (n - m) / 2;
    for y in 0..m {
        for x in 0..m {
            let s = ((y * m + x) * 4) as usize;
            let ta = icon[s + 3] as f32 / 255.0;
            if ta <= 0.0 {
                continue;
            }
            let d = (((y + o) * n + x + o) * 4) as usize;
            for k in 0..3 {
                out[d + k] = (icon[s + k] as f32 + out[d + k] as f32 * (1.0 - ta)).round().min(255.0) as u8;
            }
            out[d + 3] = (icon[s + 3] as f32 + out[d + 3] as f32 * (1.0 - ta)).round().min(255.0) as u8;
        }
    }
    out
}

pub fn multicolor(n: u32) -> Vec<u8> {
    let nf = n as f32;
    let mut out = vec![0u8; (n * n * 4) as usize];
    let c = nf / 2.0;
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let a = cov((dx * dx + dy * dy).sqrt() - (c - 0.5));
            if a <= 0.0 {
                continue;
            }
            let hue = (dy.atan2(dx) / std::f32::consts::TAU + 1.0) % 1.0;
            let rgb = hsv(hue, 0.78, 1.0);
            let i = ((y * n + x) * 4) as usize;
            out[i] = (rgb[2] * a) as u8;
            out[i + 1] = (rgb[1] * a) as u8;
            out[i + 2] = (rgb[0] * a) as u8;
            out[i + 3] = (a * 255.0) as u8;
        }
    }
    out
}

fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    let (r, g, b) = match i as i32 % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [r * 255.0, g * 255.0, b * 255.0]
}

/// WacOS-style Material Dock thumbnails: 0 = Standard/Normal, 1 = Clear (Nítido), 2 = Tinted (Tingido).
pub fn liquid_material_tile(kind: u8, dark: bool, w: u32, h: u32) -> Vec<u8> {
    let (wf, hf) = (w as f32, h as f32);
    let mut out = vec![0u8; (w * h * 4) as usize];
    for py in 0..h {
        for px in 0..w {
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            let outer = cov(rrect((x, y), (wf * 0.5, hf * 0.5), (wf * 0.5, hf * 0.5), 6.5));
            if outer <= 0.0 {
                continue;
            }
            let (u, v) = (x / wf, y / hf);
            let t = (u * 0.55 + v * 0.45).clamp(0.0, 1.0);
            let (c0, c1, c2) = if dark {
                ([26.0, 41.0, 97.0], [77.0, 31.0, 102.0], [140.0, 51.0, 64.0])
            } else {
                ([97.0, 158.0, 250.0], [199.0, 133.0, 242.0], [255.0, 158.0, 115.0])
            };
            let mut c = if t < 0.55 {
                mix(c0, c1, t / 0.55)
            } else {
                mix(c1, c2, (t - 0.55) / 0.45)
            };
            // Warm & cyan bokeh orbs behind Dock so Clear vs Tinted transparency shows vividly.
            let o1 = ((x - wf * 0.33).powi(2) + (y - hf * 0.76).powi(2)).sqrt() - hf * 0.17;
            c = mix(c, [255.0, 217.0, 89.0], cov(o1) * 0.85);
            let o2 = ((x - wf * 0.72).powi(2) + (y - hf * 0.66).powi(2)).sqrt() - hf * 0.14;
            c = mix(c, [51.0, 217.0, 191.0], cov(o2) * 0.80);

            // Glass Dock bar
            let (dx0, dy0, dw, dh) = (wf * 0.13, hf * 0.62, wf * 0.74, hf * 0.26);
            let rad = if kind == 0 { hf * 0.06 } else { hf * 0.13 };
            let d_dock = rrect((x, y), (dx0 + dw * 0.5, dy0 + dh * 0.5), (dw * 0.5, dh * 0.5), rad);
            let dcov = cov(d_dock);
            if dcov > 0.0 {
                let alpha = match kind {
                    0 => 0.44,
                    1 => 0.18,
                    _ => 0.66,
                };
                let glass_rgb = if dark { [34.0, 36.0, 40.0] } else { [255.0, 255.0, 255.0] };
                let mut dc = mix(c, glass_rgb, if dark { (alpha + 0.10f32).min(0.85) } else { alpha });
                // Specular rim on Liquid Glass variants
                let rim = cov(d_dock.abs() - 0.65);
                let diag = ((1.0 - (x - dx0) / dw) * 0.55 + (1.0 - (y - dy0) / dh) * 0.45).clamp(0.0, 1.0);
                let rim_a = if kind == 0 { 0.45 } else { 0.25 + 0.70 * (diag - 0.5).abs() * 2.0 };
                dc = mix(dc, [255.0, 255.0, 255.0], rim * rim_a);
                // 4 mini app squircles inside Dock
                let colors = [[10.0, 132.0, 255.0], [52.0, 199.0, 89.0], [255.0, 149.0, 0.0], [255.0, 45.0, 85.0]];
                let isz = dh * 0.60;
                let span = dw - 14.0 - isz;
                for (k, ic) in colors.iter().enumerate() {
                    let ix = dx0 + 7.0 + k as f32 * (span / 3.0) + isz * 0.5;
                    let iy = dy0 + dh * 0.5;
                    let icov = cov(rrect((x, y), (ix, iy), (isz * 0.5, isz * 0.5), isz * 0.24));
                    dc = mix(dc, *ic, icov);
                }
                c = mix(c, dc, dcov);
            }
            let idx = ((py * w + px) * 4) as usize;
            out[idx] = (c[2] * outer).round().clamp(0.0, 255.0) as u8;
            out[idx + 1] = (c[1] * outer).round().clamp(0.0, 255.0) as u8;
            out[idx + 2] = (c[0] * outer).round().clamp(0.0, 255.0) as u8;
            out[idx + 3] = (outer * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// WacOS Appearance Liquid Glass preview card: scenic Golden Gate sunset backdrop, bottom card,
/// and 3 floating Liquid Glass toolbar pills whose frost/tint responds live to Clear / Tinted / Tint%.
pub fn liquid_glass_card(style: u8, tint_pct: u8, dark: bool, w: u32, h: u32) -> Vec<u8> {
    let (wf, hf) = (w as f32, h as f32);
    let mut out = vec![0u8; (w * h * 4) as usize];
    let v = match style {
        1 => 0.85,
        2 => (tint_pct.min(100) as f32 / 100.0).clamp(0.0, 1.0),
        _ => 0.15,
    };
    let card_top = hf * 0.80;
    for py in 0..h {
        for px in 0..w {
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            let outer = cov(rrect((x, y), (wf * 0.5, hf * 0.5), (wf * 0.5, hf * 0.5), 14.0));
            if outer <= 0.0 {
                continue;
            }
            let mut c = if y >= card_top {
                if dark { [41.0, 41.0, 44.0] } else { [234.0, 230.0, 224.0] }
            } else {
                let u = x / wf;
                let vy = y / card_top.max(1.0);
                // Golden Gate bridge sunset sky + warm mist + bridge towers silhouette
                let sky_top = if dark { [24.0, 42.0, 78.0] } else { [76.0, 134.0, 206.0] };
                let sky_hor = if dark { [168.0, 86.0, 62.0] } else { [246.0, 174.0, 118.0] };
                let mut sc = mix(sky_top, sky_hor, vy.powf(0.85));
                let sun = ((x - wf * 0.68).powi(2) + (y - card_top * 0.52).powi(2)).sqrt() - hf * 0.16;
                sc = mix(sc, [255.0, 224.0, 156.0], cov(sun) * 0.65);
                // Bridge towers & suspension cable so refraction/clarity is unmistakably visible under the top pills
                let t1 = (x - wf * 0.24).abs() < wf * 0.022 && y > card_top * 0.08;
                let t2 = (x - wf * 0.62).abs() < wf * 0.018 && y > card_top * 0.18;
                let deck = (y - card_top * 0.66).abs() < hf * 0.018;
                let sag = card_top * (0.14 + 1.35 * (u - 0.43).powi(2));
                let cable = (y - sag).abs() < hf * 0.010 && u > 0.08 && u < 0.85;
                if t1 || t2 || deck || cable {
                    sc = mix(sc, [196.0, 72.0, 52.0], 0.88);
                }
                if y > card_top * 0.72 {
                    sc = mix(sc, if dark { [22.0, 36.0, 58.0] } else { [64.0, 102.0, 142.0] }, 0.68);
                }
                sc
            };

            // 3 floating Liquid Glass pills across the top (matching WacOS paginas.rs:1288-1305)
            let (py0, ph) = (hf * 0.06, hf * 0.20);
            let rad = ph * 0.5;
            let p1 = (wf * 0.04, wf * 0.31);
            let p2 = (wf * 0.34, wf * 0.34 + ph);
            let p3 = (wf * 0.37 + ph, wf * 0.96);
            for (x0, x1) in [p1, p2, p3] {
                let pw = (x1 - x0).max(ph);
                let d = rrect((x, y), (x0 + pw * 0.5, py0 + ph * 0.5), (pw * 0.5, ph * 0.5), rad);
                let sh = cov(rrect((x, y - 1.5), (x0 + pw * 0.5, py0 + ph * 0.5), (pw * 0.5, ph * 0.5), rad));
                if sh > 0.0 && d > 0.0 {
                    c = mix(c, [0.0, 0.0, 0.0], sh * 0.10);
                }
                let pcov = cov(d);
                if pcov > 0.0 {
                    let fill_a = if dark { 0.18 + 0.72 * v } else { 0.28 + 0.66 * v };
                    let fill_rgb = if dark { [51.0, 51.0, 54.0] } else { [255.0, 255.0, 255.0] };
                    let mut gc = mix(c, fill_rgb, fill_a);
                    let rim = cov(d.abs() - 0.75);
                    gc = mix(gc, [255.0, 255.0, 255.0], rim * if dark { 0.38 } else { 0.82 });
                    c = mix(c, gc, pcov);
                }
            }

            let idx = ((py * w + px) * 4) as usize;
            out[idx] = (c[2] * outer).round().clamp(0.0, 255.0) as u8;
            out[idx + 1] = (c[1] * outer).round().clamp(0.0, 255.0) as u8;
            out[idx + 2] = (c[0] * outer).round().clamp(0.0, 255.0) as u8;
            out[idx + 3] = (outer * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean_luma(b: &[u8]) -> f32 {
        let (mut s, mut n) = (0.0f32, 0.0f32);
        for p in b.chunks_exact(4) {
            if p[3] > 200 {
                s += 0.114 * p[0] as f32 + 0.587 * p[1] as f32 + 0.299 * p[2] as f32;
                n += 1.0;
            }
        }
        s / n.max(1.0)
    }

    #[test]
    fn appearance_light_is_brighter_than_dark_and_auto_in_between() {
        let (w, h) = (96, 64);
        let (a, l, d) = (appearance(0, w, h), appearance(1, w, h), appearance(2, w, h));
        assert_eq!(l.len(), (w * h * 4) as usize);
        let (la, ll, ld) = (mean_luma(&a), mean_luma(&l), mean_luma(&d));
        assert!(ll > la && la > ld, "terang {ll} auto {la} gelap {ld}");
        assert_eq!(l[3], 0);
    }

    #[test]
    fn previews_are_premultiplied() {
        for b in [appearance(0, 40, 28), icon_tile(IconStyle::Clear, 0, false, 40), multicolor(24)] {
            for p in b.chunks_exact(4) {
                assert!(p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
            }
        }
    }

    #[test]
    fn multicolor_has_many_hues() {
        let b = multicolor(32);
        let red = b.chunks_exact(4).any(|p| p[3] > 200 && p[2] > 200 && p[0] < 120);
        let blue = b.chunks_exact(4).any(|p| p[3] > 200 && p[0] > 200 && p[2] < 120);
        assert!(red && blue);
    }
}
