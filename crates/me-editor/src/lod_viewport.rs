//! Scene-only author preview and per-viewport presentation of the renderer's LOD result.

use crate::state::EditorState;
use me_ecs::Entity;
use me_render::{LodGroup, LodMemberIssueKind, LodScenePreviewOverride, LodSelection, LodSelectionIssue, LodSelectionStatus, LodViewDiagnostics, LodViewPlan};

pub(crate) const LOD_VIEW_IDS: [u32; 2] = [0, 2];

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum LodScenePreviewMode {
    #[default]
    Auto,
    Level(usize),
    Cull,
}

#[derive(Default)]
pub(crate) struct LodViewportState {
    preview: Option<LodScenePreviewOverride>,
    preview_source: Option<LodGroup>,
    preview_members: Vec<bool>,
    results: [Vec<LodSelection>; 2],
    diagnostics: [LodViewDiagnostics; 2],
}

pub(crate) type LodViewportPlans = [Option<LodViewPlan>; 2];

pub(crate) fn view_index(view_id: u32) -> Option<usize> { LOD_VIEW_IDS.iter().position(|&id| id == view_id) }

impl EditorState {
    pub(crate) fn lod_view_selection(&self, view_id: u32, group: Entity) -> Option<&LodSelection> {
        self.lod_views.results[view_index(view_id)?].iter().find(|selection| selection.group == group)
    }

    pub(crate) fn lod_scene_preview(&self, group: Entity) -> LodScenePreviewMode {
        match self.lod_preview_override() {
            Some(LodScenePreviewOverride::Level { group: target, level }) if target == group => LodScenePreviewMode::Level(level),
            Some(LodScenePreviewOverride::Cull { group: target }) if target == group => LodScenePreviewMode::Cull,
            _ => LodScenePreviewMode::Auto,
        }
    }

    /// Returns true only when the temporary view choice changed. The selected group is the only write target.
    pub(crate) fn set_lod_scene_preview(&mut self, app: &me_app::App, group: Entity, mode: LodScenePreviewMode) -> bool {
        if self.is_playing || self.is_paused || self.code.debugger.paused.is_some() || self.scene_is_2d
            || self.selected != Some(group) || self.locked_entities.contains(&group.to_bits()) { return false; }
        let Some(component) = app.world.get::<LodGroup>(group) else { return false; };
        let preview = match mode {
            LodScenePreviewMode::Auto => None,
            LodScenePreviewMode::Level(level) if level < component.levels.len() => Some(LodScenePreviewOverride::Level { group, level }),
            LodScenePreviewMode::Level(_) => return false,
            LodScenePreviewMode::Cull => Some(LodScenePreviewOverride::Cull { group }),
        };
        let changed = self.lod_views.preview != preview;
        self.lod_views.preview = preview;
        self.lod_views.preview_source = preview.map(|_| component.clone());
        self.lod_views.preview_members.clear();
        if preview.is_some() {
            self.lod_views.preview_members.extend(component.levels.iter().flat_map(|level| &level.members)
                .map(|&member| me_scene::lod_member_issue(&app.world, group, member).is_none()));
        }
        changed
    }

    pub(crate) fn clear_lod_scene_preview(&mut self) {
        self.lod_views.preview = None;
        self.lod_views.preview_source = None;
        self.lod_views.preview_members.clear();
    }

    pub(crate) fn invalidate_lod_views(&mut self, app: &me_app::App) {
        self.sync_lod_scene_preview(app);
        // Reparenting or adding/removing a nested group can change ownership without
        // touching the ancestor's authored member slots. Check only on scene edits.
        if let (Some(owner), Some(source)) = (self.selected, &self.lod_views.preview_source)
            && source.levels.iter().flat_map(|level| &level.members)
                .map(|&member| me_scene::lod_member_issue(&app.world, owner, member).is_none())
                .ne(self.lod_views.preview_members.iter().copied())
        {
            self.clear_lod_scene_preview();
        }
        for (index, id) in LOD_VIEW_IDS.into_iter().enumerate() {
            // Frozen frame debugger selections describe the recorded frame.
            if !self.tools.frame_dbg.frozen(id) || self.tools.frame_dbg.preview.is_none() {
                self.lod_views.results[index].clear();
            }
        }
    }

    pub(crate) fn lod_preview_override(&self) -> Option<LodScenePreviewOverride> {
        if self.scene_is_2d || self.code.debugger.paused.is_some()
            || self.selected.is_some_and(|owner| self.locked_entities.contains(&owner.to_bits())) { return None; }
        self.lod_views.preview.filter(|preview| !self.is_playing && !self.is_paused && self.selected == Some(match *preview {
            LodScenePreviewOverride::Level { group, .. } | LodScenePreviewOverride::Cull { group } => group,
        }))
    }

