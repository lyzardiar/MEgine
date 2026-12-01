use me_ecs::{Entity, Resource, World};
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Exception, IntoJs, Value};

/// The local author values on an existing CanvasGroup.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanvasGroupState {
    pub alpha: f32,
    pub interactable: bool,
    pub blocks_raycasts: bool,
    pub ignore_parent_groups: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CanvasGroupWrite {
    Alpha(f32),
    Interactable(bool),
    BlocksRaycasts(bool),
    IgnoreParentGroups(bool),
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy)]
pub(crate) enum GroupField { Alpha, Interactable, BlocksRaycasts, IgnoreParentGroups }

#[cfg(not(target_arch = "wasm32"))]
impl GroupField {
    pub fn getter(op: &str) -> Option<Self> {
        match op {
            "getCanvasGroupAlpha" => Some(Self::Alpha),
            "getCanvasGroupInteractable" => Some(Self::Interactable),
            "getCanvasGroupBlocksRaycasts" => Some(Self::BlocksRaycasts),
            "getCanvasGroupIgnoreParentGroups" => Some(Self::IgnoreParentGroups),
            _ => None,
        }
    }

    pub fn setter(op: &str) -> Option<Self> {
        match op {
            "setCanvasGroupAlpha" => Some(Self::Alpha),
            "setCanvasGroupInteractable" => Some(Self::Interactable),
            "setCanvasGroupBlocksRaycasts" => Some(Self::BlocksRaycasts),
            "setCanvasGroupIgnoreParentGroups" => Some(Self::IgnoreParentGroups),
            _ => None,
        }
    }

    pub fn read<'js>(self, ctx: &Ctx<'js>, state: Option<CanvasGroupState>) -> rquickjs::Result<Value<'js>> {
        let Some(state) = state else { return Ok(Value::new_null(ctx.clone())); };
        match self {
            Self::Alpha => state.alpha.into_js(ctx),
            Self::Interactable => state.interactable.into_js(ctx),
            Self::BlocksRaycasts => state.blocks_raycasts.into_js(ctx),
            Self::IgnoreParentGroups => state.ignore_parent_groups.into_js(ctx),
        }
    }

    pub fn write(self, ctx: &Ctx<'_>, value: Value<'_>) -> rquickjs::Result<CanvasGroupWrite> {
        let flag = || value.as_bool().ok_or_else(|| Exception::throw_type(ctx, "CanvasGroup flag must be a boolean"));
        Ok(match self {
            Self::Alpha => {
                let alpha = value.as_number().ok_or_else(|| Exception::throw_type(ctx, "CanvasGroup alpha must be a number"))?;
                if !alpha.is_finite() { return Err(Exception::throw_range(ctx, "CanvasGroup alpha must be finite")); }
                // The shared scene normalizer also clamps infinities from narrowing a finite JS number.
                CanvasGroupWrite::Alpha(alpha as f32)
            }
            Self::Interactable => CanvasGroupWrite::Interactable(flag()?),
            Self::BlocksRaycasts => CanvasGroupWrite::BlocksRaycasts(flag()?),
            Self::IgnoreParentGroups => CanvasGroupWrite::IgnoreParentGroups(flag()?),
        })
    }
}

pub(crate) fn missing_group_message(target: Entity) -> String {
    format!("CanvasGroup write ignored: target_bits={} has no CanvasGroup", target.to_bits())
}

#[derive(Default, Resource)]
pub(crate) struct CanvasGroupLayoutChanged(pub bool);

/// Consume changes to authored CanvasGroup state committed by QuickJS since the last read.
/// The shared Canvas runtime can use this to rebuild before routing more input.
pub fn take_canvas_group_layout_changed(world: &mut World) -> bool {
    world.get_resource_mut::<CanvasGroupLayoutChanged>().is_some_and(|mut changed| std::mem::take(&mut changed.0))
}
