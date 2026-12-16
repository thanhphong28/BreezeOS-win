//! macOS-style icon tile styling (Light, Dark, Clear Glass, Tinted Glass) using OKLab/OKLCh
//! color analysis and smart background lifting — ported from Muelle (MIT license).
//!
//! - `Style::Light`: single-color art becomes a white glyph on a vivid OKLCh gradient tile;
//!   multi-color art sits on a top-lit white tile; white art gets a dark tile; full-tile icons
//!   seamless-fit without double-framing.
//! - `Style::Dark`: near-black OKLab tile (`[0.35 -> 0.21]`); bright/colored tile backgrounds
//!   are lifted off and their brand color moves into white marks, while dark marks turn light.
//! - `Style::Tinted([r, g, b])`: translucent colored glass tile (`GLASS = 0.55`) with specular
//!   top gleam and glass rim; art is luminance-stretched into luminous light shades of the tint.
//! - `Style::Clear(dark)`: frosted crystal glass tile using the same glass & background-lifting
//!   pipeline with neutral crystal shading.

/// Tile inset margin as a fraction of the output side.
pub const INSET: f32 = 0.05;
/// macOS continuous squircle corner ratio (`185 / 824`).
const RADIUS: f32 = 0.225;
/// Art longer-side ratios on the tile (white glyph vs color art).
const GLYPH_ART: f32 = 0.62;
const COLOR_ART: f32 = 0.74;
/// Pixels below this alpha are treated as soft shadows/glows, not art bounds.
const OUTLINE_ALPHA: u8 = 64;
const SAMPLES: usize = 64;
const HUE_BUCKETS: usize = 36;
const GLASS: f32 = 0.55;