    pub(crate) fn sync_lod_scene_preview(&mut self, app: &me_app::App) {
        if let Some(preview) = self.lod_views.preview {
            let (group, level) = match preview {
                LodScenePreviewOverride::Level { group, level } => (group, Some(level)),
                LodScenePreviewOverride::Cull { group } => (group, None),
            };
            if self.lod_preview_override().is_none() || !app.world.get::<LodGroup>(group).is_some_and(|lod|
                level.is_none_or(|level| level < lod.levels.len()) && self.lod_views.preview_source.as_ref()
                    .is_some_and(|before| crate::inspector_lod_group::same_group(before, lod))) {
                self.clear_lod_scene_preview();
            }
        }
    }

    pub(crate) fn publish_lod_views(&mut self, plans: &LodViewportPlans) -> bool {
        let group = self.inspected_entity();
        let mut changed = false;
        for (index, id) in LOD_VIEW_IDS.into_iter().enumerate() {
            let plan = plans[index].as_ref();
            let debugger = &self.tools.frame_dbg;
            let frozen = debugger.frozen(id) && debugger.preview.is_some();
            let presented = if frozen { debugger.session.as_ref().and_then(|session| session.lod_plan()) } else { plan };
            let selections = presented.map_or(&[][..], LodViewPlan::selections);
            let previous = &mut self.lod_views.results[index];
            if previous.as_slice() != selections {
                if let Some(plan) = presented { self.lod_views.diagnostics[index].record(u64::from(id), plan); }
                let current = |selection: &&LodSelection| Some(selection.group) == group;
                changed |= previous.iter().find(current) != selections.iter().find(current);
                previous.clear();
                previous.extend_from_slice(selections);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub(crate) struct LodHudContext {
    pub(crate) group: Entity,
    pub(crate) read_only: bool,
}

#[derive(serde::Serialize)]
pub(crate) struct LodHudPaint {
    pub(crate) view_id: u32,
    pub(crate) rect: [f32; 4],
    pub(crate) reference_center_target: Option<[f32; 2]>,
    pub(crate) reference_center_workspace: Option<[f32; 2]>,
    pub(crate) rows: Vec<String>,
}

pub(crate) fn status_lines(selection: &LodSelection, read_only: bool) -> Vec<String> {
    use LodSelectionStatus::*;
    let coverage = selection.coverage.map_or_else(|| "—".into(), |coverage| {
        let mut label = format!("{:.2}%", coverage * 100.0);
        if let Some((index, threshold)) = selection.levels.iter().map(|level| f64::from(level.min_screen_height)).enumerate()
            .filter(|(_, threshold)| (coverage - threshold).abs() < 0.0001)
            .min_by(|(_, a), (_, b)| (coverage - a).abs().total_cmp(&(coverage - b).abs()))
        {
            let relation = if coverage == threshold {
                label = format!("{}%", coverage * 100.0);
                "="
            } else if coverage < threshold { "<" } else { ">" };
            label.push_str(&format!(" {relation} LOD{index} threshold"));
        }
        label
    });
    let level = |index: Option<usize>| index.map_or_else(|| "—".into(), |index| format!("LOD{index}"));
    let coverage = format!("Coverage {coverage}");
    let mut rows = Vec::new();
    if selection.status == ViewportSuspended { rows.push("Viewport suspended".into()); }
    if selection.preview.is_some() { rows.push("Scene preview only".into()); }
    rows.push(coverage);
    if selection.status == CulledByPreview { rows.push("Preview: Cull".into()); }
    let forced = if matches!(selection.preview, Some(LodScenePreviewOverride::Level { .. })) { " · Forced" } else { "" };
    rows.push(format!("Requested {}{forced}", level(selection.requested_level)));
    let unavailable = if selection.status == NoUsableLevels { " · No usable levels" } else { "" };
    rows.push(format!("Effective {}{unavailable}", level(selection.effective_level)));
    rows.push(format!("Forward: {}", match (selection.status, selection.effective_level, selection.color_visible) {
        (ViewportSuspended, _, _) => "Viewport suspended",
        (_, None, _) => "No selected level",
        (_, Some(_), Some(false)) => "Outside frustum",
        (_, Some(_), Some(true)) => "In frustum",
        (_, Some(_), None) => "Frustum unavailable",
    }));
    if selection.status == CulledByThreshold { rows.push("Culled by threshold".into()); }
    if selection.status == Fallback { rows.push("Fallback".into()); }
    if matches!(selection.status, Fallback | NoUsableLevels) {
        // Lead with the requested level, then report other unavailable levels for the all-missing case.
        let other = (0..selection.levels.len()).filter(|index| Some(*index) != selection.requested_level && selection.status == NoUsableLevels);
        for index in selection.requested_level.into_iter().chain(other) {
            let info = &selection.levels[index];
            if info.empty { rows.push(format!("LOD{index} has no members")); }
            for issue in &info.member_issues {
                rows.push(format!("LOD{index} {} · ID {}", member_issue(issue.kind), issue.stable_id));
            }
        }
    }
    if selection.status == LodUnresolved { rows.push("LOD unresolved".into()); }
    for issue in &selection.issues {
        rows.push(match issue {
            LodSelectionIssue::InvalidThresholds => "Invalid thresholds",
            LodSelectionIssue::InvalidWorldSphere => "Invalid world sphere",
            LodSelectionIssue::InvalidProjection => "Invalid projection",
        }.into());
    }
    if selection.effective_level.is_none() && selection.color_visible == Some(false) { rows.push("Reference sphere outside frustum".into()); }
    if read_only { rows.push("Read-only while playing".into()); }
    rows
}

fn member_issue(kind: LodMemberIssueKind) -> &'static str {
    use LodMemberIssueKind::*;
    match kind {
        Missing => "member missing",
        NotStrictDescendant => "member outside group",
        OwnedByNearerGroup => "member owned by nearer group",
        SkinUnavailable => "skin stream or pose unavailable",
        Duplicate => "member duplicated",
        MissingMeshRenderer => "MeshRenderer missing",
        MissingWorldTransform => "world transform missing",
        Inactive => "member inactive",
        Disabled => "MeshRenderer disabled",
        MeshUnavailable => "mesh unavailable",
        FilteredByView => "member filtered by view",
    }
}

pub(crate) fn paint_hud(rect: me_ui::UiRect, output: [u32; 2], rows: &[String], reference_center: Option<[f32; 2]>, gpu: &me_gpu::GpuDevice, atlas: &mut me_gpu::GlyphAtlas,
    engine: &mut me_ui::TextEngine, rects: &mut Vec<me_gpu::SdfRectInstance>, text: &mut Vec<me_gpu::TextQuadInstance>,
) -> Option<([f32; 4], usize)> {
    use crate::theme_ext::pk;
    use me_ui::{FontKind, TextAlign, TextRun, UiRect};
    let margin = 8.0;
    let left = rect.x.max(0.0) + margin;
    let top = rect.y.max(0.0) + margin;
    let right = (rect.x + rect.width).min(output[0] as f32) - margin;
    let bottom = (rect.y + rect.height).min(output[1] as f32) - margin;
    let row_height = 16.0;
    let rows_in = |available: f32| ((available - margin) / row_height).floor() as usize;
    let mut count = rows.len().min(rows_in(bottom - top));
    let mut width = (right - left).min(320.0);
    if count == 0 || width < 24.0 { return None; }
    let mut height = count as f32 * row_height + margin;
    let center_gap = 9.0;
    let corners = [[left, bottom - height], [right - width, bottom - height], [left, top], [right - width, top]];
    let corner = corners.into_iter().find(|&[x, y]| reference_center.is_none_or(|[cx, cy]| {
        cx <= x - center_gap || cx >= x + width + center_gap || cy <= y - center_gap || cy >= y + height + center_gap
    }));
    let [x, y] = if let Some(corner) = corner { corner }
    else if let Some([cx, cy]) = reference_center {
        // A tall status block can reach the center from all four corners. Keep
        // its rows by narrowing first, then fit the leading rows vertically.
        let left_width = cx - center_gap - left;
        let right_width = right - cx - center_gap;
        let side_width = left_width.max(right_width);
        if side_width >= 120.0 {
            width = width.min(side_width);
            [if left_width >= right_width { left } else { right - width }, bottom - height]
        } else {
            let above = rows_in(cy - center_gap - top);
            let below = rows_in(bottom - cy - center_gap);
            let available = above.max(below);
            if available == 0 { corners[0] }
            else {
                count = count.min(available);
                height = count as f32 * row_height + margin;
                [left, if below >= above { bottom - height } else { top }]
            }
        }
    } else { corners[0] };
    let clip = [x, y, width, height];
    let alpha = if reference_center.is_some() { 0.86 } else { 0.90 };
    rects.push(me_gpu::SdfRectInstance { bounds: clip, clip_rect: clip, corner_radii: [5.0; 4], fill_color: [0.10, 0.10, 0.12, alpha],
        border_color: pk::FLOAT_BORDER, border_width: 1.0, shadow_blur: 0.0, shadow_offset_x: 0.0, shadow_offset_y: 0.0, ..Default::default() });
    for (index, row) in rows[..count].iter().enumerate() {
        let rect = UiRect { x: x + margin, y: y + 4.0 + index as f32 * row_height, width: width - 2.0 * margin, height: row_height };
        engine.emit_text(gpu, atlas, TextRun { text: row, font_size: 11.0, font: FontKind::Sans, color: pk::HI, rect, clip,
            align: TextAlign::Left, ellipsis: true }, text);
    }
    Some((clip, count))
}
