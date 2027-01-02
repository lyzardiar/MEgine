//! Independent Layer-4 bridge connecting:
//! 1. Scene Canvas components -> shared game layout, pointer input and ordered drawing
//! 2. `me_ui` AccessKit & computed layout snapshot -> `me_agent::ToolProvider` (`ui.tree`, `ui.hit_test`)
//!
//! Because this lives in a separate crate (NOT a Cargo feature on `me-ui`), Cargo feature
//! unification can NEVER leak `me-ecs` into `me-ui`.

use bevy_ecs::prelude::*;
#[cfg(feature = "agent-bridge")]
use me_agent::{AgentError, AgentHost, PermissionLevel, ToolProvider, ToolSpec};
use me_app::{App, Plugin};
use me_ui::{UiPainter, UiRect, UiTree};
#[cfg(feature = "agent-bridge")]
use parking_lot::RwLock;
#[cfg(feature = "agent-bridge")]
use serde_json::{json, Value};
#[cfg(feature = "agent-bridge")]
use std::sync::Arc;

// Canvas shares value types with me-script. A UI-only Web build has no VM to dispatch to.
const SCRIPT_CALLBACKS: bool = cfg!(any(not(target_arch = "wasm32"), feature = "script"));

mod canvas;
mod canvas_safe_area;
pub use me_ui::safe_area::{SafeAreaInsets, ScreenOrientation};
pub mod canvas_a11y;
mod canvas_actions;
mod canvas_controls;
mod canvas_dirty;
mod canvas_font;
mod canvas_font_vfs;
mod canvas_content_fit;
mod canvas_draw;
mod canvas_progress_bar;
mod canvas_scroll_inertia;
mod canvas_image_alpha_hit;
mod canvas_image_fill;
mod canvas_inline_sprites;
#[cfg(all(not(target_arch = "wasm32"), feature = "devtools-probes"))]
pub mod canvas_inline_sprite_replay;
mod canvas_dropdown;
mod canvas_slider;
mod canvas_standard_controls;
mod canvas_text_links;
#[cfg(feature = "devtools-probes")]
mod canvas_text_links_verify;
pub mod canvas_toggle;
pub mod canvas_sprite_swap;
#[cfg(all(not(target_arch = "wasm32"), feature = "devtools-probes"))]
pub mod canvas_sprite_swap_probe;
pub use canvas_dropdown::OpenDropdownState;
mod canvas_focus;
mod canvas_group;
mod canvas_fit_scroll;
#[cfg(not(target_arch = "wasm32"))]
pub mod scene_sprite_warmup;
pub mod canvas_replay;
#[cfg(all(not(target_arch = "wasm32"), feature = "devtools-probes"))]
pub mod canvas_multi_touch_replay;
mod canvas_touch_input;
pub use me_script::ScriptPointerInput;
pub use canvas_touch_input::{CanvasGameTouches, CanvasTouchEvent, CanvasTouchInput, CanvasTouchKey, CanvasTouchPhase, begin_game_touches, cancel_game_touches, publish_game_touch, submit_game_touch_input};
#[cfg(feature = "devtools-probes")]
pub mod canvas_event_trigger_replay;
#[cfg(feature = "devtools-probes")]
pub mod canvas_virtual_list_replay;
pub mod input_actions;
#[cfg(all(not(target_arch = "wasm32"), feature = "legacy-scene-import", any(test, feature = "devtools-probes")))]
pub mod canvas_alpha_hit_replay;
#[cfg(all(not(target_arch = "wasm32"), feature = "devtools-probes"))]
pub mod canvas_pixel_snap_replay;
#[cfg(feature = "devtools-probes")]
pub mod canvas_replay_trace;
mod canvas_focus_geometry;
mod canvas_input;
mod canvas_scrollbar_input;
mod canvas_mask;
mod canvas_input_field;
mod canvas_layout;
#[cfg(feature = "canvas-layout-replay")]
extern crate self as me_ui_bridge;
#[cfg(feature = "canvas-layout-replay")]
pub mod canvas_layout_flush_replay;
pub mod canvas_localization;
mod canvas_nav_input;
mod canvas_projection;
mod canvas_screen;
mod canvas_scroll;
mod canvas_script_scroll;
mod canvas_scrollbar;
mod canvas_script_layout;
pub use canvas_script_layout::CanvasLayoutMeasure;
#[cfg(test)]
mod canvas_controls_tests;
#[cfg(test)]
mod canvas_content_fit_tests;
#[cfg(test)]
mod canvas_dirty_tests;
#[cfg(test)]
mod canvas_font_tests;
#[cfg(test)]
mod canvas_focus_tests;
#[cfg(test)]
mod canvas_group_tests;
#[cfg(test)]
mod canvas_layout_tests;
#[cfg(test)]
mod canvas_modes_tests;
#[cfg(test)]
mod canvas_tests;

