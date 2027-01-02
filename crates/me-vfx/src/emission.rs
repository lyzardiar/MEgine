use crate::ParticleBurst;

const EMISSION_PHASE_UNIT: u64 = 1 << 32;

pub(crate) fn quantize_ticks(seconds: f64, fixed_dt: f64) -> u64 { (seconds / fixed_dt).round() as u64 }

pub(crate) struct EmissionSchedule {
    pub(crate) duration: u64,
    bursts: Vec<(u64, u32)>,
    increment: u64,
}

impl EmissionSchedule {
    pub(crate) fn new(duration_seconds: f64, bursts: &[ParticleBurst], rate_per_second: f64, fixed_dt: f64) -> Self {
        let duration = quantize_ticks(duration_seconds, fixed_dt).max(1);
        let mut bursts: Vec<_> = bursts.iter().map(|burst| (quantize_ticks(burst.time_seconds, fixed_dt).min(duration - 1), burst.count)).collect();
        bursts.sort_by_key(|burst| burst.0);
        let increment = (rate_per_second * fixed_dt * EMISSION_PHASE_UNIT as f64).round() as u64;
        Self { duration, bursts, increment }
    }

    pub(crate) fn requests(&self, fixed_step: u64, phase: &mut u64, looping: bool) -> u64 {
        let [burst, continuous] = self.request_counts(fixed_step, phase, looping);
        burst + continuous
    }

    pub(crate) fn request_counts(&self, fixed_step: u64, phase: &mut u64, looping: bool) -> [u64; 2] {
        if fixed_step == 0 { return [0, 0]; }
        let index = fixed_step - 1;
        if !looping && index >= self.duration { return [0, 0]; }
        let tick = index % self.duration;
        let first = self.bursts.partition_point(|burst| burst.0 < tick);
        let end = self.bursts.partition_point(|burst| burst.0 <= tick);
        // Requests share one ordinal stream. Authored burst rows occupy the prefix, then rate requests.
        let burst_count: u64 = self.bursts[first..end].iter().map(|burst| u64::from(burst.1)).sum();
        *phase += self.increment;
        let continuous = *phase / EMISSION_PHASE_UNIT;
        *phase %= EMISSION_PHASE_UNIT;
        [burst_count, continuous]
    }
}
