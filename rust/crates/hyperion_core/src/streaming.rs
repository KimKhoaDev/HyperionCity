//! Hysteresis-guarded world chunk streaming scheduler.

use std::collections::HashMap;

/// Integer chunk coordinate on the horizontal `(x, z)` grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkCoord {
    /// Chunk grid index along the X axis.
    pub x: i32,
    /// Chunk grid index along the Z axis.
    pub z: i32,
}

impl ChunkCoord {
    /// Creates a new [`ChunkCoord`].
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }

    /// Computes Chebyshev distance (max of absolute axis deltas) between two chunks.
    pub fn chebyshev_distance(self, other: Self) -> i32 {
        (self.x - other.x).abs().max((self.z - other.z).abs())
    }
}

/// Residency state of a world chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ChunkState {
    /// Chunk is not loaded in memory.
    #[default]
    Unloaded,
    /// Chunk is loaded as a lightweight distant proxy/LOD mesh.
    LowLod,
    /// Chunk is fully active with collision, props, and AI.
    Active,
}

/// Configuration for [`ChunkScheduler`].
#[derive(Debug, Clone, Copy)]
pub struct ChunkStreamingConfig {
    /// World-space width/depth of a single square chunk in meters.
    pub chunk_size: f32,
    /// Radius (in chunks, Chebyshev) for [`ChunkState::Active`] residency.
    pub active_radius: i32,
    /// Outer radius (in chunks, Chebyshev) for [`ChunkState::LowLod`] residency.
    pub lod_radius: i32,
    /// Extra distance margin (in chunk units) required before downgrading/unloading.
    pub hysteresis_margin: f32,
    /// Maximum number of new chunk loads or upgrades emitted per tick.
    pub max_loads_per_tick: usize,
    /// Maximum number of chunk unloads or downgrades emitted per tick.
    pub max_unloads_per_tick: usize,
}

impl Default for ChunkStreamingConfig {
    fn default() -> Self {
        Self {
            chunk_size: 128.0,
            active_radius: 2,
            lod_radius: 5,
            hysteresis_margin: 0.35,
            max_loads_per_tick: 16,
            max_unloads_per_tick: 16,
        }
    }
}

/// Streaming state transitions emitted by a single [`ChunkScheduler::update`] call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChunkDelta {
    /// Newly loaded directly into [`ChunkState::Active`].
    pub loaded_active: Vec<ChunkCoord>,
    /// Newly loaded directly into [`ChunkState::LowLod`].
    pub loaded_lod: Vec<ChunkCoord>,
    /// Upgraded from [`ChunkState::LowLod`] to [`ChunkState::Active`].
    pub upgraded: Vec<ChunkCoord>,
    /// Downgraded from [`ChunkState::Active`] to [`ChunkState::LowLod`].
    pub downgraded: Vec<ChunkCoord>,
    /// Unloaded back to [`ChunkState::Unloaded`].
    pub unloaded: Vec<ChunkCoord>,
}

/// Deterministic chunk streaming scheduler with boundary hysteresis and per-tick budgets.
#[derive(Debug, Clone)]
pub struct ChunkScheduler {
    config: ChunkStreamingConfig,
    states: HashMap<ChunkCoord, ChunkState>,
}

impl Default for ChunkScheduler {
    fn default() -> Self {
        Self::new(ChunkStreamingConfig::default())
    }
}

impl ChunkScheduler {
    /// Creates a new scheduler with the given configuration.
    pub fn new(config: ChunkStreamingConfig) -> Self {
        let mut s = Self {
            config: ChunkStreamingConfig::default(),
            states: HashMap::new(),
        };
        s.configure(config);
        s
    }

