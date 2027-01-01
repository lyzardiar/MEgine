//! Authored Canvas progress bar component with optional display smoothing and label formatting.

use crate::{CanvasEntityBinding, RectTransform, RuntimeCanvasEntityBinding};
use bevy_ecs::prelude::Component;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ProgressBarDirection {
    #[default]
    LeftToRight,
    RightToLeft,
    BottomToTop,
    TopToBottom,
    Radial360,
}

pub type UiProgressBar = UiProgressBarData<RuntimeCanvasEntityBinding>;
pub type SerializedUiProgressBar = UiProgressBarData<CanvasEntityBinding>;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiProgressBarData<B: Send + Sync + 'static> {
    pub enabled: bool,
    pub min_value: f32,
    pub max_value: f32,
    pub value: f32,
    pub display_value: f32,
    pub smooth_speed: f32,
    pub direction: ProgressBarDirection,
    pub fill_color: [f32; 4],
    pub background_color: [f32; 4],
    pub fill_rect: B,
    pub label_text: B,
    pub label_format: String,
}

impl<B: Default + Send + Sync + 'static> Default for UiProgressBarData<B> {
    fn default() -> Self {
        Self {
            enabled: true,
            min_value: 0.0,
            max_value: 1.0,
            value: 0.5,
            display_value: 0.5,
            smooth_speed: 0.0,
            direction: ProgressBarDirection::LeftToRight,
            fill_color: [0.22, 0.62, 0.96, 1.0],
            background_color: [0.16, 0.18, 0.22, 0.92],
            fill_rect: B::default(),
            label_text: B::default(),
            label_format: "{percent}%".into(),
        }
    }
}

impl<B: Send + Sync + 'static> UiProgressBarData<B> {
    fn bounds(&self) -> (f32, f32) {
        let min = if self.min_value.is_finite() { self.min_value } else { 0.0 };
        let max = if self.max_value.is_finite() { self.max_value.max(min) } else { min.max(1.0) };
        (min, max)
    }

    fn normalize_scalar(&self, raw: f32) -> f32 {
        let (min, max) = self.bounds();
        let span = max - min;
        if span <= f32::EPSILON {
            return if raw >= max { 1.0 } else { 0.0 };
        }
        let clamped = if raw.is_finite() { raw.clamp(min, max) } else { min };
        ((clamped - min) / span).clamp(0.0, 1.0)
    }

    pub fn normalized_value(&self) -> f32 {
        self.normalize_scalar(self.value)
    }

    pub fn normalized_display(&self) -> f32 {
        self.normalize_scalar(self.display_value)
    }

    /// Advances `display_value` toward the clamped target `value`. Returns whether it changed.
    pub fn step_display(&mut self, dt_secs: f32) -> bool {
        let (min, max) = self.bounds();
        let target = if self.value.is_finite() { self.value.clamp(min, max) } else { min };
        let before = self.display_value;
        let next = if !self.smooth_speed.is_finite() || self.smooth_speed <= 0.0 {
            target
        } else {
            let dt = if dt_secs.is_finite() && dt_secs > 0.0 { dt_secs } else { 0.0 };
            let current = if self.display_value.is_finite() { self.display_value.clamp(min, max) } else { target };
            let max_delta = self.smooth_speed * dt;
            let delta = target - current;
            if delta.abs() <= max_delta {
                target
            } else {
                current + delta.signum() * max_delta
            }
        };
        self.display_value = next;
        before.to_bits() != next.to_bits()
    }

    pub fn format_label(&self) -> String {
        let (min, max) = self.bounds();
        let value = if self.value.is_finite() { self.value.clamp(min, max) } else { min };
        let percent = (self.normalized_value() * 100.0).round() as i32;
        self.label_format
            .replace("{percent}", &percent.to_string())
            .replace("{value}", &format_number(value))
            .replace("{max}", &format_number(max))
    }

    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> UiProgressBarData<T> {
        let Self {
            enabled, min_value, max_value, value, display_value, smooth_speed,
            direction, fill_color, background_color, fill_rect, label_text, label_format,
        } = self;
        UiProgressBarData {
            enabled, min_value, max_value, value, display_value, smooth_speed,
            direction, fill_color, background_color, fill_rect: map(fill_rect), label_text: map(label_text), label_format,
        }
    }
}

impl<B: Copy + Send + Sync + 'static> UiProgressBarData<B> {
    pub(crate) fn bindings(&self) -> [B; 2] {
        [self.fill_rect, self.label_text]
    }
}

