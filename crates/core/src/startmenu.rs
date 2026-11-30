use crate::appcat::{self, Cat};
use crate::display::Area;
use crate::search;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Pinned,
    All,
    Cat(Cat),
}

pub const SECTIONS: [Section; 7] = [
    Section::Pinned,
    Section::All,
    Section::Cat(Cat::Productivity),
    Section::Cat(Cat::Creative),
    Section::Cat(Cat::Entertainment),
    Section::Cat(Cat::Utility),
    Section::Cat(Cat::System),
];

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Section::Pinned => "Disematkan & Sering",
            Section::All => "Semua Aplikasi",
            Section::Cat(c) => c.title(),
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Section::Pinned => "\u{E734}",
            Section::All => "\u{E8A9}",
            Section::Cat(Cat::Productivity) => "\u{E821}",
            Section::Cat(Cat::Creative) => "\u{E790}",
            Section::Cat(Cat::Entertainment) => "\u{E7FC}",
            Section::Cat(Cat::Utility) => "\u{E90F}",
            Section::Cat(Cat::System) => "\u{E713}",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerAct {
    Lock,
    Sleep,
    Restart,
    Shutdown,
}

pub const POWER_ACTS: [PowerAct; 4] = [PowerAct::Lock, PowerAct::Sleep, PowerAct::Restart, PowerAct::Shutdown];

impl PowerAct {
    pub fn label(self) -> &'static str {
        match self {
            PowerAct::Lock => "Kunci Layar",
            PowerAct::Sleep => "Tidur",
            PowerAct::Restart => "Mulai Ulang",
            PowerAct::Shutdown => "Matikan",
        }
    }

    pub fn question(self) -> Option<&'static str> {
        match self {
            PowerAct::Lock => None,
            PowerAct::Sleep => Some("Tidur sekarang?"),
            PowerAct::Restart => Some("Mulai ulang komputer sekarang?"),
            PowerAct::Shutdown => Some("Matikan komputer sekarang?"),
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            PowerAct::Lock => "\u{E72E}",
            PowerAct::Sleep => "\u{E708}",
            PowerAct::Restart => "\u{E777}",
            PowerAct::Shutdown => "\u{E7E8}",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Explorer,
    Downloads,
    BreezeSettings,
    WinSettings,
}

impl Place {
    pub fn label(self) -> &'static str {
        match self {
            Place::Explorer => "Penjelajah Berkas",
            Place::Downloads => "Unduhan",
            Place::BreezeSettings => "Pengaturan BreezeOS…",
            Place::WinSettings => "Pengaturan Sistem…",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Place::Explorer => "\u{E8B7}",
            Place::Downloads => "\u{E896}",
            Place::BreezeSettings => "\u{E713}",
            Place::WinSettings => "\u{E770}",
        }
    }
}

pub const SIDEBAR_PLACES: [Place; 3] = [Place::Explorer, Place::Downloads, Place::BreezeSettings];

pub fn normalize_key(path: &str) -> String {
    path.split('?').next().unwrap_or(path).replace('/', "\\").trim().to_lowercase()
}

/// Computes indices into `apps` `(name, path)` for a given `Section`, prioritizing dock pins and
/// recent apps for `Section::Pinned` and backfilling up to `max_pinned` alphabetically.
pub fn filter_section(
    section: Section,
    apps: &[(String, String)],
    pin_paths: &[String],
    max_pinned: usize,
) -> Vec<usize> {
    match section {
        Section::Pinned => {
            let mut out: Vec<usize> = Vec::new();
            for p in pin_paths {
                let want = normalize_key(p);
                if want.is_empty() {
                    continue;
                }
                let found = apps.iter().position(|(_, ap)| normalize_key(ap) == want).or_else(|| {
                    let stem = want.rsplit('\\').next().unwrap_or("").trim_end_matches(".exe");
                    (!stem.is_empty() && stem.len() >= 3)
                        .then(|| apps.iter().position(|(n, ap)| normalize_key(ap).ends_with(&format!("\\{stem}.exe")) || n.to_lowercase() == stem))
                        .flatten()
                });
                if let Some(i) = found {
                    if !out.contains(&i) {
                        out.push(i);
                    }
                }
                if out.len() >= max_pinned {
                    return out;
                }
            }
            let mut rest: Vec<usize> = (0..apps.len()).filter(|i| !out.contains(i)).collect();
            rest.sort_by_key(|&i| apps[i].0.to_lowercase());
            out.extend(rest.into_iter().take(max_pinned.saturating_sub(out.len())));
            out
        }
        Section::All => {
            let mut v: Vec<usize> = (0..apps.len()).collect();
            v.sort_by_key(|&i| apps[i].0.to_lowercase());
            v
        }
        Section::Cat(cat) => {
            let mut v: Vec<usize> = (0..apps.len())
                .filter(|&i| appcat::guess(&apps[i].0, &apps[i].1) == cat)
                .collect();
            v.sort_by_key(|&i| apps[i].0.to_lowercase());
            v
        }
    }
}

