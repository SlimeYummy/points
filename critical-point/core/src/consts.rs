use glam::Vec3A;
use glam_ext::Vec2xz;

pub const FPS_U32: u32 = 30;
pub const FPS_USIZE: usize = FPS_U32 as usize;
pub const FPS: f32 = FPS_U32 as f32; // frames per second
pub const SPF: f32 = 1.0 / FPS; // seconds per frame

pub const CFG_FPS: f32 = 60.0;
pub const CFG_SPF: f32 = 1.0 / CFG_FPS;

pub const STD_FPS_U32: u32 = 15;
pub const STD_FPS_USIZE: u32 = STD_FPS_U32 as u32;
pub const STD_FPS: f32 = STD_FPS_U32 as f32;
pub const STD_SPF: f32 = 1.0 / STD_FPS;

pub const KB: usize = 1024;
pub const MB: usize = 1024 * KB;
pub const GB: usize = 1024 * MB;

pub const MAX_PLAYER: usize = 8;
pub const MAX_INPUT_WINDOW: u32 = 1 * FPS_U32;

pub const EQUIPMENT_MAX_COUNT: usize = 3;
pub const ACCESSORY_MAX_COUNT: usize = 4;
pub const MAX_ENTRY_PLUS: u32 = 3;

pub const INVALID_ACTION_ID: u32 = u32::MAX;
pub const INVALID_ANIMATION_ID: u16 = u16::MAX;
pub const INVALID_AI_TASK_ID: u32 = u32::MAX;

pub const MAX_JOINT_WEIGHTS_TABLE: usize = 255 - 1;
pub const EMPTY_JOINT_WEIGHT_INDEX: u8 = 255;

/// The max animaitons count for an action
pub const MAX_ACTION_ANIMATIONS: usize = 6;
/// The max layers count for an animation
pub const MAX_ANIMATION_LAYERS: usize = 4;

pub const MAX_WALK_DIR_LENGTH: f32 = 0.5;
pub const MIN_RUN_DIR_LENGTH: f32 = 0.5;

/// default camera direction
pub const DEFAULT_CAMERA_DIR_2D: Vec2xz = Vec2xz::NEG_Z;
/// default camera direction
pub const DEFAULT_CAMERA_DIR_3D: Vec3A = Vec3A::NEG_Z;
/// default camera angle (XZ plane, in radians)
pub const DEFAULT_CAMERA_ANGLE_2D: f32 = std::f32::consts::FRAC_PI_2;

/// default character toward direction
pub const DEFAULT_TOWARD_DIR_2D: Vec2xz = Vec2xz::Z;
/// default character toward direction
pub const DEFAULT_TOWARD_DIR_3D: Vec3A = Vec3A::Z;
/// default character toward angle (XZ plane, in radians)
pub const DEFAULT_TOWARD_ANGLE_2D: f32 = -std::f32::consts::FRAC_PI_2;

pub const MAX_HIT_TIMES_PER_FRAME: u16 = 100;

#[cfg(test)]
pub const TEST_TMP_PATH: &str = "../../test-tmp";
#[cfg(test)]
pub const TEST_TMPL_PATH: &str = "../../test-tmp/test-template";
#[cfg(test)]
pub const TEST_ASSET_PATH: &str = "../../test-tmp/test-asset";
#[cfg(test)]
pub const TEST_WASM_PATH: &str = "../../turning-point-wasm/target/wasm32-unknown-unknown/debug/turning_point.wasm";
