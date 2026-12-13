//! Shared size-curve and RGBA-gradient draft and graph.

use super::{Issue, button, field_group, note};
use crate::{kit, state::EditorState, theme_ext::pk};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use me_vfx::{ParticleColorKey, ParticleSizeKey, ParticleSystem2D, ParticleSystem3D, ParticleTrails2D, sample_color_gradient, sample_size_curve};

pub(super) const PLOT: &str = "Particle2DPlot";
pub(super) const SCROLL: &str = "Particle2DCurveScroll";
pub(super) const POPUP: &str = "Particle2DCurvePopup";
const PADDING: f32 = 9.0;
const PLOT_H: f32 = 116.0;

#[derive(Clone, PartialEq)]
pub(super) enum Keys {
    Size(Vec<ParticleSizeKey>),
    Color(Vec<ParticleColorKey>),
}

#[derive(Clone)]
pub(crate) struct Curve {
    original: Keys,
    pub(super) keys: Keys,
    pub selected: Option<usize>,
    pub insert: bool,
    pub(super) drag: Option<(UiRect, Keys)>,
    pub scroll: f32,
    fixed_endpoints: bool,
    trails: bool,
}

impl Curve {
    pub fn new(value: &ParticleSystem2D, color: bool) -> Self {
        let keys = if color { Keys::Color(value.color_gradient.clone()) } else { Keys::Size(value.size_curve.clone()) };
        Self::from_keys(keys, false)
    }

    pub fn new_3d(value: &ParticleSystem3D, color: bool) -> Self {
        let keys = if color { Keys::Color(value.color_gradient.clone()) } else { Keys::Size(value.size_curve.clone()) };
        Self::from_keys(keys, true)
    }

    pub(super) fn new_trails(value: &ParticleTrails2D) -> Self {
        let mut curve = Self::from_keys(Keys::Color(value.color_gradient.clone()), false);
        curve.trails = true;
        curve
    }

    fn from_keys(keys: Keys, fixed_endpoints: bool) -> Self {
        let mut result = Self { original: keys.clone(), keys, selected: None, insert: false, drag: None, scroll: 0.0, fixed_endpoints, trails: false };
        if result.len() != 0 { result.selected = Some(0); }
        result
    }

    // All three editors stage key text as a group before publishing it to keys.
    // Include invalid/incomplete input, but ignore focus, selection and graph navigation.
    pub(crate) fn changed(&self, state: &EditorState, display: for<'a> fn(&'a EditorState, &str, &'a str) -> &'a str) -> bool {
        if self.keys != self.original { return true; }
        ["key.t", "key.multiplier", "key.rgba[0]", "key.rgba[1]", "key.rgba[2]", "key.rgba[3]"].into_iter().any(|field| {
            let Some(value) = self.read(field) else { return false; };
            let draft = display(state, field, &value);
            draft != value && draft.trim().parse::<f32>().ok() != value.parse::<f32>().ok()
        })
    }

    pub fn len(&self) -> usize { match &self.keys { Keys::Size(keys) => keys.len(), Keys::Color(keys) => keys.len() } }
    pub fn color(&self) -> bool { matches!(self.keys, Keys::Color(_)) }
    pub(super) fn trails(&self) -> bool { self.trails }
    pub fn size_limit(&self) -> f32 { if self.fixed_endpoints { 4.0 } else { 16.0 } }
    pub fn key_limit(&self) -> usize { if self.fixed_endpoints { 16 } else { 32 } }
    pub fn can_move_key(&self, index: usize) -> bool { !self.fixed_endpoints || (index > 0 && index + 1 < self.len()) }
    pub fn can_delete(&self) -> bool { self.selected.is_some_and(|index| self.len() > 1 && self.can_move_key(index)) }
    pub fn dragging(&self) -> bool { self.drag.is_some() }
    pub fn finish_drag(&mut self, cancel: bool) {
        if let Some((_, before)) = self.drag.take() && cancel { self.keys = before; }
    }
    fn times(&self) -> impl Iterator<Item = f32> + '_ { (0..self.len()).map(|index| self.time(index)) }
    fn time(&self, index: usize) -> f32 { match &self.keys { Keys::Size(keys) => keys[index].t, Keys::Color(keys) => keys[index].t } }