pub use canvas::{CanvasDiagnostic, CanvasFrame, CanvasHit, CanvasHitDetail, CanvasIssue, CanvasLocalPoint, CanvasNode, CanvasOwner, CanvasRoot, CanvasView, canvas_layout, canvas_layout_for_scaler, first_active_overlay, layout_frame, layout_frame_with_text, rect_spec};
pub use canvas_dirty::CanvasPerfMetrics;
pub use canvas_progress_bar::sync_progress_bars;
pub use canvas_scroll_inertia::{ScrollInertiaState, advance_scroll_inertia, elastic_rubber_band};
pub use canvas_screen::{CanvasScreenCamera, CanvasScreenPlan, CanvasScreenPresentation, CanvasScreenSpan, ScreenCameraTargets2D};
mod canvas_drag_drop;
pub use canvas_drag_drop::{CanvasDragCancel, CanvasDragCapture, CanvasDragCounters, CanvasDragDispatch, CanvasDragEvent, CanvasDragPhase, CanvasDragStatus, CanvasDropOutcome, DropZoneVisualOverride};
pub use canvas_input::{CanvasEventTriggerDiagnostic, CanvasEventTriggerRoute, CanvasEventTriggerTraceRow, CanvasTooltipState, TooltipInputBoundary};
#[cfg(feature = "devtools-probes")]
pub mod canvas_stack_probe;
#[cfg(all(not(target_arch = "wasm32"), feature = "legacy-scene-import", any(test, feature = "devtools-probes")))]
pub mod line_renderer_2d_evidence;
#[cfg(all(not(target_arch = "wasm32"), feature = "devtools-probes"))]
pub mod virtual_camera_2d_replay;
#[cfg(feature = "devtools-probes")]
pub mod canvas_aspect_ratio_probe;
#[cfg(all(not(target_arch = "wasm32"), feature = "devtools-probes"))]
pub mod canvas_rect_mask_softness_probe;
#[cfg(all(not(target_arch = "wasm32"), feature = "devtools-probes"))]
pub mod canvas_text_overflow_report;
#[cfg(test)]
mod canvas_screen_tests;
pub use canvas_projection::overlay_plane;
pub use canvas_a11y::{CanvasA11y, CanvasA11yDispatch, CanvasA11yGate, CanvasA11yHostState, CanvasA11yPrepareError, CanvasA11yRequest, CanvasA11ySnapshot};
mod canvas_virtual_list;
mod canvas_virtual_list_script;
pub use canvas_virtual_list::{CanvasVirtualListAlign, CanvasVirtualListEvent, CanvasVirtualListScroll, CanvasVirtualListState, CanvasVirtualRowControlValue, CanvasVirtualRowIdentity};
pub use canvas_input::PressedRowIdentity;
pub use canvas_actions::CanvasClick;
pub use canvas_text_links::{CanvasLinkCancel, CanvasLinkCancelReason, CanvasLinkClick, CanvasRichTextPaint};
#[cfg(any(test, feature = "devtools-probes"))]
mod canvas_raycast_replay;
#[cfg(any(test, feature = "devtools-probes"))]
pub use canvas_raycast_replay::verify_canvas_raycast_all;
#[cfg(feature = "devtools-probes")]
pub use canvas_text_links_verify::verify_canvas_text_links;
pub use canvas_content_fit::{CanvasAspectFitIssue, CanvasAspectFitStatus, CanvasLayoutAxis, CanvasLayoutAxisSource, CanvasTextIntrinsic, ContentFitIssue, ContentFitIssueKind};
pub use canvas_controls::{CanvasControlDiagnostic, CanvasControlIssue};
pub use canvas_image_alpha_hit::{CanvasImageAlphaHitFailure, CanvasImageAlphaHitProbe, CanvasImageAlphaSourceIssue};
#[cfg(feature = "ron-format")]
mod canvas_raw_image;
#[cfg(feature = "ron-format")]
pub use canvas_raw_image::CanvasRawImageAssets;
pub use canvas_draw::{CanvasDrawCommand, CanvasPrimitive, CanvasSprite, evaluate_image_gradient};
pub use canvas_mask::{CanvasImageAlphaSnapshot, CanvasImageAlphaUnavailable, CanvasMaskAssets, CanvasMaskObservation, CanvasMaskSampler};
pub use canvas_inline_sprites::{CanvasInlineSpriteAssets, CanvasInlineSpriteBox, CanvasInlineSpriteProbe};
pub use canvas_font_vfs::{CanvasFontVfsError, CanvasTextFrameMetrics, CanvasTextLineMetrics};
pub use canvas_font::{CanvasFontAssets, CanvasFontScope, MissingFontAssetDiagnostic};
pub use canvas_focus::{CanvasFocusDiagnostic, CanvasFocusIssue, CanvasFocusState};
pub use canvas_nav_input::{CanvasCancelSource, CanvasImeRequest, CanvasNavConsumption, CanvasNavInput, CanvasNavOutput};
pub use canvas_input::{CanvasAspectFitDiagnostic, CanvasCancelReason, CanvasPointerEvent, CanvasPointerSample, CanvasReceiver, CanvasRuntime, MOUSE_POINTER_ID};
pub use canvas_scrollbar_input::{CanvasScrollbarChange, CanvasScrollbarChangeSource};
pub use canvas_layout::{LayoutDiagnostic, LayoutDriver, LayoutElementFallback, LayoutGroupInfo};
pub use canvas_input_field::{CanvasImeEvent, CanvasInputHistory, CanvasInputState, CanvasKeySample, CanvasTextResult};
pub use canvas_scroll::{CanvasScrollStatus, CanvasWheelDelta, CanvasWheelResult, CanvasWheelSample};
pub use canvas_scrollbar::{CanvasScrollbarIssue, CanvasScrollbarStatus};
pub use me_ui::canvas_clip::{CanvasClip, ClipChainId, ClipRect};
pub use me_ui::pointer::{ButtonState, PointerAction, SelectableVisualState};
pub use me_ui::rect_layout::CanvasViewport;

