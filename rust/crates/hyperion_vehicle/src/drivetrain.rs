//! Engine torque curve, 6-speed automatic gearbox, and wheel torque output.

/// Piecewise-linear engine torque curve defined by sorted `(rpm, torque_nm)` points.
#[derive(Debug, Clone, PartialEq)]
pub struct TorqueCurve {
    points: Vec<(f32, f32)>,
}

impl TorqueCurve {
    /// Creates a torque curve, sorting control points by RPM.
    pub fn new(mut points: Vec<(f32, f32)>) -> Self {
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self { points }
    }

    /// Evaluates interpolated torque in Newton-meters at the given RPM.
    pub fn sample(&self, rpm: f32) -> f32 {
        if self.points.is_empty() {
            return 0.0;
        }
        if rpm <= self.points[0].0 {
            return self.points[0].1;
        }
        for window in self.points.windows(2) {
            let (r0, t0) = window[0];
            let (r1, t1) = window[1];
            if rpm <= r1 {
                let span = (r1 - r0).max(1e-3);
                let u = (rpm - r0) / span;
                return t0 + u * (t1 - t0);
            }
        }
        self.points.last().map(|p| p.1).unwrap_or(0.0)
    }
}

impl Default for TorqueCurve {
    fn default() -> Self {
        Self::new(vec![
            (850.0, 190.0),
            (2000.0, 310.0),
            (3800.0, 420.0),
            (5600.0, 455.0),
            (6800.0, 390.0),
            (7400.0, 300.0),
        ])
    }
}

/// Configuration for a 6-speed automatic drivetrain with reverse gear.
#[derive(Debug, Clone, PartialEq)]
pub struct DrivetrainParams {
    /// Engine torque curve.
    pub torque_curve: TorqueCurve,
    /// Forward gear ratios for gears 1 through 6.
    pub gear_ratios: [f32; 6],
    /// Reverse gear ratio (positive magnitude).
    pub reverse_ratio: f32,
    /// Differential final drive ratio.
    pub final_drive: f32,
    /// Mechanical transmission efficiency (`0.0..=1.0`).
    pub efficiency: f32,
    /// Idle engine speed in RPM.
    pub idle_rpm: f32,
    /// Rev limiter cut speed in RPM.
    pub redline_rpm: f32,
    /// Automatic upshift threshold in RPM.
    pub upshift_rpm: f32,
    /// Automatic downshift threshold in RPM.
    pub downshift_rpm: f32,
    /// Duration of torque cut during a gear shift in seconds.
    pub shift_duration_s: f32,
}

impl Default for DrivetrainParams {
    fn default() -> Self {
        Self {
            torque_curve: TorqueCurve::default(),
            gear_ratios: [3.62, 2.19, 1.54, 1.18, 0.96, 0.78],
            reverse_ratio: 3.30,
            final_drive: 3.42,
            efficiency: 0.88,
            idle_rpm: 850.0,
            redline_rpm: 7400.0,
            upshift_rpm: 6500.0,
            downshift_rpm: 2300.0,
            shift_duration_s: 0.16,
        }
    }
}

/// Runtime state of the vehicle drivetrain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrivetrainState {
    /// Active gear: `-1` = Reverse, `0` = Neutral, `1..=6` = Forward gears.
    pub gear: i8,
    /// Current engine speed in RPM.
    pub rpm: f32,
    /// Remaining shift torque-cut timer in seconds.
    pub shift_timer: f32,
    /// Output torque delivered at the driven wheels in Newton-meters.
    pub wheel_torque_nm: f32,
}

impl Default for DrivetrainState {
    fn default() -> Self {
        Self {
            gear: 1,
            rpm: 850.0,
            shift_timer: 0.0,
            wheel_torque_nm: 0.0,
        }
    }
}

impl DrivetrainState {
    /// Returns the signed effective gear ratio (`gear_ratio * final_drive`).
    pub fn effective_ratio(&self, params: &DrivetrainParams) -> f32 {
        match self.gear {
            -1 => -params.reverse_ratio * params.final_drive,
            1..=6 => params.gear_ratios[(self.gear - 1) as usize] * params.final_drive,
            _ => 0.0,
        }
    }

