use super::sprite_preview;
use crate::gizmo_drag::GizmoDragState;
use me_ecs::{Entity, LocalTransform};
use me_ui::{SplitAxis, UiRect};

#[derive(Clone, Debug)]
pub(crate) struct TransformScrub {
    owner: Entity,
    kind: String,
    start_x: f32,
    initial: LocalTransform,
    preview: LocalTransform,
    moved: bool,
    started_in_play: bool,
}

impl TransformScrub {
    pub(super) fn new(owner: Entity, kind: &str, x: f32, initial: LocalTransform, playing: bool) -> Self {
        Self { owner, kind: kind.into(), start_x: x, initial, preview: initial, moved: false, started_in_play: playing }
    }

    pub(super) fn motion(&mut self, x: f32, state: &super::EditorState, app: &mut super::App) -> bool {
        if state.inspected_entity() != Some(self.owner) || state.is_playing != self.started_in_play
            || app.world.get::<LocalTransform>(self.owner) != Some(&self.preview) { return false; }
        let dx = x - self.start_x;
        self.moved |= dx.abs() >= 3.0;
        if self.moved {
            self.preview = crate::controls_ctx::scrub_transform_value(&self.kind, dx, self.initial, state.uniform_scale_lock);
            if let Some(mut live) = app.world.get_mut::<LocalTransform>(self.owner) { *live = self.preview; }
        }
        true
    }

    pub(super) fn finish(self, commit: bool, state: &mut super::EditorState, app: &mut super::App) {
        if state.is_playing != self.started_in_play || app.world.get::<LocalTransform>(self.owner) != Some(&self.preview) { return; }
        let commit = commit && state.inspected_entity() == Some(self.owner);
        if self.initial != self.preview {
            // Restore before applying SetTransform so undo captures the original value.
            if let Some(mut live) = app.world.get_mut::<LocalTransform>(self.owner) { *live = self.initial; }
            if commit {
                state.edit_transform(app, self.owner, |tr| *tr = self.preview, "scrub_transform");
            } else {
                state.sync_after_scene_edit(app);
            }
        } else if commit && !self.moved {
            crate::inspector_actions::begin_transform_edit(state, app, &self.kind);
        }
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
    Gizmo(GizmoDragState),
    Rect(crate::rect_tool::RectDrag),
    Mask(crate::canvas_clip_gizmos::MaskDrag),
    CanvasField(crate::inspector_canvas_control_actions::FieldDrag),
    LocalizationParam(crate::localization_actions::ParamDrag),
    AudioAsset { source: Option<std::sync::Arc<crate::asset_db::relocation::MoveSource>>, path: std::path::PathBuf, start: [f32; 2], double: bool },
    SpriteAsset { source: Option<std::sync::Arc<crate::asset_db::relocation::MoveSource>>, path: std::path::PathBuf, key: Option<me_asset::SpriteKey>, folder: bool, deferred_click: Option<bool>, start: [f32; 2], moved: bool },
    SpriteSlice(Box<crate::sprite_slice_editor::SliceDrag>),
    SpritePreviewPan(sprite_preview::PreviewPan),
    HierReparent {
        entity: Entity,
        stable_id: u64,
        start: [f32; 2],
        active: bool,
        camera_canvas: Option<Entity>,
        preserve_inspector: bool,
        script_drop_owner: Option<Entity>,
        deferred_script_click: Option<bool>,
    },
    DockTab { src_path: String, src_idx: usize, tab_id: String, start_pos: [f32; 2], active: bool },
    DockSplitter { path: String, axis: SplitAxis, parent_rect: UiRect },
    FloatMove { wid: u64, offset: [f32; 2] },
    FloatResize { wid: u64, start_pos: [f32; 2], start_size: [f32; 2] },
    ScrubTransform(TransformScrub),
    ScrubUv { kind: String, start_x: f32 },
    Slider { id: String, rect: UiRect },
    FrameDebugPan { rect: UiRect },
    FrameDebugPick { rect: UiRect, start: [f32; 2], dragged: bool, can_confirm: bool },
    FrameDebugSplit { left: bool, start_x: f32, start_width: f32 },
    LeftSplitV { origin_y: f32, available: f32 },
    HierarchyScroll(crate::panels::hierarchy_scroll::Drag),
    Timeline2d(crate::timeline_2d_actions::PointerDrag),
    BoneRotate(Box<crate::scene_skin2d_overlay::Drag>),
    TimelineKey { track: u8, idx: usize, lane_x: f32, lane_w: f32 },
    AnimNode { state_idx: usize, start_cursor: [f32; 2], start_pos: [f32; 2] },
    AnimGraphLayout { node: crate::animator_sub_state_machine::LayoutNode, group: Option<u64>, start_cursor: [f32; 2], start_pos: [f32; 2] },
    AnimGraphLink { source: crate::animator_sub_state_machine::LinkSource, start_cursor: [f32; 2] },
    AnimRmb { start_pos: [f32; 2], panning: bool },
}
