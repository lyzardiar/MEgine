use super::*;
use crate::{kit, theme_ext::pk};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use Rule::{Average, Maximum, Minimum, Multiply};

pub(super) const PRESETS: [(&str, f32, f32, Rule, Rule); 5] = [
    ("Unbound Collider", 0.5, 0.1, Average, Average),
    ("Unbound Tilemap", 0.5, 0.0, Average, Average),
    ("IceZero", 0.0, 0.0, Minimum, Average),
    ("DeadClay", 0.6, 0.0, Average, Multiply),
    ("SuperBounce", 0.4, 1.0, Average, Maximum),
];

pub(super) fn combine(a: f32, b: f32, left: Rule, right: Rule) -> (Rule, f32) {
    let rule = if left as u8 >= right as u8 { left } else { right };
    (rule, match rule {
        Average => (a + b) * 0.5,
        Minimum => a.min(b),
        Multiply => a * b,
        Maximum => a.max(b),
    })
}

struct Panel<'a> {
    tree: &'a mut UiTree,
    state: &'a EditorState,
    body: UiNodeId,
    w: f32,
}

impl Panel<'_> {
    fn row(&mut self) -> UiNodeId {
        let row = self.tree.spawn("PMat2D::row", WidgetKind::Panel, UiStyle {
            width: Some(self.w), height: Some(24.0), direction: FlexDir::Row, gap: 4.0,
            flex_shrink: 0.0, align_items: Some(Align::Center), ..Default::default()
        });
        self.tree.add_child(self.body, row);
        row
    }

    fn line(&mut self, id: &str, text: &str, color: [f32; 4]) {
        let node = kit::text(self.tree, id, text, 11.5, color, FontKind::Sans, Some(self.w));
        self.tree.add_child(self.body, node);
    }

    fn button(&mut self, row: UiNodeId, id: &str, caption: &str, width: f32, enabled: bool) -> UiNodeId {
        let active = self.state.pmat_drafts.edit.as_ref().is_some_and(|edit| FIELDS[edit.field] == id);
        let name = if enabled { id.to_string() } else { format!("{id}::readonly") };
        let color = if !enabled { pk::MUTED } else if active { pk::HI } else { pk::TEXT };
        let button = kit::text_btn(self.tree, self.state, &name, None, caption, id.ends_with("Pick"),
            24.0, true, active, color);
        let style = &mut self.tree.get_mut(button).unwrap().style;
        style.width = Some(width);
        style.clip_children = true;
        if active {
            style.border_color = if self.state.pmat_drafts.edit.as_ref().unwrap().parse().is_err() { pk::ERR } else { pk::INFO };
        }
        self.tree.add_child(row, button);
        button
    }

    fn full(&mut self, id: &str, label: &str, enabled: bool) {
        self.button(self.body, id, label, self.w, enabled);
    }

    fn input(&mut self, row: UiNodeId, field: usize, value: &str, width: f32) {
        let display = self.state.pmat_drafts.edit.as_ref().filter(|e| e.field == field)
            .map(|e| if e.replace { e.buffer.clone() } else { format!("{}|", e.buffer) });
        self.button(row, FIELDS[field], display.as_deref().unwrap_or(value), width, !self.state.is_playing);
    }

    fn number(&mut self, field: usize, label: &str, value: f32) {
        let row = self.row();
        let wide = self.w >= 284.0;
        let size = if wide { 68.0 } else { 64.0 };
        let title = kit::text(self.tree, "PMat2D::caption", label, 12.0, pk::TEXT, FontKind::Sans,
            Some(if wide { 92.0 } else { self.w - size - 4.0 }));
        self.tree.add_child(row, title);
        if !wide { self.input(row, field + 1, &value.to_string(), size); }
        let width = if wide { self.w - size - 100.0 } else { self.w };
        let parent = if wide { row } else { self.body };
        let track = self.button(parent, SLIDERS[field], "", width, !self.state.is_playing);
        let f = (value / if field == 0 { 2.0 } else { 1.0 }).clamp(0.0, 1.0);
        for (part, x, y, w, h, color) in [
            ("track", 4.0, 11.0, width - 8.0, 2.0, pk::MUTED),
            ("fill", 4.0, 11.0, (width - 8.0) * f, 2.0, pk::IC_PHYSICS),
            ("thumb", (width - 8.0) * f, 5.0, 8.0, 14.0, pk::HI),
        ] {
            let child = self.tree.spawn(format!("{}::{part}", SLIDERS[field]), WidgetKind::Panel, UiStyle {
                absolute_pos: Some([x, y]), width: Some(w), height: Some(h), corner_radius: 0.0,
                fill_color: if self.state.is_playing { pk::MUTED } else { color }, ..Default::default()
            });
            self.tree.add_child(track, child);
        }
        if wide { self.input(row, field + 1, &value.to_string(), size); }
    }

    fn menu(&mut self, rev: &Revision, field: usize, text: &str) {
        let key = FIELDS.get(field).copied().unwrap_or("PMat2DCounterpartyPick");
        self.full(key, text, !self.state.is_playing);
        if !self.state.pmat_drafts.menu.as_ref().is_some_and(|(r, f)| r == rev && *f == field) { return; }
        if field == 5 {
            for (i, (name, ..)) in PRESETS.iter().enumerate() {
                self.full(&format!("PMat2DOption_{i}"), name, true);
            }
        } else {
            for (i, formula) in ["(A+B)/2", "min(A,B)", "A × B", "max(A,B)"].iter().enumerate() {
                self.full(&format!("PMat2DOption_{i}"), &format!("{:?} P{i}  {formula}", RULES[i]), true);
            }
        }
    }

    fn normal(&mut self, rev: &Revision, value: &Asset) {
        let drafts = &self.state.pmat_drafts;
        let enabled = !self.state.is_playing;
        let history = drafts.history(rev);
        let row = self.row();
        let wide = self.w >= 284.0;
        let button = if wide { (self.w - 134.0) * 0.5 } else { (self.w - 4.0) * 0.5 };
        self.button(row, "PMat2DUndoBtn", "Undo", button, enabled && history.is_some_and(|h| !h.undo.is_empty()));
        self.button(row, "PMat2DRedoBtn", "Redo", button, enabled && history.is_some_and(|h| !h.redo.is_empty()));
        self.button(if wide { row } else { self.body }, "PMat2DResetDefaultsBtn", "Reset Defaults",
            if wide { 126.0 } else { self.w }, enabled);
        self.full("PMat2DFoldSurface", if drafts.collapsed { "▸ Surface Properties" } else { "▾ Surface Properties" }, enabled);
        let preview = drafts.drag.as_ref().filter(|d| d.base == *rev).map(|d| d.value.clone())
            .or_else(|| drafts.edit.as_ref().filter(|e| e.base == *rev).and_then(|e| e.parse().ok().map(|p| p.0)));
        let asset = preview.as_ref().unwrap_or(value);
        if !drafts.collapsed {
            self.line("PMat2D::name", "Display Name", pk::MUTED);
            let fallback = rev.path.file_name().unwrap_or_default().to_string_lossy();
            self.input(self.body, 0, if value.name.is_empty() { fallback.trim_end_matches(".pmat2d.ron") } else { &value.name }, self.w);
            self.number(0, "Friction", asset.friction);
            self.number(1, "Bounciness", asset.restitution);
            if let Some(edit) = &drafts.edit {
                if edit.base != *rev { self.line("PMat2DConflict", "File changed · Revert to reload", pk::ERR); }
                else if edit.parse().is_err() { self.line("PMat2DInvalid", "Enter a finite number", pk::ERR); }
            }
            let row = self.row();
            let half = (self.w - 4.0) * 0.5;
            self.button(row, "PMat2DApplyBtn", "Apply", half, enabled && drafts.edit.is_some());
            self.button(row, "PMat2DRevertBtn", "Revert", half, enabled);
            for (field, title, rule) in [(3, "Friction Combine", asset.friction_combine), (4, "Bounciness Combine", asset.restitution_combine)] {
                self.line("PMat2D::combine", title, pk::MUTED);
                self.menu(rev, field, &format!("{rule:?} · P{}", rule as usize));
            }
        }
        self.line("PMat2D::preview", "Contact Combine Preview", pk::IC_PHYSICS);
        let (name, f, b, rf, rb) = PRESETS[drafts.counterparty];
        self.menu(rev, 5, name);
        for (id, tag, a, b, l, r) in [
            ("PMat2DPreviewResult", "μ", asset.friction, f, asset.friction_combine, rf),
            ("PMat2DPreviewBounce", "e", asset.restitution, b, asset.restitution_combine, rb),
        ] {
            let (rule, n) = combine(a, b, l, r);
            self.line(id, &format!("{tag} = {n:.3} · {rule:?} ({},{})", l as usize, r as usize), pk::TEXT);
        }
    }

    fn broken(&mut self, rev: Option<&Revision>, error: &str) {
        self.line("PMat2DBrokenAssetCard", "Invalid Physics Material 2D", pk::ERR);
        for chunk in error.chars().take(288).collect::<Vec<_>>().chunks((self.w / 8.0).max(1.0) as usize) {
            self.line("PMat2D::detail", &chunk.iter().collect::<String>(), pk::WARN);
        }
        self.line("PMat2D::fallback", "L3 · Inline fallback", pk::WARN);
        if let Some(rev) = rev {
            if repair(rev).is_some() && !self.state.is_playing {
                self.full("PMat2DRepairAssetBtn", "Reset & Repair File", true);
            }
            for line in String::from_utf8_lossy(&rev.source).lines().take(14) {
                let node = kit::text(self.tree, "PMat2D::raw", &line.chars().take(100).collect::<String>(),
                    11.0, pk::MUTED, FontKind::Mono, Some(self.w));
                self.tree.add_child(self.body, node);
            }
        }
        if !self.state.is_playing { self.full("PMat2DRevertBtn", "Reload from disk", true); }
    }
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, path: &Path, width: f32, h: f32) -> UiNodeId {
    let frame = UiStyle { width: Some(width), height: Some(h), clip_children: true, fill_color: pk::SIDE, ..Default::default() };
    let outer = tree.spawn("PMat2DAssetInspector", WidgetKind::Panel, frame);
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, frame);
    tree.add_child(outer, body);
    let w = (width - 16.0).max(1.0);
    let content = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([8.0, 8.0 - state.insp_scroll.max(0.0)]), width: Some(w),
        direction: FlexDir::Column, gap: 4.0, ..Default::default()
    });
    tree.add_child(body, content);
    let mut p = Panel { tree, state, body: content, w };
    let title = p.row();
    let result = current(state);
    let marker = result.as_ref().map(|r| format!("PMat2D::icon-{}", r.guid)).unwrap_or_else(|_| "PMat2D::icon".into());
    let icon = kit::icon(p.tree, marker, ic::SHAPES, 14.0, pk::IC_PHYSICS);
    p.tree.add_child(title, icon);
    let caption = kit::text_grow(p.tree, "PMat2D::type", "Physics Material 2D", 12.0, pk::HI, FontKind::Sans);
    p.tree.add_child(title, caption);
    p.line("PMat2DFile", &path.file_name().unwrap_or_default().to_string_lossy(), pk::HI);
    p.line("PMat2DPath", &state.rel_path(path), pk::MUTED);
    if state.is_playing { p.line("PMat2DPlayReadonly", "Read-only while playing", pk::PINK); }
    let row = p.row();
    p.button(row, "AssetRevealBtn", "Reveal", (w - 4.0) * 0.5, true);
    if let Ok(rev) = &result {
        p.button(row, "PMat2DCopyGuidBtn", "Copy GUID", (w - 4.0) * 0.5, true);
        for part in rev.guid.to_string().as_bytes().chunks(if w < 270.0 { 19 } else { 36 }) {
            p.line("PMat2D::guid", std::str::from_utf8(part).unwrap_or_default(), pk::MUTED);
        }
        match &rev.value {
            Ok(value) => p.normal(rev, value),
            Err(error) => p.broken(Some(rev), error),
        }
        let refs = usage(app, rev.guid);
        p.line("PMat2DUsage", "Scene Usage", pk::IC_PHYSICS);
        p.line("PMat2DCounts", &format!("{} Collider · {} Tilemap", refs.iter().filter(|e| e.2).count(),
            refs.iter().filter(|e| e.3).count()), pk::TEXT);
        for (entity, name, ..) in refs {
            p.full(&format!("PMat2DSelectRef_{}", entity.to_bits()), &name, !state.is_playing);
        }
    } else if let Err(error) = &result { p.broken(None, error); }
    outer
}
