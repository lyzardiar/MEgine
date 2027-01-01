use super::sprite_preview;
use crate::gizmo_drag::GizmoDragState;
use crate::state::EditorState;
use me_ecs::Entity;
use me_ui::{SplitAxis, UiRect};
use std::path::PathBuf;

// A thumb press delays the first preview. Keep its targets until the regular
// component or asset transaction takes ownership on horizontal motion.
#[derive(Clone, Debug)]
pub(crate) struct SliderThumb { x: f32, entities: Box<[Entity]>, asset: Option<PathBuf> }

impl SliderThumb {
    pub(crate) fn moved(&self, x: f32, state: &EditorState) -> bool {
        self.x != x && self.entities.as_ref() == state.inspected_entities() && (state.inspector_locked || self.asset == state.selected_asset)
    }
}

impl ActiveDrag {
    pub(crate) fn slider(id: String, rect: UiRect, thumb_x: Option<f32>, state: &EditorState) -> Self {
        let thumb = thumb_x.map(|x| SliderThumb { x, entities: state.inspected_entities().into(), asset: state.selected_asset.clone() });
        Self::Slider { id, rect, thumb }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum ActiveDrag {
    OneWay(crate::physics_2d::OneWayDrag),
    SceneRmbFly { start_pos: [f32; 2], rect: UiRect, moved: bool, previous_focus: super::FocusPanel },
    SceneAltOrbit,
    SceneAltZoom,
    Pan { rect: UiRect },
    PreviewOrbit,
    PreviewLightOrbit,
    Gizmo(GizmoDragState),
    Rect(crate::rect_tool::RectDrag),
    Mask(crate::canvas_clip_gizmos::MaskDrag),
    CanvasField(crate::inspector_canvas_control_actions::FieldDrag, Option<f32>),
    LocalizationParam(crate::localization_actions::ParamDrag),
    AudioAsset { source: Option<std::sync::Arc<crate::asset_db::relocation::MoveSource>>, pointer: crate::state::audio::input::AssetPointer },
    SpriteAsset { source: Option<std::sync::Arc<crate::asset_db::relocation::MoveSource>>, path: std::path::PathBuf, key: Option<me_asset::SpriteKey>, folder: bool, deferred_click: Option<bool>, inspector: Option<super::sprite_asset::Owners>, start: [f32; 2], moved: bool },
    SpriteSlice(Box<crate::sprite_slice_editor::SliceDrag>),
    SpritePreviewPan(sprite_preview::PreviewPan),
    HierReparent {
        entity: Entity,
        stable_id: u64,
        start: [f32; 2],
        active: bool,
        camera_canvas: Option<Box<[Entity]>>,
        preserve_inspector: bool,
        script_drop_owner: Option<Entity>,
        deferred_script_click: Option<bool>,
    },
    DockTab { src_path: String, src_idx: usize, tab_id: String, start_pos: [f32; 2], active: bool },
    DockSplitter { path: String, axis: SplitAxis, parent_rect: UiRect },
    FloatMove { wid: u64, offset: [f32; 2] },
    FloatResize { wid: u64, start_pos: [f32; 2], start_size: [f32; 2] },
    ScrubTransform(crate::inspector_actions::transforms::Scrub),
    ScrubUv { owner: Option<crate::asset_db::material_inspector::Target>, kind: String, start_x: f32, initial: Option<f32> },
    Slider { id: String, rect: UiRect, thumb: Option<SliderThumb> },
    FrameDebugPan { rect: UiRect },
    FrameDebugPick { rect: UiRect, start: [f32; 2], dragged: bool, can_confirm: bool },
    FrameDebugSplit { left: bool, start_x: f32, start_width: f32 },
    LeftSplitV { origin_y: f32, available: f32 },
    HierarchyScroll(crate::panels::hierarchy_scroll::Drag),
    Timeline2d(crate::timeline_2d_actions::PointerDrag),
    TimelineTangent(crate::timeline_curves::TangentDrag),
    BoneRotate(Box<crate::scene_skin2d_overlay::Drag>),
    TimelineKey { key: crate::tool_state::SelectedKeyframe, start: [f32; 2], lane_w: f32, channel: Option<(u8, f64)>, group: bool },
    TimelineMarquee,
    AnimNode { owner: Entity, state_idx: usize, start_cursor: [f32; 2], start_pos: [f32; 2] },
    AnimGraphLayout { node: crate::animator_sub_state_machine::LayoutNode, group: Option<u64>, start_cursor: [f32; 2], start_pos: [f32; 2] },
    AnimGraphLink { source: crate::animator_sub_state_machine::LinkSource, start_cursor: [f32; 2] },
    AnimRmb { start_pos: [f32; 2], panning: bool },
}
