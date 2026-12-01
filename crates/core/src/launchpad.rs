use crate::search;
use crate::startmenu::normalize_key;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridMetrics {
    pub cols: usize,
    pub rows: usize,
    pub per_page: usize,
    pub pad_x: f32,
    pub grid_top: f32,
    pub grid_h: f32,
    pub cell_w: f32,
    pub cell_h: f32,
    pub dots_cy: f32,
    pub search_y: f32,
    pub search_h: f32,
}

/// Computes macOS Launchpad-style fullscreen grid metrics that adapt cleanly across resolutions
/// and DPI scales while keeping generous breathing room above `dock_top_local`.
pub fn compute_grid(screen_w: f32, screen_h: f32, dpi: f32, icon_dp: u8, dock_top_local: f32) -> GridMetrics {
    let icon_px = icon_dp.clamp(52, 92) as f32 * dpi;
    let search_y = (36.0 * dpi).max(screen_h * 0.036);
    let search_h = 38.0 * dpi;
    let grid_top = search_y + search_h + (28.0 * dpi).max(screen_h * 0.032);
    let dots_cy = (dock_top_local - 24.0 * dpi).min(screen_h - 32.0 * dpi);
    let grid_bot = (dots_cy - 22.0 * dpi).max(grid_top + 220.0 * dpi);
    let grid_h = (grid_bot - grid_top).max(200.0 * dpi);

    let pad_x = (screen_w * 0.105).max(56.0 * dpi);
    let usable_w = (screen_w - 2.0 * pad_x).max(320.0 * dpi);

    let min_cell_w = icon_px + 68.0 * dpi;
    let cols = ((usable_w / min_cell_w).floor() as usize).clamp(5, 8);
    let min_cell_h = icon_px + 46.0 * dpi;
    let rows = ((grid_h / min_cell_h).floor() as usize).clamp(3, 5);

    let cell_w = usable_w / cols as f32;
    let cell_h = grid_h / rows as f32;
    GridMetrics {
        cols,
        rows,
        per_page: cols * rows,
        pad_x,
        grid_top,
        grid_h,
        cell_w,
        cell_h,
        dots_cy,
        search_y,
        search_h,
    }
}

/// Orders all installed apps `(name, path)` so user-pinned apps appear first (matching Image 1's
/// curated first row), followed by all remaining installed apps sorted alphabetically without duplicates.
pub fn order_all_apps(apps: &[(String, String)], pin_paths: &[String]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for p in pin_paths {
        let want = normalize_key(p);
        if want.is_empty() {
            continue;
        }
        let found = apps.iter().position(|(_, ap)| normalize_key(ap) == want).or_else(|| {
            let stem = want.rsplit('\\').next().unwrap_or("").trim_end_matches(".exe");
            (!stem.is_empty() && stem.len() >= 3)
                .then(|| {
                    apps.iter().position(|(n, ap)| {
                        normalize_key(ap).ends_with(&format!("\\{stem}.exe")) || n.to_lowercase() == stem
                    })
                })
                .flatten()
        });
        if let Some(i) = found {
            if !out.contains(&i) {
                out.push(i);
            }
        }
    }
    let mut rest: Vec<usize> = (0..apps.len()).filter(|i| !out.contains(i)).collect();
    rest.sort_by_key(|&i| apps[i].0.to_lowercase());
    out.extend(rest);
    out
}

pub fn filter_apps(query: &str, apps: &[(String, String)], ordered: &[usize]) -> Vec<usize> {
    let q = query.trim();
    if q.is_empty() {
        return ordered.to_vec();
    }
    let names: Vec<String> = apps.iter().map(|(n, _)| n.clone()).collect();
    search::rank(q, &names, apps.len().max(1))
}

pub fn page_count(total_items: usize, per_page: usize) -> usize {
    if total_items == 0 {
        1
    } else {
        total_items.div_ceil(per_page.max(1))
    }
}

pub fn page_slice(total_items: usize, page: usize, per_page: usize) -> std::ops::Range<usize> {
    let pp = per_page.max(1);
    let start = (page * pp).min(total_items);
    let end = (start + pp).min(total_items);
    start..end
}

pub fn rubber_band_x(raw_x: f32, min_x: f32, max_x: f32) -> f32 {
    if raw_x > max_x {
        max_x + (raw_x - max_x) * 0.28
    } else if raw_x < min_x {
        min_x + (raw_x - min_x) * 0.28
    } else {
        raw_x
    }
}

pub fn resolve_drag_page(cur_page: usize, pages: usize, dx: f32, vx: f32, width: f32, dpi: f32) -> usize {
    if pages <= 1 {
        return 0;
    }
    let last = pages - 1;
    if dx < -width * 0.14 || (dx < -18.0 * dpi && vx < -300.0 * dpi) {
        (cur_page + 1).min(last)
    } else if dx > width * 0.14 || (dx > 18.0 * dpi && vx > 300.0 * dpi) {
        cur_page.saturating_sub(1)
    } else {
        cur_page.min(last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_1080p_fits_clean_8x5_or_7x5_grid_above_dock() {
        let m = compute_grid(1920.0, 1080.0, 1.0, 68, 994.0);
        assert!((7..=8).contains(&m.cols), "cols={}", m.cols);
        assert!((4..=5).contains(&m.rows), "rows={}", m.rows);
        assert!(m.grid_top + m.grid_h < m.dots_cy - 16.0);
        assert!(m.dots_cy < 994.0 - 16.0);
    }

    #[test]
    fn orders_pins_first_and_paginates_all_apps() {
        let apps: Vec<(String, String)> = (0..45)
            .map(|i| (format!("App {i:02}"), format!("C:\\Apps\\app{i}.exe")))
            .collect();
        let pins = vec!["c:/apps/app42.exe".to_string()];
        let ordered = order_all_apps(&apps, &pins);
        assert_eq!(ordered[0], 42);
        assert_eq!(ordered.len(), 45);
        assert_eq!(page_count(ordered.len(), 40), 2);
        assert_eq!(page_slice(ordered.len(), 0, 40), 0..40);
        assert_eq!(page_slice(ordered.len(), 1, 40), 40..45);
    }

    #[test]
    fn rubber_band_and_drag_flick_paging_match_macos_feel() {
        assert!((rubber_band_x(100.0, -1920.0, 0.0) - 28.0).abs() < 0.01);
        assert!((rubber_band_x(-2020.0, -1920.0, 0.0) - (-1948.0)).abs() < 0.01);
        assert_eq!(resolve_drag_page(0, 4, -320.0, 0.0, 1920.0, 1.0), 1);
        assert_eq!(resolve_drag_page(0, 4, -40.0, -520.0, 1920.0, 1.0), 1);
        assert_eq!(resolve_drag_page(0, 4, 400.0, 600.0, 1920.0, 1.0), 0);
        assert_eq!(resolve_drag_page(2, 4, 40.0, 480.0, 1920.0, 1.0), 1);
        assert_eq!(resolve_drag_page(2, 4, -40.0, 0.0, 1920.0, 1.0), 2);
    }
}
