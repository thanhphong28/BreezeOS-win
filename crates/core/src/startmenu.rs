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

/// Computes dock-safe window rectangle `(x, y, w, h)` on `area` so the Start Menu floats cleanly
/// `gap_px` above `dock_top_y` (never clipped or overlapping Breeze Bar or Upper Bar).
pub fn place_above_dock(
    area: Area,
    dpi: f32,
    dock_top_y: Option<i32>,
    rail_h: i32,
) -> (i32, i32, i32, i32) {
    let margin = (16.0 * dpi).round() as i32;
    let gap = (14.0 * dpi).round() as i32;
    let top_safe = area.y + rail_h.max((8.0 * dpi).round() as i32) + (12.0 * dpi).round() as i32;
    let bottom_limit = match dock_top_y {
        Some(dy) if dy > area.y + area.h / 2 && dy <= area.bottom() => dy - gap,
        _ => area.bottom() - (22.0 * dpi).round() as i32,
    };
    let avail_w = (area.w - 2 * margin).max(360);
    let avail_h = (bottom_limit - top_safe).max(320);
    let w = ((644.0 * dpi).round() as i32).min(avail_w);
    let h = ((508.0 * dpi).round() as i32).min(avail_h);
    let x = area.x + (area.w - w) / 2;
    let y = (bottom_limit - h).max(top_safe);
    (x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_overlaps_breeze_bar_or_upper_bar() {
        let area = Area { x: 0, y: 0, w: 1920, h: 1080 };
        let dock_top = 1004;
        let (_x, y, _w, h) = place_above_dock(area, 1.0, Some(dock_top), 30);
        assert!(y >= 42, "must stay below Upper Bar: y={y}");
        assert!(y + h <= dock_top - 14, "must float at least 14px above Breeze Bar: bottom={} dock_top={dock_top}", y + h);

        // High-DPI laptop (1920x1080 @ 150% -> dpi 1.5, tight vertical space):
        let (_x2, y2, _w2, h2) = place_above_dock(area, 1.5, Some(960), 45);
        assert!(y2 >= 45 + 18);
        assert!(y2 + h2 <= 960 - 21);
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
