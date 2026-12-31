//! Height edits belong to one image snapshot and never enter the scene undo log.
use super::{EditorState, HeightField, ImportSnapshot, panel::caption};
use crate::{inspector_2d::picker, sprite_authoring_ui as ui, theme_ext::pk};
use me_asset::terrain::Brush;
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};
use std::collections::VecDeque;

// At most 64 × 129² floats (about 4 MiB), shared between both stacks.
const HISTORY: usize = 64;
const SPAN: u32 = 16;

pub(super) struct Draft {
    pub snapshot: ImportSnapshot,
    pub field: HeightField,
    pub radius: u32,
    pub strength: u32,
    point: [u32; 2],
    detail: Option<[u32; 2]>,
    undo: VecDeque<HeightField>,
    redo: Vec<HeightField>,
}

impl Draft {
    pub fn new(snapshot: ImportSnapshot, field: HeightField) -> Self {
        let cells = field.cells();
        Self {
            snapshot, field, radius: (cells / 8).next_power_of_two(), strength: 10, point: [cells / 2; 2], detail: None,
            undo: VecDeque::new(), redo: Vec::new(),
        }
    }

    fn sample(&self, [x, z]: [u32; 2]) -> f32 {
        self.field.samples()[(z * (self.field.cells() + 1) + x) as usize]
    }

    /// Only a change to the height samples invalidates a prepared mesh.
    pub fn command(&mut self, name: &str, height: f32) -> bool {
        let cells = self.field.cells();
        let next = match name {
            "TerrainUndo" => {
                let Some(prev) = self.undo.pop_back() else { return false };
                self.redo.push(std::mem::replace(&mut self.field, prev));
                return true;
            }
            "TerrainRedo" => self.redo.pop(),
            "TerrainZoom" if cells > SPAN => {
                self.detail = if self.detail.is_none() { Some(self.point.map(|p| p.saturating_sub(SPAN / 2).min(cells - SPAN))) } else { None };
                return false;
            }
            "TerrainRaise" | "TerrainLower" | "TerrainSmooth" if height > 0.0 => {
                let brush = match name { "TerrainRaise" => Brush::Raise, "TerrainLower" => Brush::Lower, _ => Brush::Smooth };
                let next = self.field.sculpt(brush, self.point, self.radius, self.strength as f32 / 100.0);
                if next.is_some() { self.redo.clear(); }
                next
            }
            _ => {
                if let Some((x, z)) = name.strip_prefix("TerrainPoint_").and_then(|s| s.split_once('_'))
                    && let (Ok(x), Ok(z)) = (x.parse::<u32>(), z.parse::<u32>()) && x <= cells && z <= cells {
                    self.point = [x, z];
                }
                return false;
            }
        };
        let Some(next) = next else { return false };
        if self.undo.len() == HISTORY { self.undo.pop_front(); }
        self.undo.push_back(std::mem::replace(&mut self.field, next));
        true
    }

    pub fn build(&self, tree: &mut UiTree, state: &EditorState, body: UiNodeId, height: f32, enabled: bool) {
        let width = ui::inner_width(tree, body);
        let [x, z] = self.point;
        let h = self.sample(self.point) * height;
        ui::message(tree, body, "TerrainReadout", &format!("X {x}   Z {z}    ·    {h:.3} m"), pk::TEXT);
        self.preview(tree, state, body, width, enabled);
        if self.field.cells() > SPAN {
            let label = if self.detail.is_some() { "Show full grid" } else { "Zoom to selected vertex" };
            ui::action_enabled(tree, state, body, "TerrainZoom", label, enabled);
        }
        picker(tree, state, body, "TerrainRadius", "Radius", &caption("TerrainRadius", self.radius));
        picker(tree, state, body, "TerrainStrength", "Strength", &caption("TerrainStrength", self.strength));
        let paint = enabled && height > 0.0;
        if height == 0.0 { ui::message(tree, body, "TerrainFlat", "Set Peak height above zero to edit heights.", pk::WARN); }
        ui::buttons_enabled(tree, state, body, "TerrainBrush", width, [
            ("TerrainRaise", "Raise", paint), ("TerrainLower", "Lower", paint), ("TerrainSmooth", "Smooth", paint),
        ]);
        ui::buttons_enabled(tree, state, body, "TerrainHistory", width, [
            ("TerrainUndo", "Undo", enabled && !self.undo.is_empty()), ("TerrainRedo", "Redo", enabled && !self.redo.is_empty()),
            ("TerrainDiscard", "Discard edits", true),
        ]);
        ui::message(tree, body, "TerrainDraftHint", "Select a point, then apply a brush. Leaving this image discards edits. The PNG stays unchanged.", pk::MUTED);
    }

    fn preview(&self, tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, enabled: bool) {
        // All grid presets above 16 are multiples of 16. Detail exposes every vertex including the edges.
        let cells = self.field.cells();
        let span = cells.min(SPAN);
        let step = if self.detail.is_some() { 1 } else { cells / span };
        let [left, top] = self.detail.unwrap_or_default();
        let side = width.min(272.0).floor();
        let tile = side / (span + 1) as f32;
        let grid = tree.spawn("TerrainPreview", WidgetKind::Panel, UiStyle { width: Some(side), height: Some(side), flex_shrink: 0.0, ..Default::default() });
        tree.add_child(body, grid);
        let selected = self.point.map(|p| (p + step / 2) / step * step);
        for row in 0..=span {
            for col in 0..=span {
                let [x, z] = [left + col * step, top + row * step];
                let name = format!("TerrainPoint_{x}_{z}");
                // Keep a single-vertex edit visible when returning to the subsampled overview.
                let value = self.sample(if [x, z] == selected { self.point } else { [x, z] });
                let distance = x.abs_diff(self.point[0]).pow(2) + z.abs_diff(self.point[1]).pow(2);
                let (border_width, border_color) = if [x, z] == selected { (2.0, pk::PINK) }
                    else if state.hovered == name { (2.0, pk::WHITE) }
                    else if distance < self.radius.pow(2) { (1.0, pk::SEL) }
                    else { (0.0, pk::CLEAR) };
                let kind = if enabled { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel };
                let node = tree.spawn(name, kind, UiStyle {
                    width: Some(tile), height: Some(tile), absolute_pos: Some([col as f32 * tile, row as f32 * tile]),
                    fill_color: [value, value, value, 1.0], corner_radius: 0.0, border_width, border_color, ..Default::default()
                });
                tree.add_child(grid, node);
            }
        }
    }
}
