//! Exclusive CPU timings for an opt-in render on the current thread.

use me_gpu::wgpu::{CommandEncoder, CommandEncoderDescriptor, Device, PollType, Queue, SubmissionIndex};
#[cfg(not(target_arch = "wasm32"))]
use me_gpu::wgpu::wgc::{encoder_pool, finish_trace, readback_trace::readback_trace_time_ns};
#[cfg(not(target_arch = "wasm32"))]
pub use me_gpu::wgpu::wgc::finish_trace::Mode as FinishTraceMode;
use std::{cell::RefCell, marker::PhantomData, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Other,
    ProfilerBegin,
    PresentationPrepare,
    Composition,
    UrpPrepare,
    UrpEncode,
    IndirectUpload,
    EncoderFinish,
    QueueSubmit,
    UrpCleanup,
    ProfilerFinish,
    PresentationAssetSync,
    PresentationParticles,
    PresentationRenderTextures,
    PresentationCanvas,
    UrpForwardPsoCreate,
    UrpEncoderFinish,
    UrpQueueSubmit,
    Render2dEncoderFinish,
    Render2dQueueSubmit,
}

const PHASES: [(Phase, &str); 11] = [
    (Phase::Other, "other_ms"),
    (Phase::ProfilerBegin, "profiler_begin_ms"),
    (Phase::PresentationPrepare, "presentation_prepare_ms"),
    (Phase::Composition, "composition_ms"),
    (Phase::UrpPrepare, "urp_prepare_ms"),
    (Phase::UrpEncode, "urp_encode_ms"),
    (Phase::IndirectUpload, "indirect_upload_ms"),
    (Phase::EncoderFinish, "encoder_finish_ms"),
    (Phase::QueueSubmit, "queue_submit_ms"),
    (Phase::UrpCleanup, "urp_cleanup_ms"),
    (Phase::ProfilerFinish, "profiler_finish_ms"),
];

const DETAIL_PHASES: [(Phase, Phase, &str); 9] = [
    (Phase::PresentationAssetSync, Phase::PresentationPrepare, "presentation_asset_sync_ms"),
    (Phase::PresentationParticles, Phase::PresentationPrepare, "presentation_particles_ms"),
    (Phase::PresentationRenderTextures, Phase::PresentationPrepare, "presentation_render_textures_ms"),
    (Phase::PresentationCanvas, Phase::PresentationPrepare, "presentation_canvas_ms"),
    (Phase::UrpForwardPsoCreate, Phase::UrpEncode, "urp_forward_pso_create_ms"),
    (Phase::UrpEncoderFinish, Phase::EncoderFinish, "urp_encoder_finish_ms"),
    (Phase::UrpQueueSubmit, Phase::QueueSubmit, "urp_queue_submit_ms"),
    (Phase::Render2dEncoderFinish, Phase::EncoderFinish, "render_2d_encoder_finish_ms"),
    (Phase::Render2dQueueSubmit, Phase::QueueSubmit, "render_2d_queue_submit_ms"),
];

#[derive(Clone, Default)]
pub struct Timings {
    durations: [Duration; PHASES.len() + DETAIL_PHASES.len()],
    pub render_submissions: u32,
    pub urp_forward_pso_creations: u32,
    pub urp_transient_texture_allocations: u64,
    pub urp_finish_start_ns: Option<u64>,
    pub urp_finish_end_ns: Option<u64>,
    pub urp_finish_calls: u32,
    pub urp_pre_poll_time: Duration,
    pub urp_pre_poll_calls: u32,
    pub urp_pre_poll_errors: u32,
    pub forward_prewarm_workers: u32,
    pub forward_prewarm_creations: u32,
    pub forward_prewarm_compile_time: Duration,
    pub forward_prewarm_join_time: Duration,
    pub forward_prewarm_failures: u32,
    #[cfg(not(target_arch = "wasm32"))]
    pub finish_trace: Option<Box<FinishTrace>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub vk_pool_reuse: Option<Box<VkPoolReuse>>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, Default)]
pub struct VkPoolReuse {
    pub urp: encoder_pool::Sample,
    pub render_2d: encoder_pool::Sample,
}

#[cfg(not(target_arch = "wasm32"))]
impl VkPoolReuse {
    fn record(&mut self, submission: Submission, sample: encoder_pool::Sample) {
        if sample.calls == 0 { return; }
        let total = match submission { Submission::Urp => &mut self.urp, Submission::Render2d => &mut self.render_2d };
        total.calls += sample.calls;
        total.hits += sample.hits;
        total.empty += sample.empty;
        total.larger_available += sample.larger_available;
        total.smaller_available += sample.smaller_available;
        total.chosen_free = sample.chosen_free;
        total.lifo_free = sample.lifo_free;
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, Default)]
pub struct FinishTrace {
    pub urp: Option<FinishSubmission>,
    pub render_2d: Option<FinishSubmission>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug)]
