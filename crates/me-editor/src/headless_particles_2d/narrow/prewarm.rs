use super::*;
use me_scene_importer::particle_prewarm_evidence as ppw;
use me_vfx::ParticleSystem2D;

const PREWARM: &str = "Particle2DPrewarm";
const LOOP: &str = "Particle2DLoop";
const AWAKE: &str = "Particle2DAwake";
const HELP: &str = "Particle2D::note-prewarm::text-";

impl Probe {
    pub(super) fn prewarm(&mut self) -> Result<Value> {
        let mut layouts = Vec::new();
        for width in [360.0, 200.0] {
            let emitter = self.setup(super::super::PACK, "Main", super::super::MAIN, None)?;
            self.set_inspector_width(width);
            self.editor.app.world.entity_mut(emitter).insert(ParticleSystem2D { prewarm: false, ..ppw::fixture() });
            let tree = self.scroll_to(LOOP, 66.0)?;
            let body = rect(&tree, "InspectorBody")?;
            let [loop_rect, checkbox, awake] = [rect(&tree, LOOP)?, rect(&tree, PREWARM)?, rect(&tree, AWAKE)?];
            require(checkbox.width >= 20.0 && checkbox.height >= 20.0 && loop_rect.y < checkbox.y && checkbox.y < awake.y,
                "Prewarm needs a 20 px hit rectangle between Loop and Play On Awake")?;
            for name in [LOOP, PREWARM, AWAKE] { hit(&tree, name)?; }
            let lines = text_lines(&tree, HELP, body)?;
            require(compact(&lines.join(" ")) == compact("Simulate one emission cycle before playback, up to 600 fixed steps.")
                && (width != 200.0 || lines.len() > 1), "Prewarm help is incomplete or fails to wrap at 200 px")?;
            let history = self.editor.history();
            self.click(&tree, PREWARM)?;
            let tree = self.tree();
            require(self.editor.app.world.get::<ParticleSystem2D>(emitter).unwrap().prewarm && self.editor.history() == (history.0 + 1, 0),
                "Prewarm click must create one author transaction")?;
            self.key(KeyCode::Tab, false, None);
            require(node(&self.tree(), AWAKE)?.style.border_width == 2.0, "Tab did not move from Prewarm to Play On Awake")?;
            self.key(KeyCode::Tab, true, None);
            require(node(&self.tree(), PREWARM)?.style.border_width == 2.0, "Shift+Tab did not return to Prewarm")?;
            self.key(KeyCode::Space, false, None);
            require(!self.editor.app.world.get::<ParticleSystem2D>(emitter).unwrap().prewarm && self.editor.history() == (history.0 + 2, 0),
                "Space must toggle Prewarm once")?;
            require(self.editor.state.undo(&mut self.editor.app).as_deref() == Some("Toggle Particle Prewarm"), "missing Prewarm undo")?;
            self.click(&tree, LOOP)?;
            let disabled = self.tree();
            let value = self.editor.app.world.get::<ParticleSystem2D>(emitter).unwrap();
            require(value.prewarm && !value.looping && matches!(node(&disabled, PREWARM)?.kind, WidgetKind::Panel),
                "Loop off must preserve the checked read-only Prewarm value")?;
            require(compact(&text_lines(&disabled, HELP, rect(&disabled, "InspectorBody")?)?.join(" ")) == compact("Enable Loop to use Prewarm."),
                "wrong non-looping Prewarm help")?;
            self.key(KeyCode::Tab, false, None);
            require(node(&self.tree(), AWAKE)?.style.border_width == 2.0, "Tab must skip read-only Prewarm")?;
            for name in ["Toggle Loop", "Toggle Particle Prewarm"] {
                require(self.editor.state.undo(&mut self.editor.app).as_deref() == Some(name), format!("missing undo {name}"))?;
            }
            for name in ["Toggle Particle Prewarm", "Toggle Loop"] {
                require(self.editor.state.redo(&mut self.editor.app).as_deref() == Some(name), format!("missing redo {name}"))?;
            }
            let value = self.editor.app.world.get::<ParticleSystem2D>(emitter).unwrap();
            require(value.prewarm && !value.looping, "Redo must restore checked read-only Prewarm")?;
            for (looping, help) in [(false, "Enable Loop and turn off Trigger Only to use Prewarm."),
                (true, "Turn off Trigger Only to use Prewarm.")] {
                {
                    let mut value = self.editor.app.world.get_mut::<ParticleSystem2D>(emitter).unwrap();
                    value.looping = looping;
                    value.trigger_only = true;
                }
                let disabled = self.tree();
                require(matches!(node(&disabled, PREWARM)?.kind, WidgetKind::Panel)
                    && compact(&text_lines(&disabled, HELP, rect(&disabled, "InspectorBody")?)?.join(" ")) == compact(help),
                    "Trigger Only must disable Prewarm and show the applicable help")?;
                let history = self.editor.history();
                self.move_to(&disabled, center(rect(&disabled, PREWARM)?));
                self.button(&disabled, MouseButton::Left, ElementState::Pressed);
                self.button(&disabled, MouseButton::Left, ElementState::Released);
                require(self.editor.app.world.get::<ParticleSystem2D>(emitter).unwrap().prewarm && self.editor.history() == history,
                    "Clicking read-only Prewarm must preserve the value and history")?;
            }
            layouts.push(json!({ "requested_width": width, "content_width": body.width, "loop": bounds(loop_rect),
                "prewarm": bounds(checkbox), "awake": bounds(awake), "help_lines": lines, "checked": true,
                "history": self.editor.history() }));
        }
        Ok(json!(layouts))
    }
}
