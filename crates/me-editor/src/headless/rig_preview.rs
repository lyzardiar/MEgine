//! Replay `--select <name> --rig-preview-time <seconds>` in an edit-mode capture.

use crate::state::EditorState;
use me_app::App;
use me_ecs::Entity;
use me_project::{ProjectError, Result};
use me_scene::{SceneName, SerializedRig3D};

pub(super) const FLAG: &str = "--rig-preview-time";
const FIELD: &str = "Rig3dTime";

pub(super) fn parse(args: &[String]) -> Result<Option<(&str, f32)>> {
    let Some(index) = args.iter().position(|arg| arg == FLAG) else { return Ok(None); };
    let invalid = |message| ProjectError::new("InvalidArgument", message);
    if args[index + 1..].iter().any(|arg| arg == FLAG) { return Err(invalid("duplicate --rig-preview-time")); }
    if args.iter().any(|arg| matches!(arg.as_str(), "--play" | "--playing")) { return Err(invalid("--rig-preview-time requires edit mode")); }
    let seconds = args.get(index + 1).and_then(|arg| arg.parse::<f32>().ok()).filter(|value| value.is_finite() && *value >= 0.0)
        .ok_or_else(|| invalid("--rig-preview-time requires finite, nonnegative seconds"))?;
    let name = super::arg_value(args, "--select").filter(|arg| !arg.trim().is_empty() && !arg.starts_with("--"))
        .ok_or_else(|| invalid("--rig-preview-time requires --select <Rig name>"))?;
    if args.iter().filter(|arg| *arg == "--select").count() != 1 { return Err(invalid("--rig-preview-time requires exactly one --select")); }
    if args.iter().any(|arg| arg == "--viewport-only") && super::capture_cli::camera_override(args).is_none() {
        return Err(invalid("--viewport-only with --rig-preview-time requires a Scene camera from --cam-pos and --cam-target"));
    }
    Ok(Some((name, seconds)))
}

pub(super) fn apply(app: &mut App, state: &mut EditorState, name: &str, seconds: f32) -> Result<()> {
    let invalid = |reason: &str| ProjectError::new("InvalidRigPreview", format!("--rig-preview-time for {name:?}: {reason}"));
    let mut names = app.world.query::<(Entity, &SceneName)>();
    let mut matches = names.iter(&app.world).filter(|(_, scene_name)| scene_name.0 == name);
    let (entity, _) = matches.next().ok_or_else(|| invalid("no entity has that name"))?;
    if matches.next().is_some() { return Err(invalid("more than one entity has that name")); }
    if app.world.get::<SerializedRig3D>(entity).is_none() { return Err(invalid("the selected entity has no Rig 3D component")); }
    state.select_entity(Some(entity), app);
    if state.selected_entities() != [entity] || state.inspected_entity() != Some(entity) { return Err(invalid("the Rig must be the only selected and inspected entity")); }
    if !crate::rig_3d::command(FIELD, state, app) || state.numeric_field.as_deref() != Some(FIELD) {
        return Err(invalid("the selected Rig does not expose an editable Preview Time field"));
    }
    crate::keyboard::handle_ime_commit(state, &seconds.to_string());
    crate::inspector_2d_actions::commit_field(state, app);
    crate::rig_3d::validate_capture_preview(state, app, entity, seconds).map_err(|reason| invalid(&reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rig_preview_checks_seconds_selection_and_edit_mode() {
        let args = |values: &[&str]| values.iter().map(ToString::to_string).collect::<Vec<_>>();
        for (value, seconds) in [("0", 0.0), ("0.5", 0.5)] {
            assert_eq!(parse(&args(&[FLAG, value, "--select", "Three Joint Rig"])).unwrap(), Some(("Three Joint Rig", seconds)));
        }
        for value in ["NaN", "inf", "-0.5", "invalid"] {
            assert!(parse(&args(&[FLAG, value, "--select", "Rig"])).unwrap_err().to_string().contains("finite, nonnegative"));
        }
        for (values, expected) in [
            (&[FLAG][..], "finite, nonnegative"),
            (&[FLAG, "0.5"][..], "requires --select"),
            (&[FLAG, "0.5", "--select", "Rig", FLAG, "1"][..], "duplicate --rig-preview-time"),
            (&[FLAG, "0.5", "--select", "Rig", "--select", "Other"][..], "exactly one --select"),
            (&[FLAG, "0.5", "--select", "Rig", "--playing"][..], "requires edit mode"),
        ] {
            assert!(parse(&args(values)).unwrap_err().to_string().contains(expected));
        }
    }

    #[test]
    fn rig_preview_viewport_only_requires_scene_camera() {
        let mut args = [FLAG, "0.5", "--select", "Rig", "--viewport-only"].map(str::to_string).to_vec();
        for camera in [&[][..], &["--cam-pos", "0,1.5,5.2"][..], &["--cam-pos", "0,1.5,5.2", "--cam-target", "0,1.5,5.2"][..], &["--cam-pos", "inf,0,5.2", "--cam-target", "0,0.45,0"][..]] {
            let with_camera = args.iter().cloned().chain(camera.iter().map(ToString::to_string)).collect::<Vec<_>>();
            assert!(parse(&with_camera).unwrap_err().to_string().contains("requires a Scene camera"));
        }
        args.extend(["--cam-pos", "0,1.5,5.2", "--cam-target", "0,0.45,0"].map(str::to_string));
        assert_eq!(parse(&args).unwrap(), Some(("Rig", 0.5)));
    }

    #[test]
    fn rig_preview_reports_missing_non_rig_and_duplicate_targets() {
        let mut app = App::new();
        let mut state = EditorState::default();
        let check = |app: &mut App, state: &mut EditorState, expected: &str| {
            assert!(apply(app, state, "Rig", 0.5).unwrap_err().to_string().contains(expected));
        };
        check(&mut app, &mut state, "no entity has that name");
        app.world.spawn(SceneName("Rig".into()));
        check(&mut app, &mut state, "no Rig 3D component");
        app.world.spawn(SceneName("Rig".into()));
        check(&mut app, &mut state, "more than one entity");
    }
}
