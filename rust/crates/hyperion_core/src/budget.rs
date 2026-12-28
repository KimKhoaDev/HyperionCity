//! Frame-time budgeting, quality presets, and dynamic resolution scaling.

/// Hardware scalability preset targeting 60 FPS across low-end to high-end GPUs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum QualityPreset {
    /// Aggressive dynamic scaling and tight memory limits for integrated GPUs.
    Potato60,
    /// Balanced visual quality and performance for mid-range hardware.
    #[default]
    Balanced,
    /// High fidelity with relaxed memory limits and minimal downscaling.
    Ultra,
}

impl QualityPreset {
    /// Converts a Godot-facing integer preset index into a [`QualityPreset`].
    ///
    /// `0` = [`Potato60`](Self::Potato60), `1` = [`Balanced`](Self::Balanced),
    /// `2` = [`Ultra`](Self::Ultra). Out-of-range values fall back to [`Balanced`](Self::Balanced).
    pub fn from_index(index: i32) -> Self {
        match index {
            0 => Self::Potato60,
            1 => Self::Balanced,
            2 => Self::Ultra,
            _ => Self::Balanced,
        }
    }

    /// Returns the human-readable display name for this preset.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Potato60 => "Potato 60",
            Self::Balanced => "Balanced",
            Self::Ultra => "Ultra",
        }
    }

    /// Returns the soft RAM budget in megabytes for this preset.
    pub fn ram_budget_mb(self) -> i32 {
        match self {
            Self::Potato60 => 900,
            Self::Balanced => 1800,
            Self::Ultra => 3200,
        }
    }

    /// Returns the target frame time in milliseconds (60 FPS = 16.666... ms).
    pub fn target_frame_ms(self) -> f64 {
        1000.0 / 60.0
    }

    /// Minimum allowed dynamic resolution scale for this preset.
    pub fn min_res_scale(self) -> f64 {
        match self {
            Self::Potato60 => 0.65,
            Self::Balanced => 0.70,
            Self::Ultra => 0.80,
        }
    }

    /// Maximum allowed dynamic resolution scale for this preset.
    pub fn max_res_scale(self) -> f64 {
        1.0
    }

    /// Whether dynamic sun/local shadows are enabled.
    pub fn shadow_enabled(self) -> bool {
        !matches!(self, Self::Potato60)
    }

    /// LOD distance bias multiplier (lower values keep higher detail further away).
    pub fn lod_bias(self) -> f32 {
        match self {
            Self::Potato60 => 1.5,
            Self::Balanced => 1.0,
            Self::Ultra => 0.65,
        }
    }
}

/// Rolling EMA frame-time tracker with hysteresis-guarded dynamic resolution scaling.
#[derive(Debug, Clone)]
pub struct FrameBudgetController {
    preset: QualityPreset,
    ema_alpha: f64,
    avg_frame_ms: f64,
    has_sample: bool,
    resolution_scale: f64,
    /// Deadband half-width around the target frame time before scaling reacts.
    deadband_ms: f64,
    /// Minimum frames to wait after a scale adjustment before adjusting again.
    cooldown_frames: u32,
    frames_until_adjust: u32,
    /// Step sizes for downscaling (faster response) and upscaling (gentle recovery).
    downscale_step: f64,
    upscale_step: f64,
}

impl Default for FrameBudgetController {
    fn default() -> Self {
        Self::new(QualityPreset::Balanced)
    }
}

impl FrameBudgetController {
    /// Creates a new controller initialized to the given [`QualityPreset`].
    pub fn new(preset: QualityPreset) -> Self {
        let target = preset.target_frame_ms();
        Self {
            preset,
            ema_alpha: 0.15,
            avg_frame_ms: target,
            has_sample: false,
            resolution_scale: preset.max_res_scale(),
            deadband_ms: 1.0,
            cooldown_frames: 4,
            frames_until_adjust: 0,
            downscale_step: 0.05,
            upscale_step: 0.025,
        }
    }

    /// Switches the active quality preset and clamps resolution scale to the new bounds.
    pub fn set_preset(&mut self, preset: QualityPreset) {
        self.preset = preset;
        self.resolution_scale = self
            .resolution_scale
            .clamp(preset.min_res_scale(), preset.max_res_scale());
    }

    /// Returns the currently active [`QualityPreset`].
    pub fn preset(&self) -> QualityPreset {
        self.preset
    }

