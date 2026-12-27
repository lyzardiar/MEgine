//! Load the project action baseline from the mounted Web bundle.
use me_ecs::World;
use me_platform::{
    Vfs, VfsError, action_eval::ActionEvaluator,
    action_model::{ActionBindings, INPUT_ACTIONS_PATH, InputActionAsset},
};
use me_script::ScriptActionState;

pub(super) fn begin(world: &mut World, vfs: &Vfs) -> Result<(), String> {
    let load = || -> Result<InputActionAsset, String> {
        match vfs.read_shared_bytes(INPUT_ACTIONS_PATH) {
            Ok(bytes) => {
                let text = std::str::from_utf8(&bytes).map_err(|error| error.to_string())?;
                ron::from_str(text).map_err(|error| error.to_string())
            }
            Err(VfsError::NotFound(_)) => Ok(InputActionAsset::builtin_default()),
            Err(error) => Err(error.to_string()),
        }
    };
    let baseline = load().map_err(|error| format!("{INPUT_ACTIONS_PATH}: {error}"))?;
    let bindings = ActionBindings::new(baseline).map_err(|error| format!("{INPUT_ACTIONS_PATH}: {error}"))?;
    world.insert_resource(ScriptActionState::new(ActionEvaluator::new(bindings), None));
    Ok(())
}

pub(super) fn end(world: &mut World) {
    world.remove_resource::<ScriptActionState>();
}

pub(super) fn evaluator(world: &mut World) -> Option<&mut ActionEvaluator> {
    world.get_resource_mut::<ScriptActionState>().map(|state| state.into_inner().evaluator_mut())
}
