//! Pure-Rust AI simulation library for Hyperion City.
//!
//! Includes distance-based staggered AI LOD ticking, priority-driven NPC
//! behavior transitions, RVO-style collision avoidance against pedestrians and
//! vehicles, and a 5-star wanted/police escalation system.

pub mod lod;
pub mod npc;
pub mod rvo;
pub mod wanted;

pub use lod::{lod_tier_for_distance, should_tick_agent, AiLodTier};
pub use npc::{evaluate_npc_state, NpcContext, NpcDecision, NpcPersonality, NpcState};
pub use rvo::{compute_rvo_velocity, Agent2D};
pub use wanted::{PoliceTactic, TargetMovementMode, WantedSystem};
