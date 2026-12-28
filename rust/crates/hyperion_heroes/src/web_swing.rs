//! Pendulum web-swinging physics with slack rope handling and release boosts.

use crate::Vec3;

/// Attached web line anchor point and fixed rope length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WebAnchor {
    pub position: Vec3,
    pub rope_length: f32,
}

/// Tuning parameters for pendulum web-swinging.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WebSwingParams {
    /// Downward gravitational acceleration (m/s^2).
    pub gravity: f32,
    /// Linear aerodynamic drag factor (1/s).
    pub air_drag: f32,
    /// Extra downward acceleration multiplier when diving to build swing speed.
    pub dive_accel_factor: f32,
    /// Tangential pump acceleration from directional player input (m/s^2).
    pub swing_pump_force: f32,
    /// Forward launch impulse added when releasing from a taut swing (m/s).
    pub release_forward_boost: f32,
    /// Upward launch impulse added when releasing (especially with jump pressed) (m/s).
    pub release_up_boost: f32,
    /// Maximum allowed swing/air speed (m/s).
    pub max_speed: f32,
}

impl Default for WebSwingParams {
    fn default() -> Self {
        Self {
            gravity: 24.0,
            air_drag: 0.08,
            dive_accel_factor: 1.55,
            swing_pump_force: 18.0,
            release_forward_boost: 6.5,
            release_up_boost: 7.5,
            max_speed: 58.0,
        }
    }
}

/// Dynamic state of the swinging character.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WebSwingState {
    pub position: Vec3,
    pub velocity: Vec3,
    pub anchor: Option<WebAnchor>,
    /// Normalized/scalar rope tension force magnitude (>= 0).
    pub tension: f32,
}

/// Advances the web pendulum simulation by `dt` seconds.
///
/// The rope constraint is enforced only when taut (`distance >= rope_length` and
/// radial velocity is outward), allowing natural slack arcs when rising inside the radius.
pub fn step_pendulum(
    state: &mut WebSwingState,
    move_input_dir: Vec3,
    diving: bool,
    dt: f32,
    params: &WebSwingParams,
) {
    if dt <= 0.0 {
        return;
    }

    // Apply gravity (amplified while diving to reward kinetic swing arcs).
    let g_scale = if diving {
        params.dive_accel_factor
    } else {
        1.0
    };
    state.velocity.y -= params.gravity * g_scale * dt;

    // Optional directional pumping along the horizontal plane.
    let input_n = move_input_dir.normalize();
    if input_n.length_sq() > 1e-6 {
        state.velocity = state
            .velocity
            .add(input_n.scale(params.swing_pump_force * dt));
    }

    // Light air drag.
    let drag = (1.0 - params.air_drag * dt).clamp(0.0, 1.0);
    state.velocity = state.velocity.scale(drag);

    // Clamp max speed.
    let spd = state.velocity.length();
    if spd > params.max_speed {
        state.velocity = state.velocity.scale(params.max_speed / spd);
    }

    // Integrate position.
    state.position = state.position.add(state.velocity.scale(dt));

    // Enforce taut rope constraint if attached.
    if let Some(anchor) = state.anchor {
        let to_player = state.position.sub(anchor.position);
        let dist = to_player.length();
        let radial_dir = to_player.normalize();
        let radial_vel = state.velocity.dot(radial_dir);

        if dist >= anchor.rope_length && radial_vel > 0.0 {
            // Pull position back onto the sphere of radius rope_length.
            state.position = anchor.position.add(radial_dir.scale(anchor.rope_length));
            // Remove outward radial velocity while preserving tangential momentum.
            state.velocity = state.velocity.sub(radial_dir.scale(radial_vel));

            let speed_sq = state.velocity.length_sq();
            let centripetal = speed_sq / anchor.rope_length.max(0.5);
            let grav_proj = (-params.gravity * radial_dir.y).max(0.0);
            state.tension = centripetal + grav_proj;
        } else {
            state.tension = 0.0;
        }
    } else {
        state.tension = 0.0;
    }
}

/// Detaches the active web line and applies a forward/upward launch boost.
///
/// Returns the resulting post-release velocity.
pub fn release_web_with_boost(
    state: &mut WebSwingState,
    jump_pressed: bool,
    params: &WebSwingParams,
) -> Vec3 {
    let had_anchor = state.anchor.take().is_some();
    state.tension = 0.0;

    if had_anchor {
        let horiz = Vec3::new(state.velocity.x, 0.0, state.velocity.z);
        let fwd_dir = horiz.normalize();
        if fwd_dir.length_sq() > 1e-6 {
            state.velocity = state
                .velocity
                .add(fwd_dir.scale(params.release_forward_boost));
        }
        let up_boost = if jump_pressed {
            params.release_up_boost
        } else {
            params.release_up_boost * 0.45
        };
        state.velocity.y += up_boost;

        let spd = state.velocity.length();
        if spd > params.max_speed {
            state.velocity = state.velocity.scale(params.max_speed / spd);
        }
    }

    state.velocity
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taut_rope_clamps_distance_and_preserves_tangential_momentum() {
        let params = WebSwingParams::default();
        let mut state = WebSwingState {
            position: Vec3::new(0.0, -20.0, 0.0),
            velocity: Vec3::new(15.0, -4.0, 0.0),
            anchor: Some(WebAnchor {
                position: Vec3::ZERO,
                rope_length: 20.0,
            }),
            tension: 0.0,
        };

        step_pendulum(&mut state, Vec3::ZERO, false, 1.0 / 60.0, &params);
        let dist = state.position.sub(Vec3::ZERO).length();
        assert!((dist - 20.0).abs() < 1e-3);
        assert!(state.tension > 0.0);
        // Tangential X velocity remains strong.
        assert!(state.velocity.x > 14.0);
    }

    #[test]
    fn slack_rope_has_zero_tension() {
        let params = WebSwingParams::default();
        let mut state = WebSwingState {
            position: Vec3::new(0.0, -10.0, 0.0),
            velocity: Vec3::new(5.0, 2.0, 0.0),
            anchor: Some(WebAnchor {
                position: Vec3::ZERO,
                rope_length: 25.0,
            }),
            tension: 10.0,
        };

        step_pendulum(&mut state, Vec3::ZERO, false, 1.0 / 60.0, &params);
        assert_eq!(state.tension, 0.0);
    }

    #[test]
    fn release_boost_increases_forward_and_upward_velocity() {
        let params = WebSwingParams::default();
        let mut state = WebSwingState {
            position: Vec3::new(10.0, -15.0, 0.0),
            velocity: Vec3::new(20.0, 1.0, 0.0),
            anchor: Some(WebAnchor {
                position: Vec3::ZERO,
                rope_length: 20.0,
            }),
            tension: 12.0,
        };

        let out = release_web_with_boost(&mut state, true, &params);
        assert!(state.anchor.is_none());
        assert_eq!(state.tension, 0.0);
        assert!(out.x > 25.0);
        assert!(out.y > 7.0);
    }
}
