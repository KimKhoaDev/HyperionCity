//! GDExtension entrypoint and Godot 4.7 bindings for Hyperion City.

use godot::classes::{Node, Node3D};
use godot::prelude::*;
use hyperion_core::{
    ChunkCoord, ChunkScheduler, ChunkStreamingConfig, FrameBudgetController, QualityPreset,
};

struct HyperionExtension;

#[gdextension]
unsafe impl ExtensionLibrary for HyperionExtension {}

/// Runtime frame-budgeting, quality preset, and dynamic resolution controller exposed to Godot.
#[derive(GodotClass)]
#[class(base=Node)]
pub struct HyperionEngineRuntime {
    base: Base<Node>,
    budget: FrameBudgetController,
}

#[godot_api]
impl INode for HyperionEngineRuntime {
    fn init(base: Base<Node>) -> Self {
        Self {
            base,
            budget: FrameBudgetController::new(QualityPreset::Balanced),
        }
    }
}

#[godot_api]
impl HyperionEngineRuntime {
    /// Sets the active quality preset (`0=Potato60`, `1=Balanced`, `2=Ultra`).
    #[func]
    pub fn set_preset(&mut self, preset_index: i32) {
        self.budget
            .set_preset(QualityPreset::from_index(preset_index));
    }

    /// Returns the human-readable name of the active quality preset.
    #[func]
    pub fn get_preset_name(&self) -> GString {
        GString::from(self.budget.preset().display_name())
    }

    /// Records the latest frame time in milliseconds and returns the updated resolution scale.
    #[func]
    pub fn record_frame_time_ms(&mut self, frame_ms: f64) -> f64 {
        self.budget.record_frame_time_ms(frame_ms)
    }

    /// Returns the rolling EMA frame time in milliseconds.
    #[func]
    pub fn get_avg_frame_ms(&self) -> f64 {
        self.budget.avg_frame_ms()
    }

    /// Returns the current dynamic resolution scale (`0.65..=1.0`).
    #[func]
    pub fn get_resolution_scale(&self) -> f64 {
        self.budget.resolution_scale()
    }

    /// Returns the active preset's soft RAM budget in megabytes.
    #[func]
    pub fn get_ram_budget_mb(&self) -> i32 {
        self.budget.ram_budget_mb()
    }

    /// Returns the static engine identity banner string.
    #[func]
    pub fn get_engine_banner(&self) -> GString {
        GString::from("Hyperion Rust Core v0.1.0 (gdext 0.5.6 / api-4-7)")
    }
}

/// World chunk streaming scheduler exposed to Godot as a `Node3D`.
#[derive(GodotClass)]
#[class(base=Node3D)]
pub struct WorldChunkStreamer {
    base: Base<Node3D>,
    scheduler: ChunkScheduler,
}

#[godot_api]
impl INode3D for WorldChunkStreamer {
    fn init(base: Base<Node3D>) -> Self {
        Self {
            base,
            scheduler: ChunkScheduler::default(),
        }
    }
}

#[godot_api]
impl WorldChunkStreamer {
    /// Configures chunk dimensions and active/LOD streaming radii.
    #[func]
    pub fn configure(&mut self, chunk_size: f32, active_radius: i32, lod_radius: i32) {
        self.scheduler.configure(ChunkStreamingConfig {
            chunk_size,
            active_radius,
            lod_radius,
            ..ChunkStreamingConfig::default()
        });
    }

    /// Updates streaming residency around `world_pos` and returns a dictionary of chunk deltas.
    #[func]
    pub fn update_focus(&mut self, world_pos: Vector3) -> VarDictionary {
        let delta = self.scheduler.update(world_pos.x, world_pos.z);

        let mut loaded = Array::<Vector2i>::new();
        for c in delta.loaded_active.iter().chain(delta.loaded_lod.iter()) {
            loaded.push(coord_to_vec2i(*c));
        }

        let mut unloaded = Array::<Vector2i>::new();
        for c in &delta.unloaded {
            unloaded.push(coord_to_vec2i(*c));
        }

        let mut upgraded = Array::<Vector2i>::new();
        for c in &delta.upgraded {
            upgraded.push(coord_to_vec2i(*c));
        }

        let mut downgraded = Array::<Vector2i>::new();
        for c in &delta.downgraded {
            downgraded.push(coord_to_vec2i(*c));
        }

        let mut dict = VarDictionary::new();
        let _ = dict.insert("loaded", &loaded);
        let _ = dict.insert("unloaded", &unloaded);
        let _ = dict.insert("upgraded", &upgraded);
        let _ = dict.insert("downgraded", &downgraded);
        let _ = dict.insert("active_count", self.scheduler.active_count() as i32);
        let _ = dict.insert("lod_count", self.scheduler.lod_count() as i32);
        dict
    }

    /// Returns the number of currently active world chunks.
    #[func]
    pub fn get_active_chunk_count(&self) -> i32 {
        self.scheduler.active_count() as i32
    }
}

#[inline]
fn coord_to_vec2i(coord: ChunkCoord) -> Vector2i {
    Vector2i::new(coord.x, coord.z)
}
