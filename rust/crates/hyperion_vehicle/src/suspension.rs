//! Asymmetric bump/rebound suspension strut solver and anti-roll bar transfer.

/// Physical parameters for a single corner suspension strut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SuspensionParams {
    /// Uncompressed strut rest length in meters.
    pub rest_length: f32,
    /// Maximum allowable compression travel in meters.
    pub max_travel: f32,
    /// Linear spring stiffness `k` in N/m.
    pub spring_stiffness: f32,
    /// Damping coefficient during compression (bump) in N·s/m.
    pub bump_damping: f32,
    /// Damping coefficient during extension (rebound) in N·s/m.
    pub rebound_damping: f32,
    /// Anti-roll bar stiffness across an axle in N/m.
    pub anti_roll_stiffness: f32,
}

impl Default for SuspensionParams {
    fn default() -> Self {
        Self {
            rest_length: 0.55,
            max_travel: 0.28,
            spring_stiffness: 32_000.0,
            bump_damping: 3_800.0,
            rebound_damping: 5_200.0,
            anti_roll_stiffness: 14_000.0,
        }
    }
}

/// Persistent per-wheel suspension state across physics ticks.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WheelSuspensionState {
    /// Current compression in meters (`0.0..=max_travel`).
    pub compression: f32,
    /// Compression velocity in m/s (`> 0` = bump, `< 0` = rebound).
    pub compression_velocity: f32,
    /// Whether the tire is currently contacting the ground.
    pub grounded: bool,
}

/// Computed suspension force output for a single physics step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SuspensionOutput {
    /// Upward spring + damper force in Newtons (always `>= 0`).
    pub force: f32,
    /// Updated compression in meters.
    pub compression: f32,
    /// Updated compression velocity in m/s.
    pub compression_velocity: f32,
    /// Whether the wheel hit the ground within `rest_length`.
    pub grounded: bool,
}

/// Solves a single suspension strut using asymmetric bump/rebound damping.
///
/// `hit_distance` is the raycast distance from strut mount to ground contact.
/// Passing a value `>= params.rest_length` (or `None` encoded as `f32::INFINITY`)
/// yields an ungrounded strut with zero force.
pub fn solve_suspension_strut(
    hit_distance: f32,
    prev_compression: f32,
    dt: f32,
    params: &SuspensionParams,
) -> SuspensionOutput {
    if !hit_distance.is_finite() || hit_distance >= params.rest_length || dt <= 1e-6 {
        return SuspensionOutput {
            force: 0.0,
            compression: 0.0,
            compression_velocity: 0.0,
            grounded: false,
        };
    }

    let raw_compression = params.rest_length - hit_distance.max(0.0);
    let compression = raw_compression.clamp(0.0, params.max_travel);
    let compression_velocity = (compression - prev_compression) / dt;

    let spring_force = params.spring_stiffness * compression;
    let damper_coeff = if compression_velocity >= 0.0 {
        params.bump_damping
    } else {
        params.rebound_damping
    };
    let damper_force = damper_coeff * compression_velocity;

    // Tires cannot pull down on the road surface.
    let force = (spring_force + damper_force).max(0.0);

    SuspensionOutput {
        force,
        compression,
        compression_velocity,
        grounded: true,
    }
}

/// Computes equal-and-opposite anti-roll bar forces for an axle.
///
/// Returns `(left_force, right_force)` in Newtons.
pub fn compute_anti_roll_transfer(
    left_compression: f32,
    right_compression: f32,
    stiffness: f32,
) -> (f32, f32) {
    let diff = left_compression - right_compression;
    let transfer = diff * stiffness.max(0.0);
    (transfer, -transfer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ungrounded_returns_zero_force() {
        let params = SuspensionParams::default();
        let out = solve_suspension_strut(params.rest_length + 0.1, 0.1, 1.0 / 60.0, &params);
        assert!(!out.grounded);
        assert_eq!(out.force, 0.0);
        assert_eq!(out.compression, 0.0);
    }

    #[test]
    fn asymmetric_bump_and_rebound_damping() {
        let params = SuspensionParams::default();
        let dt = 1.0 / 60.0;

        // Compressing into compression=0.15 from 0.14 (bump, +0.6 m/s).
        let bump = solve_suspension_strut(params.rest_length - 0.15, 0.14, dt, &params);
        // Extending into compression=0.15 from 0.16 (rebound, -0.6 m/s).
        let rebound = solve_suspension_strut(params.rest_length - 0.15, 0.16, dt, &params);

        let spring_only = params.spring_stiffness * 0.15;
        let bump_delta = (bump.force - spring_only).abs();
        let rebound_delta = (spring_only - rebound.force).abs();

        assert!(bump.force > spring_only);
        assert!(rebound.force < spring_only && rebound.force > 0.0);
        assert!(rebound_delta > bump_delta);

        // Extreme rebound clamps total force to zero (tire cannot pull road).
        let extreme_rebound = solve_suspension_strut(params.rest_length - 0.15, 0.25, dt, &params);
        assert_eq!(extreme_rebound.force, 0.0);
    }

    #[test]
    fn anti_roll_forces_are_equal_and_opposite() {
        let (fl, fr) = compute_anti_roll_transfer(0.20, 0.05, 10_000.0);
        assert!((fl + fr).abs() < 1e-4);
        assert!(fl > 0.0);
        assert!(fr < 0.0);
    }
}
