//! Pure-Rust vehicle dynamics library for Hyperion City.
//!
//! Includes a Pacejka Magic Formula tire model with friction-circle clamping,
//! asymmetric bump/rebound suspension struts with anti-roll transfer, and a
//! 6-speed automatic drivetrain with torque curve interpolation and shift cut.

pub mod drivetrain;
pub mod pacejka;
pub mod suspension;

pub use drivetrain::{DrivetrainParams, DrivetrainState, TorqueCurve};
pub use pacejka::{
    compute_combined_tire_force, pacejka_force, CombinedTireForce, PacejkaParams, SurfaceType,
};
pub use suspension::{
    compute_anti_roll_transfer, solve_suspension_strut, SuspensionOutput, SuspensionParams,
    WheelSuspensionState,
};