pub struct FinishSubmission {
    pub start_ns: u64,
    pub end_ns: u64,
    pub thread_id: Option<u32>,
    pub totals: finish_trace::Totals,
    stages: finish_trace::Capture,
}

#[cfg(not(target_arch = "wasm32"))]
impl FinishSubmission {
    pub fn stages(&self) -> impl Iterator<Item = (&'static str, finish_trace::Totals)> + '_ { self.stages.stages() }
    pub fn vk_begin(&self) -> Option<&finish_trace::VkBeginTotals> { self.stages.vk_begin.as_ref() }
}

#[cfg(not(target_arch = "wasm32"))]
impl FinishTrace {
    fn record(&mut self, submission: Submission, start_ns: u64, end_ns: u64, capture: finish_trace::Capture) {
        let entry = match submission { Submission::Urp => &mut self.urp, Submission::Render2d => &mut self.render_2d };
        let totals = finish_trace::Totals { calls: 1, wall_ns: end_ns - start_ns, thread_cycles: capture.thread_cycles };
        if let Some(entry) = entry {
            entry.end_ns = end_ns;
            if entry.thread_id != capture.thread_id { entry.thread_id = None; }
            entry.totals.add(totals);
            entry.stages.add_details(&capture);
        } else {
            *entry = Some(FinishSubmission { start_ns, end_ns, thread_id: capture.thread_id, totals, stages: capture });
        }
    }
}

impl Timings {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn forward_pso_create_time(&self) -> Duration { self.durations[Phase::UrpForwardPsoCreate as usize] }