    /// Updates streaming parameters, clamping radii and chunk size to sane minimums.
    pub fn configure(&mut self, config: ChunkStreamingConfig) {
        let chunk_size = if config.chunk_size.is_finite() && config.chunk_size > 1.0 {
            config.chunk_size
        } else {
            128.0
        };
        let active_radius = config.active_radius.max(0);
        let lod_radius = config.lod_radius.max(active_radius);
        self.config = ChunkStreamingConfig {
            chunk_size,
            active_radius,
            lod_radius,
            hysteresis_margin: config.hysteresis_margin.max(0.0),
            max_loads_per_tick: config.max_loads_per_tick.max(1),
            max_unloads_per_tick: config.max_unloads_per_tick.max(1),
        };
    }

    /// Returns the current streaming configuration.
    pub fn config(&self) -> ChunkStreamingConfig {
        self.config
    }

    /// Computes chunk transitions around world position `(x, z)` with hysteresis.
    pub fn update(&mut self, x: f32, z: f32) -> ChunkDelta {
        let inv = 1.0 / self.config.chunk_size;
        let fx = x * inv;
        let fz = z * inv;
        let center = ChunkCoord::new(fx.floor() as i32, fz.floor() as i32);

        let mut delta = ChunkDelta::default();

        let active_unload_r = self.config.active_radius as f32 + 0.5 + self.config.hysteresis_margin;
        let lod_unload_r = self.config.lod_radius as f32 + 0.5 + self.config.hysteresis_margin;

        // 1. Gather candidates for load/upgrade within lod_radius around center.
        let mut load_candidates: Vec<(i32, ChunkCoord, ChunkState)> = Vec::new();
        for dz in -self.config.lod_radius..=self.config.lod_radius {
            for dx in -self.config.lod_radius..=self.config.lod_radius {
                let coord = ChunkCoord::new(center.x + dx, center.z + dz);
                let dist = dx.abs().max(dz.abs());
                let desired = if dist <= self.config.active_radius {
                    ChunkState::Active
                } else {
                    ChunkState::LowLod
                };
                let current = self.state_of(coord);
                if desired != current
                    && matches!(
                        (current, desired),
                        (ChunkState::Unloaded, ChunkState::Active)
                            | (ChunkState::Unloaded, ChunkState::LowLod)
                            | (ChunkState::LowLod, ChunkState::Active)
                    )
                {
                    load_candidates.push((dist, coord, desired));
                }
            }
        }

        // Prioritize closest chunks first; break ties deterministically by coord.
        load_candidates.sort_by_key(|(dist, coord, _)| (*dist, *coord));

        let mut loads_done = 0usize;
        for (_, coord, desired) in load_candidates {
            if loads_done >= self.config.max_loads_per_tick {
                break;
            }
            let current = self.state_of(coord);
            self.states.insert(coord, desired);
            match (current, desired) {
                (ChunkState::Unloaded, ChunkState::Active) => delta.loaded_active.push(coord),
                (ChunkState::Unloaded, ChunkState::LowLod) => delta.loaded_lod.push(coord),
                (ChunkState::LowLod, ChunkState::Active) => delta.upgraded.push(coord),
                _ => {}
            }
            loads_done += 1;
        }

        // 2. Gather candidates for downgrade/unload using hysteresis against focus (fx, fz).
        let mut unload_candidates: Vec<(f32, ChunkCoord, ChunkState)> = Vec::new();
        for (&coord, &state) in &self.states {
            let chunk_cx = coord.x as f32 + 0.5;
            let chunk_cz = coord.z as f32 + 0.5;
            let cheb_f = (chunk_cx - fx).abs().max((chunk_cz - fz).abs());
            match state {
                ChunkState::Active => {
                    if cheb_f > lod_unload_r {
                        unload_candidates.push((cheb_f, coord, ChunkState::Unloaded));
                    } else if cheb_f > active_unload_r {
                        unload_candidates.push((cheb_f, coord, ChunkState::LowLod));
                    }
                }
                ChunkState::LowLod => {
                    if cheb_f > lod_unload_r {
                        unload_candidates.push((cheb_f, coord, ChunkState::Unloaded));
                    }
                }
                ChunkState::Unloaded => {}
            }
        }

        // Unload furthest chunks first; break ties deterministically.
        unload_candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let mut unloads_done = 0usize;
        for (_, coord, target) in unload_candidates {
            if unloads_done >= self.config.max_unloads_per_tick {
                break;
            }
            match target {
                ChunkState::Unloaded => {
                    self.states.remove(&coord);
                    delta.unloaded.push(coord);
                }
                ChunkState::LowLod => {
                    self.states.insert(coord, ChunkState::LowLod);
                    delta.downgraded.push(coord);
                }
                ChunkState::Active => {}
            }
            unloads_done += 1;
        }

        delta
    }

