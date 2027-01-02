use super::{CameraStackMember2D, CameraStackRole2D, ScreenCameraIdentity2D};
#[cfg(feature = "editor-gizmos")]
use crate::FrameCaptureReport;
#[cfg(feature = "editor-gizmos")]
use me_ecs::Entity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraStackDebugPhase2D { Single, World, WorldCanvas, CameraCanvas, GlobalCanvas, Resolve }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraStackDebugScope2D {
    pub phase: CameraStackDebugPhase2D,
    pub order: Option<usize>,
    pub role: Option<CameraStackRole2D>,
    pub camera: Option<ScreenCameraIdentity2D>,
}

impl CameraStackDebugScope2D {
    pub(crate) fn member(order: usize, member: &CameraStackMember2D) -> Self {
        Self { phase: CameraStackDebugPhase2D::World, order: Some(order), role: Some(member.role), camera: member.identity }
    }

    pub(crate) fn global(phase: CameraStackDebugPhase2D) -> Self { Self { phase, order: None, role: None, camera: None } }
    pub(crate) fn phase(self, phase: CameraStackDebugPhase2D) -> Self { Self { phase, ..self } }

    #[cfg(feature = "editor-gizmos")]
    pub(crate) fn submit_label(self, label: &str) -> String {
        let phase = match self.phase {
            CameraStackDebugPhase2D::Single => "single", CameraStackDebugPhase2D::World => "world", CameraStackDebugPhase2D::WorldCanvas => "world_canvas",
            CameraStackDebugPhase2D::CameraCanvas => "camera_canvas", CameraStackDebugPhase2D::GlobalCanvas => "global_canvas", CameraStackDebugPhase2D::Resolve => "resolve",
        };
        if let (Some(order), Some(role), Some(camera)) = (self.order, self.role, self.camera) {
            let id = camera.stable_id.map_or_else(|| "-".into(), |id| id.to_string());
            format!("camera_stack_2d/{phase}/{role:?}/{order}/{}/{id}/{label}", camera.entity.to_bits())
        } else { format!("camera_stack_2d/{phase}/{label}") }
    }

    #[cfg(feature = "editor-gizmos")]
    fn from_submit_label(label: &str) -> Option<Self> {
        use CameraStackDebugPhase2D::*;
        let mut parts = label.strip_prefix("camera_stack_2d/")?.split('/');
        let phase = match parts.next()? { "single" => Single, "world" => World, "world_canvas" => WorldCanvas, "camera_canvas" => CameraCanvas,
            "global_canvas" => GlobalCanvas, "resolve" => Resolve, _ => return None };
        if matches!(phase, GlobalCanvas | Resolve) { return Some(Self::global(phase)); }
        let role = match parts.next()? { "Single" => CameraStackRole2D::Single, "Base" => CameraStackRole2D::Base, "Overlay" => CameraStackRole2D::Overlay, _ => return None };
        let order = parts.next()?.parse().ok()?;
        let entity = Entity::try_from_bits(parts.next()?.parse().ok()?)?;
        let stable_id = match parts.next()? { "-" => None, id => Some(id.parse().ok()?) };
        Some(Self { phase, order: Some(order), role: Some(role), camera: Some(ScreenCameraIdentity2D { entity, stable_id }) })
    }
}

#[cfg(feature = "editor-gizmos")]
impl FrameCaptureReport {
    /// Camera identity and phase are recorded in the submit label and retained in serialized reports.
    pub fn camera_stack_pass(&self, pass_index: u32) -> Option<CameraStackDebugScope2D> {
        let submit = self.passes.get(pass_index as usize)?.submit_index;
        CameraStackDebugScope2D::from_submit_label(self.submits.get(submit as usize)?)
    }
}
