//! Distance-based AI LOD classification and phase-staggered tick scheduling.

/// AI update frequency tier based on distance from the camera/player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AiLodTier {
    /// `< 35m`: full per-frame simulation (stride 1).
    Near,
    /// `35m..75m`: reduced simulation rate (stride 3).
    Mid,
    /// `>= 75m`: coarse background simulation rate (stride 10).
    Far,
}

impl AiLodTier {
    /// Returns the tick stride (number of frames between updates) for this tier.
    pub const fn stride(self) -> u64 {
        match self {
            Self::Near => 1,
            Self::Mid => 3,
            Self::Far => 10,
        }
    }
}

/// Classifies an agent into an [`AiLodTier`] from its distance in meters.
pub fn lod_tier_for_distance(dist_m: f32) -> AiLodTier {
    if dist_m < 35.0 {
        AiLodTier::Near
    } else if dist_m < 75.0 {
        AiLodTier::Mid
    } else {
        AiLodTier::Far
    }
}

/// Determines whether `agent_id` should tick on `frame_index` using a staggered phase offset.
pub fn should_tick_agent(agent_id: u32, frame_index: u64, tier: AiLodTier) -> bool {
    let stride = tier.stride();
    (frame_index.wrapping_add(agent_id as u64)).is_multiple_of(stride)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lod_thresholds_match_spec() {
        assert_eq!(lod_tier_for_distance(12.0), AiLodTier::Near);
        assert_eq!(lod_tier_for_distance(34.9), AiLodTier::Near);
        assert_eq!(lod_tier_for_distance(35.0), AiLodTier::Mid);
        assert_eq!(lod_tier_for_distance(74.9), AiLodTier::Mid);
        assert_eq!(lod_tier_for_distance(75.0), AiLodTier::Far);
        assert_eq!(lod_tier_for_distance(200.0), AiLodTier::Far);
    }

    #[test]
    fn staggering_distributes_ticks_evenly() {
        let mut mid_counts = [0u32; 3];
        for frame in 0..3 {
            for id in 0..300 {
                if should_tick_agent(id, frame, AiLodTier::Mid) {
                    mid_counts[frame as usize] += 1;
                }
            }
        }
        assert_eq!(mid_counts, [100, 100, 100]);

        let mut far_counts = [0u32; 10];
        for frame in 0..10 {
            for id in 0..500 {
                if should_tick_agent(id, frame, AiLodTier::Far) {
                    far_counts[frame as usize] += 1;
                }
            }
        }
        assert!(far_counts.iter().all(|&c| c == 50));
    }
}
