//! Core runtime systems for Hyperion City.
//!
//! Provides frame-budget management with dynamic resolution scaling,
//! an allocation-friendly 2D spatial hash grid, and a hysteresis-guarded
//! world chunk streaming scheduler.

pub mod budget;
pub mod spatial;
pub mod streaming;

pub use budget::{FrameBudgetController, QualityPreset};
pub use spatial::SpatialHashGrid;
pub use streaming::{ChunkCoord, ChunkDelta, ChunkScheduler, ChunkState, ChunkStreamingConfig};
