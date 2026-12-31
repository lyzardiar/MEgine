use me_ecs::Entity;

/// Position in the current frame's append-only 2D event lists.
#[derive(Default)]
pub struct ScriptPhysicsEventCursor2D {
    pub collisions: usize,
    pub triggers: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScriptPhysicsEvent2D {
    Collision { entered: bool, entity_a: Entity, entity_b: Entity, point: [f32; 2], normal_a_to_b: [f32; 2] },
    Trigger { entered: bool, sensor: Entity, other: Entity },
}

impl ScriptPhysicsEvent2D {
    pub(crate) fn endpoints(self) -> (Entity, Entity) {
        match self {
            Self::Collision { entity_a, entity_b, .. } => (entity_a, entity_b),
            Self::Trigger { sensor, other, .. } => (sensor, other),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn collision_js<'js>(self, ctx: &rquickjs::Ctx<'js>, freeze: &rquickjs::Function<'js>) -> rquickjs::Result<rquickjs::Object<'js>> {
        use crate::host_api::{array, entity_object};
        use rquickjs::{Object, Value};
        let Self::Collision { entered, entity_a, entity_b, point, normal_a_to_b } = self else { unreachable!() };
        let result = Object::new(ctx.clone())?;
        result.set("kind", if entered { "enter" } else { "exit" })?;
        result.set("entityA", freeze.call::<_, Object>((entity_object(ctx, entity_a)?,))?)?;
        result.set("entityB", freeze.call::<_, Object>((entity_object(ctx, entity_b)?,))?)?;
        result.set("point", freeze.call::<_, Value>((array(ctx, point)?,))?)?;
        result.set("normalAToB", freeze.call::<_, Value>((array(ctx, normal_a_to_b)?,))?)?;
        freeze.call((result,))
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn collision_web(self) -> crate::web_value::JsResult<wasm_bindgen::JsValue> {
        use crate::{vm_runtime::frozen, web_value::{array, entity, object}};
        let Self::Collision { entered, entity_a, entity_b, point, normal_a_to_b } = self else { unreachable!() };
        Ok(frozen(object([
            ("kind", if entered { "enter".into() } else { "exit".into() }),
            ("entityA", frozen(entity(entity_a))), ("entityB", frozen(entity(entity_b))),
            ("point", frozen(array(point))), ("normalAToB", frozen(array(normal_a_to_b))),
        ])?))
    }
}
