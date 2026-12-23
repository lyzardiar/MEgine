use super::sprite_preview;
use crate::gizmo_drag::GizmoDragState;
use me_ecs::Entity;
use me_ui::{SplitAxis, UiRect};

#[derive(Clone, Debug)]
pub(crate) enum ActiveDrag {
    OneWay(crate::physics_2d::OneWayDrag),
    SceneRmbFly { start_pos: [f32; 2], rect: UiRect, moved: bool },
    SceneAltOrbit,
    SceneAltZoom,
    Pan,
    PreviewOrbit,
    Gizmo(GizmoDragState),
    Rect(crate::rect_tool::RectDrag),
    Mask(crate::canvas_clip_gizmos::MaskDrag),
    CanvasField(crate::inspector_canvas_control_actions::FieldDrag),
    LocalizationParam(crate::localization_actions::ParamDrag),
    AudioAsset { path: std::path::PathBuf, start: [f32; 2], double: bool },
    SpriteAsset { path: std::path::PathBuf, key: Option<me_asset::SpriteKey>, folder: bool, deferred_click: Option<bool>, inspector: Option<super::sprite_asset::Owners>, start: [f32; 2], moved: bool },
    SpriteSlice(Box<crate::sprite_slice_editor::SliceDrag>),
    SpritePreviewPan(sprite_preview::PreviewPan),
    HierReparent { entity: Entity, stable_id: u64, start: [f32; 2], active: bool, camera_canvas: Option<Entity>, preserve_inspector: bool },
    DockTab { src_path: String, src_idx: usize, label: String, start_pos: [f32; 2], active: bool },
    DockSplitter { path: String, axis: SplitAxis, parent_rect: UiRect },
    FloatMove { wid: u64, offset: [f32; 2] },
    FloatResize { wid: u64, start_pos: [f32; 2], start_size: [f32; 2] },
    ScrubTransform(crate::inspector_actions::transforms::Scrub),
    ScrubUv { owner: crate::asset_db::material_inspector::Target, kind: String, start_x: f32, initial: Option<f32> },
    Slider { id: String, rect: UiRect },
    FrameDebugPan { rect: UiRect },
    FrameDebugPick { rect: UiRect, start: [f32; 2], dragged: bool, can_confirm: bool },
    FrameDebugSplit { left: bool, start_x: f32, start_width: f32 },
    LeftSplitV { start_y: f32, start_val: f32 },
    Timeline2d(crate::timeline_2d_actions::PointerDrag),
    BoneRotate(Box<crate::scene_skin2d_overlay::Drag>),
    TimelineKey { key: crate::tool_state::SelectedKeyframe, start_x: f32, lane_w: f32 },
    AnimNode { owner: Entity, state_idx: usize, start_cursor: [f32; 2], start_pos: [f32; 2] },
    AnimGraphLayout { node: crate::animator_sub_state_machine::LayoutNode, group: Option<u64>, start_cursor: [f32; 2], start_pos: [f32; 2] },
    AnimGraphLink { source: crate::animator_sub_state_machine::LinkSource, start_cursor: [f32; 2] },
    AnimRmb { start_pos: [f32; 2], panning: bool },
}