    /// Returns the number of chunks currently in [`ChunkState::Active`].
    pub fn active_count(&self) -> usize {
        self.states
            .values()
            .filter(|s| **s == ChunkState::Active)
            .count()
    }

    /// Returns the number of chunks currently in [`ChunkState::LowLod`].
    pub fn lod_count(&self) -> usize {
        self.states
            .values()
            .filter(|s| **s == ChunkState::LowLod)
            .count()
    }

    /// Returns the residency state of `coord`.
    pub fn state_of(&self, coord: ChunkCoord) -> ChunkState {
        self.states.get(&coord).copied().unwrap_or(ChunkState::Unloaded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_active_and_lod_rings_and_transitions_on_move() {
        let mut sched = ChunkScheduler::new(ChunkStreamingConfig {
            chunk_size: 100.0,
            active_radius: 1,
            lod_radius: 2,
            hysteresis_margin: 0.3,
            max_loads_per_tick: 64,
            max_unloads_per_tick: 64,
        });

        let d0 = sched.update(50.0, 50.0);
        assert_eq!(d0.loaded_active.len(), 9); // 3x3
        assert_eq!(d0.loaded_lod.len(), 16); // 5x5 - 3x3
        assert_eq!(sched.active_count(), 9);
        assert_eq!(sched.lod_count(), 16);
        assert_eq!(sched.state_of(ChunkCoord::new(0, 0)), ChunkState::Active);
        assert_eq!(sched.state_of(ChunkCoord::new(2, 0)), ChunkState::LowLod);

        // Move far enough east so chunk (-1, 0) downgrades/unloads and (3, 0) upgrades/loads.
        let d1 = sched.update(250.0, 50.0);
        assert!(!d1.upgraded.is_empty());
        assert!(!d1.downgraded.is_empty());
        assert!(!d1.unloaded.is_empty());
        assert_eq!(sched.state_of(ChunkCoord::new(2, 0)), ChunkState::Active);
    }

    #[test]
    fn hysteresis_prevents_boundary_thrash() {
        let mut sched = ChunkScheduler::new(ChunkStreamingConfig {
            chunk_size: 100.0,
            active_radius: 0,
            lod_radius: 1,
            hysteresis_margin: 0.4,
            max_loads_per_tick: 32,
            max_unloads_per_tick: 32,
        });

        sched.update(50.0, 50.0);
        assert_eq!(sched.state_of(ChunkCoord::new(0, 0)), ChunkState::Active);

        // Slightly past boundary (102.0): distance to chunk (0,0) center (0.5) is 0.52 <= 0.9.
        let d_jiggle = sched.update(102.0, 50.0);
        assert!(d_jiggle.downgraded.is_empty());
        assert_eq!(sched.state_of(ChunkCoord::new(0, 0)), ChunkState::Active);
    }

    #[test]
    fn throttles_loads_per_tick() {
        let mut sched = ChunkScheduler::new(ChunkStreamingConfig {
            chunk_size: 100.0,
            active_radius: 1,
            lod_radius: 2,
            hysteresis_margin: 0.2,
            max_loads_per_tick: 4,
            max_unloads_per_tick: 4,
        });

        let d0 = sched.update(50.0, 50.0);
        assert_eq!(d0.loaded_active.len() + d0.loaded_lod.len(), 4);
        assert_eq!(sched.state_of(ChunkCoord::new(0, 0)), ChunkState::Active);
    }
}
