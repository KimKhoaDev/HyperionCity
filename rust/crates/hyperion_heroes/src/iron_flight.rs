//! 6-DOF Iron-suit flight physics with hover PID damping and supersonic drag equilibrium.

use crate::Vec3;

/// Active propulsion flight regime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FlightMode {
    #[default]
    Ground,
    Hover,
    Cruise,
    Supersonic,
}

/// Tuning parameters for repulsor-assisted flight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IronFlightParams {
    pub gravity: f32,
    /// Proportional altitude hold gain during hover (1/s^2).
    pub hover_kp: f32,
    /// Derivative vertical damping gain during hover (1/s).
    pub hover_kd: f32,
    /// Standard cruise thrust acceleration (m/s^2).
    pub cruise_thrust: f32,
    /// Afterburner supersonic thrust acceleration (m/s^2).
    pub supersonic_thrust: f32,
    /// Quadratic aerodynamic drag coefficient (`c_d`).
    pub quadratic_drag: f32,
    /// Linear low-speed damping coefficient.
    pub linear_drag: f32,
    /// Cruise speed cap (m/s).
    pub max_cruise_speed: f32,
    /// Supersonic speed cap (m/s).
    pub max_supersonic_speed: f32,
    /// Attitude (pitch/roll) exponential smoothing rate (1/s).
    pub attitude_smooth_rate: f32,
}

impl Default for IronFlightParams {
    fn default() -> Self {
        Self {
            gravity: 9.81,
            hover_kp: 6.5,
            hover_kd: 4.8,
            cruise_thrust: 38.0,
            supersonic_thrust: 88.0,
            quadratic_drag: 0.006,
            linear_drag: 0.55,
            max_cruise_speed: 55.0,
            max_supersonic_speed: 125.0,
            attitude_smooth_rate: 8.0,
        }
    }
}

/// Runtime state of the Iron-suit flight controller.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IronFlightState {
    pub position: Vec3,
    pub velocity: Vec3,
    pub target_altitude: f32,
    pub pitch_rad: f32,
    pub roll_rad: f32,
    pub mode: FlightMode,
    /// Normalized reactor energy draw (`0.0..=1.0`).
    pub energy_draw: f32,
}

/// Advances the 6-DOF flight simulation by `dt` seconds.
pub fn step_flight(
    state: &mut IronFlightState,
    input_forward: f32,
    input_strafe: f32,
    input_vertical: f32,
    boost: bool,
    dt: f32,
    params: &IronFlightParams,
) {
    if dt <= 0.0 {
        return;
    }

    let fwd = input_forward.clamp(-1.0, 1.0);
    let strafe = input_strafe.clamp(-1.0, 1.0);
    let vert = input_vertical.clamp(-1.0, 1.0);
    let planar_mag = (fwd * fwd + strafe * strafe).sqrt();

    let mode = if boost && planar_mag > 0.2 {
        FlightMode::Supersonic
    } else if planar_mag > 0.1 || vert.abs() > 0.1 {
        FlightMode::Cruise
    } else if state.position.y > 0.2 || state.target_altitude > 0.2 {
        FlightMode::Hover
    } else {
        FlightMode::Ground
    };
    state.mode = mode;

    // Horizontal thrust in world space (-Z forward, +X strafe right).
    let thrust_accel = match mode {
        FlightMode::Supersonic => params.supersonic_thrust,
        FlightMode::Cruise => params.cruise_thrust,
        FlightMode::Hover => params.cruise_thrust * 0.45,
        FlightMode::Ground => 0.0,
    };

    let dir_norm = if planar_mag > 1.0 { planar_mag } else { 1.0 };
    let mut ax = (strafe / dir_norm) * thrust_accel;
    let mut az = (-fwd / dir_norm) * thrust_accel;

    // Vertical control: PID altitude hold during Hover, direct climb/descend otherwise.
    let mut ay =
        if matches!(mode, FlightMode::Hover) || (vert.abs() < 0.05 && mode != FlightMode::Ground) {
            let alt_err = state.target_altitude - state.position.y;
            params.hover_kp * alt_err - params.hover_kd * state.velocity.y
        } else if mode == FlightMode::Ground {
            0.0
        } else {
            // Update desired hover altitude as the pilot climbs/dives.
            state.target_altitude = (state.position.y + vert * 4.0).max(0.0);
            vert * thrust_accel * 0.75
        };

    // Aerodynamic drag: linear + quadratic.
    let speed = state.velocity.length();
    if speed > 1e-4 {
        let drag_coeff = params.linear_drag + params.quadratic_drag * speed;
        ax -= state.velocity.x * drag_coeff;
        ay -= state.velocity.y * drag_coeff;
        az -= state.velocity.z * drag_coeff;
    }

    // Integrate velocity & enforce mode speed ceiling.
    state.velocity.x += ax * dt;
    state.velocity.y += ay * dt;
    state.velocity.z += az * dt;

    let speed_cap = match mode {
        FlightMode::Supersonic => params.max_supersonic_speed,
        _ => params.max_cruise_speed,
    };
    let new_speed = state.velocity.length();
    if new_speed > speed_cap {
        state.velocity = state.velocity.scale(speed_cap / new_speed);
    }

    // Integrate position (keep above ground plane y = 0).
    state.position = state.position.add(state.velocity.scale(dt));
    if state.position.y < 0.0 {
        state.position.y = 0.0;
        if state.velocity.y < 0.0 {
            state.velocity.y = 0.0;
        }
    }

    // Smooth bank/pitch attitude toward commanded flight inputs.
    let target_pitch = match mode {
        FlightMode::Supersonic => -0.65 * fwd,
        FlightMode::Cruise => -0.35 * fwd + 0.2 * vert,
        _ => 0.0,
    };
    let target_roll = -0.55 * strafe;
    let blend = (params.attitude_smooth_rate * dt).clamp(0.0, 1.0);
    state.pitch_rad += (target_pitch - state.pitch_rad) * blend;
    state.roll_rad += (target_roll - state.roll_rad) * blend;

    state.energy_draw = match mode {
        FlightMode::Ground => 0.0,
        FlightMode::Hover => 0.22,
        FlightMode::Cruise => 0.48,
        FlightMode::Supersonic => 0.95,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_stabilizes_near_target_altitude() {
        let params = IronFlightParams::default();
        let mut state = IronFlightState {
            position: Vec3::new(0.0, 12.0, 0.0),
            velocity: Vec3::new(0.0, -3.5, 0.0),
            target_altitude: 20.0,
            ..Default::default()
        };

        for _ in 0..360 {
            step_flight(&mut state, 0.0, 0.0, 0.0, false, 1.0 / 60.0, &params);
        }

        assert_eq!(state.mode, FlightMode::Hover);
        assert!((state.position.y - 20.0).abs() < 0.5);
        assert!(state.velocity.y.abs() < 0.5);
    }

    #[test]
    fn supersonic_reaches_high_drag_equilibrium() {
        let params = IronFlightParams::default();
        let mut state = IronFlightState {
            position: Vec3::new(0.0, 50.0, 0.0),
            target_altitude: 50.0,
            ..Default::default()
        };

        for _ in 0..600 {
            step_flight(&mut state, 1.0, 0.0, 0.0, true, 1.0 / 60.0, &params);
        }

        assert_eq!(state.mode, FlightMode::Supersonic);
        let speed = state.velocity.length();
        assert!(speed > 60.0);
        assert!(speed <= params.max_supersonic_speed + 1e-3);
        assert!(state.pitch_rad < -0.5);
        assert!(state.energy_draw > 0.9);
    }
}