    pub fn set_time(&mut self, index: usize, t: f32) {
        match &mut self.keys { Keys::Size(keys) => keys[index].t = t, Keys::Color(keys) => keys[index].t = t }
    }
    pub fn set_size(&mut self, index: usize, value: f32) {
        if let Keys::Size(keys) = &mut self.keys { keys[index].value = value; }
    }
    pub fn set_channel(&mut self, index: usize, channel: usize, value: f32) {
        if let Keys::Color(keys) = &mut self.keys && let Some(component) = keys[index].value.get_mut(channel) { *component = value; }
    }

    pub fn rgba(&self) -> Option<[f32; 4]> {
        let index = self.selected?;
        if let Keys::Color(keys) = &self.keys { Some(keys[index].value) } else { None }
    }

    pub fn set_rgba(&mut self, rgba: [f32; 4]) {
        if let (Keys::Color(keys), Some(index)) = (&mut self.keys, self.selected) { keys[index].value = rgba; }
    }

    pub fn read(&self, field: &str) -> Option<String> {
        let i = self.selected?;
        let value = match field {
            "key.t" => self.time(i),
            "key.multiplier" => if let Keys::Size(keys) = &self.keys { keys[i].value } else { return None; },
            _ => {
                let channel = field.strip_prefix("key.rgba[")?.strip_suffix(']')?.parse::<usize>().ok()?;
                *self.rgba()?.get(channel)?
            }
        };
        Some(value.to_string())
    }

    pub fn write_to(&self, value: &mut ParticleSystem2D) {
        match &self.keys { Keys::Size(keys) => value.size_curve.clone_from(keys), Keys::Color(keys) => value.color_gradient.clone_from(keys) }
    }

    pub fn write_to_3d(&self, value: &mut ParticleSystem3D) {
        match &self.keys { Keys::Size(keys) => value.size_curve.clone_from(keys), Keys::Color(keys) => value.color_gradient.clone_from(keys) }
    }

    pub(super) fn write_to_trails(&self, value: &mut ParticleTrails2D) {
        if let Keys::Color(keys) = &self.keys { value.color_gradient.clone_from(keys); }
    }

    pub fn validate(&self) -> Result<(), Issue> {
        if self.trails {
            let mut trails = ParticleTrails2D::default();
            self.write_to_trails(&mut trails);
            return trails.validate().map_err(Issue::from);
        }
        let mut settings = ParticleSystem2D::default();
        self.write_to(&mut settings);
        settings.validate().map_err(Issue::from)
    }

