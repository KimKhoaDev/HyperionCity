//! Priority-driven NPC civilian behavior state machine.

/// High-level civilian NPC state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NpcState {
    #[default]
    Walking,
    IdleChat,
    PhoneCheck,
    WaitingCrosswalk,
    SeekingShelter,
    FilmingHero,
    Fleeing,
    Cowering,
    Confronting,
    ReportingCrime,
}

/// Personality traits shaping NPC reactions (`0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NpcPersonality {
    /// Likelihood to confront threats vs cower/flee.
    pub bravery: f32,
    /// Likelihood to pause and film superhero stunts or inspect oddities.
    pub curiosity: f32,
    /// Likelihood to report witnessed crimes to police.
    pub law_abiding: f32,
}

impl Default for NpcPersonality {
    fn default() -> Self {
        Self {
            bravery: 0.35,
            curiosity: 0.6,
            law_abiding: 0.65,
        }
    }
}

/// Per-agent sensory snapshot used to evaluate the next NPC state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NpcContext {
    pub is_raining: bool,
    pub has_shelter_nearby: bool,
    /// Distance in meters to nearest danger source (`f32::INFINITY` if none).
    pub danger_distance_m: f32,
    /// Threat intensity (`0.0..=1.0`).
    pub danger_intensity: f32,
    /// Distance in meters to a nearby superhero stunt (`f32::INFINITY` if none).
    pub hero_stunt_distance_m: f32,
    pub saw_crime: bool,
    pub at_crosswalk: bool,
    pub crosswalk_green: bool,
    pub near_friendly_npc: bool,
    /// Seconds spent in the current state.
    pub state_elapsed_s: f32,
}

/// Output decision from [`evaluate_npc_state`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NpcDecision {
    pub next_state: NpcState,
    pub emit_crime_report: bool,
    pub target_speed_mps: f32,
}

/// Evaluates the next NPC state using a strict priority hierarchy:
/// danger > crime report > rain shelter > hero spectacle > crosswalk > ambient.
pub fn evaluate_npc_state(
    current: NpcState,
    personality: &NpcPersonality,
    ctx: &NpcContext,
) -> NpcDecision {
    let bravery = personality.bravery.clamp(0.0, 1.0);
    let curiosity = personality.curiosity.clamp(0.0, 1.0);
    let law_abiding = personality.law_abiding.clamp(0.0, 1.0);

    // 1. Immediate danger.
    if ctx.danger_distance_m < 22.0 && ctx.danger_intensity > 0.25 {
        if ctx.danger_distance_m < 6.0 && bravery < 0.45 {
            return NpcDecision {
                next_state: NpcState::Cowering,
                emit_crime_report: false,
                target_speed_mps: 0.0,
            };
        }
        if bravery >= 0.78 && ctx.danger_intensity < 0.75 {
            return NpcDecision {
                next_state: NpcState::Confronting,
                emit_crime_report: ctx.saw_crime && law_abiding > 0.5,
                target_speed_mps: 1.8,
            };
        }
        return NpcDecision {
            next_state: NpcState::Fleeing,
            emit_crime_report: false,
            target_speed_mps: 4.8,
        };
    }

    // 2. Witnessed crime when not actively running for life.
    if ctx.saw_crime {
        if law_abiding >= 0.45 {
            return NpcDecision {
                next_state: NpcState::ReportingCrime,
                emit_crime_report: current != NpcState::ReportingCrime,
                target_speed_mps: 0.0,
            };
        }
        return NpcDecision {
            next_state: NpcState::Fleeing,
            emit_crime_report: false,
            target_speed_mps: 4.0,
        };
    }

    // 3. Weather reaction.
    if ctx.is_raining && ctx.has_shelter_nearby {
        return NpcDecision {
            next_state: NpcState::SeekingShelter,
            emit_crime_report: false,
            target_speed_mps: 2.4,
        };
    }

    // 4. Superhero stunt reaction.
    if ctx.hero_stunt_distance_m < 45.0 && curiosity >= 0.35 {
        return NpcDecision {
            next_state: NpcState::FilmingHero,
            emit_crime_report: false,
            target_speed_mps: 0.0,
        };
    }

    // 5. Crosswalk discipline.
    if ctx.at_crosswalk && !ctx.crosswalk_green {
        return NpcDecision {
            next_state: NpcState::WaitingCrosswalk,
            emit_crime_report: false,
            target_speed_mps: 0.0,
        };
    }

    // 6. Ambient city life.
    if ctx.near_friendly_npc && (current == NpcState::IdleChat || ctx.state_elapsed_s < 8.0) {
        return NpcDecision {
            next_state: NpcState::IdleChat,
            emit_crime_report: false,
            target_speed_mps: 0.0,
        };
    }
    if current == NpcState::PhoneCheck && ctx.state_elapsed_s < 6.0 {
        return NpcDecision {
            next_state: NpcState::PhoneCheck,
            emit_crime_report: false,
            target_speed_mps: 0.6,
        };
    }

    NpcDecision {
        next_state: NpcState::Walking,
        emit_crime_report: false,
        target_speed_mps: 1.45,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn danger_selects_flee_cower_or_confront_by_bravery() {
        let base_ctx = NpcContext {
            danger_distance_m: 12.0,
            danger_intensity: 0.5,
            ..Default::default()
        };

        let timid = NpcPersonality {
            bravery: 0.2,
            ..Default::default()
        };
        assert_eq!(
            evaluate_npc_state(NpcState::Walking, &timid, &base_ctx).next_state,
            NpcState::Fleeing
        );

        let close_ctx = NpcContext {
            danger_distance_m: 3.0,
            danger_intensity: 0.6,
            ..Default::default()
        };
        assert_eq!(
            evaluate_npc_state(NpcState::Walking, &timid, &close_ctx).next_state,
            NpcState::Cowering
        );

        let bold = NpcPersonality {
            bravery: 0.9,
            ..Default::default()
        };
        assert_eq!(
            evaluate_npc_state(NpcState::Walking, &bold, &base_ctx).next_state,
            NpcState::Confronting
        );
    }

    #[test]
    fn rain_crime_and_hero_stunt_transitions() {
        let citizen = NpcPersonality::default();

        let rain = NpcContext {
            is_raining: true,
            has_shelter_nearby: true,
            danger_distance_m: f32::INFINITY,
            hero_stunt_distance_m: f32::INFINITY,
            ..Default::default()
        };
        assert_eq!(
            evaluate_npc_state(NpcState::Walking, &citizen, &rain).next_state,
            NpcState::SeekingShelter
        );

        let crime = NpcContext {
            saw_crime: true,
            danger_distance_m: f32::INFINITY,
            hero_stunt_distance_m: f32::INFINITY,
            ..Default::default()
        };
        let report = evaluate_npc_state(NpcState::Walking, &citizen, &crime);
        assert_eq!(report.next_state, NpcState::ReportingCrime);
        assert!(report.emit_crime_report);

        let hero = NpcContext {
            hero_stunt_distance_m: 20.0,
            danger_distance_m: f32::INFINITY,
            ..Default::default()
        };
        assert_eq!(
            evaluate_npc_state(NpcState::Walking, &citizen, &hero).next_state,
            NpcState::FilmingHero
        );
    }
}