/// Muelle's vibrant macOS palette colors.
pub const PALETTE: [[u8; 3]; 10] = [
    [0xff, 0xff, 0xff],
    [0x3a, 0x3a, 0x3c],
    [0xff, 0x45, 0x3a],
    [0xff, 0x9f, 0x0a],
    [0xff, 0xd6, 0x0a],
    [0x30, 0xd1, 0x58],
    [0x40, 0xc8, 0xe0],
    [0x0a, 0x84, 0xff],
    [0xbf, 0x5a, 0xf2],
    [0xff, 0x37, 0x5f],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    /// White and vivid OKLCh tiles, lit from above.
    Light,
    /// Near-black tiles with smart background lifting and color transfer.
    Dark,
    /// Translucent colored glass tile with luminous tinted art.
    Tinted([u8; 3]),
    /// Translucent neutral crystal glass tile (`dark = true` for smoked crystal, `false` for frosted light).
    Clear(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Hue {
    angle: f32,
    chroma: f32,
    lightness: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub bounds: [u32; 4],
    pub tiled: bool,
    single: Option<Hue>,
    pub pale: bool,
    pub edge: [u8; 3],
}

impl Glyph {
    /// Measures art bounds, dominant OKLCh hue, and whether the icon is already a full tile.
    /// Returns `None` for fully transparent or malformed buffers.
    pub fn measure(bgra: &[u8], width: u32, height: u32) -> Option<Self> {
        let (width, height) = (width as usize, height as usize);
        if width == 0 || height == 0 || bgra.len() < width * height * 4 {
            return None;
        }
        let (mut left, mut top, mut right, mut bottom) = (width, height, 0usize, 0usize);
        for (y, row) in bgra.chunks_exact(width * 4).take(height).enumerate() {
            let mut first = None;
            let mut last = 0usize;
            for (x, px) in row.chunks_exact(4).enumerate() {
                if px[3] >= OUTLINE_ALPHA {
                    if first.is_none() {
                        first = Some(x);
                    }
                    last = x;
                }
            }
            let Some(first) = first else { continue };
            left = left.min(first);
            right = right.max(last + 1);
            top = top.min(y);
            bottom = bottom.max(y + 1);
        }
        if left >= right || top >= bottom {
            return None;
        }
        let (art_width, art_height) = (right - left, bottom - top);
        let step = (art_width.max(art_height) / SAMPLES).max(1);
        let band = (art_width.min(art_height) / 24).max(step);
        let (mut sampled, mut opaque) = (0usize, 0usize);
        let (mut total, mut chromatic, mut dark) = (0.0f32, 0.0f32, 0.0f32);
        let mut white = 0.0f32;
        let mut hues = [[0.0f32; 4]; HUE_BUCKETS];
        let (mut edge, mut edge_weight) = ([0.0f32; 3], 0.0f32);
        for y in (top..bottom).step_by(step) {
            for x in (left..right).step_by(step) {
                let off = (y * width + x) * 4;
                let pixel = [bgra[off], bgra[off + 1], bgra[off + 2], bgra[off + 3]];
                sampled += 1;
                if pixel[3] >= 200 {
                    opaque += 1;
                }
                if pixel[3] < 128 {
                    continue;
                }
                let cover = f32::from(pixel[3]) / 255.0;
                let (straight, [lightness, a, b]) = pixel_lab(&pixel);
                total += cover;
                if lightness > 0.85 && a.hypot(b) <= 0.05 {
                    white += cover;
                }
                if a.hypot(b) > 0.05 {
                    chromatic += cover;
                    let angle = b.atan2(a).rem_euclid(std::f32::consts::TAU);
                    let bucket = (angle / std::f32::consts::TAU * HUE_BUCKETS as f32) as usize;
                    let sums = &mut hues[bucket % HUE_BUCKETS];
                    sums[0] += cover;
                    sums[1] += a * cover;
                    sums[2] += b * cover;
                    sums[3] += lightness * cover;
                } else if lightness < 0.4 {
                    dark += cover;
                }
                if x < left + band || x + band >= right || y < top + band || y + band >= bottom {
                    for (sum, value) in edge.iter_mut().zip(straight) {
                        *sum += value * cover;
                    }
                    edge_weight += cover;
                }
            }
        }
        let side = width.min(height) as f32;
        let aspect = art_width as f32 / art_height as f32;
        let tiled = opaque as f32 >= sampled as f32 * 0.88
            && (0.92..=1.08).contains(&aspect)
            && art_width.min(art_height) as f32 >= side * 0.6;

        let window = (0..HUE_BUCKETS)
            .map(|at| {
                let mut sum = [0.0f32; 4];
                for offset in [HUE_BUCKETS - 2, HUE_BUCKETS - 1, 0, 1, 2] {
                    for (tot, val) in sum.iter_mut().zip(hues[(at + offset) % HUE_BUCKETS]) {
                        *tot += val;
                    }
                }
                sum
            })
            .max_by(|a, b| a[0].total_cmp(&b[0]));

        let single = window
            .filter(|sum| {
                !tiled
                    && chromatic >= total * 0.5
                    && sum[0] >= chromatic * 0.85
                    && dark < total * 0.08
            })
            .map(|[weight, a, b, lightness]| Hue {
                angle: b.atan2(a),
                chroma: (a / weight).hypot(b / weight),
                lightness: lightness / weight,
            })
            .filter(|hue| hue.lightness <= 0.8);

        let edge = if edge_weight > 0.0 {
            edge.map(|sum| to_byte(sum / edge_weight))
        } else {
            [0x80; 3]
        };
        Some(Self {
            bounds: [left as u32, top as u32, right as u32, bottom as u32],
            tiled,
            single,
            pale: !tiled && white >= total * 0.9,
            edge,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Plate {
    top: [f32; 3],
    bottom: [f32; 3],
}

impl Plate {
    const WHITE: Self = Self {
        top: [1.0, 0.0, 0.0],
        bottom: [0.925, 0.0, -0.004],
    };

    const DARK: Self = Self {
        top: [0.35, 0.001, -0.008],
        bottom: [0.21, 0.001, -0.006],
    };

    const CLEAR_LIGHT: Self = Self {
        top: [0.94, 0.0, -0.006],
        bottom: [0.80, 0.0, -0.008],
    };

    const CLEAR_DARK: Self = Self {
        top: [0.56, 0.0, -0.008],
        bottom: [0.38, 0.0, -0.008],
    };

    fn automatic(glyph: &Glyph) -> Self {
        if glyph.tiled {
            let flat = oklab(glyph.edge.map(|c| f32::from(c) / 255.0));
            return Self { top: flat, bottom: flat };
        }
        if glyph.pale {
            return Self::DARK;
        }
        let Some(hue) = glyph.single else {
            return Self::WHITE;
        };
        let middle = (hue.lightness + 0.04).clamp(0.6, 0.72);
        let chroma = (hue.chroma * 1.2).clamp(0.12, 0.22);
        Self {
            top: in_gamut(middle + 0.09, chroma, hue.angle),
            bottom: in_gamut(middle - 0.07, chroma, hue.angle),
        }
    }

    fn chosen(color: [u8; 3]) -> Self {
        let [lightness, a, b] = oklab(color.map(|c| f32::from(c) / 255.0));
        if lightness > 0.97 {
            return Self::WHITE;
        }
        Self {
            top: [(lightness + 0.07).min(1.0), a, b],
            bottom: [(lightness - 0.06).max(0.0), a, b],
        }
    }

    fn is_light(&self) -> bool {
        (self.top[0] + self.bottom[0]) * 0.5 > 0.8
    }
}

/// Composes `bgra` (`src_w x src_h` premultiplied BGRA) onto a `side x side` premultiplied BGRA
/// macOS tile using Muelle's OKLab/OKLCh styling.
pub fn compose(bgra: &[u8], src_w: u32, src_h: u32, side: u32, style: Style) -> Vec<u8> {
    if side < 4 || src_w == 0 || src_h == 0 || bgra.len() < (src_w * src_h * 4) as usize {
        return bgra.to_vec();
    }
    let Some(glyph) = Glyph::measure(bgra, src_w, src_h) else {
        return vec![0u8; (side * side * 4) as usize];
    };
    let plate = match style {
        Style::Light => Plate::automatic(&glyph),
        Style::Dark => Plate::DARK,
        Style::Tinted(tint) => Plate::chosen(tint),
        Style::Clear(false) => Plate::CLEAR_LIGHT,
        Style::Clear(true) => Plate::CLEAR_DARK,
    };
    let white = glyph
        .single
        .filter(|_| style == Style::Light && !plate.is_light());
    let size = side as f32;
    let tile = size * (1.0 - 2.0 * INSET);
    let [left, top, right, bottom] = glyph.bounds;
    let (art_w, art_h) = ((right - left) as f32, (bottom - top) as f32);
    let scale = if glyph.tiled {
        tile / art_w.min(art_h)
    } else {
        let fraction = if white.is_some() { GLYPH_ART } else { COLOR_ART };
        tile * fraction / art_w.max(art_h)
    };
    let width = ((art_w * scale).round() as usize).max(1);
    let height = ((art_h * scale).round() as usize).max(1);
    let mut pixels = resize(bgra, src_w as usize, &glyph, width, height);
    if let Some(hue) = white {
        whiten(&mut pixels, hue);
    }
    match style {
        Style::Light => {}
        Style::Dark => darken(&mut pixels, width, glyph.tiled),
        Style::Tinted(tint) => tinten(&mut pixels, width, glyph.tiled, tint),
        Style::Clear(dark) => {
            let tint = if dark { [168, 176, 192] } else { [224, 230, 240] };
            tinten(&mut pixels, width, glyph.tiled, tint);
        }
    }
    let art = Art {
        pixels,
        width,
        height,
        left: (side as i64 - width as i64) / 2,
        top: (side as i64 - height as i64) / 2,
    };
    let glass = matches!(style, Style::Tinted(_) | Style::Clear(_));
    paint(side, Tile::new(size, tile), plate, Some(&art), true, glass)
}

struct Art {
    pixels: Vec<[f32; 4]>,
    width: usize,
    height: usize,
    left: i64,
    top: i64,
}

impl Art {
    fn at(&self, x: i64, y: i64) -> [f32; 4] {
        let (x, y) = (x - self.left, y - self.top);
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return [0.0; 4];
        }
        self.pixels[y as usize * self.width + x as usize]
    }
}

fn paint(
    side: u32,
    shape: Tile,
    plate: Plate,
    art: Option<&Art>,
    shadow: bool,
    glass: bool,
) -> Vec<u8> {
    let size = side as f32;
    let light = !glass && plate.is_light();
    let solid = if glass { GLASS } else { 1.0 };
    let rim = (size / 72.0).max(1.0);
    let (drop, blur) = (size * 0.012, (size * 0.022).max(1.0));
    let mut bgra = vec![0u8; (side * side * 4) as usize];
    let top = shape.center - shape.half;
    for y in 0..side {
        let py = y as f32 + 0.5;
        let along = ((py - top) / (2.0 * shape.half)).clamp(0.0, 1.0);
        let lab: [f32; 3] =
            std::array::from_fn(|at| plate.top[at] + (plate.bottom[at] - plate.top[at]) * along);
        let row = srgb(lab);
        let gleam = if light { 0.0 } else { 0.55 * (1.0 - along * 1.6).max(0.0) };
        for x in 0..side {
            let px = x as f32 + 0.5;
            let distance = shape.distance(px, py);
            let cover = (0.5 - distance).clamp(0.0, 1.0);
            let shade = if shadow && cover < 1.0 {
                let below = shape.distance(px, py - drop);
                0.26 * solid * (1.0 - smoothstep(-blur, blur, below))
            } else {
                0.0
            };
            if cover <= 0.0 && shade < 0.004 {
                continue;
            }
            let edge = (1.0 - (-distance - 0.5) / rim).clamp(0.0, 1.0);
            let mut color = row;
            if light {
                for ch in &mut color {
                    *ch *= 1.0 - 0.11 * edge;
                }
            } else {
                for ch in &mut color {
                    *ch += (1.0 - *ch) * gleam * edge;
                }
            }
            let ink = art.map_or([0.0; 4], |a| a.at(i64::from(x), i64::from(y)));
            let out = &mut bgra[((y * side + x) * 4) as usize..][..4];
            for (at, ch) in [(2, 0), (1, 1), (0, 2)] {
                out[at] = to_byte((ink[ch] + color[ch] * (1.0 - ink[3]) * solid) * cover);
            }
            let rimmed = if glass { 0.5 * edge } else { 0.0 };
            if rimmed > 0.0 {
                for ch in &mut out[..3] {
                    let part = f32::from(*ch) / 255.0;
                    *ch = to_byte(part + (cover - part) * rimmed);
                }
            }
            let body = cover * (ink[3] + solid * (1.0 - ink[3]));
            let body = body + (cover - body) * rimmed;
            let a = to_byte(body + shade * (1.0 - cover));
            // Guarantee strict premultiplied BGRA invariant (channel <= alpha).
            out[0] = out[0].min(a);
            out[1] = out[1].min(a);
            out[2] = out[2].min(a);
            out[3] = a;
        }
    }
    bgra
}

fn resize(bgra: &[u8], stride: usize, glyph: &Glyph, width: usize, height: usize) -> Vec<[f32; 4]> {
    let [left, top, right, bottom] = glyph.bounds.map(|v| v as usize);
    let (src_w, src_h) = (right - left, bottom - top);
    let columns = weights(src_w, width);
    let rows = weights(src_h, height);
    let mut across = vec![[0.0f32; 4]; width * src_h];
    for y in 0..src_h {
        let row = &bgra[((top + y) * stride + left) * 4..][..src_w * 4];
        for (x, taps) in columns.iter().enumerate() {
            across[y * width + x] = blend(taps.iter().map(|&(at, share)| {
                let off = at * 4;
                let [b, g, r, a] = [row[off], row[off + 1], row[off + 2], row[off + 3]];
                ([r, g, b, a].map(|c| f32::from(c) / 255.0), share)
            }));
        }
    }
    let mut out = vec![[0.0f32; 4]; width * height];
    for (y, taps) in rows.iter().enumerate() {
        for x in 0..width {
            out[y * width + x] = blend(taps.iter().map(|&(at, share)| (across[at * width + x], share)));
        }
    }
    out
}

fn whiten(pixels: &mut [[f32; 4]], hue: Hue) {
    for pixel in pixels {
        let alpha = pixel[3];
        if alpha < 1.0 / 255.0 {
            *pixel = [0.0; 4];
            continue;
        }
        let [r, g, b] = [pixel[0], pixel[1], pixel[2]];
        let (_, [lightness, a, b]) = pixel_lab(&[b, g, r, alpha].map(to_byte));
        let detail = smoothstep(0.8, 0.93, lightness) * (1.0 - smoothstep(0.035, 0.08, a.hypot(b)));
        let lit = ((lightness - hue.lightness) / 0.25).clamp(0.0, 1.0);
        *pixel = [alpha * (1.0 - detail) * (1.0 - 0.3 * lit); 4];
    }
}

fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn saturation([r, g, b]: [f32; 3]) -> f32 {
    let high = r.max(g).max(b);
    if high <= 0.0 { 0.0 } else { (high - r.min(g).min(b)) / high }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / 3.0).sqrt()
}

fn straight([r, g, b, a]: [f32; 4]) -> ([f32; 3], f32) {
    if a <= 0.0 { ([0.0; 3], 0.0) } else { ([r, g, b].map(|c| (c / a).min(1.0)), a) }
}

fn repaint(pixels: &mut [[f32; 4]], paint: impl Fn([f32; 3], f32) -> ([f32; 3], f32)) {
    for pixel in pixels {
        let (colour, alpha) = straight(*pixel);
        let (colour, alpha) = paint(colour, alpha);
        *pixel = [colour[0] * alpha, colour[1] * alpha, colour[2] * alpha, alpha];
    }
}

fn drawn(colour: [f32; 3], back: [f32; 3]) -> f32 {
    smoothstep(0.08, 0.30, apart(colour, back))
}

fn background(pixels: &[[f32; 4]], width: usize) -> Option<[f32; 3]> {
    let width = width.max(1);
    let height = pixels.len() / width;
    let (dx, dy) = (width / 10 + 1, height / 10 + 1);
    if width <= 2 * dx || height <= 2 * dy {
        return None;
    }
    let at = |x: usize, y: usize| straight(pixels[y * width + x]).0;
    let ring: Vec<[f32; 3]> = (dx..width - dx)
        .flat_map(|x| [at(x, dy), at(x, height - 1 - dy)])
        .chain((dy..height - dy).flat_map(|y| [at(dx, y), at(width - 1 - dx, y)]))
        .collect();
    if ring.is_empty() {
        return None;
    }
    let mean: [f32; 3] =
        std::array::from_fn(|i| ring.iter().map(|c| c[i]).sum::<f32>() / ring.len() as f32);
    let near = ring.iter().filter(|&&c| apart(c, mean) < 0.16).count();
    if near * 100 < ring.len() * 85 {
        return None;
    }
    let (seen, kept) = pixels
        .iter()
        .map(|&p| straight(p))
        .filter(|&(_, alpha)| alpha > 0.5)
        .fold((0.0, 0.0), |(seen, kept), (colour, _)| (seen + 1.0, kept + drawn(colour, mean)));
    (kept > seen * 0.03 && kept < seen * 0.75).then_some(mean)
}

fn darken(pixels: &mut [[f32; 4]], width: usize, tiled: bool) {
    if tiled {
        let Some(back) = background(pixels, width) else {
            return repaint(pixels, |colour, alpha| (mix([0.0; 3], colour, 0.74), alpha));
        };
        if luma(back) < 0.22 {
            return;
        }
        let colourful = saturation(back) > 0.3;
        return repaint(pixels, |colour, alpha| {
            let part = drawn(colour, back);
            let own: [f32; 3] = std::array::from_fn(|i| {
                ((colour[i] - back[i] * (1.0 - part)) / part.max(0.25)).clamp(0.0, 1.0)
            });
            let neutral = saturation(own) < 0.18;
            let own = if neutral && colourful && luma(own) > 0.65 {
                mix(back, [1.0; 3], (0.45 - luma(back)).max(0.0))
            } else if neutral && luma(own) < 0.35 {
                mix([1.0; 3], own, 0.15)
            } else {
                own
            };
            (own, alpha * part)
        });
    }
    let (count, pale) = pixels
        .iter()
        .map(|&p| straight(p))
        .filter(|&(_, alpha)| alpha > 0.5)
        .fold((0.0, 0.0), |(n, pale), (colour, _)| (n + 1.0, pale + f32::from(luma(colour) > 0.4)));
    if pale < count * 0.04 {
        repaint(pixels, |colour, alpha| {
            if saturation(colour) < 0.25 {
                (mix([1.0; 3], colour, 0.2), alpha)
            } else {
                (colour, alpha)
            }
        });
    }
}

fn tinten(pixels: &mut [[f32; 4]], width: usize, tiled: bool, tint: [u8; 3]) {
    let tint = tint.map(|c| f32::from(c) / 255.0);
    let pale = mix(tint, [1.0; 3], 0.45);
    if tiled {
        if let Some(back) = background(pixels, width) {
            return repaint(pixels, |colour, alpha| {
                let part = drawn(colour, back);
                (mix(pale, [1.0; 3], 0.4 + 0.6 * luma(colour)), alpha * part)
            });
        }
    }
    let (low, high) = pixels
        .iter()
        .map(|&p| straight(p))
        .filter(|&(_, alpha)| alpha > 0.5)
        .map(|(colour, _)| luma(colour))
        .fold((1.0_f32, 0.0_f32), |(low, high), v| (low.min(v), high.max(v)));
    let level = |colour| {
        if high - low < 0.08 {
            1.0
        } else {
            ((luma(colour) - low) / (high - low)).clamp(0.0, 1.0)
        }
    };
    let (dim, least) = if tiled {
        (mix(tint, [0.0; 3], 0.3), 0.55)
    } else {
        (mix(tint, [1.0; 3], 0.3), 0.5)
    };
    let most = if tiled { 0.95 } else { 1.0 };
    repaint(pixels, |colour, alpha| {
        let v = level(colour);
        (mix(dim, [1.0; 3], v), alpha * (least + (most - least) * v))
    });
}

fn weights(source: usize, target: usize) -> Vec<Vec<(usize, f32)>> {
    let ratio = source as f32 / target as f32;
    (0..target)
        .map(|at| {
            if ratio <= 1.0 {
                let center = ((at as f32 + 0.5) * ratio - 0.5).max(0.0);
                let first = (center.floor() as usize).min(source - 1);
                let second = (first + 1).min(source - 1);
                let share = center - first as f32;
                return vec![(first, 1.0 - share), (second, share)];
            }
            let (start, end) = (at as f32 * ratio, (at as f32 + 1.0) * ratio);
            let mut taps = Vec::with_capacity(ratio.ceil() as usize + 1);
            let mut x = start.floor() as usize;
            while (x as f32) < end && x < source {
                let covered = (end.min(x as f32 + 1.0) - start.max(x as f32)).max(0.0);
                taps.push((x, covered / ratio));
                x += 1;
            }
            taps
        })
        .collect()
}

fn blend(taps: impl Iterator<Item = ([f32; 4], f32)>) -> [f32; 4] {
    let mut sum = [0.0f32; 4];
    for (pixel, share) in taps {
        for (total, value) in sum.iter_mut().zip(pixel) {
            *total += value * share;
        }
    }
    sum
}

struct Tile {
    center: f32,
    half: f32,
    radius: f32,
}

impl Tile {
    fn new(size: f32, tile: f32) -> Self {
        Self { center: size * 0.5, half: tile * 0.5, radius: tile * RADIUS }
    }

    fn distance(&self, x: f32, y: f32) -> f32 {
        let inner = self.half - self.radius;
        let qx = (x - self.center).abs() - inner;
        let qy = (y - self.center).abs() - inner;
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - self.radius
    }
}

fn smoothstep(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn pixel_lab(pixel: &[u8; 4]) -> ([f32; 3], [f32; 3]) {
    static LINEAR: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    let linear_tbl = LINEAR.get_or_init(|| std::array::from_fn(|c| to_linear(c as f32 / 255.0)));
    let cover = u32::from(pixel[3]).max(1);
    let straight =
        [pixel[2], pixel[1], pixel[0]].map(|c| ((u32::from(c) * 255 + cover / 2) / cover).min(255));
    (
        straight.map(|c| c as f32 / 255.0),
        linear_oklab(straight.map(|c| linear_tbl[c as usize])),
    )
}

fn to_byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

fn oklab(rgb: [f32; 3]) -> [f32; 3] {
    linear_oklab(rgb.map(to_linear))
}

fn linear_oklab([r, g, b]: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn linear([lightness, a, b]: [f32; 3]) -> [f32; 3] {
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

fn srgb(lab: [f32; 3]) -> [f32; 3] {
    linear(lab).map(to_srgb)
}

fn in_gamut(lightness: f32, chroma: f32, angle: f32) -> [f32; 3] {
    let at = |c: f32| [lightness, c * angle.cos(), c * angle.sin()];
    let fits = |lab| linear(lab).iter().all(|c| (-0.001..=1.001).contains(c));
    if fits(at(chroma)) {
        return at(chroma);
    }
    let (mut low, mut high) = (0.0, chroma);
    for _ in 0..12 {
        let mid = (low + high) * 0.5;
        if fits(at(mid)) { low = mid; } else { high = mid; }
    }
    at(low)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(side: u32, paint: impl Fn(u32, u32) -> Option<([u8; 3], u8)>) -> Vec<u8> {
        let mut bgra = vec![0; (side * side * 4) as usize];
        for y in 0..side {
            for x in 0..side {
                if let Some(([r, g, b], a)) = paint(x, y) {
                    let pre = |c: u8| (u32::from(c) * u32::from(a) / 255) as u8;
                    let off = ((y * side + x) * 4) as usize;
                    bgra[off..off + 4].copy_from_slice(&[pre(b), pre(g), pre(r), a]);
                }
            }
        }
        bgra
    }

    fn px(bgra: &[u8], side: u32, x: u32, y: u32) -> [u8; 4] {
        let off = ((y * side + x) * 4) as usize;
        [bgra[off], bgra[off + 1], bgra[off + 2], bgra[off + 3]]
    }

    #[test]
    fn dark_lifts_tile_background_and_transfers_brand_color_into_mark() {
        let art = image(64, |x, y| {
            let inside = (20..44).contains(&x) && (20..44).contains(&y);
            Some((if inside { [255; 3] } else { [0, 90, 220] }, 255))
        });
        let dark = compose(&art, 64, 64, 64, Style::Dark);
        let [b, g, r, a] = px(&dark, 64, 10, 32);
        assert!(a == 255 && r < 100 && g < 100 && b < 100, "dark tile background: {r} {g} {b}");
        let [b, _, r, _] = px(&dark, 64, 32, 32);
        assert!(b > 180 && r < 100, "blue color moved into mark: {r} {b}");
    }

    #[test]
    fn tinted_and_clear_render_translucent_glass_tiles_with_luminous_art() {
        let art = image(64, |x, y| {
            let inside = (20..44).contains(&x) && (20..44).contains(&y);
            Some((if inside { [255; 3] } else { [0, 90, 220] }, 255))
        });
        let tinted = compose(&art, 64, 64, 64, Style::Tinted([200, 40, 40]));
        assert!(px(&tinted, 64, 10, 32)[3] < 200, "glass tile lets background through");
        let [_, _, r, a] = px(&tinted, 64, 32, 32);
        assert!(a == 255 && r > 200, "luminous tinted mark: r={r} a={a}");

        let clear_light = compose(&art, 64, 64, 64, Style::Clear(false));
        let clear_dark = compose(&art, 64, 64, 64, Style::Clear(true));
        assert!(px(&clear_light, 64, 10, 32)[3] < 200);
        assert!(px(&clear_light, 64, 10, 32)[2] > px(&clear_dark, 64, 10, 32)[2]);
    }

    #[test]
    fn single_color_art_becomes_white_glyph_on_vivid_light_tile() {
        let art = image(128, |x, y| {
            ((48..80).contains(&x) && (20..108).contains(&y)).then_some(([10, 132, 255], 255))
        });
        let out = compose(&art, 128, 128, 96, Style::Light);
        let [b, g, r, a] = px(&out, 96, 48, 12);
        assert_eq!(a, 255);
        assert!(b > 200 && r < 120 && g > 90, "vivid blue tile: {r} {g} {b}");
        let [b, g, r, _] = px(&out, 96, 48, 48);
        assert!(r > 235 && g > 235 && b > 235, "white glyph: {r} {g} {b}");
    }
}