    pub fn validate_key(&self, index: usize) -> Result<(), Issue> {
        let t = self.time(index);
        if !self.can_move_key(index) && t != if index == 0 { 0.0 } else { 1.0 } {
            return Err(Issue::new("key.t", "endpoint age is fixed"));
        }
        if !(0.0..=1.0).contains(&t) { return Err(Issue::new("key.t", "must be in [0, 1]")); }
        if index > 0 && self.time(index - 1) >= t || index + 1 < self.len() && t >= self.time(index + 1) {
            return Err(Issue::new("key.t", "key times must be strictly increasing"));
        }
        match &self.keys {
            Keys::Size(keys) if !(0.0..=self.size_limit()).contains(&keys[index].value) => Err(Issue::new("key.multiplier", format!("must be in [0, {}]", self.size_limit()))),
            Keys::Color(keys) => {
                if let Some(channel) = keys[index].value.iter().position(|value| !(0.0..=1.0).contains(value)) {
                    return Err(Issue::new(format!("key.rgba[{channel}]"), "must be in [0, 1]"));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn ordered(&self) -> bool {
        let mut previous = -1.0;
        self.times().all(|t| {
            let valid = (0.0..=1.0).contains(&t) && t > previous;
            previous = t;
            valid
        })
    }

    pub fn insert_key(&mut self, t: f32) -> Result<(), Issue> {
        if self.len() >= self.key_limit() { return Err(Issue::new("key.t", format!("at most {} keys", self.key_limit()))); }
        if !self.ordered() || !(0.0..=1.0).contains(&t) || self.times().any(|old| old == t) {
            return Err(Issue::new("key.t", if self.trails { "choose an unused position between 0 and 1" } else { "choose an unused age between 0 and 1" }));
        }
        let index = self.times().take_while(|old| *old < t).count();
        match &mut self.keys {
            Keys::Size(keys) => {
                let value = if keys.is_empty() { 1.0 } else { sample_size_curve(keys, t) };
                keys.insert(index, ParticleSizeKey { t, value });
            }
            Keys::Color(keys) => {
                let value = if keys.is_empty() { [1.0; 4] } else { sample_color_gradient(keys, t) };
                keys.insert(index, ParticleColorKey { t, value });
            }
        }
        self.insert = false;
        self.selected = Some(index);
        Ok(())
    }

    pub(super) fn insert_trail_key(&mut self) -> Result<(), Issue> {
        let mut previous = 0.0;
        let (_, t) = self.times().chain([1.0]).map(|next| {
            let gap = (next - previous, previous.midpoint(next));
            previous = next;
            gap
        }).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        self.insert_key(t)
    }

    pub fn delete_key(&mut self) {
        let Some(index) = self.selected.filter(|_| self.can_delete()) else { return; };
        match &mut self.keys { Keys::Size(keys) => { keys.remove(index); } Keys::Color(keys) => { keys.remove(index); } }
        self.selected = Some(index.min(self.len() - 1));
    }

    pub fn step_key(&mut self, next: bool) {
        if let Some(index) = self.selected {
            self.selected = Some(if next { (index + 1).min(self.len() - 1) } else { index.saturating_sub(1) });
        }
    }

    pub fn press(&mut self, rect: UiRect, cursor: [f32; 2]) -> Result<(), Issue> {
        let t = ((cursor[0] - rect.x - PADDING) / (rect.width - 2.0 * PADDING)).clamp(0.0, 1.0);
        let hit = (0..self.len()).rev().filter_map(|index| {
            let point = self.point(index, rect.width, rect.height);
            let dx = cursor[0] - rect.x - point[0];
            let dy = cursor[1] - rect.y - point[1];
            (dx.abs() <= 8.0 && dy.abs() <= 8.0).then_some((index, dx * dx + dy * dy))
        }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(index, _)| index);
        if self.insert {
            if hit.is_some() { return Err(Issue::new("key.t", "choose an empty position on the graph")); }
            return self.insert_key(t);
        }
        if let Some(index) = hit {
            self.selected = Some(index);
            self.drag = Some((rect, self.keys.clone()));
        }
        Ok(())
    }

    pub fn move_pointer(&mut self, [x, y]: [f32; 2]) {
        let (Some((rect, _)), Some(i)) = (&self.drag, self.selected) else { return; };
        let t = ((x - rect.x - PADDING) / (rect.width - PADDING * 2.0)).clamp(0.0, 1.0);
        let value = ((rect.y + rect.height - PADDING - y) / (rect.height - PADDING * 2.0)).clamp(0.0, 1.0) * self.size_limit();
        let min = if i == 0 { 0.0 } else { self.time(i - 1).next_up().max(0.0) };
        let max = if i + 1 == self.len() { 1.0 } else { self.time(i + 1).next_down().min(1.0) };
        if self.can_move_key(i) && min <= max { self.set_time(i, t.clamp(min, max)); }
        self.set_size(i, value);
    }

    fn point(&self, index: usize, width: f32, height: f32) -> [f32; 2] {
        let x = coord(self.time(index), width);
        let y = match &self.keys {
            Keys::Size(keys) => coord(1.0 - keys[index].value / self.size_limit(), height),
            Keys::Color(_) => height - PADDING,
        };
        [x, y]
    }
}

fn coord(t: f32, span: f32) -> f32 {
    PADDING + if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 } * (span - PADDING * 2.0)
}

fn block(tree: &mut UiTree, parent: UiNodeId, name: String, [x, y, w, h]: [f32; 4], fill_color: [f32; 4], border_color: [f32; 4]) {
    let node = tree.spawn(name, WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(w), height: Some(h), fill_color, border_color,
        border_width: if border_color == pk::CLEAR { 0.0 } else { 1.0 }, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(parent, node);
}

pub(super) fn trail_swatch(tree: &mut UiTree, parent: UiNodeId, keys: &[ParticleColorKey], width: f32) {
    let name = "Particle2DTrails::swatch";
    let swatch = tree.spawn(name, WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(24.0), flex_shrink: 0.0, clip_children: true,
        fill_color: pk::INPUT, border_color: pk::INPUT_BORDER, border_width: 1.0, ..Default::default()
    });
    tree.add_child(parent, swatch);
    let valid_times = keys.iter().all(|key| (0.0..=1.0).contains(&key.t)) && keys.windows(2).all(|pair| pair[0].t < pair[1].t);
    let columns = ((width - 2.0) / 3.0).ceil().max(1.0) as usize;
    let step = (width - 2.0) / columns as f32;
    for column in 0..columns {
        let t = (column as f32 + 0.5) / columns as f32;
        let rgba = if valid_times && !keys.is_empty() { sample_color_gradient(keys, t) } else { [0.0; 4] };
        for row in 0..2 {
            let color = checker_color(rgba, column / 3 + row);
            block(tree, swatch, format!("{name}::color{column}-{row}"), [1.0 + column as f32 * step, 1.0 + row as f32 * 11.0, step + 0.4, 11.0], color, pk::CLEAR);
        }
    }
}

fn checker_color(rgba: [f32; 4], cell: usize) -> [f32; 4] {
    let rgba = rgba.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
    let background = if cell % 2 == 0 { pk::INPUT_BORDER } else { pk::MUTED };
    let mix = |channel: usize| rgba[channel] * rgba[3] + background[channel] * (1.0 - rgba[3]);
    [mix(0), mix(1), mix(2), 1.0]
}

pub(super) fn graph(tree: &mut UiTree, parent: UiNodeId, curve: &Curve, width: f32) {
    graph_named(tree, parent, curve, PLOT, [width, PLOT_H], true);
}

pub(crate) fn graph_named(tree: &mut UiTree, parent: UiNodeId, curve: &Curve, name: &str, [width, height]: [f32; 2], show_keys: bool) {
    let plot = tree.spawn(name, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        width: Some(width), height: Some(height), flex_shrink: 0.0, fill_color: pk::INPUT,
        border_color: pk::INPUT_BORDER, border_width: 1.0, corner_radius: 0.0, clip_children: true, ..Default::default()
    });
    tree.add_child(parent, plot);
    let span = width - PADDING * 2.0;
    if curve.len() != 0 && curve.ordered() {
        let columns = (span / 3.0).ceil().max(1.0) as usize;
        let step = span / columns as f32;
        for index in 0..columns {
            let t = index as f32 / columns as f32;
            let x = PADDING + index as f32 * step;
            match &curve.keys {
                Keys::Size(keys) => {
                    let y = coord(1.0 - sample_size_curve(keys, t) / curve.size_limit(), height);
                    let next = coord(1.0 - sample_size_curve(keys, t + 1.0 / columns as f32) / curve.size_limit(), height);
                    block(tree, plot, format!("{name}::line{index}"), [x, y.min(next), step + 0.4, (next - y).abs() + 1.0], pk::IC_CANVAS, pk::CLEAR);
                }
                Keys::Color(keys) => {
                    let rgba = sample_color_gradient(keys, t + 0.5 / columns as f32);
                    for row in 0..((height - 2.0 * PADDING) / 12.0).floor() as usize {
                        let color = checker_color(rgba, index / 4 + row);
                        block(tree, plot, format!("{name}::color{index}-{row}"), [x, PADDING + row as f32 * 12.0, step + 0.4, 12.0], color, pk::CLEAR);
                    }
                }
            }
        }
    }
    for i in 0..if show_keys { curve.len() } else { 0 } {
        let [x, y] = curve.point(i, width, height);
        let active = curve.selected == Some(i);
        let color = match &curve.keys {
            Keys::Color(keys) => {
                let [r, g, b, _] = keys[i].value.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
                [r, g, b, 1.0]
            }
            _ => pk::IC_CANVAS,
        };
        block(tree, plot, format!("{name}::key{i}"), [x - 5.0, y - 5.0, 10.0, 10.0], color, if active { pk::PINK } else { pk::INPUT });
    }
}

pub(super) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, [win_w, win_h]: [f32; 2]) -> bool {
    let Some(curve) = state.particle_inspector.curve.as_ref() else { return false; };
    if state.is_playing { return false; }
    let width = (win_w - 16.0).clamp(if curve.trails { 1.0 } else { 180.0 }, 430.0);
    let height = if curve.trails { (win_h - 16.0).clamp(1.0, 428.0) } else { (win_h - 82.0).clamp(118.0, if curve.color() { 428.0 } else { 368.0 }) };
    let pop = tree.spawn(POPUP, WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(height), absolute_pos: Some([(win_w - width) * 0.5, (win_h - height) * 0.5]),
        popup: true, clip_children: true, fill_color: pk::POPOVER, border_color: pk::INPUT_BORDER, border_width: 1.0,
        pad: Some([10.0, 8.0, 10.0, 8.0]), gap: 4.0, ..Default::default()
    });
    tree.add_child(root, pop);
    let title = kit::text_grow(tree, "Particle2DCurvePopup::title", if curve.trails { "Trail Gradient" } else if curve.color() { "Color over Lifetime" } else { "Size over Lifetime" }, 13.0, pk::HI, FontKind::SansSemibold);
    let heading = kit::row(tree, "Particle2DCurvePopup::heading", 24.0, 4.0, [0.0, 0.0]);
    tree.add_child(heading, title);
    button(tree, state, heading, "Particle2DCurveClose", "×", true);
    tree.add_child(pop, heading);

