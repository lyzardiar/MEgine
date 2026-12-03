use super::{Author, CTRL, Member, Probe, Result, State, fixture, input::{ADD, BAR, BOUNDS, DIAMETER, PREVIEW, THRESHOLD}, require};
use winit::keyboard::KeyCode;

const PICK: &str = "LodGroup_PickMember_0";
const REMOVE_MEMBER: &str = "LodGroup_RemoveMember_0_0";

fn remove(index: usize) -> String { format!("LodGroup_RemoveLevel_{index}") }

impl State {
    pub(super) fn author(&self) -> Result<&Author> { self.author.as_ref().ok_or_else(|| "LOD Group is missing".into()) }
    pub(super) fn thresholds(&self) -> Result<Vec<f32>> { Ok(self.author()?.levels.iter().map(|level| level.threshold).collect()) }
}

fn one_edit(before: &State, after: &State, name: &str) -> Result {
    require(after.undo == before.undo + 1 && after.redo == 0 && after.dirty && after.author != before.author,
        format!("{name}: expected one author change and one Undo entry, got {:?} → {:?}", before.undo, after.undo))
}

impl Probe<'_> {
    pub(super) fn add_component(&mut self) -> Result {
        self.select(fixture::EMPTY)?;
        let before = self.state_for(fixture::EMPTY)?;
        require(before.author.is_none(), "Add Component target already had an LOD Group")?;
        for id in ["OpenAddCompBtn", "MenuSub_comp-render", "AddComp_LodGroup"] { self.click(id)?; }
        let after = self.state_for(fixture::EMPTY)?;
        self.steps.push(serde_json::json!({"step": "add-component", "before": before, "after": after}));
        one_edit(&before, &after, "Add Component > Rendering > LOD Group")?;
        let author = after.author()?;
        require(after.thresholds()? == [0.5, 0.25, 0.0625] && author.diameter == 1.0 && author.center == [0.0; 3]
            && author.levels.iter().all(|level| level.members.is_empty()), "new component did not use author defaults")?;
        self.editor.key(KeyCode::KeyZ, CTRL);
        let undone = self.state_for(fixture::EMPTY)?;
        self.steps.push(serde_json::json!({"step": "undo-add-component", "state": undone}));
        require(undone.author.is_none() && undone.undo == before.undo, "one Undo did not remove the added component")
    }

    pub(super) fn author_fields(&mut self) -> Result {
        self.editor.frame()?;
        let entry = self.record("author-entry")?;
        self.reveal(BAR)?;
        self.bar("original-threshold-bar", &entry.thresholds()?)?;
        self.capture("ld-ue-01-00-threshold-bar.png")?;
        self.passive_click(BAR, "display")?;
        for id in [THRESHOLD, PICK, "LodGroup_Center_0", DIAMETER, BOUNDS, PREVIEW] { self.passive_click(id, "outside")?; }
        self.edit(THRESHOLD, "60", KeyCode::Enter)?;
        let edited = self.record("threshold-confirmed")?;
        one_edit(&entry, &edited, "threshold confirm")?;
        require(edited.thresholds()? == [0.6, 0.25, 0.0625], "threshold percent did not store the intended ratio")?;
        self.reveal(BAR)?;
        self.bar("threshold-bar-after-input", &edited.thresholds()?)?;
        self.capture("ld-ue-01-00-threshold-bar-edited.png")?;
        for (text, key, label) in [("75", KeyCode::Escape, "threshold-cancel"), ("60", KeyCode::Enter, "threshold-same"), ("20", KeyCode::Enter, "threshold-invalid-order")] {
            self.edit(THRESHOLD, text, key)?;
            require(self.record(label)? == edited, format!("{label} changed author state or Undo"))?;
        }
        self.expect_label("LodGroup_Threshold_0::error", "strictly between adjacent thresholds")?;

        self.click(THRESHOLD)?;
        self.tab_expect(false, REMOVE_MEMBER)?;
        self.tab_expect(false, PICK)?;
        self.tab_expect(false, &remove(0))?;
        self.tab_expect(false, "LodGroup_Threshold_1")?;
        self.tab_expect(true, &remove(0))?;
        require(self.record("tab-forward-and-reverse")? == edited, "Tab navigation wrote author history")?;
        self.click_child(PICK, "lbl")?;
        self.tap(KeyCode::Escape);
        self.click_child(PICK, "chev")?;
        self.tap(KeyCode::Escape);
        require(self.record("picker-label-arrow-cancel")? == edited, "member picker cancellation wrote author history")?;
        self.click(PICK)?;
        let spare = self.entity(fixture::SPARE)?;
        self.click(&format!("LodGroup_ChooseMember_0_{}", spare.to_bits()))?;
        let member = self.record("member-confirmed")?;
        one_edit(&edited, &member, "member confirm")?;
        require(member.author()?.levels[0].members.last() == Some(&Member { id: fixture::SPARE, resolved: true }), "picker did not store the spare's stable ID")?;

        let mut previous = member;
        for (id, text, axis, value) in [("LodGroup_Center_0", "0.25", 0, 0.25), ("LodGroup_Center_1", "0.5", 1, 0.5),
            ("LodGroup_Center_2", "-0.25", 2, -0.25), (DIAMETER, "3", 3, 3.0)] {
            self.edit(id, text, KeyCode::Enter)?;
            let state = self.record(&format!("{id}-confirmed"))?;
            one_edit(&previous, &state, id)?;
            let author = state.author()?;
            require(author.center.get(axis).copied().unwrap_or(author.diameter) == value, format!("{id} did not write the intended value"))?;
            previous = state;
        }
        self.edit(DIAMETER, "0", KeyCode::Enter)?;
        require(self.record("diameter-invalid")? == previous, "zero diameter changed author state")?;
        self.expect_label("LodGroup_Diameter::error", "finite positive diameter")?;
        self.click(BOUNDS)?;
        let recomputed = self.record("bounds-recomputed")?;
        one_edit(&previous, &recomputed, BOUNDS)?;
        require(recomputed.author()?.center == [0.625, 0.0, 0.0] && (recomputed.author()?.diameter - 7.0625_f32.sqrt()).abs() < 1e-6,
            "Recalculate Bounds did not use the union of the imported member bounds")?;
        self.click(BOUNDS)?;
        require(self.record("bounds-same")? == recomputed, "recalculating the same bounds wrote an Undo entry")?;
        self.capture("ld-ue-01-01-author-bounds.png")?;
        self.reset(fixture::NO_BOUNDS)?;
        let empty = self.record("no-bounds-entry")?;
        self.click(BOUNDS)?;
        self.expect_label("LodGroup_RecalculateBounds::error", "No valid mesh bounds")?;
        require(self.record("no-bounds-after-recalculate")? == empty, "empty bounds wrote author state or Undo")
    }

    pub(super) fn level_controls(&mut self) -> Result {
        let baseline = self.record("levels-entry")?;
        let original = self.bar("levels-original", &baseline.thresholds()?)?;
        self.separate_rows([REMOVE_MEMBER, PICK, "LodGroup_RemoveLevel_0", "LodGroup_Threshold_1", "LodGroup_RemoveLevel_2", ADD,
            "LodGroup_Center_0", "LodGroup_Center_1", "LodGroup_Center_2", DIAMETER, BOUNDS, PREVIEW])?;
        self.passive_click(ADD, "outside")?;
        self.passive_click(&remove(2), "outside")?;
        self.click("LodGroup_PickMember_2")?;
        self.tap(KeyCode::Escape);
        self.editor.tree();
        self.scroll(-8192.0)?;
        self.tab_expect(false, &remove(2))?;
        self.tab_expect(false, ADD)?;
        let end = ["LodGroup_Center_0", "LodGroup_Center_1", "LodGroup_Center_2", DIAMETER, BOUNDS, PREVIEW];
        for id in end { self.tab_expect(false, id)?; }
        for id in end.into_iter().rev().skip(1).chain([ADD]) { self.tab_expect(true, id)?; }
        self.tap(KeyCode::Enter);
        let added = self.record("level-added-via-keyboard")?;
        one_edit(&baseline, &added, "Add LOD")?;
        require(added.thresholds()? == [0.5, 0.25, 0.0625, 0.03125] && added.author()?.levels[3].members.is_empty(), "Add LOD did not append the half-threshold empty level")?;
        self.bar("level-added", &added.thresholds()?)?;
        self.editor.key(KeyCode::KeyZ, CTRL);
        let undone = self.record("undo-add-level")?;
        require(undone.author == baseline.author && undone.undo == baseline.undo && self.bar("bar-restored-after-add", &undone.thresholds()?)? == original,
            "one Undo did not restore author levels and the threshold bar")?;

        self.click(&remove(1))?;
        let removed = self.record("level-removed-by-pointer")?;
        one_edit(&undone, &removed, "Remove LOD")?;
        require(removed.thresholds()? == [0.5, 0.0625], "Remove LOD did not remove only the selected level")?;
        self.bar("level-removed", &removed.thresholds()?)?;
        self.editor.key(KeyCode::KeyZ, CTRL);
        let restored = self.record("undo-remove-level")?;
        require(restored.author == baseline.author && restored.undo == baseline.undo && self.bar("bar-restored-after-remove", &restored.thresholds()?)? == original,
            "one Undo did not restore the removed level and the threshold bar")?;

        let mut previous = restored;
        for count in 4..=8 {
            self.click(ADD)?;
            let state = self.record(&format!("grow-to-{count}"))?;
            one_edit(&previous, &state, "grow levels")?;
            let (current, last) = (state.thresholds()?, previous.thresholds()?);
            require(current.len() == count && current[..count - 1] == last && current[count - 1] == last[count - 2] * 0.5, "growth did not preserve earlier thresholds")?;
            previous = state;
        }
        self.expect_label(ADD, "Maximum 8 levels")?;
        self.passive_click("LodGroup_AddLevel::disabled", "disabled-center")?;
        self.click("LodGroup_Center_0")?;
        self.tap(KeyCode::Escape);
        self.tab_expect(true, &remove(7))?;
        self.tab_expect(false, "LodGroup_Center_0")?;
        require(self.record("eight-levels-tab-skips-add")? == previous, "eight-level boundary wrote author state")?;
        self.capture("ld-ue-01-02-level-limit.png")?;

        self.reset(fixture::SOURCE)?;
        let mut previous = self.record("shrink-entry")?;
        for index in [2, 1] {
            self.click(&remove(index))?;
            let state = self.record(&format!("shrink-to-{index}"))?;
            one_edit(&previous, &state, "shrink levels")?;
            require(state.author()?.levels.len() == index, "removed an unexpected number of levels")?;
            previous = state;
        }
        self.expect_label(&remove(0), "At least one level is required")?;
        self.passive_click("LodGroup_RemoveLevel_0::disabled", "disabled-center")?;
        self.click(PICK)?;
        self.tap(KeyCode::Escape);
        self.tab_expect(false, ADD)?;
        self.tab_expect(true, PICK)?;
        require(self.record("one-level-tab-skips-remove")? == previous, "one-level boundary wrote author state")?;

        self.reset(fixture::TINY)?;
        let tiny = self.record("unrepresentable-threshold-entry")?;
        require(tiny.thresholds()?.last().copied() == Some(f32::from_bits(1)), "fixture lost the smallest positive threshold")?;
        self.expect_label(ADD, "No smaller positive threshold can be represented")?;
        self.passive_click("LodGroup_AddLevel::disabled", "disabled-center")?;
        require(self.record("unrepresentable-threshold-after-input")? == tiny, "unrepresentable threshold wrote author state")
    }
}
