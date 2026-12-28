use me_gpu::MAX_TIMESTAMP_PASSES;

pub const GPU_PROFILER_WINDOW: usize = 120;
pub const MAX_SANE_PASS_MS: f64 = 10_000.0;
const MAX_TICK_DELTA: u64 = 1 << 62;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuFrameReport {
    pub timestamp_period_ns: f32,
    pub gpu_frame_span_ms: Option<f64>,
    pub gpu_pass_sum_ms: Option<f64>,
    pub gpu_envelope_span_ms: Option<f64>,
    pub gpu_bubble_ms: Option<f64>,
    pub truncated_passes: u32,
}

impl GpuFrameReport {
    pub fn share_pct(self, gpu_ms: f64) -> Option<f64> {
        self.gpu_pass_sum_ms.filter(|&sum| sum > 0.0).map(|sum| 100.0 * gpu_ms / sum)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuWindowStats {
    pub valid_count: usize,
    pub ready_count: usize,
    pub dropped_count: usize,
    pub drop_rate_pct: Option<f64>,
    pub latest: Option<f64>,
    pub min: Option<f64>,
    pub mean: Option<f64>,
    pub p50: Option<f64>,
    pub p95: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnomalousCounterDelta;

pub(crate) fn pass_ms(pair: [u64; 2], period_ns: f32) -> Result<f64, AnomalousCounterDelta> {
    let ticks = pair[1].wrapping_sub(pair[0]);
    let ms = ticks as f64 * f64::from(period_ns) / 1_000_000.0;
    if ticks > MAX_TICK_DELTA || !period_ns.is_finite() || period_ns <= 0.0 || ms > MAX_SANE_PASS_MS {
        return Err(AnomalousCounterDelta);
    }
    Ok(ms)
}

/// Reports active union, aggregate pass work and idle time in a single GPU clock domain.
pub fn summarize_gpu_frame(pairs: &[[u64; 2]], period_ns: f32, total_passes: u32) -> Result<GpuFrameReport, AnomalousCounterDelta> {
    let mut report = GpuFrameReport {
        timestamp_period_ns: period_ns,
        truncated_passes: total_passes.saturating_sub(MAX_TIMESTAMP_PASSES),
        ..Default::default()
    };
    let Some(first) = pairs.first() else {
        if total_passes == 0 {
            report.gpu_frame_span_ms = Some(0.0);
            report.gpu_pass_sum_ms = Some(0.0);
            report.gpu_envelope_span_ms = Some(0.0);
            report.gpu_bubble_ms = Some(0.0);
        }
        return Ok(report);
    };
    if pairs.len() > MAX_TIMESTAMP_PASSES as usize { return Err(AnomalousCounterDelta); }
    // All-zero readbacks and multi-pass readbacks stuck on one tick carry no usable timing.
    if first[0] == first[1] && (first[0] == 0 || pairs.len() > 1) && pairs[1..].iter().all(|pair| pair == first) {
        return Err(AnomalousCounterDelta);
    }
    let mut storage = [(0i128, 0i128); MAX_TIMESTAMP_PASSES as usize];
    let intervals = &mut storage[..pairs.len()];
    let mut sum = 0i128;
    for (interval, &pair) in intervals.iter_mut().zip(pairs) {
        pass_ms(pair, period_ns)?;
        let start = i128::from(pair[0].wrapping_sub(first[0]) as i64);
        let length = i128::from(pair[1].wrapping_sub(pair[0]));
        *interval = (start, start + length);
        sum += length;
    }
    intervals.sort_unstable();
    let (mut start, mut end) = intervals[0];
    let first = start;
    let mut active = 0i128;
    for &(next_start, next_end) in &intervals[1..] {
        if next_start > end {
            active += end - start;
            start = next_start;
        }
        end = end.max(next_end);
    }
    active += end - start;
    let envelope = end - first;
    if envelope > i128::from(MAX_TICK_DELTA) { return Err(AnomalousCounterDelta); }
    let ms = |ticks: i128| ticks as f64 * f64::from(period_ns) / 1_000_000.0;
    report.gpu_frame_span_ms = Some(ms(active));
    report.gpu_pass_sum_ms = Some(ms(sum));
    report.gpu_envelope_span_ms = Some(ms(envelope));
    report.gpu_bubble_ms = Some(ms(envelope - active));
    Ok(report)
}

pub(crate) fn window_stats(samples: &mut [f64], ready: usize, dropped: usize) -> GpuWindowStats {
    let mut stats = GpuWindowStats {
        valid_count: samples.len(), ready_count: ready, dropped_count: dropped,
        drop_rate_pct: (ready + dropped > 0).then(|| 100.0 * dropped as f64 / (ready + dropped) as f64),
        latest: samples.first().copied(), ..Default::default()
    };
    if !samples.is_empty() {
        me_base::sort::sort_unstable_by(samples, f64::total_cmp);
        let count = samples.len();
        stats.min = samples.first().copied();
        stats.max = samples.last().copied();
        stats.mean = Some(samples.iter().sum::<f64>() / count as f64);
        stats.p50 = Some(samples[(50 * count).div_ceil(100) - 1]);
        stats.p95 = Some(samples[(95 * count).div_ceil(100) - 1]);
    }
    stats
}
