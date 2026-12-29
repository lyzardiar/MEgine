//! Open an existing 3D state in the Animator after loading the capture scene.

use crate::{state::{EditorState, FocusPanel}, tool_state::{AnimatorSelection, AnimatorSidebarTab}};
use me_anim::AnimatorController;
use me_app::App;
use me_ecs::Entity;
use me_project::{ProjectError, Result};
use me_scene::SceneName;

pub(super) const FLAG: &str = "--animator-state";
pub(super) const SCROLL: &str = "--animator-scroll";

pub(super) struct Target<'a> { entity: &'a str, state: &'a str, scroll: f32 }

pub(super) fn parse(args: &[String]) -> Result<Option<Target<'_>>> {
    if !args.iter().any(|arg| arg == FLAG || arg == SCROLL) { return Ok(None); }
    let value = |flag: &str| {
        super::arg_value(args, flag).filter(|value| !value.trim().is_empty() && !value.starts_with("--") && args.iter().filter(|arg| *arg == flag).count() == 1)
            .ok_or_else(|| ProjectError::new("InvalidArgument", format!("{FLAG} requires one {flag} value")))
    };
    if args.iter().any(|arg| matches!(arg.as_str(), "--animator-demo" | "--playing" | "--play" | "--rig-preview-time" | "--viewport-only")) {
        return Err(ProjectError::new("InvalidArgument", "--animator-state requires an edit-mode Animator capture without demo data"));
    }
    let scroll = if args.iter().any(|arg| arg == SCROLL) {
        value(SCROLL)?.parse::<f32>().ok().filter(|n| n.is_finite() && *n >= 0.0)
            .ok_or_else(|| ProjectError::new("InvalidArgument", "--animator-scroll requires a finite, nonnegative offset"))?
    } else { 0.0 };
    Ok(Some(Target { entity: value("--select")?, state: value(FLAG)?, scroll }))
}

impl Target<'_> {
    pub(super) fn apply(self, app: &mut App, state: &mut EditorState) -> Result<()> {
        let invalid = |reason: &str| ProjectError::new("InvalidAnimatorState", format!("{} / {}: {reason}", self.entity, self.state));
        let mut names = app.world.query::<(Entity, &SceneName)>();
        let mut entities = names.iter(&app.world).filter(|(_, name)| name.0 == self.entity);
        let (entity, _) = entities.next().ok_or_else(|| invalid("entity not found"))?;
        if entities.next().is_some() { return Err(invalid("ambiguous entity name")); }
        if !crate::animator_skin3d_ext::entity_controller(app, entity) { return Err(invalid("expected a skinned mesh with an Animator")); }
        let graph = app.world.get::<AnimatorController>(entity).unwrap();
        let mut matches = graph.states.iter().enumerate().filter(|(_, node)| node.name == self.state);
        let (index, _) = matches.next().ok_or_else(|| invalid("state not found"))?;
        if matches.next().is_some() { return Err(invalid("ambiguous state name")); }
        state.select_entity(Some(entity), app);
        if state.inspected_entity() != Some(entity) { return Err(invalid("entity is not inspected")); }
        state.open_dock_panel("animator", "Animator", &["scene_view", "game_view"]);
        state.tools.anim_selected = AnimatorSelection::State(index);
        state.tools.anim_sidebar = AnimatorSidebarTab::Parameters;
        state.skin_ui.sidebar = true;
        state.animator2d.blend.scroll.set(self.scroll);
        state.focus_panel = FocusPanel::Animator;
        Ok(())
    }
}

#[test]
fn animator_capture_requires_unique_arguments_and_finite_scroll() {
    let args = |values: &[&str]| values.iter().map(ToString::to_string).collect::<Vec<_>>();
    let valid = args(&[FLAG, "Move", "--select", "Runner", SCROLL, "125"]);
    let target = parse(&valid).unwrap().unwrap();
    assert_eq!((target.entity, target.state, target.scroll), ("Runner", "Move", 125.0));
    for invalid in [vec![FLAG, "Move"], vec![SCROLL, "1"], vec![FLAG, "Move", "--select", "Runner", FLAG, "Idle"],
        vec![FLAG, "Move", "--select", "Runner", SCROLL, "NaN"], vec![FLAG, "Move", "--select", "Runner", "--animator-demo"]] {
        assert!(parse(&args(&invalid)).is_err());
    }
}