    /// Records a single frame duration in milliseconds and returns the updated resolution scale.
    ///
    /// Invalid (non-finite or non-positive) inputs are ignored to keep the EMA stable.
    pub fn record_frame_time_ms(&mut self, frame_ms: f64) -> f64 {
        if !frame_ms.is_finite() || frame_ms <= 0.0 {
            return self.resolution_scale;
        }

        // Clamp extreme pause/debugger spikes so a single stall doesn't ruin the average.
        let clamped_ms = frame_ms.min(250.0);
        if !self.has_sample {
            self.avg_frame_ms = clamped_ms;
            self.has_sample = true;
        } else {
            self.avg_frame_ms =
                self.ema_alpha * clamped_ms + (1.0 - self.ema_alpha) * self.avg_frame_ms;
        }

        if self.frames_until_adjust > 0 {
            self.frames_until_adjust -= 1;
            return self.resolution_scale;
        }

        let target = self.preset.target_frame_ms();
        let min_scale = self.preset.min_res_scale();
        let max_scale = self.preset.max_res_scale();

        let prev_scale = self.resolution_scale;
        if self.avg_frame_ms > target + self.deadband_ms {
            self.resolution_scale = (self.resolution_scale - self.downscale_step).max(min_scale);
        } else if self.avg_frame_ms < target - self.deadband_ms {
            self.resolution_scale = (self.resolution_scale + self.upscale_step).min(max_scale);
        }

        if (self.resolution_scale - prev_scale).abs() > f64::EPSILON {
            self.frames_until_adjust = self.cooldown_frames;
        }

        self.resolution_scale
    }

    /// Returns the current exponential moving average frame time in milliseconds.
    pub fn avg_frame_ms(&self) -> f64 {
        self.avg_frame_ms
    }

    /// Returns the current dynamic resolution scale (`0.65..=1.0`).
    pub fn resolution_scale(&self) -> f64 {
        self.resolution_scale
    }

    /// Returns the active preset's soft RAM budget in megabytes.
    pub fn ram_budget_mb(&self) -> i32 {
        self.preset.ram_budget_mb()
    }

    /// Returns `true` if `used_mb` is within the active preset's RAM budget.
    pub fn is_within_ram_budget(&self, used_mb: i32) -> bool {
        used_mb <= self.preset.ram_budget_mb()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_mapping_and_budgets() {
        assert_eq!(QualityPreset::from_index(0), QualityPreset::Potato60);
        assert_eq!(QualityPreset::from_index(1), QualityPreset::Balanced);
        assert_eq!(QualityPreset::from_index(2), QualityPreset::Ultra);
        assert_eq!(QualityPreset::from_index(99), QualityPreset::Balanced);

        assert_eq!(QualityPreset::Potato60.ram_budget_mb(), 900);
        assert_eq!(QualityPreset::Balanced.ram_budget_mb(), 1800);
        assert_eq!(QualityPreset::Ultra.ram_budget_mb(), 3200);
        assert!(!QualityPreset::Potato60.shadow_enabled());
        assert!(QualityPreset::Balanced.shadow_enabled());
    }

    #[test]
    fn downscales_on_20ms_spikes_and_clamps_to_min() {
        let mut ctrl = FrameBudgetController::new(QualityPreset::Potato60);
        let min_scale = QualityPreset::Potato60.min_res_scale();

        for _ in 0..80 {
            ctrl.record_frame_time_ms(20.0);
        }

        assert!(ctrl.avg_frame_ms() > 19.5);
        assert!((ctrl.resolution_scale() - min_scale).abs() < 1e-9);
        assert!(ctrl.resolution_scale() >= 0.65);
    }

    #[test]
    fn recovers_on_10ms_frames_and_clamps_to_max() {
        let mut ctrl = FrameBudgetController::new(QualityPreset::Balanced);
        for _ in 0..50 {
            ctrl.record_frame_time_ms(22.0);
        }
        let low = ctrl.resolution_scale();
        assert!(low < 1.0);

        for _ in 0..120 {
            ctrl.record_frame_time_ms(10.0);
        }
        assert!((ctrl.resolution_scale() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn hysteresis_prevents_oscillation_in_deadband() {
        let mut ctrl = FrameBudgetController::new(QualityPreset::Balanced);
        // Feed frames slightly above and below 16.67ms within the 1.0ms deadband.
        for i in 0..40 {
            let ms = if i % 2 == 0 { 17.2 } else { 16.1 };
            ctrl.record_frame_time_ms(ms);
        }
        assert!((ctrl.resolution_scale() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn ignores_non_finite_and_negative_samples() {
        let mut ctrl = FrameBudgetController::new(QualityPreset::Ultra);
        let before = ctrl.record_frame_time_ms(14.0);
        assert!((ctrl.record_frame_time_ms(f64::NAN) - before).abs() < 1e-9);
        assert!((ctrl.record_frame_time_ms(-5.0) - before).abs() < 1e-9);
        assert!(ctrl.is_within_ram_budget(3000));
        assert!(!ctrl.is_within_ram_budget(3500));
    }
}
