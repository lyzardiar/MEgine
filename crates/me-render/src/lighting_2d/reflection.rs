use super::{Light2D, Light2DKind, LightMode2D, ShadowCaster2D, ShadowShape2D, SortingLayerMask2D};
use crate::SpriteRenderer;
use me_base::{FieldConstraints, FieldKind, FieldMeta, ReflectedType, SchemaVersion, TypeMeta, TypeUuid};

const KIND: TypeUuid = TypeUuid::from_name("me.render.Light2DKind");
const MODE: TypeUuid = TypeUuid::from_name("me.render.LightMode2D");
const MASK: TypeUuid = TypeUuid::from_name("me.render.SortingLayerMask2D");
const SHAPE: TypeUuid = TypeUuid::from_name("me.render.ShadowShape2D");
const VERTICES: TypeUuid = TypeUuid::from_name("me.render.Light2DShapeVertices");

macro_rules! field {
    ($owner:ty, $field:ident, $ty:ty, $kind:expr, $range:expr) => {
        FieldMeta {
            name: stringify!($field), kind: $kind, offset: std::mem::offset_of!($owner, $field), size: std::mem::size_of::<$ty>(),
            constraints: FieldConstraints { range: $range, step: None, read_only: false },
        }
    };
}

macro_rules! reflect {
    ($ty:ty, $uuid:expr, $name:literal, $fields:expr) => {
        impl ReflectedType for $ty {
            fn type_meta() -> TypeMeta {
                TypeMeta { uuid: $uuid, name: $name, version: SchemaVersion(1),
                    size: std::mem::size_of::<Self>(), align: std::mem::align_of::<Self>(), is_pod: false, fields: $fields }
            }
        }
    };
}

// The registry describes these enum fields as structured, non-POD values. Serde owns their variants.
reflect!(Light2DKind, KIND, "me.render.Light2DKind", &[]);
reflect!(LightMode2D, MODE, "me.render.LightMode2D", &[]);
reflect!(SortingLayerMask2D, MASK, "me.render.SortingLayerMask2D", &[]);
reflect!(ShadowShape2D, SHAPE, "me.render.ShadowShape2D", &[]);

reflect!(Light2D, TypeUuid::from_name("me.render.Light2D"), "me.render.Light2D", &[
    field!(Light2D, enabled, bool, FieldKind::Bool, None),
    field!(Light2D, kind, Light2DKind, FieldKind::Struct(KIND), None),
    field!(Light2D, color, [f32; 3], FieldKind::Vec3, Some((0.0, 1.0))),
    field!(Light2D, intensity, f32, FieldKind::F32, Some((0.0, 64.0))),
    field!(Light2D, target_sorting_layers, SortingLayerMask2D, FieldKind::Struct(MASK), None),
    field!(Light2D, inner_radius, f32, FieldKind::F32, Some((0.0, 1024.0))),
    field!(Light2D, outer_radius, f32, FieldKind::F32, Some((0.0, 1024.0))),
    field!(Light2D, falloff_exponent, f32, FieldKind::F32, Some((0.1, 16.0))),
    field!(Light2D, shadows_enabled, bool, FieldKind::Bool, None),
    field!(Light2D, shadow_strength, f32, FieldKind::F32, Some((0.0, 1.0))),
    field!(Light2D, height, f32, FieldKind::F32, Some((0.05, 256.0))),
    field!(Light2D, inner_angle_deg, f32, FieldKind::F32, Some((0.0, 360.0))),
    field!(Light2D, outer_angle_deg, f32, FieldKind::F32, Some((1.0, 360.0))),
    field!(Light2D, shape_vertices, Vec<[f32; 2]>, FieldKind::Struct(VERTICES), None),
    field!(Light2D, falloff_distance, f32, FieldKind::F32, Some((0.0, 512.0))),
    field!(Light2D, shadow_softness, f32, FieldKind::F32, Some((0.0, 2.0))),
    field!(Light2D, global_normal_dir, [f32; 3], FieldKind::Vec3, None),
]);

reflect!(ShadowCaster2D, TypeUuid::from_name("me.render.ShadowCaster2D"), "me.render.ShadowCaster2D", &[
    field!(ShadowCaster2D, enabled, bool, FieldKind::Bool, None),
    field!(ShadowCaster2D, shape, ShadowShape2D, FieldKind::Struct(SHAPE), None),
    field!(ShadowCaster2D, self_shadows, bool, FieldKind::Bool, None),
    field!(ShadowCaster2D, target_sorting_layers, SortingLayerMask2D, FieldKind::Struct(MASK), None),
]);

reflect!(SpriteRenderer, TypeUuid::from_name("me.render.SpriteRenderer"), "me.render.SpriteRenderer", &[
    field!(SpriteRenderer, light_mode, LightMode2D, FieldKind::Struct(MODE), None),
    field!(SpriteRenderer, normal_scale, f32, FieldKind::F32, Some((0.0, 2.0))),
]);

pub(super) fn register(app: &mut me_app::App) {
    app.register_type::<Light2DKind>().register_type::<LightMode2D>().register_type::<SortingLayerMask2D>()
        .register_type::<ShadowShape2D>().register_type::<Light2D>().register_type::<ShadowCaster2D>().register_type::<SpriteRenderer>();
}