    /// Engages reverse (`-1`), neutral (`0`), or a specific forward gear (`1..=6`).
    pub fn shift_to(&mut self, gear: i8, params: &DrivetrainParams) {
        let clamped = gear.clamp(-1, 6);
        if clamped != self.gear {
            self.gear = clamped;
            self.shift_timer = params.shift_duration_s;
            self.wheel_torque_nm = 0.0;
        }
    }

    /// Advances engine RPM, automatic shifting, rev limiting, and wheel torque output.
    ///
    /// `throttle` is clamped to `0.0..=1.0`. `wheel_omega_rad_s` is the driven wheel angular velocity.
    pub fn step(
        &mut self,
        throttle: f32,
        wheel_omega_rad_s: f32,
        dt: f32,
        params: &DrivetrainParams,
    ) -> f32 {
        let throttle = throttle.clamp(0.0, 1.0);
        if dt <= 0.0 {
            return self.wheel_torque_nm;
        }

        if self.shift_timer > 0.0 {
            self.shift_timer = (self.shift_timer - dt).max(0.0);
        }

        let ratio = self.effective_ratio(params);
        let target_rpm = if self.gear == 0 {
            params.idle_rpm + throttle * (params.redline_rpm - params.idle_rpm)
        } else {
            let coupled = (wheel_omega_rad_s * ratio).abs() * (60.0 / std::f32::consts::TAU);
            coupled.max(params.idle_rpm)
        };

        // Smooth RPM tracking to avoid instantaneous numerical spikes.
        let alpha = (dt * 18.0).clamp(0.0, 1.0);
        self.rpm =
            (self.rpm + (target_rpm - self.rpm) * alpha).clamp(params.idle_rpm, params.redline_rpm);

        // Automatic shifting only in forward gears when no shift is in progress.
        if self.shift_timer <= 0.0 && self.gear >= 1 {
            if self.rpm >= params.upshift_rpm && self.gear < 6 {
                self.shift_to(self.gear + 1, params);
                return 0.0;
            } else if self.rpm <= params.downshift_rpm && self.gear > 1 {
                self.shift_to(self.gear - 1, params);
                return 0.0;
            }
        }

        if self.shift_timer > 0.0 || self.gear == 0 || self.rpm >= params.redline_rpm * 0.995 {
            self.wheel_torque_nm = 0.0;
            return 0.0;
        }

        let engine_torque = params.torque_curve.sample(self.rpm) * throttle;
        let wheel_torque = engine_torque * self.effective_ratio(params) * params.efficiency;
        self.wheel_torque_nm = wheel_torque;
        wheel_torque
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn torque_curve_interpolates_linearly() {
        let curve = TorqueCurve::new(vec![(1000.0, 200.0), (3000.0, 400.0)]);
        assert!((curve.sample(500.0) - 200.0).abs() < 1e-4);
        assert!((curve.sample(2000.0) - 300.0).abs() < 1e-4);
        assert!((curve.sample(4000.0) - 400.0).abs() < 1e-4);
    }

    #[test]
    fn auto_upshift_and_rpm_drop_continuity() {
        let params = DrivetrainParams::default();
        let mut dt_state = DrivetrainState::default();

        // Spin wheels fast enough in 1st gear to hit upshift RPM.
        let high_omega = 56.0;
        for _ in 0..30 {
            dt_state.step(1.0, high_omega, 1.0 / 60.0, &params);
        }
        assert!(dt_state.gear >= 2);
        // After shift timer finishes, torque resumes and RPM stays inside valid range.
        for _ in 0..20 {
            dt_state.step(1.0, high_omega, 1.0 / 60.0, &params);
        }
        assert!(dt_state.rpm >= params.idle_rpm && dt_state.rpm <= params.redline_rpm);
        assert!(dt_state.wheel_torque_nm > 0.0);
    }

    #[test]
    fn reverse_gear_produces_negative_torque() {
        let params = DrivetrainParams::default();
        let mut dt_state = DrivetrainState::default();
        dt_state.shift_to(-1, &params);
        for _ in 0..20 {
            dt_state.step(0.8, -10.0, 1.0 / 60.0, &params);
        }
        assert_eq!(dt_state.gear, -1);
        assert!(dt_state.wheel_torque_nm < 0.0);
    }
}
