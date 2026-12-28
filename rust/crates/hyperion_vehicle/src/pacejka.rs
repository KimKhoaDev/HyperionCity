//! Pacejka Magic Formula tire model with combined slip friction-circle clamping.

/// Road surface classification affecting peak tire grip and curve shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SurfaceType {
    /// Dry tarmac with high peak grip.
    #[default]
    DryAsphalt,
    /// Wet tarmac with reduced peak friction.
    WetAsphalt,
    /// Loose gravel or dirt with softer peak build-up.
    Dirt,
}

impl SurfaceType {
    /// Returns the peak friction multiplier (`mu`) relative to dry baseline.
    pub fn mu(self) -> f32 {
        match self {
            Self::DryAsphalt => 1.05,
            Self::WetAsphalt => 0.72,
            Self::Dirt => 0.60,
        }
    }

    /// Returns default Pacejka Magic Formula coefficients for this surface.
    pub fn default_pacejka_params(self) -> PacejkaParams {
        match self {
            Self::DryAsphalt => PacejkaParams {
                b: 10.0,
                c: 1.9,
                d: 1.05,
                e: 0.97,
            },
            Self::WetAsphalt => PacejkaParams {
                b: 12.0,
                c: 2.0,
                d: 0.72,
                e: 1.0,
            },
            Self::Dirt => PacejkaParams {
                b: 6.5,
                c: 1.65,
                d: 0.60,
                e: 0.75,
            },
        }
    }
}

/// Pacejka Magic Formula coefficients (`B`, `C`, `D`, `E`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PacejkaParams {
    /// Stiffness factor.
    pub b: f32,
    /// Shape factor.
    pub c: f32,
    /// Peak factor (normalized friction coefficient).
    pub d: f32,
    /// Curvature factor.
    pub e: f32,
}

impl Default for PacejkaParams {
    fn default() -> Self {
        SurfaceType::DryAsphalt.default_pacejka_params()
    }
}

/// Evaluates the scalar Pacejka Magic Formula:
/// `D * sin(C * atan(B * x - E * (B * x - atan(B * x))))`.
pub fn pacejka_force(slip: f32, params: &PacejkaParams) -> f32 {
    if !slip.is_finite() {
        return 0.0;
    }
    let bx = params.b * slip;
    let inner = bx - params.e * (bx - bx.atan());
    params.d * (params.c * inner.atan()).sin()
}

/// Combined longitudinal and lateral tire force output in Newtons.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CombinedTireForce {
    /// Longitudinal force along the wheel heading (+forward, -braking) in Newtons.
    pub longitudinal: f32,
    /// Lateral cornering force perpendicular to the wheel heading in Newtons.
    pub lateral: f32,
    /// Input longitudinal slip ratio.
    pub slip_ratio: f32,
    /// Input lateral slip angle in radians.
    pub slip_angle: f32,
    /// `true` when combined force hit the friction-circle limit (`load_n * mu`).
    pub saturated: bool,
}

/// Computes combined longitudinal and lateral tire forces clamped to the friction circle.
pub fn compute_combined_tire_force(
    load_n: f32,
    slip_ratio: f32,
    slip_angle_rad: f32,
    surface: SurfaceType,
    params: &PacejkaParams,
) -> CombinedTireForce {
    let safe_load = load_n.max(0.0);
    if safe_load <= 1e-4 {
        return CombinedTireForce {
            longitudinal: 0.0,
            lateral: 0.0,
            slip_ratio,
            slip_angle: slip_angle_rad,
            saturated: false,
        };
    }

    let mu = surface.mu();
    // Scale normalized Magic Formula curve by normal load and surface peak ratio.
    let d_scale = if params.d.abs() > 1e-5 {
        mu / params.d
    } else {
        0.0
    };
    let fx_raw = pacejka_force(slip_ratio, params) * safe_load * d_scale;
    // Lateral force opposes positive slip angle.
    let fy_raw = -pacejka_force(slip_angle_rad, params) * safe_load * d_scale;

    let max_force = safe_load * mu;
    let mag = (fx_raw * fx_raw + fy_raw * fy_raw).sqrt();

    if mag > max_force && mag > 1e-5 {
        let scale = max_force / mag;
        CombinedTireForce {
            longitudinal: fx_raw * scale,
            lateral: fy_raw * scale,
            slip_ratio,
            slip_angle: slip_angle_rad,
            saturated: true,
        }
    } else {
        CombinedTireForce {
            longitudinal: fx_raw,
            lateral: fy_raw,
            slip_ratio,
            slip_angle: slip_angle_rad,
            saturated: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pacejka_is_odd_symmetric_and_peaks_at_d() {
        let params = SurfaceType::DryAsphalt.default_pacejka_params();
        let f_pos = pacejka_force(0.12, &params);
        let f_neg = pacejka_force(-0.12, &params);
        assert!((f_pos + f_neg).abs() < 1e-5);
        assert!(f_pos > 0.0);
        assert!(pacejka_force(0.0, &params).abs() < 1e-6);

        let mut peak = 0.0f32;
        for i in 0..200 {
            let s = i as f32 * 0.005;
            peak = peak.max(pacejka_force(s, &params));
        }
        assert!((peak - params.d).abs() < 0.02);
    }

    #[test]
    fn wet_has_lower_grip_than_dry_and_friction_circle_clamps() {
        let load = 4000.0;
        let dry_params = SurfaceType::DryAsphalt.default_pacejka_params();
        let wet_params = SurfaceType::WetAsphalt.default_pacejka_params();

        let dry =
            compute_combined_tire_force(load, 0.12, 0.0, SurfaceType::DryAsphalt, &dry_params);
        let wet =
            compute_combined_tire_force(load, 0.12, 0.0, SurfaceType::WetAsphalt, &wet_params);
        assert!(wet.longitudinal < dry.longitudinal);

        let combined =
            compute_combined_tire_force(load, 0.25, 0.25, SurfaceType::DryAsphalt, &dry_params);
        let mag = (combined.longitudinal.powi(2) + combined.lateral.powi(2)).sqrt();
        let limit = load * SurfaceType::DryAsphalt.mu();
        assert!(combined.saturated);
        assert!(mag <= limit + 1e-2);
    }
}
