//! Entity components copy animation data. 2D controller documents keep their own save and history.
use super::*;
use crate::inspector_actions::multi_components::{self as components, Value};
use crate::state::CompKind as Kind;
use me_anim::{AnimatorController, TimelinePlayer};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Destination { Open, Field, Hierarchy }

pub(crate) fn kind(path: &Path) -> Option<Kind> {
    match authored::format(path)?.1 {
        ImporterKind::Raw => Some(Kind::Timeline),
        ImporterKind::AnimatorController => Some(Kind::Animator),
        _ => None,
    }
}

impl EditorState {
    pub(crate) fn save_animation(&mut self, app: &App, kind: Kind) {
        let save = || -> Result<PathBuf, String> {
            let e = self.inspected_entity().ok_or("Select a GameObject first")?;
            match kind {
                Kind::Timeline => {
                    let tl = app.world.get::<TimelinePlayer>(e).ok_or("Missing Timeline Player")?;
                    tl.validate_asset()?;
                    let name = app.world.get::<SceneName>(e).map_or("Timeline", |n| n.0.as_str());
                    self.save_authored("Animations", name, "Timeline", ".timeline.ron", tl)
                }
                Kind::Animator => {
                    let ctrl = app.world.get::<AnimatorController>(e).ok_or("Missing Animator Controller")?;
                    ctrl.validate_asset()?;
                    self.save_authored("Animations", &ctrl.controller_name, "Controller", ".controller.ron", ctrl)
                }
                _ => Err("Unsupported animation asset".into()),
            }
        };
        match save() {
            Ok(path) => {
                if kind == Kind::Animator {
                    crate::inspector_anim2d::invalidate_controller_cache(&path);
                }
                self.refresh_assets();
                self.log("INFO", format!("Saved {} '{}'", kind.label(), self.asset_rel(&path)));
                self.selected_asset = Some(path);
            }
            Err(err) => self.log("ERR", format!("Save {} failed: {err}", kind.label())),
        }
    }

    pub(crate) fn apply_animation(&mut self, e: Entity, component: Kind, path: &Path, app: &mut App, dest: Destination) -> Result<(), String> {
        if self.is_playing || self.is_paused { return Err("Stop Play Mode before replacing animation components".into()); }
        let open = dest == Destination::Open;
        let targets = if dest == Destination::Field { self.inspected_entities().to_vec() } else { vec![e] };
        if dest == Destination::Field && (!self.inspected_entities().contains(&e) || targets.iter().any(|&target| !components::exists(app, target, component))) {
            return Err("Animation component changed".into());
        }
        if kind(path) != Some(component) { return Err("Animation asset type does not match the target".into()); }
        let text = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
        let text = text.trim_start_matches('\u{feff}');
        let value = match component {
            Kind::Timeline => {
                let tl: TimelinePlayer = ron::from_str(text).map_err(|err| err.to_string())?;
                tl.validate_asset()?;
                Value::Timeline(Box::new(tl))
            }
            Kind::Animator => {
                let ctrl: AnimatorController = ron::from_str(text).map_err(|err| err.to_string())?;
                ctrl.validate_asset()?;
                Value::Animator(Box::new(ctrl))
            }
            _ => return Err("Unsupported animation asset".into()),
        };
        components::apply_animation(self, app, &targets, component, value)?;
        if self.inspected_entity() == Some(e) {
            if component == Kind::Timeline {
                self.tools.tl_preview = None;
                self.tools.clear_timeline_selection();
                self.tools.tl_scroll = 0.0;
                if open { crate::control_actions::handle_unity_command("TlOpenWindow", self, app, None); }
            } else if open {
                crate::inspector_components::animator::command(self, app, "CtrlOpenGraph");
            } else if self.animator2d.active.is_none() {
                crate::inspector_anim2d::blend::reset(self);
                self.tools.anim_pending_src = None;
                self.tools.anim_selected = crate::tool_state::AnimatorSelection::None;
            }
        }
        Ok(())
    }
}
