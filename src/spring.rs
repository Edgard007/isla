/// Semi-implicit Euler integrator for a damped spring.
///
/// Tune omega0 (natural frequency, rad/s) for snappiness and
/// zeta (damping ratio) for oscillation: 1.0 = no overshoot.
#[derive(Debug, Clone)]
pub struct Spring {
    pub omega0: f32,
    pub zeta: f32,
    pub x: f32,
    pub v: f32,
}

impl Spring {
    pub fn new(omega0: f32, zeta: f32) -> Self {
        Self {
            omega0,
            zeta,
            x: 0.0,
            v: 0.0,
        }
    }

    /// Advance by `dt` seconds toward `target`.
    pub fn step(&mut self, target: f32, dt: f32) {
        let k = self.omega0 * self.omega0;
        let c = 2.0 * self.zeta * self.omega0;
        let a = -k * (self.x - target) - c * self.v;
        self.v += a * dt;
        self.x += self.v * dt;
    }

    pub fn is_settled(&self, target: f32) -> bool {
        (self.x - target).abs() < 0.001 && self.v.abs() < 0.001
    }

    pub fn snap(&mut self, x: f32) {
        self.x = x;
        self.v = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_reaches_target_in_one_second() {
        let mut s = Spring::new(12.0, 1.0);
        for _ in 0..60 {
            s.step(1.0, 1.0 / 60.0);
        }
        assert!(s.x > 0.99, "expected x > 0.99, got {}", s.x);
    }

    #[test]
    fn spring_snap_clears_velocity() {
        let mut s = Spring::new(10.0, 1.0);
        s.v = 999.0;
        s.snap(0.5);
        assert_eq!(s.x, 0.5);
        assert_eq!(s.v, 0.0);
    }

    #[test]
    fn spring_is_settled_at_target() {
        let mut s = Spring::new(12.0, 1.0);
        s.snap(1.0);
        assert!(s.is_settled(1.0));
    }
}