#[derive(Component, Clone, Debug)]
pub struct GameUiCanvas {
    pub title: String,
    pub visible: bool,
}

#[cfg(test)]
mod ss03_reference_tests;

pub struct GameUiBridgePlugin;

impl Plugin for GameUiBridgePlugin {
    fn name(&self) -> &'static str {
        "me.ui_bridge"
    }

    fn build(&self, app: &mut App) {
        app.world.register_component::<me_scene::UiCanvas>();
        app.world.register_component::<me_scene::CanvasGroup>();
        app.world.register_component::<me_scene::CanvasScaler>();
        app.world.register_component::<me_scene::RectTransform>();
        app.world.register_component::<me_scene::UiImage>();
        app.world.register_component::<me_scene::UiText>();
        app.world.register_component::<me_scene::UiTextLinks>();
        app.world.register_component::<me_scene::UiButton>();
        app.world.register_component::<me_scene::UiNavigation>();
        app.world.register_component::<me_scene::UiLayoutGroup>();
        app.world.register_component::<me_scene::UiLayoutElement>();
        app.world.register_component::<me_scene::RectMask2D>();
        app.world.register_component::<me_scene::ScrollRect>();
        app.world.register_component::<me_scene::UiInputField>();
        app.world.register_component::<me_scene::UiProgressBar>();
        app.world.init_resource::<CanvasRuntime>();
    }
}

#[derive(Clone, Debug)]
pub struct UiSnapshotNode {
    pub id: u64,
    pub role: String,
    pub label: String,
    pub rect: UiRect,
}

/// Thread-safe (`Send + Sync`) AccessKit + layout snapshot published after `UiTree::compute_layout`.
#[derive(Clone, Debug, Default)]
pub struct UiAutomationSnapshot {
    pub nodes: Vec<UiSnapshotNode>,
}

