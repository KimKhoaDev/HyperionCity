//! Lightweight RVO-inspired local collision avoidance for NPCs and vehicles.

/// 2D horizontal agent representation for local steering avoidance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Agent2D {
    pub id: u32,
    pub x: f32,
    pub z: f32,
    pub vx: f32,
    pub vz: f32,
    pub radius: f32,
    pub is_vehicle: bool,
}

/// Computes a collision-avoiding `(vx, vz)` velocity near `pref_vx, pref_vz`.
///
/// Uses predictive time-to-collision sampling around the preferred velocity plus
/// soft positional separation. Moving vehicles receive stronger avoidance weight
/// so pedestrians yield cleanly out of traffic lanes.
pub fn compute_rvo_velocity(
    agent: &Agent2D,
    pref_vx: f32,
    pref_vz: f32,
    max_speed: f32,
    neighbors: &[Agent2D],
    time_horizon: f32,
) -> (f32, f32) {
    let max_speed = max_speed.max(0.0);
    if max_speed <= 1e-4 {
        return (0.0, 0.0);
    }
    let horizon = time_horizon.max(0.2);

    let (mut pvx, mut pvz) = clamp_vec2(pref_vx, pref_vz, max_speed);

    // Apply soft positional separation if already overlapping or very close.
    for other in neighbors {
        if other.id == agent.id {
            continue;
        }
        let dx = agent.x - other.x;
        let dz = agent.z - other.z;
        let dist_sq = dx * dx + dz * dz;
        let min_sep = agent.radius + other.radius + if other.is_vehicle { 1.0 } else { 0.35 };
        if dist_sq < min_sep * min_sep && dist_sq > 1e-6 {
            let dist = dist_sq.sqrt();
            let push = (min_sep - dist) / min_sep;
            let weight = if other.is_vehicle { 3.0 } else { 1.2 };
            pvx += (dx / dist) * push * max_speed * weight;
            pvz += (dz / dist) * push * max_speed * weight;
        }
    }

    let (base_vx, base_vz) = clamp_vec2(pvx, pvz, max_speed);

    // Candidate velocity evaluation: preferred + angular fan at full and half speed.
    let base_angle = base_vz.atan2(base_vx);
    let base_speed = (base_vx * base_vx + base_vz * base_vz)
        .sqrt()
        .max(max_speed * 0.5);

    let mut best_vx = base_vx;
    let mut best_vz = base_vz;
    let mut best_cost = f32::INFINITY;

    const ANGLES: [f32; 13] = [
        0.0, 0.25, -0.25, 0.52, -0.52, 0.85, -0.85, 1.2, -1.2, 1.57, -1.57, 2.2, -2.2,
    ];
    const SPEEDS: [f32; 2] = [1.0, 0.55];

    for &ang_off in &ANGLES {
        for &spd_mul in &SPEEDS {
            let ang = base_angle + ang_off;
            let spd = (base_speed * spd_mul).min(max_speed);
            let cvx = ang.cos() * spd;
            let cvz = ang.sin() * spd;

            let pref_dx = cvx - base_vx;
            let pref_dz = cvz - base_vz;
            let mut cost = (pref_dx * pref_dx + pref_dz * pref_dz).sqrt();

            for other in neighbors {
                if other.id == agent.id {
                    continue;
                }
                let rx = other.x - agent.x;
                let rz = other.z - agent.z;
                // RVO blend: assume reciprocal sharing for peers, full yield for vehicles.
                let share = if other.is_vehicle && !agent.is_vehicle {
                    0.0
                } else {
                    0.5
                };
                let rvx = (cvx - agent.vx) * share + (cvx - other.vx);
                let rvz = (cvz - agent.vz) * share + (cvz - other.vz);
                let rv_sq = rvx * rvx + rvz * rvz;

                let combined_r =
                    agent.radius + other.radius + if other.is_vehicle { 0.85 } else { 0.25 };

                let ttc = if rv_sq > 1e-6 {
                    let t = ((rx * rvx + rz * rvz) / rv_sq).clamp(0.0, horizon);
                    let cx = rx - rvx * t;
                    let cz = rz - rvz * t;
                    let dist = (cx * cx + cz * cz).sqrt();
                    if dist < combined_r {
                        t
                    } else {
                        f32::INFINITY
                    }
                } else if rx * rx + rz * rz < combined_r * combined_r {
                    0.0
                } else {
                    f32::INFINITY
                };

                if ttc < horizon {
                    let danger = if other.is_vehicle { 14.0 } else { 4.5 };
                    cost += danger * (horizon - ttc) / (ttc + 0.15);
                }
            }

            if cost < best_cost {
                best_cost = cost;
                best_vx = cvx;
                best_vz = cvz;
            }
        }
    }

    clamp_vec2(best_vx, best_vz, max_speed)
}

#[inline]
fn clamp_vec2(x: f32, z: f32, max_len: f32) -> (f32, f32) {
    let len_sq = x * x + z * z;
    if len_sq > max_len * max_len && len_sq > 1e-8 {
        let s = max_len / len_sq.sqrt();
        (x * s, z * s)
    } else {
        (x, z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steers_around_oncoming_npc() {
        let a = Agent2D {
            id: 1,
            x: 0.0,
            z: 0.0,
            vx: 1.5,
            vz: 0.0,
            radius: 0.45,
            is_vehicle: false,
        };
        let b = Agent2D {
            id: 2,
            x: 3.0,
            z: 0.0,
            vx: -1.5,
            vz: 0.0,
            radius: 0.45,
            is_vehicle: false,
        };
        let (vx, vz) = compute_rvo_velocity(&a, 1.5, 0.0, 2.0, &[b], 2.5);
        let speed = (vx * vx + vz * vz).sqrt();
        assert!(speed <= 2.01);
        // Must introduce lateral steering to avoid head-on collision.
        assert!(vz.abs() > 0.25);
    }

    #[test]
    fn yields_strongly_to_approaching_vehicle() {
        let npc = Agent2D {
            id: 1,
            x: 0.0,
            z: 0.0,
            vx: 1.5,
            vz: 0.0,
            radius: 0.4,
            is_vehicle: false,
        };
        let car = Agent2D {
            id: 2,
            x: 8.0,
            z: 0.0,
            vx: -10.0,
            vz: 0.0,
            radius: 1.8,
            is_vehicle: true,
        };
        let (vx, vz) = compute_rvo_velocity(&npc, 1.5, 0.0, 3.0, &[car], 2.0);
        // Pedestrian should deflect off the vehicle's centerline.
        assert!(vz.abs() > 0.5 || vx < 1.0);
    }
}
