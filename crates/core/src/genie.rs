//! macOS-style Genie minimize/restore funnel math (ported from Muelle, MIT license).
//!
//! Two overlapping phases:
//! 1. `bend(t)` (`0.0..=0.40`): window sides curve smoothly along a cosine funnel
//!    into the Dock slot edges.
//! 2. `slide(t)` (`0.20..=1.00`): horizontal strips slide down into the slot and
//!    vanish cleanly past `slot.bottom`.

use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edges {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Genie {
    pub window: Edges,
    pub slot: Edges,
}

/// Duration constants matching Muelle's crisp macOS Genie feel.
pub const MINIMIZE_MS: u32 = 380;
pub const RESTORE_MS: u32 = 350;
pub const SETTLE_MS: u32 = 180;
pub const KEYFRAMES: usize = 30;
pub const STRIP_ROWS: u32 = 3;
pub const MAX_STRIPS: u32 = 300;
pub const OVERLAP_ROWS: f32 = 1.0;

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Genie {
    /// How much the funnel walls have bent inward at normalized progress `t` in `[0, 1]`.
    #[must_use]
    pub fn bend(t: f32) -> f32 {
        ease(t / 0.4)
    }

    /// Fraction of the total vertical travel completed at normalized progress `t` in `[0, 1]`.
    #[must_use]
    pub fn slide(t: f32) -> f32 {
        ease((t - 0.2) / 0.8)
    }

    /// Left and right x-coordinates of a strip at vertical coordinate `y`.
    #[must_use]
    pub fn sides(&self, y: f32, bend: f32) -> (f32, f32) {
        let span = (self.slot.top - self.window.top).max(1.0);
        let u = ((y - self.window.top) / span).clamp(0.0, 1.0);
        let curve = 0.5 * (1.0 - (PI * u).cos()) * bend;
        (
            lerp(self.window.left, self.slot.left, curve),
            lerp(self.window.right, self.slot.right, curve),
        )
    }

    /// Evaluates `count` horizontal strips into `out` at normalized progress `t` (zero allocations).
    pub fn frame(&self, t: f32, count: usize, out: &mut Vec<Strip>) {
        out.clear();
        if count == 0 {
            return;
        }
        let bend = Self::bend(t);
        let travel = (self.slot.bottom - self.window.top).max(0.0);
        let shift = Self::slide(t) * travel;
        let row_h = (self.window.bottom - self.window.top) / count as f32;
        for i in 0..count {
            let y0 = self.window.top + i as f32 * row_h;
            let y1 = y0 + row_h;
            let top = y0 + shift;
            let bottom = (y1 + shift).min(self.slot.bottom);
            let height = (bottom - top).max(0.0);
            let mid = (top + bottom) * 0.5;
            let (left, right) = self.sides(mid, bend);
            out.push(Strip {
                x: left,
                y: top,
                width: (right - left).max(0.0),
                height,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_GENIE: Genie = Genie {
        window: Edges { left: 200.0, top: 100.0, right: 1000.0, bottom: 700.0 },
        slot: Edges { left: 900.0, top: 1010.0, right: 948.0, bottom: 1058.0 },
    };

    #[test]
    fn t0_matches_window_and_t1_vanishes_into_slot() {
        let mut strips = Vec::new();
        TEST_GENIE.frame(0.0, 60, &mut strips);
        assert!((strips[0].x - 200.0).abs() < 1e-3);
        assert!((strips[0].y - 100.0).abs() < 1e-3);
        assert!((strips[0].width - 800.0).abs() < 1e-3);
        assert!((strips[59].y + strips[59].height - 700.0).abs() < 1e-2);

        TEST_GENIE.frame(1.0, 60, &mut strips);
        for s in &strips {
            assert_eq!(s.height, 0.0);
        }
    }

    #[test]
    fn mid_flight_forms_monotonic_funnel_clipped_at_slot_bottom() {
        let mut strips = Vec::new();
        TEST_GENIE.frame(0.45, 60, &mut strips);
        assert!(strips[0].width > strips[30].width && strips[30].width > strips[59].width);
        for s in &strips {
            assert!(s.y + s.height <= TEST_GENIE.slot.bottom + 1e-3);
        }
    }

    #[test]
    fn bend_leads_slide_for_two_phase_feel() {
        assert!(Genie::bend(0.15) > 0.0);
        assert_eq!(Genie::slide(0.15), 0.0);
        assert_eq!(Genie::bend(0.40), 1.0);
        assert!(Genie::slide(0.60) > 0.4 && Genie::slide(0.60) < 0.6);
        assert_eq!(Genie::slide(1.0), 1.0);
    }
}