pub fn rank_apps(query: &str, names: &[String], limit: usize) -> Vec<usize> {
    search::rank(query.trim(), names, limit)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub pivot_x: f32,
}

/// Computes dock-safe window placement on `area` so Breeze Start always floats `gap_dp` cleanly
/// above Breeze Bar (using analytical dock height as a fallback if live `dock_rect` isn't cached yet),
/// supporting both centered (`align = 0`) and Start-button-aligned (`align = 1`) horizontal modes.
#[allow(clippy::too_many_arguments)]
pub fn place_above_dock(
    area: Area,
    dpi: f32,
    dock_rect: Option<(i32, i32, i32, i32)>,
    dock_fallback_h_px: Option<i32>,
    rail_h: i32,
    scale_pct: u8,
    gap_dp: u8,
    align: u8,
) -> Placement {
    let scale = (scale_pct.clamp(80, 125) as f32) / 100.0;
    let margin = (16.0 * dpi).round() as i32;
    let gap = (gap_dp.clamp(8, 48) as f32 * dpi).round() as i32;
    let top_safe = area.y + rail_h.max((8.0 * dpi).round() as i32) + (12.0 * dpi).round() as i32;

    let resolved_dock_top = dock_rect
        .map(|r| r.1)
        .filter(|&dy| dy > area.y + area.h / 2 && dy <= area.bottom())
        .or_else(|| dock_fallback_h_px.map(|dh| area.bottom() - dh));

    let bottom_limit = match resolved_dock_top {
        Some(dy) => dy - gap,
        None => area.bottom() - (22.0 * dpi).round() as i32,
    };

    let avail_w = (area.w - 2 * margin).max(360);
    let avail_h = (bottom_limit - top_safe).max(320);
    let w = ((644.0 * dpi * scale).round() as i32).min(avail_w);
    let h = ((508.0 * dpi * scale).round() as i32).min(avail_h);

    let (x, pivot_x) = if align == 1 {
        if let Some((dl, _, _, _)) = dock_rect {
            let lx = dl.clamp(area.x + margin, (area.right() - w - margin).max(area.x + margin));
            let px = ((dl + (28.0 * dpi) as i32) - lx).clamp(24, w - 24) as f32;
            (lx, px)
        } else {
            (area.x + margin, (36.0 * dpi).min(w as f32 / 2.0))
        }
    } else {
        (area.x + (area.w - w) / 2, w as f32 / 2.0)
    };
    let y = (bottom_limit - h).max(top_safe);
    Placement { x, y, w, h, pivot_x }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_overlaps_breeze_bar_even_with_fallback_or_reentrancy() {
        let area = Area { x: 0, y: 0, w: 1920, h: 1080 };
        let dock_rect = (366, 994, 1554, 1072);
        let p = place_above_dock(area, 1.0, Some(dock_rect), Some(86), 30, 100, 18, 0);
        assert!(p.y >= 42, "must stay below Upper Bar: y={}", p.y);
        assert!(p.y + p.h <= 994 - 18, "must float >= 18px above Breeze Bar: bottom={}", p.y + p.h);

        // Even if live dock_rect is None (e.g. before first layout), fallback keeps it above Breeze Bar!
        let p_fb = place_above_dock(area, 1.0, None, Some(86), 30, 100, 18, 0);
        assert!(p_fb.y + p_fb.h <= 1080 - 86 - 18);

        // Start-button aligned mode aligns left edge with Breeze Bar left edge:
        let p_left = place_above_dock(area, 1.0, Some(dock_rect), Some(86), 30, 100, 18, 1);
        assert_eq!(p_left.x, 366);
        assert!(p_left.pivot_x < p_left.w as f32 / 4.0);
    }

    #[test]
    fn pinned_prioritizes_dock_pins_and_deduplicates() {
        let apps = vec![
            ("Calculator".to_string(), "shell:AppsFolder\\calc".to_string()),
            ("Microsoft Edge".to_string(), "C:\\Program Files\\Edge\\msedge.exe".to_string()),
            ("Zalo".to_string(), "C:\\Users\\PC\\Zalo.exe".to_string()),
        ];
        let pins = vec!["c:/users/pc/zalo.exe".to_string(), "c:/users/pc/zalo.exe".to_string()];
        let res = filter_section(Section::Pinned, &apps, &pins, 12);
        assert_eq!(res[0], 2);
        assert_eq!(res.len(), 3);
    }
}