impl UiAutomationSnapshot {
    pub fn capture(tree: &UiTree) -> Self {
        let update = UiPainter::build_accesskit_update(tree, None);
        let nodes = update
            .nodes
            .into_iter()
            .map(|(id, node)| {
                let bounds = node.bounds().unwrap_or_default();
                UiSnapshotNode {
                    id: id.0,
                    role: format!("{:?}", node.role()),
                    label: node.label().unwrap_or_default().to_owned(),
                    rect: UiRect {
                        x: bounds.x0 as f32,
                        y: bounds.y0 as f32,
                        width: (bounds.x1 - bounds.x0) as f32,
                        height: (bounds.y1 - bounds.y0) as f32,
                    },
                }
            })
            .collect();
        Self { nodes }
    }
}

/// Registers `ui.*` automation tools into `me-agent` backed by `me-ui`'s AccessKit snapshot.
#[cfg(feature = "agent-bridge")]
pub struct UiAutomationToolProvider {
    pub snapshot: Arc<RwLock<UiAutomationSnapshot>>,
}

#[cfg(feature = "agent-bridge")]
impl ToolProvider for UiAutomationToolProvider {
    fn namespace(&self) -> &str {
        "ui"
    }

    fn specs(&self) -> Vec<ToolSpec> {
        vec![
            ToolSpec {
                name: "ui.tree".into(),
                description: "Inspect the current AccessKit UI accessibility & widget layout tree".into(),
                permission: PermissionLevel::ReadOnly,
            },
            ToolSpec {
                name: "ui.hit_test".into(),
                description: "Hit-test the UI snapshot at logical coordinates (x, y)".into(),
                permission: PermissionLevel::ReadOnly,
            },
        ]
    }

    fn invoke(
        &self,
        tool_name: &str,
        params: Value,
        _host: &mut AgentHost<'_>,
    ) -> Result<Value, AgentError> {
        let snap = self.snapshot.read();
        match tool_name {
            "ui.tree" => {
                let items: Vec<Value> = snap
                    .nodes
                    .iter()
                    .map(|n| {
                        json!({
                            "id": n.id,
                            "role": n.role,
                            "label": n.label,
                            "rect": [n.rect.x, n.rect.y, n.rect.width, n.rect.height],
                        })
                    })
                    .collect();
                Ok(json!({ "nodeCount": items.len(), "nodes": items }))
            }
            "ui.hit_test" => {
                let x = params.get("x").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let y = params.get("y").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let hit = snap
                    .nodes
                    .iter()
                    .rev()
                    .find(|n| n.rect.contains(x, y))
                    .map(|n| json!({ "id": n.id, "name": n.label, "role": n.role }));
                Ok(json!({ "hit": hit }))
            }
            other => Err(AgentError::UnknownTool(other.to_owned())),
        }
    }
}

#[cfg(all(test, feature = "agent-bridge"))]
mod tests {
    use super::*;
    use me_agent::{AgentKernel, AgentSandboxConfig};
    use me_ui::{FlexDir, UiStyle, WidgetKind};

    #[test]
    fn agent_inspects_me_ui_via_tool_provider_without_ecs_leak() {
        let mut tree = UiTree::new();
        let root = tree.spawn(
            "EditorRoot",
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Row,
                width: Some(1280.0),
                height: Some(720.0),
                ..Default::default()
            },
        );
        let btn = tree.spawn(
            "PlayButton",
            WidgetKind::Button {
                label: "Play".into(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(80.0),
                height: Some(28.0),
                ..Default::default()
            },
        );
        tree.add_child(root, btn);
        tree.set_root(root);
        tree.compute_layout(1280.0, 720.0);

        let snap = Arc::new(RwLock::new(UiAutomationSnapshot::capture(&tree)));
        let mut kernel = AgentKernel::new(AgentSandboxConfig::default());
        kernel.register_provider(Box::new(UiAutomationToolProvider { snapshot: snap }));

        let mut app = App::new();
        let mut host = AgentHost {
            app: &mut app,
            renderer: None,
        };
        let res = kernel.dispatch("ui.tree", json!({}), &mut host).unwrap();
        assert_eq!(res["nodeCount"], json!(2));
        let hit = kernel
            .dispatch("ui.hit_test", json!({ "x": 10.0, "y": 10.0 }), &mut host)
            .unwrap();
        assert_eq!(hit["hit"]["name"], json!("PlayButton"));
    }
}
pub mod render_texture;
