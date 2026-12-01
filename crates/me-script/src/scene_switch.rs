use crate::loader::validate_project_path;
use me_base::AssetGuid;
use me_ecs::{Resource, World};
use rquickjs::{Ctx, Object, Value, object::Property};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SceneSwitchTarget {
    PathOrName(String),
    Index(u32),
    Guid(AssetGuid),
}

/// Published by the scene owner before running callbacks for the active scene.
#[derive(Clone, Debug, Default, Eq, PartialEq, Resource)]
pub struct ActiveSceneInfo {
    pub name: String,
    pub path: String,
    pub build_index: Option<u32>,
    pub enabled_count: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SceneSwitchError {
    pub code: String,
    pub message: String,
}

/// Shared with the scene owner, which drains requests at the frame boundary and reports preflight failures.
#[derive(Debug, Default, Resource)]
pub struct SceneSwitchQueue {
    pending: Option<SceneSwitchTarget>,
    last_error: Option<SceneSwitchError>,
    superseded: bool,
}

impl SceneSwitchQueue {
    pub fn request(&mut self, target: SceneSwitchTarget) {
        if self.pending.replace(target).is_some() && !self.superseded {
            self.superseded = true;
            tracing::debug!(code = "SceneSwitchSuperseded", "SceneSwitchSuperseded: a later request replaced the pending scene switch");
        }
    }

    pub fn pending(&self) -> Option<&SceneSwitchTarget> { self.pending.as_ref() }

    pub fn take_pending(&mut self) -> Option<SceneSwitchTarget> {
        self.superseded = false;
        self.pending.take()
    }

    pub fn last_error(&self) -> Option<&SceneSwitchError> { self.last_error.as_ref() }

    pub fn set_last_error(&mut self, error: Option<SceneSwitchError>) { self.last_error = error; }
}

pub(crate) struct SceneCallback {
    active: ActiveSceneInfo,
    last_error: Option<SceneSwitchError>,
    tearing_down: bool,
    pub ignored_during_teardown: bool,
}

impl SceneCallback {
    pub fn capture(world: &World, tearing_down: bool) -> Self {
        Self {
            active: world.get_resource::<ActiveSceneInfo>().cloned().unwrap_or_default(),
            last_error: world.get_resource::<SceneSwitchQueue>().and_then(SceneSwitchQueue::last_error).cloned(),
            tearing_down,
            ignored_during_teardown: false,
        }
    }

    pub fn query<'js>(&self, ctx: &Ctx<'js>, op: &str) -> Option<rquickjs::Result<Value<'js>>> {
        match op {
            "sceneCurrent" => Some(self.current(ctx)),
            "sceneLastError" => Some(self.last_error(ctx)),
            _ => None,
        }
    }

    pub fn request(&mut self, op: &str, value: Option<Value<'_>>) -> Option<SceneSwitchTarget> {
        if self.tearing_down {
            self.ignored_during_teardown = true;
            return None;
        }
        parse_scene_switch(op, value?)
    }

    fn current<'js>(&self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        let object = Object::new(ctx.clone())?;
        let active = &self.active;
        object.prop("name", Property::from(active.name.as_str()).enumerable())?;
        object.prop("path", Property::from(active.path.as_str()).enumerable())?;
        let index = active.build_index.map_or_else(|| Value::new_null(ctx.clone()), |index| Value::new_number(ctx.clone(), f64::from(index)));
        object.prop("buildIndex", Property::from(index).enumerable())?;
        object.prop("enabledCount", Property::from(active.enabled_count).enumerable())?;
        Ok(object.into_value())
    }

    fn last_error<'js>(&self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        let Some(error) = &self.last_error else { return Ok(Value::new_null(ctx.clone())); };
        let object = Object::new(ctx.clone())?;
        object.prop("code", Property::from(error.code.as_str()).writable().enumerable().configurable())?;
        object.prop("message", Property::from(error.message.as_str()).writable().enumerable().configurable())?;
        Ok(object.into_value())
    }
}

fn parse_scene_switch(op: &str, value: Value<'_>) -> Option<SceneSwitchTarget> {
    if op == "sceneLoadByIndex" {
        let index = value.as_number().filter(|index| (0.0..=f64::from(u32::MAX)).contains(index) && index.fract() == 0.0)?;
        return Some(SceneSwitchTarget::Index(index as u32));
    }
    let specifier = value.as_string()?.to_string().ok()?;
    if specifier.trim().is_empty() { return None; }
    validate_project_path(&specifier).ok().map(SceneSwitchTarget::PathOrName)
}
