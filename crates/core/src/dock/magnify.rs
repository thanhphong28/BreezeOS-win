//! Elastic-band dock magnification (ported from Muelle, MIT license).
//!
//! Uses a closed-form cosine-bump integral so icons never overlap, total width
//! stays constant across the interior, and growth splits equally left/right.

use std::f32::consts::PI;

use super::layout::{Layout, Metrics, Placed, Slot};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Magnifier {
    pub range: f32,
    pub max_scale: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Magnified {
    pub left: f32,
    pub right: f32,
    pub cells: Vec<Placed>,
}

/// Smooth bump: 1 at `u = 0`, 0 for `|u| >= 1`, zero derivative at both ends.
fn falloff(u: f32) -> f32 {
    if u.abs() >= 1.0 {
        0.0
    } else {
        0.5 * (1.0 + (PI * u).cos())
    }
}

/// Antiderivative of `falloff` normalized to `[-0.5, 0.5]`.
fn falloff_integral(u: f32) -> f32 {
    if u <= -1.0 {
        -0.5
    } else if u >= 1.0 {
        0.5
    } else {
        0.5 * u + (PI * u).sin() / (2.0 * PI)
    }
}

/// Computes magnified dock cells in window coordinates, centered around `base` (resting layout).
///
/// `cursor_x` is in the same coordinate space as `base.cells[i].x`.
/// `amount` in `[0.0, 1.0]` smoothly blends entry/exit on a single spring.
#[must_use]
pub fn magnify(
    slots: &[Slot],
    base: &Layout,
    pad_side: f32,
    cursor_x: f32,
    amount: f32,
    m: &Metrics,
) -> Magnified {
    let base_left = base
        .cells
        .first()
        .map_or(0.0, |c| c.x - pad_side);
    let base_right = base
        .cells
        .last()
        .map_or(base.total + 2.0 * pad_side, |c| c.x + c.w + pad_side);

    let gain = (m.max_scale - 1.0).max(0.0) * amount.clamp(0.0, 1.0);
    if gain <= 1e-5 || base.cells.is_empty() || m.reach <= 1.0 {
        return Magnified {
            left: base_left,
            right: base_right,
            cells: base.cells.clone(),
        };
    }

    // Muelle's elastic band: range = 3 icons on each side, scaled cleanly from Metrics::reach.
    let range = m.reach.max(m.icon * 1.5);
    let warp = |x: f32| -> f32 {
        x + gain * range * falloff_integral((x - cursor_x) / range)
    };
    let anchor = warp(base_left) - base_left + warp(base_right) - base_right;
    let map = |x: f32| -> f32 { warp(x) - 0.5 * anchor };

    let left = map(base_left);
    let right = map(base_right);

    let cells = slots
        .iter()
        .zip(&base.cells)
        .map(|(&slot, cell)| {
            let center_rest = cell.x + cell.w * 0.5;
            let center = map(center_rest);
            match slot {
                Slot::Item => {
                    let scale = 1.0 + gain * falloff((center_rest - cursor_x) / range);
                    let w = m.icon * scale;
                    Placed {
                        x: center - w * 0.5,
                        w,
                        scale,
                    }
                }
                Slot::Separator => Placed {
                    x: center - cell.w * 0.5,
                    w: cell.w,
                    scale: 1.0,
                },
            }
        })
        .collect();

    Magnified { left, right, cells }
}

/// Hit-test against a magnified frame, matching Muelle's half-gap tolerance.
#[must_use]
pub fn hit_magnified(slots: &[Slot], cells: &[Placed], x: f32, gap: f32) -> Option<usize> {
    let half = gap * 0.5;
    for (i, c) in cells.iter().enumerate() {
        if slots.get(i) == Some(&Slot::Item) && x >= c.x - half && x <= c.x + c.w + half {
            return Some(i);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::layout::layout;

    fn metrics() -> Metrics {
        Metrics::custom(48.0, 8.0, 1.84, 1.0)
    }

    #[test]
    fn zero_amount_matches_resting_layout_exactly() {
        let slots = vec![Slot::Item; 10];
        let m = metrics();
        let base = layout(&slots, None, 1200.0, &m);
        let mag = magnify(&slots, &base, 10.0, 600.0, 0.0, &m);
        assert_eq!(mag.cells, base.cells);
        assert!((mag.left - (base.cells[0].x - 10.0)).abs() < 1e-3);
        assert!((mag.right - (base.cells[9].x + base.cells[9].w + 10.0)).abs() < 1e-3);
    }

    #[test]
    fn icons_never_overlap_and_growth_is_symmetric() {
        let slots = vec![
            Slot::Item, Slot::Item, Slot::Separator, Slot::Item, Slot::Item,
            Slot::Item, Slot::Item, Slot::Item, Slot::Item, Slot::Item,
            Slot::Separator, Slot::Item,
        ];
        let m = metrics();
        let base = layout(&slots, None, 1600.0, &m);
        let rest_left = base.cells[0].x - 10.0;
        let rest_right = base.cells.last().unwrap().x + base.cells.last().unwrap().w + 10.0;
        for step in 0..=40 {
            let cx = rest_left + (rest_right - rest_left) * (step as f32 / 40.0);
            let mag = magnify(&slots, &base, 10.0, cx, 1.0, &m);
            let grow_left = rest_left - mag.left;
            let grow_right = mag.right - rest_right;
            assert!((grow_left - grow_right).abs() < 0.02, "asymmetric growth at cx={cx}");
            for pair in mag.cells.windows(2) {
                assert!(pair[1].x >= pair[0].x + pair[0].w - 0.02, "overlap at cx={cx}");
            }
        }
    }

    #[test]
    fn separators_never_scale() {
        let slots = [Slot::Item, Slot::Separator, Slot::Item];
        let m = metrics();
        let base = layout(&slots, None, 800.0, &m);
        let sep_cx = base.cells[1].x + base.cells[1].w * 0.5;
        let mag = magnify(&slots, &base, 10.0, sep_cx, 1.0, &m);
        assert_eq!(mag.cells[1].scale, 1.0);
        assert_eq!(mag.cells[1].w, m.separator);
    }
}
