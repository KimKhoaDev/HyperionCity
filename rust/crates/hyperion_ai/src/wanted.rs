//! Five-star wanted escalation system with LOS cooldown and tactic adaptation.

/// Locomotion mode of the wanted player target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TargetMovementMode {
    #[default]
    OnFoot,
    Driving,
    WebSwinging,
    Flying,
}

/// Recommended police response tier and unit composition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PoliceTactic {
    #[default]
    None,
    Patrol,
    Interceptor,
    Swat,
    Helicopter,
    AntiAirContainment,
}

/// Tracks crime heat (`0.0..=500.0`), wanted stars (`0..=5`), and LOS cooldown decay.
#[derive(Debug, Clone)]
pub struct WantedSystem {
    heat: f32,
    stars: u8,
    time_without_los_s: f32,
    los_cooldown_delay_s: f32,
    decay_rate_per_s: f32,
}

impl Default for WantedSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl WantedSystem {
    /// Creates a new wanted system starting at 0 stars.
    pub fn new() -> Self {
        Self {
            heat: 0.0,
            stars: 0,
            time_without_los_s: 0.0,
            los_cooldown_delay_s: 6.0,
            decay_rate_per_s: 12.0,
        }
    }

    /// Accumulates heat from a witnessed crime report (`severity` in `0.0..=1.0`).
    pub fn report_crime(&mut self, severity: f32, has_los: bool) {
        let sev = severity.clamp(0.0, 1.0);
        let los_mult = if has_los { 1.0 } else { 0.65 };
        self.heat = (self.heat + sev * 100.0 * los_mult).clamp(0.0, 500.0);
        if has_los {
            self.time_without_los_s = 0.0;
        }
        self.recompute_stars();
    }

    /// Advances wanted cooldown decay when law enforcement lacks line-of-sight.
    pub fn step(&mut self, dt: f32, has_los: bool) {
        if dt <= 0.0 || self.heat <= 0.0 {
            return;
        }
        if has_los {
            self.time_without_los_s = 0.0;
            return;
        }
        self.time_without_los_s += dt;
        if self.time_without_los_s >= self.los_cooldown_delay_s {
            self.heat = (self.heat - self.decay_rate_per_s * dt).max(0.0);
            self.recompute_stars();
        }
    }

    /// Returns the current star level (`0..=5`).
    pub fn stars(&self) -> u8 {
        self.stars
    }

    /// Returns the raw continuous heat value (`0.0..=500.0`).
    pub fn heat(&self) -> f32 {
        self.heat
    }

    /// Recommends a police tactic based on current wanted stars and target locomotion.
    pub fn recommended_tactic(&self, mode: TargetMovementMode) -> PoliceTactic {
        match (self.stars, mode) {
            (0, _) => PoliceTactic::None,
            (1, TargetMovementMode::Flying) => PoliceTactic::Helicopter,
            (1, _) => PoliceTactic::Patrol,
            (2, TargetMovementMode::Driving) => PoliceTactic::Interceptor,
            (2, TargetMovementMode::WebSwinging) => PoliceTactic::Helicopter,
            (2, TargetMovementMode::Flying) => PoliceTactic::Helicopter,
            (2, TargetMovementMode::OnFoot) => PoliceTactic::Patrol,
            (3, TargetMovementMode::Flying) => PoliceTactic::AntiAirContainment,
            (3, TargetMovementMode::WebSwinging) => PoliceTactic::Helicopter,
            (3, TargetMovementMode::Driving) => PoliceTactic::Interceptor,
            (3, TargetMovementMode::OnFoot) => PoliceTactic::Swat,
            (4, TargetMovementMode::Flying | TargetMovementMode::WebSwinging) => {
                PoliceTactic::AntiAirContainment
            }
            (4, _) => PoliceTactic::Swat,
            (5, TargetMovementMode::Flying | TargetMovementMode::WebSwinging) => {
                PoliceTactic::AntiAirContainment
            }
            (5, _) => PoliceTactic::Helicopter,
            _ => PoliceTactic::None,
        }
    }

    fn recompute_stars(&mut self) {
        self.stars = match self.heat {
            h if h >= 420.0 => 5,
            h if h >= 300.0 => 4,
            h if h >= 190.0 => 3,
            h if h >= 95.0 => 2,
            h if h >= 25.0 => 1,
            _ => 0,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escalates_to_five_stars_and_adapts_tactics() {
        let mut wanted = WantedSystem::new();
        assert_eq!(wanted.stars(), 0);
        assert_eq!(
            wanted.recommended_tactic(TargetMovementMode::OnFoot),
            PoliceTactic::None
        );

        wanted.report_crime(0.5, true);
        assert_eq!(wanted.stars(), 1);
        assert_eq!(
            wanted.recommended_tactic(TargetMovementMode::OnFoot),
            PoliceTactic::Patrol
        );

        wanted.report_crime(1.0, true);
        wanted.report_crime(1.0, true);
        assert!(wanted.stars() >= 3);
        assert_eq!(
            wanted.recommended_tactic(TargetMovementMode::Flying),
            PoliceTactic::AntiAirContainment
        );
        assert_eq!(
            wanted.recommended_tactic(TargetMovementMode::Driving),
            PoliceTactic::Interceptor
        );

        for _ in 0..4 {
            wanted.report_crime(1.0, true);
        }
        assert_eq!(wanted.stars(), 5);
    }

    #[test]
    fn decays_only_after_losing_los() {
        let mut wanted = WantedSystem::new();
        wanted.report_crime(1.0, true);
        let initial_heat = wanted.heat();

        // While police maintain LOS, heat does not decay.
        wanted.step(10.0, true);
        assert!((wanted.heat() - initial_heat).abs() < 1e-4);

        // Once LOS is lost past the delay, heat decays down to zero.
        wanted.step(20.0, false);
        assert!(wanted.heat() < initial_heat);
        assert_eq!(wanted.stars(), 0);
    }
}
