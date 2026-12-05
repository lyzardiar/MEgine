use super::*;
use crate::compositor::EditorCompositor;

const INTERACT: &str = "Gameplay/Interact";
const SLOT: &str = "Btn_RebindJump_Reject";
const RESET_SLOT: &str = "Btn_ResetSlot_Gameplay_Jump_0";
const RESET_ACTION: &str = "Btn_ResetAction_Gameplay_Jump";
const RESET_MAP: &str = "Btn_ResetMap_Gameplay";

pub(super) struct Run<'a> {
    output: &'a Path,
    compositor: Option<EditorCompositor>,
}

impl<'a> Run<'a> {
    pub(super) fn new(output: &'a Path, capture: bool) -> VerifyResult<Self> {
        let compositor = if capture {
            let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default())?;
            Some(EditorCompositor::new(gpu, me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb))
        } else { None };
        Ok(Self { output, compositor })
    }

    pub(super) fn capture(&mut self, editor: &mut Replay, name: &str) -> VerifyResult {
        if let Some(compositor) = &mut self.compositor {
            compositor.capture_game(&mut editor.app, &mut editor.state, editor.slot)?.save(self.output.join(format!("arena-{name}.png")))?;
        }
        Ok(())
    }

    pub(super) fn exercise(&mut self, project: &Path, size: [u32; 2]) -> VerifyResult {
        let mut editor = self.open(project, size, None)?;
        editor.click_widget(SLOT)?;
        editor.check_text("Txt_JumpBinding", "Press key/mouse…")?;
        let timer = editor.entity("Btn_RebindJump_Reject::countdown")?;
        let image = editor.app.world.get::<me_scene::UiImage>(timer).ok_or("missing countdown image")?;
        let rect = editor.app.world.get::<me_scene::RectTransform>(timer).ok_or("missing countdown rect")?;
        require(image.corner_radius == 0.0 && rect.size_delta[1] == 2.0 && image.fill.amount > 0.9, "invalid first listening frame")?;
        self.capture(&mut editor, "listening")?;
        editor.click_widget("Btn_RebindJump_Reject::cancel")?;
        editor.check_text("Txt_RebindFeedback", "Rebind canceled — Kept 'Space'")?;
        editor.check_active("Btn_RebindJump_Reject::cancel", false)?;
        editor.click_widget(SLOT)?;
        editor.app.world.resource_mut::<ScriptActionState>().evaluator_mut().begin_frame(1000, std::time::Duration::from_secs(11));
        editor.tick()?;
        editor.check_text("Txt_RebindFeedback", "Listening timed out (10s) — Kept 'Space'")?;
        editor.check_active("Btn_RebindJump_Reject::timeout", true)?;
        editor.check_active("Btn_RebindJump_Reject::countdown", false)?;
        self.capture(&mut editor, "timeout")?;

        for (button, jump, interact) in [
            ("Btn_ConflictCancel", "Space", "E"),
            ("Escape", "Space", "E"),
            ("Btn_ConflictSwap", "E", "Space"),
            ("Btn_ConflictReplace", "E", "Unbound"),
        ] {
            if editor.binding(JUMP)?.as_str() != "Space" { editor.click_widget(RESET_MAP)?; }
            editor.click_widget(SLOT)?;
            editor.key(KeyCode::E, KeyPhase::Tap, Modifiers::default())?;
            editor.tick()?;
            editor.check_active("InputConflictCard", true)?;
            require(editor.binding(JUMP)? == "Space" && editor.binding(INTERACT)? == "E", "rejected capture mutated bindings")?;
            if button == "Escape" {
                editor.key(KeyCode::Escape, KeyPhase::Tap, Modifiers::default())?;
                editor.tick()?;
                require(editor.action_state()?.evaluator().events().is_empty() && editor.state.game_captured(), "conflict Escape escaped its owner")?;
            } else { editor.click_widget(button)?; }
            editor.check_active("InputConflictCard", false)?;
            require(editor.binding(JUMP)? == jump && editor.binding(INTERACT)? == interact, format!("{button} did not apply its conflict decision"))?;
        }

        let snapshot = self.output.join("input_overrides-f16.ron");
        for (index, button) in [RESET_SLOT, RESET_ACTION, RESET_MAP, "Btn_ResetDefaults"].into_iter().enumerate() {
            let storage = self.output.join(format!("reset-{index}.ron"));
            fs::copy(&snapshot, &storage)?;
            let mut reopened = self.open(project, size, Some(storage.clone()))?;
            reopened.check_text("Txt_JumpBinding", "K")?;
            reopened.check_override(true)?;
            if index == 0 { self.capture(&mut reopened, "reopened")?; }
            reopened.click_widget(button)?;
            reopened.check_text("Txt_JumpBinding", "Space")?;
            reopened.check_override(false)?;
            let saved: UserInputOverrides = ron::from_str(&fs::read_to_string(storage)?)?;
            require(saved.overrides.is_empty(), format!("{button} left local overrides on disk"))?;
        }
        let broken = self.output.join("corrupt-overrides.ron");
        fs::write(&broken, "broken_ron(((")?;
        let mut fallback = self.open(project, size, Some(broken.clone()))?;
        fallback.check_text("Txt_JumpBinding", "Space")?;
        fallback.check_active("InputCorruptOverridesBanner", true)?;
        require(fs::read_to_string(broken)? == "broken_ron(((", "corrupt overrides were rewritten on load")?;
        self.capture(&mut fallback, "corrupt")?;
        println!("Canvas feedback PASS countdown, timeout, conflict decisions, reopened overrides, four restoration entry points and corrupt fallback");
        Ok(())
    }

    fn open(&self, project: &Path, size: [u32; 2], overrides: Option<std::path::PathBuf>) -> VerifyResult<Replay> {
        let mut editor = Replay::new(project, size);
        editor.state.open_scene_document(Path::new(SCENE), &mut editor.app)?;
        editor.state.game_input.actions.override_path = overrides;
        editor.play();
        editor.capture_without_action()?;
        Ok(editor)
    }
}

impl Replay {
    fn click_widget(&mut self, name: &str) -> VerifyResult {
        self.state.sync_game_slot(&mut self.app, self.slot);
        let center = self.widget_center(name)?;
        let entity = self.entity(name)?;
        let hit = self.app.world.resource::<CanvasRuntime>().frame().hit_test(center).and_then(|hit| hit.button);
        require(hit == Some(entity), format!("{name} center misses the Canvas button"))?;
        self.click(center);
        self.tick()
    }

    fn binding(&self, id: &str) -> VerifyResult<String> {
        self.action_state()?.evaluator().binding_label(id, 0).ok_or_else(|| format!("missing binding {id}").into())
    }

    pub(super) fn check_active(&mut self, name: &str, expected: bool) -> VerifyResult {
        let entity = self.entity(name)?;
        let active = self.app.world.get::<me_ecs::SceneActive>(entity).is_none_or(|active| active.0);
        require(active == expected, format!("{name} active={active}, expected {expected}"))
    }

    pub(super) fn check_override(&mut self, expected: bool) -> VerifyResult {
        for name in ["Btn_RebindJump_Reject::override", RESET_SLOT, RESET_ACTION, RESET_MAP] { self.check_active(name, expected)?; }
        Ok(())
    }
}
