use crate::{Frame, headless_backend::MIX_BLOCK, mixer_insert::InsertBoundary};
use me_project::audio_mixer::{MixerDuckingDef, MixerFilterDef, MixerInsert, MixerProcessingDef};

pub(crate) struct GroupFilters {
    filters: [Option<Biquad>; 5],
    boundaries: [InsertBoundary; 3],
}

impl GroupFilters {
    pub fn new(settings: MixerProcessingDef, rate: u32) -> Self {
        let mut filters = [None; 5];
        let filter = |spec: MixerFilterDef, kind| Biquad::new(spec.frequency_hz, spec.q, kind, rate);
        filters[0] = settings.high_pass.filter(|spec| !spec.bypass).map(|spec| filter(spec, Kind::HighPass));
        filters[1] = settings.band_pass.filter(|spec| !spec.bypass).map(|spec| filter(spec, Kind::BandPass));
        if let Some(eq) = settings.eq.filter(|eq| !eq.bypass) {
            for (filter, band) in filters[2..].iter_mut().zip(eq.bands) {
                if band.gain_db != 0.0 { *filter = Some(Biquad::new(band.frequency_hz, band.q, Kind::Peak(band.gain_db), rate)); }
            }
        }
        Self { filters, boundaries: [InsertBoundary::default(); 3] }
    }

    pub fn process(&mut self, insert: MixerInsert, frames: &mut [Frame], advancing: usize, boundary: InsertBoundary) {
        let (slot, filters) = match insert {
            MixerInsert::HighPass => (0, &mut self.filters[..1]),
            MixerInsert::BandPass => (1, &mut self.filters[1..2]),
            MixerInsert::Eq => (2, &mut self.filters[2..]),
            _ => unreachable!("invalid filter insert"),
        };
        if filters.iter().all(Option::is_none) { return; }
        if advancing == 0 { frames.fill(Frame::ZERO); return; }
        let reset = self.boundaries[slot] != boundary;
        self.boundaries[slot] = boundary;
        for filter in filters.iter_mut().flatten() {
            if reset { filter.history = [[0.0; 2]; 2]; }
            for frame in &mut frames[..advancing] { *frame = filter.process(*frame); }
        }
        frames[advancing..].fill(Frame::ZERO);
    }
}

enum Kind { HighPass, BandPass, Peak(f32) }

#[derive(Clone, Copy)]
struct Biquad {
    feedforward: [f64; 3],
    feedback: [f64; 2],
    history: [[f64; 2]; 2],
}

impl Biquad {
    fn new(frequency_hz: f32, q: f32, kind: Kind, rate: u32) -> Self {
        let rate = f64::from(rate);
        let omega = std::f64::consts::TAU * f64::from(frequency_hz).min(0.45 * rate) / rate;
        let (sin, cos) = omega.sin_cos();
        let alpha = sin / (2.0 * f64::from(q));
        let (b, a0, a2) = match kind {
            Kind::HighPass => {
                let b = (1.0 + cos) * 0.5;
                ([b, -2.0 * b, b], 1.0 + alpha, 1.0 - alpha)
            }
            Kind::BandPass => ([alpha, 0.0, -alpha], 1.0 + alpha, 1.0 - alpha),
            Kind::Peak(db) => {
                let gain = 10.0_f64.powf(f64::from(db) / 40.0);
                ([1.0 + alpha * gain, -2.0 * cos, 1.0 - alpha * gain], 1.0 + alpha / gain, 1.0 - alpha / gain)
            }
        };
        Self { feedforward: b.map(|coefficient| coefficient / a0), feedback: [-2.0 * cos / a0, a2 / a0], history: [[0.0; 2]; 2] }
    }

    fn process(&mut self, frame: Frame) -> Frame {
        let [b0, b1, b2] = self.feedforward;
        let [a1, a2] = self.feedback;
        let [left, right] = [frame.left, frame.right].map(f64::from);
        let [left, right] = std::array::from_fn(|channel| {
            let sample = [left, right][channel];
            let [z1, z2] = self.history[channel];
            let output = b0 * sample + z1;
            self.history[channel] = [quiet(b1 * sample - a1 * output + z2), quiet(b2 * sample - a2 * output)];
            output as f32
        });
        Frame::new(left, right)
    }
}

fn quiet(value: f64) -> f64 {
    if !value.is_finite() || value.abs() < 1e-20 { 0.0 } else { value }
}

pub(crate) struct SidechainTap {
    samples: [(u64, f32); MIX_BLOCK * 2],
    boundary: InsertBoundary,
}

impl Default for SidechainTap {
    fn default() -> Self { Self { samples: [(u64::MAX, 0.0); MIX_BLOCK * 2], boundary: InsertBoundary::default() } }
}

impl SidechainTap {
    pub fn write(&mut self, start: u64, frames: &[Frame], boundary: InsertBoundary) {
        if self.boundary != boundary {
            self.samples.fill((u64::MAX, 0.0));
            self.boundary = boundary;
        }
        for (offset, frame) in frames.iter().enumerate() {
            let clock = start + offset as u64;
            self.samples[clock as usize % self.samples.len()] = (clock, frame.left.abs().max(frame.right.abs()));
        }
    }

    pub fn peak(&self, clock: u64, boundary: InsertBoundary) -> f32 {
        // Read one full render quantum back, independent of track order and callback size.
        let Some(clock) = clock.checked_sub(MIX_BLOCK as u64).filter(|_| self.boundary == boundary) else { return 0.0; };
        let (stamp, peak) = self.samples[clock as usize % self.samples.len()];
        if stamp == clock { peak } else { 0.0 }
    }
}

pub(crate) struct GroupDucking {
    threshold: f64,
    reduced_gain: f64,
    attack: f64,
    release: f64,
    gain: f64,
    boundary: InsertBoundary,
}

impl GroupDucking {
    pub fn new(settings: MixerDuckingDef, sample_rate: u32) -> Self {
        let linear = |db: f32| 10.0_f64.powf(f64::from(db) / 20.0);
        let coefficient = |time_ms: f32| {
            if !time_ms.is_finite() || time_ms <= 0.0 || sample_rate == 0 {
                0.0
            } else {
                (-1000.0 / (f64::from(sample_rate) * f64::from(time_ms))).exp()
            }
        };
        Self {
            threshold: linear(settings.threshold_db), reduced_gain: linear(-settings.reduction_db),
            attack: coefficient(settings.attack_ms), release: coefficient(settings.release_ms), gain: 1.0, boundary: InsertBoundary::default(),
        }
    }

    pub fn process(&mut self, frames: &mut [Frame], key: &SidechainTap, start: u64, boundary: InsertBoundary) {
        if self.boundary != boundary {
            self.gain = 1.0;
            self.boundary = boundary;
        }
        for (offset, frame) in frames.iter_mut().enumerate() {
            let (target, coefficient) = if f64::from(key.peak(start + offset as u64, boundary)) >= self.threshold {
                (self.reduced_gain, self.attack)
            } else { (1.0, self.release) };
            self.gain = target + (self.gain - target) * coefficient;
            if self.gain != 1.0 { *frame *= self.gain as f32; }
        }
    }
}
