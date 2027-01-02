//! MEngine v2 Layer-0 foundation crate.
//!
//! Provides math re-exports, `.meta`-compatible asset GUIDs, flat generational pools,
//! zero-`serde_json` stable-UUID reflection metadata, 4-byte aligned POD command framing,
//! and unified `tracing` + `puffin` telemetry.

pub mod camera_follow_2d;
pub mod camera_polygon_2d;
pub mod canvas_group_math;
pub mod cooked;
pub mod drag_drop;
#[doc(hidden)]
pub mod canvas_layout_probe;
mod follow_transition;
pub mod font_ref;
pub mod fs_safe;
pub mod hash;
pub mod id;
pub mod image_fill;
mod joint_pose_2d;
pub mod nav_types;
pub mod physics_material_2d;
pub mod pod_ring;
pub mod rect_layout;
pub mod reflect;
pub mod remote_profiler;
mod script_hooks;
pub mod shadow_2d;
pub mod slider_math;
pub mod sort;
pub mod spline_shape_2d;
pub mod sprite_geometry;
pub mod telemetry;
pub mod time;
pub mod virtual_list_identity;
pub mod virtual_list_math;

pub use cooked::{CookedMesh, CookedTexture, CookedTextureFormat, CookedVertex, MipSlice};
pub use follow_transition::FollowTransitionMode;
pub use font_ref::{FontAssetRef, FontFaceKey, MAX_FALLBACK_FONTS};
pub use glam::{
    Affine3A, EulerRot, IVec2, IVec3, Mat2, Mat3, Mat4, Quat, UVec2, UVec3, Vec2, Vec3, Vec3A, Vec4,
};
pub use hash::{FxHashMap, FxHashSet, FxHasher};
pub use id::{AssetGuid, FlatSlotPool, Handle, TypeUuid};
pub use image_fill::{ImageFillConfig, ImageFillGeometry, ImageFillMethod, UnitPolygon, UnitPolygonList, normalize_fill_amount};
pub use joint_pose_2d::JointPose2D;
pub use physics_material_2d::{PhysicsMaterial2DData, PhysicsMaterialCombine2D, normalize_material_guid};
pub use pod_ring::{PodCommandReader, PodCommandWriter, PodFrameError};
pub use reflect::{
    FieldConstraints, FieldKind, FieldMeta, ReflectError, ReflectedType, SchemaVersion, TypeMeta,
    TypeRegistry,
};
pub use script_hooks::{ScriptHook, is_reserved_animation_event_function};
pub use sprite_geometry::{SpriteDrawMode, SpriteTileMode};
pub use telemetry::{init_telemetry, new_profiler_frame};

/// Shared 8-byte header magic for `rkyv`-encoded configuration and metadata blobs.
pub const MEBIN_MAGIC: &[u8; 8] = b"MEBIN01\0";
