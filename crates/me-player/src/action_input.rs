//! Player session setup and frame-end persistence for action bindings.

use me_ecs::{Resource, World, bevy_ecs};
use me_platform::action_eval::ActionEvaluator;
use me_platform::action_model::{ActionBindings, INPUT_ACTIONS_PATH, INPUT_OVERRIDES_PATH};
use me_script::ScriptActionState;
use std::path::{Component, Path, PathBuf};

#[derive(Resource)]
pub(crate) struct OverridePath(pub PathBuf);

pub(crate) fn begin(world: &mut World, project: &Path) -> Result<(), String> {
    let baseline = project.join(INPUT_ACTIONS_PATH);
    let overrides = world.get_resource::<OverridePath>().map_or_else(|| project.join(INPUT_OVERRIDES_PATH), |path| path.0.clone());
    let baseline_location = normalized_location(&baseline)?;
    let override_location = normalized_location(&overrides)?;
    if baseline_location == override_location || (cfg!(windows) && baseline_location.as_os_str().eq_ignore_ascii_case(override_location.as_os_str())) {
        return Err(format!("--input-overrides must be separate from the project baseline: {}", baseline.display()));
    }
    let bindings = ActionBindings::load(&baseline, Some(&overrides)).map_err(|error| error.to_string())?;
    world.insert_resource(ScriptActionState::new(ActionEvaluator::new(bindings), Some(overrides)));
    Ok(())
}

fn normalized_location(path: &Path) -> Result<PathBuf, String> {
    if let Ok(canonical) = path.canonicalize() { return Ok(canonical); }
    let absolute = std::path::absolute(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut location = PathBuf::new();
    for component in absolute.components() {
        if component == Component::ParentDir { location.pop(); }
        else { location.push(component); }
    }
    if let Some((parent, name)) = location.parent().zip(location.file_name())
        && let Ok(parent) = parent.canonicalize() { return Ok(parent.join(name)); }
    Ok(location)
}

pub(crate) fn evaluator(world: &mut World) -> Option<&mut ActionEvaluator> {
    world.get_resource_mut::<ScriptActionState>().map(|state| state.into_inner().evaluator_mut())
}

pub(crate) fn flush(world: &mut World) -> Result<(), String> {
    if let Some(mut state) = world.get_resource_mut::<ScriptActionState>() {
        state.flush_save().map_err(|error| format!("save Player input overrides: {error}"))?;
    }
    Ok(())
}