    let scroll = tree.spawn(SCROLL, WidgetKind::Panel, UiStyle { flex_grow: 1.0, height: Some(0.0), clip_children: true, ..Default::default() });
    let width = width - 22.0;
    let content = tree.spawn("Particle2DCurveContent", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0, -curve.scroll]), width: Some(width), gap: 4.0, ..Default::default()
    });
    tree.add_child(pop, scroll);
    tree.add_child(scroll, content);

    if !curve.color() { note(tree, content, "Particle2DCurveContent::yaxis", "Multiplier   0–16", width, pk::MUTED, false); }
    graph(tree, content, curve, width);
    note(tree, content, "Particle2DCurveContent::xaxis", if curve.trails { "Tail 0  →  Head 1" } else { "Normalized Age   0–1" }, width, pk::MUTED, false);
    let toolbar = kit::row(tree, "Particle2DCurveContent::keys", 24.0, 4.0, [0.0, 0.0]);
    button(tree, state, toolbar, "Particle2DCurvePrevious", "←", curve.selected.is_some_and(|i| i > 0));
    button(tree, state, toolbar, "Particle2DCurveNext", "→", curve.selected.is_some_and(|i| i + 1 < curve.len()));
    tree.add_child(content, toolbar);
    let actions = if width < 200.0 {
        let row = kit::row(tree, "Particle2DCurveContent::actions", 24.0, 4.0, [0.0, 0.0]);
        tree.add_child(content, row);
        row
    } else { toolbar };
    button(tree, state, actions, "Particle2DCurveInsert", "+ Key", curve.len() < 32);
    button(tree, state, actions, "Particle2DCurveDelete", "Delete Key", curve.len() > 1);
    let status = if curve.insert { "Choose an empty age on the graph".into() }
        else if let Some(i) = curve.selected { format!("Selected key {} of {}", i + 1, curve.len()) }
        else { "No keys".into() };
    note(tree, content, "Particle2DCurveContent::selection", &status, width, pk::TEXT, false);

    if let Some(t) = curve.read("key.t") {
        field_group(tree, state, content, width, if curve.trails { "Position" } else { "Age" }, &[("key.t", "t", t)], true);
        if let Some(value) = curve.read("key.multiplier") {
            field_group(tree, state, content, width, "Multiplier", &[("key.multiplier", "Value", value)], true);
        } else if let Some(rgba) = curve.rgba() {
            super::ui::swatch(tree, state, content, width, "Particle2DGradientColor", "Color", rgba, true);
            super::ui::rgba_fields(tree, state, content, width, "key.rgba", rgba, true);
        }
    }
    if let Some(issue) = state.particle_inspector.issue.as_ref().filter(|error| error.curve()) {
        note(tree, content, "Particle2DCurveContent::issue", &issue.description(), width, pk::ERR, true);
    }
    if curve.trails {
        for (index, t) in curve.times().enumerate() {
            let id = format!("Particle2DCurveKey_{index}");
            let label = format!("Key {} · {t:.4}", index + 1);
            let key = kit::text_btn(tree, state, &id, None, &label, false, 24.0, false, curve.selected == Some(index), pk::TEXT);
            tree.get_mut(key).unwrap().accessible_label = Some(label);
            tree.add_child(content, key);
        }
    }
    let footer = kit::row(tree, "Particle2DCurvePopup::footer", 24.0, 6.0, [0.0, 0.0]);
    button(tree, state, footer, "Particle2DCurveCancel", "Cancel", true);
    button(tree, state, footer, "Particle2DCurveApply", "Apply", true);
    tree.add_child(pop, footer);
    true
}