    /// Report the original exclusive phases and their included detail timings.
    pub fn phases(&self) -> impl Iterator<Item = (&'static str, Duration)> + '_ {
        PHASES.into_iter().map(|(phase, name)| {
            let details = DETAIL_PHASES.iter().filter(|(_, parent, _)| *parent == phase)
                .map(|(detail, _, _)| self.durations[*detail as usize]).sum::<Duration>();
            (name, self.durations[phase as usize] + details)
        }).chain(DETAIL_PHASES.into_iter().map(|(phase, _, name)| (name, self.durations[phase as usize])))
    }
}

#[derive(Clone, Copy, Default)]
pub struct CaptureOptions {
    pub trace_urp_finish: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub trace_finish: Option<FinishTraceMode>,
    pub poll_before_urp_encode: bool,
    pub prewarm_visible_forward: bool,
    /// For an already enabled first-frame worker, wait at the Forward node instead of graph compilation.
    pub join_at_forward: bool,
    /// None keeps the normal allocator. Some(false) observes LIFO, Some(true) enables selection.
    #[cfg(not(target_arch = "wasm32"))]
    pub vk_pool_reuse: Option<bool>,
}

struct Active {
    phase: Phase,
    since: Instant,
    timings: Timings,
    last_submission: Option<SubmissionIndex>,
    options: CaptureOptions,
}

impl Active {
    fn switch(&mut self, phase: Phase, now: Instant) {
        self.timings.durations[self.phase as usize] += now - self.since;
        self.phase = phase;
        self.since = now;
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

/// Capture exclusive wall time inside the render closure, including CPU waits.
pub fn capture<T>(render: impl FnOnce() -> T) -> (T, Timings) {
    let (result, timings, _) = capture_with_submission(render);
    (result, timings)
}

/// Return the last 2D or URP submission for single-queue offscreen pacing, without an extra submit.
pub fn capture_with_submission<T>(render: impl FnOnce() -> T) -> (T, Timings, Option<SubmissionIndex>) {
    capture_with_options(CaptureOptions::default(), render)
}

pub fn capture_with_options<T>(options: CaptureOptions, render: impl FnOnce() -> T) -> (T, Timings, Option<SubmissionIndex>) {
    struct Restore(Option<Active>);
    impl Drop for Restore {
        fn drop(&mut self) { ACTIVE.with(|slot| { slot.replace(self.0.take()); }); }
    }
    let _restore = Restore(ACTIVE.with(|slot| slot.replace(Some(Active { phase: Phase::Other, since: Instant::now(), timings: Timings::default(), last_submission: None, options }))));
    let result = render();
    let (timings, last_submission) = ACTIVE.with_borrow_mut(|slot| {
        let active = slot.as_mut().expect("render CPU capture is active");
        active.switch(Phase::Other, Instant::now());
        (std::mem::take(&mut active.timings), active.last_submission.take())
    });
    (result, timings, last_submission)
}

pub struct Scope(Option<Phase>, PhantomData<*const ()>);

impl Scope {
    pub(crate) fn is_active(&self) -> bool { self.0.is_some() }

    pub(crate) fn create_encoder(&self, device: &Device, label: Option<&str>, submission: Submission) -> CommandEncoder {
        let create = || device.create_command_encoder(&CommandEncoderDescriptor { label });
        #[cfg(not(target_arch = "wasm32"))]
        if self.is_active() && let Some(enabled) = ACTIVE.with_borrow(|slot| slot.as_ref()?.options.vk_pool_reuse) {
            let (encoder, sample) = encoder_pool::capture(matches!(submission, Submission::Urp), enabled, create);
            ACTIVE.with_borrow_mut(|slot| {
                if let Some(active) = slot { active.timings.vk_pool_reuse.get_or_insert_with(Box::default).record(submission, sample); }
            });
            return encoder;
        }
        #[cfg(target_arch = "wasm32")]
        let _ = submission;
        create()
    }

    #[must_use]
    pub fn enter_detail(&self, phase: Phase) -> Scope {
        if self.is_active() { phase.enter() } else { Scope(None, PhantomData) }
    }
}

impl Phase {
    pub fn measure<T>(self, work: impl FnOnce() -> T) -> T {
        let _scope = self.enter();
        work()
    }

    #[must_use]
    pub fn enter(self) -> Scope {
        Scope(ACTIVE.with_borrow_mut(|slot| {
            let active = slot.as_mut()?;
            let previous = active.phase;
            active.switch(self, Instant::now());
            match self {
                Phase::QueueSubmit | Phase::UrpQueueSubmit | Phase::Render2dQueueSubmit => active.timings.render_submissions += 1,
                Phase::UrpForwardPsoCreate => active.timings.urp_forward_pso_creations += 1,
                _ => {}
            }
            Some(previous)
        }), PhantomData)
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(previous) = self.0 {
            ACTIVE.with_borrow_mut(|slot| {
                if let Some(active) = slot { active.switch(previous, Instant::now()); }
            });
        }
    }
}

pub(crate) fn record_urp_transient_allocations(allocations: u64) {
    ACTIVE.with_borrow_mut(|slot| {
        if let Some(active) = slot { active.timings.urp_transient_texture_allocations += allocations; }
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn wants_forward_prewarm() -> bool {
    ACTIVE.with_borrow(|slot| slot.as_ref().is_some_and(|active| active.options.prewarm_visible_forward))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn join_at_forward() -> bool {
    ACTIVE.with_borrow(|slot| slot.as_ref().is_some_and(|active| active.options.join_at_forward))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn record_forward_prewarm(creations: u32, compile_time: Duration, join_time: Duration) {
    ACTIVE.with_borrow_mut(|slot| {
        if let Some(active) = slot {
            active.timings.forward_prewarm_workers += 1;
            active.timings.forward_prewarm_creations += creations;
            active.timings.forward_prewarm_compile_time += compile_time;
            active.timings.forward_prewarm_join_time += join_time;
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn record_forward_prewarm_failure() {
    ACTIVE.with_borrow_mut(|slot| {
        if let Some(active) = slot { active.timings.forward_prewarm_failures += 1; }
    });
}

pub(crate) enum Submission { Urp, Render2d }

pub(crate) fn poll_before_urp_encode(device: &Device) {
    if !ACTIVE.with_borrow(|slot| slot.as_ref().is_some_and(|active| active.options.poll_before_urp_encode)) { return; }
    let start = Instant::now();
    let failed = device.poll(PollType::Poll).is_err();
    let elapsed = start.elapsed();
    ACTIVE.with_borrow_mut(|slot| {
        if let Some(active) = slot {
            active.timings.urp_pre_poll_time += elapsed;
            active.timings.urp_pre_poll_calls += 1;
            active.timings.urp_pre_poll_errors += u32::from(failed);
        }
    });
}

pub(crate) fn submit(queue: &Queue, encoder: CommandEncoder, submission: Submission) {
    let (finish, submit) = match submission {
        Submission::Urp => (Phase::UrpEncoderFinish, Phase::UrpQueueSubmit),
        Submission::Render2d => (Phase::Render2dEncoderFinish, Phase::Render2dQueueSubmit),
    };
    let finish = finish.enter();
    #[cfg(not(target_arch = "wasm32"))]
    let commands = if finish.is_active() { finish_encoder(encoder, submission) } else { encoder.finish() };
    #[cfg(target_arch = "wasm32")]
    let commands = encoder.finish();
    drop(finish);
    let submit_scope = submit.enter();
    let index = me_gpu::submit_render_commands(queue, Some(commands));
    if submit_scope.is_active() {
        ACTIVE.with_borrow_mut(|slot| {
            if let Some(active) = slot { active.last_submission = Some(index); }
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn finish_encoder(encoder: CommandEncoder, submission: Submission) -> me_gpu::wgpu::CommandBuffer {
    let options = ACTIVE.with_borrow(|slot| slot.as_ref().map(|active| active.options).unwrap_or_default());
    let trace_urp = matches!(submission, Submission::Urp) && options.trace_urp_finish;
    if !trace_urp && options.trace_finish.is_none() { return encoder.finish(); }

    let finish = || {
        let start_ns = readback_trace_time_ns();
        let commands = encoder.finish();
        (commands, start_ns, readback_trace_time_ns())
    };
    let ((commands, start_ns, end_ns), detail) = if let Some(mode) = options.trace_finish {
        let (result, capture) = finish_trace::capture(mode, classify_finish_pass, finish);
        (result, Some(capture))
    } else { (finish(), None) };

    ACTIVE.with_borrow_mut(|slot| {
        if let Some(active) = slot {
            if trace_urp {
                active.timings.urp_finish_start_ns.get_or_insert(start_ns);
                active.timings.urp_finish_end_ns = Some(end_ns);
                active.timings.urp_finish_calls += 1;
            }
            if let Some(capture) = detail {
                active.timings.finish_trace.get_or_insert_with(Box::default).record(submission, start_ns, end_ns, capture);
            }
        }
    });
    commands
}

#[cfg(not(target_arch = "wasm32"))]
fn classify_finish_pass(label: Option<&str>) -> finish_trace::Stage {
    use finish_trace::Stage;
    match label.unwrap_or_default() {
        "forward_pbr_pass" | "overdraw_count_pass" => Stage::RenderPassForward,
        label if label.starts_with("shadow_") => Stage::RenderPassShadow,
        _ => Stage::RenderPassOther,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn pool_reuse_keeps_submission_totals_and_last_capacity_separate() {
        use encoder_pool::Sample;
        assert!(CaptureOptions::default().vk_pool_reuse.is_none());
        assert!(capture(|| {}).1.vk_pool_reuse.is_none());
        let mut trace = VkPoolReuse::default();
        trace.record(Submission::Urp, Sample { calls: 1, empty: 1, ..Default::default() });
        trace.record(Submission::Render2d, Sample { calls: 1, smaller_available: 1, chosen_free: 6, lifo_free: 7, hits: 1, ..Default::default() });
        trace.record(Submission::Urp, Sample { calls: 1, larger_available: 1, chosen_free: 9, lifo_free: 4, hits: 1, ..Default::default() });
        trace.record(Submission::Urp, Sample::default());
        let (u, d) = (trace.urp, trace.render_2d);
        assert_eq!((u.calls, u.hits, u.empty, u.larger_available, u.smaller_available, u.chosen_free, u.lifo_free), (2, 1, 1, 1, 0, 9, 4));
        assert_eq!((d.calls, d.hits, d.empty, d.larger_available, d.smaller_available, d.chosen_free, d.lifo_free), (1, 1, 0, 0, 1, 6, 7));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn forward_prewarm_options_are_local_to_the_capture() {
        let options = CaptureOptions { prewarm_visible_forward: true, join_at_forward: true, ..Default::default() };
        capture_with_options(options, || {
            assert!(wants_forward_prewarm() && join_at_forward());
            capture(|| assert!(!wants_forward_prewarm() && !join_at_forward()));
            assert!(wants_forward_prewarm() && join_at_forward());
        });
        assert!(!wants_forward_prewarm() && !join_at_forward());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn finish_trace_groups_submission_totals_and_passes() {
        use finish_trace::Stage;
        let (_, urp) = finish_trace::capture(FinishTraceMode::Full, classify_finish_pass, || {
            let _shadow = finish_trace::Scope::render_pass(Some("shadow_local_pass[0]"));
            let _forward = finish_trace::Scope::render_pass(Some("forward_pbr_pass"));
        });
        let (_, render_2d) = finish_trace::capture(FinishTraceMode::Full, classify_finish_pass, || {
            finish_trace::measure(Stage::CoreReplay, || {});
        });
        let mut trace = FinishTrace::default();
        trace.record(Submission::Urp, 10, 20, urp.clone());
        trace.record(Submission::Render2d, 21, 22, render_2d);
        trace.record(Submission::Urp, 23, 30, urp);
        let urp = trace.urp.unwrap();
        assert_eq!((urp.start_ns, urp.end_ns, urp.totals.calls, urp.totals.wall_ns), (10, 30, 2, 17));
        assert_eq!(urp.stages().map(|(name, total)| (name, total.calls)).collect::<Vec<_>>(),
            [("render_pass_shadow", 2), ("render_pass_forward", 2)]);
        let render_2d = trace.render_2d.unwrap();
        assert_eq!((render_2d.totals.calls, render_2d.totals.wall_ns), (1, 1));
        assert_eq!(render_2d.stages().map(|(name, total)| (name, total.calls)).collect::<Vec<_>>(), [("core_replay", 1)]);
    }

    #[test]
    fn nested_phases_are_exclusive_and_restore_prior_phase() {
        let start = Instant::now();
        let mut active = Active { phase: Phase::Other, since: start, timings: Timings::default(), last_submission: None, options: CaptureOptions::default() };
        let at = |ms| start + Duration::from_millis(ms);
        active.switch(Phase::Composition, at(1));
        active.switch(Phase::UrpEncode, at(3));
        active.switch(Phase::Composition, at(7));
        active.switch(Phase::Other, at(10));
        active.switch(Phase::Other, at(11));
        let times = active.timings.durations;
        assert_eq!(times[Phase::Composition as usize], Duration::from_millis(5));
        assert_eq!(times[Phase::UrpEncode as usize], Duration::from_millis(4));
        assert_eq!(times[Phase::Other as usize], Duration::from_millis(2));
        assert_eq!(times.into_iter().sum::<Duration>(), Duration::from_millis(11));
        assert!(Phase::QueueSubmit.enter().0.is_none());
        let (_, outer) = capture(|| {
            let _composition = Phase::Composition.enter();
            let (_, inner) = capture(|| { let _submit = Phase::QueueSubmit.enter(); });
            assert_eq!(inner.render_submissions, 1);
            let _submit = Phase::QueueSubmit.enter();
        });
        assert_eq!(outer.render_submissions, 1);
        assert!(Phase::QueueSubmit.enter().0.is_none());
    }

    #[test]
    fn details_preserve_parent_phase_totals() {
        let start = Instant::now();
        let mut active = Active { phase: Phase::PresentationPrepare, since: start, timings: Timings::default(), last_submission: None, options: CaptureOptions::default() };
        for (ms, phase) in [
            (1, Phase::PresentationAssetSync), (3, Phase::PresentationParticles), (6, Phase::UrpEncode),
            (7, Phase::UrpForwardPsoCreate), (9, Phase::UrpEncode), (10, Phase::UrpEncoderFinish),
            (14, Phase::UrpQueueSubmit), (15, Phase::Render2dEncoderFinish), (17, Phase::Render2dQueueSubmit), (20, Phase::Other),
        ] {
            active.switch(phase, start + Duration::from_millis(ms));
        }
        let phases = active.timings.phases().collect::<std::collections::HashMap<_, _>>();
        let ms = |name| phases[name].as_millis();
        assert_eq!(ms("presentation_prepare_ms"), 6);
        assert_eq!(ms("presentation_asset_sync_ms"), 2);
        assert_eq!(ms("presentation_particles_ms"), 3);
        assert_eq!(ms("urp_encode_ms"), 4);
        assert_eq!(ms("urp_forward_pso_create_ms"), 2);
        assert_eq!(ms("encoder_finish_ms"), ms("urp_encoder_finish_ms") + ms("render_2d_encoder_finish_ms"));
        assert_eq!(ms("queue_submit_ms"), ms("urp_queue_submit_ms") + ms("render_2d_queue_submit_ms"));
        assert_eq!(PHASES.iter().map(|(_, name)| ms(*name)).sum::<u128>(), 20);
    }

    #[test]
    fn details_count_capture_events_once() {
        let parent = Phase::PresentationPrepare.enter();
        assert!(!parent.enter_detail(Phase::PresentationAssetSync).is_active());
        let (_, timings) = capture(|| {
            Phase::UrpForwardPsoCreate.measure(|| {});
            Phase::UrpQueueSubmit.measure(|| {});
            Phase::Render2dQueueSubmit.measure(|| {});
            record_urp_transient_allocations(3);
            record_urp_transient_allocations(2);
        });
        assert_eq!(timings.render_submissions, 2);
        assert_eq!(timings.urp_forward_pso_creations, 1);
        assert_eq!(timings.urp_transient_texture_allocations, 5);
    }
}