fn format_number(value: f32) -> String {
    if value.fract() == 0.0 && value.abs() < 1.0e7 {
        format!("{}", value as i64)
    } else {
        format!("{value:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CanvasComponentEdit, SceneName, SceneOp, TransactionBatch, TransactionLog, capture_scene_snapshot, restore_scene_snapshot};
    use bevy_ecs::world::World;

    #[test]
    fn progress_bar_math_and_label_formatting() {
        let mut bar = UiProgressBar {
            min_value: 20.0,
            max_value: 120.0,
            value: 70.0,
            display_value: 20.0,
            smooth_speed: 50.0,
            label_format: "{value}/{max} ({percent}%)".into(),
            ..Default::default()
        };
        assert!((bar.normalized_value() - 0.5).abs() < 1e-6);
        assert!((bar.normalized_display() - 0.0).abs() < 1e-6);
        assert_eq!(bar.format_label(), "70/120 (50%)");
        assert!(bar.step_display(0.5));
        assert!((bar.display_value - 45.0).abs() < 1e-6);
        assert!(bar.step_display(1.0));
        assert!((bar.display_value - 70.0).abs() < 1e-6);
        assert!(!bar.step_display(0.5));
        bar.smooth_speed = 0.0;
        bar.value = 100.0;
        assert!(bar.step_display(0.0));
        assert!((bar.display_value - 100.0).abs() < 1e-6);
    }

    #[test]
    fn progress_bar_roundtrip_and_undo() {
        let mut world = World::new();
        let fill = world.spawn((SceneName("Fill".into()), me_ecs::LocalTransform::IDENTITY, RectTransform::default())).id();
        let owner = world.spawn((SceneName("Bar".into()), me_ecs::LocalTransform::IDENTITY, RectTransform::default())).id();
        let bar = UiProgressBar {
            min_value: 0.0,
            max_value: 200.0,
            value: 150.0,
            display_value: 100.0,
            smooth_speed: 4.0,
            direction: ProgressBarDirection::Radial360,
            fill_rect: RuntimeCanvasEntityBinding::bind_in_world(&world, fill),
            label_format: "{value}/{max}".into(),
            ..Default::default()
        };
        let mut log = TransactionLog::default();
        log.apply(&mut world, TransactionBatch {
            label: "Add ProgressBar".into(),
            ops: vec![SceneOp::SetCanvasComponent {
                entity_bits: owner.to_bits(),
                component: Box::new(CanvasComponentEdit::ProgressBar(Some(bar.clone()))),
            }],
        }).unwrap();
        assert_eq!(world.get::<UiProgressBar>(owner), Some(&bar));
        log.undo(&mut world).unwrap();
        assert!(world.get::<UiProgressBar>(owner).is_none());
        log.redo(&mut world).unwrap();
        assert_eq!(world.get::<UiProgressBar>(owner), Some(&bar));

        let scene = capture_scene_snapshot(&mut world, "ProgressBar");
        let ron_text = ron::to_string(&scene).unwrap();
        let bin = crate::format::encode_scene_bin(&scene).unwrap();
        for decoded in [ron::from_str(&ron_text).unwrap(), crate::format::decode_scene_bin(&bin).unwrap()] {
            let restored = restore_scene_snapshot(&mut world, &decoded);
            let restored_bar = world.get::<UiProgressBar>(restored[&owner.to_bits()]).unwrap();
            assert_eq!(restored_bar.direction, ProgressBarDirection::Radial360);
            assert_eq!(restored_bar.max_value, 200.0);
            assert_eq!(restored_bar.value, 150.0);
            assert_eq!(restored_bar.fill_rect.target(), Some(restored[&fill.to_bits()]));
        }
    }

    #[test]
    fn progress_bar_bindings_mark_missing_on_delete_and_restore_on_undo() {
        let mut world = World::new();
        let fill = world.spawn((SceneName("Fill".into()), me_ecs::LocalTransform::IDENTITY, RectTransform::default())).id();
        let label = world.spawn((SceneName("Label".into()), me_ecs::LocalTransform::IDENTITY, RectTransform::default(), crate::UiText::default())).id();
        let owner = world.spawn((SceneName("Bar".into()), me_ecs::LocalTransform::IDENTITY, RectTransform::default())).id();
        let mut log = TransactionLog::default();
        let fill_binding = RuntimeCanvasEntityBinding::bind_in_world(&world, fill);
        let label_binding = RuntimeCanvasEntityBinding::bind_in_world(&world, label);
        log.apply(&mut world, TransactionBatch {
            label: "Bind ProgressBar".into(),
            ops: vec![SceneOp::SetCanvasComponent {
                entity_bits: owner.to_bits(),
                component: Box::new(CanvasComponentEdit::ProgressBar(Some(UiProgressBar {
                    fill_rect: fill_binding,
                    label_text: label_binding,
                    ..Default::default()
                }))),
            }],
        }).unwrap();

        log.apply(&mut world, TransactionBatch {
            label: "Delete Fill".into(),
            ops: vec![SceneOp::Despawn { entity_bits: fill.to_bits() }],
        }).unwrap();
        let RuntimeCanvasEntityBinding::Missing(fill_id) = world.get::<UiProgressBar>(owner).unwrap().fill_rect else {
            panic!("expected fill_rect to become Missing after deleting fill entity");
        };
        assert_eq!(world.get::<UiProgressBar>(owner).unwrap().label_text.target(), Some(label));

        log.apply(&mut world, TransactionBatch {
            label: "Delete Label".into(),
            ops: vec![SceneOp::Despawn { entity_bits: label.to_bits() }],
        }).unwrap();
        let RuntimeCanvasEntityBinding::Missing(label_id) = world.get::<UiProgressBar>(owner).unwrap().label_text else {
            panic!("expected label_text to become Missing after deleting label entity");
        };

        log.undo(&mut world).unwrap();
        let restored_label = world.get::<UiProgressBar>(owner).unwrap().label_text.target().expect("label restored");
        assert_eq!(crate::scene_record_id(&world, restored_label), Some(label_id));
        log.undo(&mut world).unwrap();
        let restored_fill = world.get::<UiProgressBar>(owner).unwrap().fill_rect.target().expect("fill restored");
        assert_eq!(crate::scene_record_id(&world, restored_fill), Some(fill_id));
    }
}
