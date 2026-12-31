use me_base::Vec3;
use me_ecs::Entity;

const SOUND_SPEED: f32 = 343.0;
const MAX_TRACKED_SPEED: f32 = SOUND_SPEED * 0.25;
const MIN_DISTANCE: f32 = 0.02;

#[derive(Clone, Copy)]
struct Sample {
    frame: u64,
    listener: Entity,
    ear: Vec3,
    source: Vec3,
}

pub(super) struct Doppler {
    sample: Option<Sample>,
    pub ratio: f64,
}

impl Default for Doppler {
    fn default() -> Self { Self { sample: None, ratio: 1.0 } }
}

impl Doppler {
    pub fn reset(&mut self) -> bool {
        self.sample = None;
        std::mem::replace(&mut self.ratio, 1.0) != 1.0
    }

    pub fn update(&mut self, frame: u64, dt: f32, listener: Option<Entity>, ear: Vec3, source: Vec3) -> bool {
        let separation = source - ear;
        let distance = separation.length();
        let Some(listener) = listener.filter(|_| (0.001..=0.125).contains(&dt) && distance.is_finite() && distance >= MIN_DISTANCE) else {
            return self.reset();
        };
        let previous = self.sample.replace(Sample { frame, listener, ear, source });
        let ratio = previous.filter(|last| last.frame.wrapping_add(1) == frame && last.listener == listener)
            .map_or(1.0, |last| {
                let ear_speed = (ear - last.ear) / dt;
                let source_speed = (source - last.source) / dt;
                let limit = MAX_TRACKED_SPEED * MAX_TRACKED_SPEED;
                if !(ear_speed.length_squared() <= limit && source_speed.length_squared() <= limit)
                    || (last.source - last.ear).dot(separation) <= 0.0 { return 1.0; }
                let direction = separation / distance;
                let observed = f64::from(SOUND_SPEED + ear_speed.dot(direction)) / f64::from(SOUND_SPEED + source_speed.dot(direction));
                observed.clamp(0.8, 1.25)
            });
        std::mem::replace(&mut self.ratio, ratio) != ratio
    }
}
