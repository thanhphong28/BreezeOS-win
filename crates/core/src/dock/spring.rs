//! Analytical critically-damped spring (ported from Muelle, MIT license).
//!
//! Moves monotonically toward `target` without overshoot and is unconditionally
//! stable at any frame interval `dt`.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub omega: f32,
}

impl Spring {
    #[must_use]
    pub const fn new(value: f32, omega: f32) -> Self {
        Self {
            value,
            velocity: 0.0,
            target: value,
            omega,
        }
    }

    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        let x0 = self.value - self.target;
        let decay = (-self.omega * dt).exp();
        let coeff = self.velocity + self.omega * x0;

        self.value = self.target + (x0 + coeff * dt) * decay;
        self.velocity = (self.velocity - coeff * self.omega * dt) * decay;

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
        }
    }

    #[must_use]
    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.001 && self.velocity.abs() < 0.01
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_reaches_target_without_overshoot() {
        let mut s = Spring::new(0.0, 28.0);
        s.target = 1.0;
        for _ in 0..120 {
            s.step(1.0 / 60.0);
            assert!(s.value <= 1.0001, "overshoot: {}", s.value);
        }
        assert!(s.is_settled());
        assert_eq!(s.value, 1.0);
    }

    #[test]
    fn spring_is_stable_across_large_dt_spikes() {
        let mut s = Spring::new(0.0, 28.0);
        s.target = 1.0;
        s.step(0.5);
        assert!(s.value.is_finite() && (0.0..=1.0).contains(&s.value));
    }
}
