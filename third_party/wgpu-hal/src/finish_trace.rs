//! Thread-local diagnostic counters for one native command encoder finish.
//! Stage counters include nested scopes. Cycle counts use the current thread's
//! Windows counter and can be unavailable for any sample.

#[derive(Clone, Copy, Debug)]
pub enum Stage {
    EncoderLookup,
    EncoderDataLock,
    SnatchLock,
    CoreReplay,
    CommandBufferPublish,
    RenderPassShadow,
    RenderPassForward,
    RenderPassOther,
    RenderPassSetup,
    RenderPassCommands,
    RenderPassFinalize,
    ComputePass,
    VkCommandBufferAllocate,
    VkCommandBufferBegin,
    VkCommandBufferEnd,
    VkRenderPassBegin,
    VkRenderPassEnd,
    VkRenderPassCacheLock,
    VkRenderPassCacheLookup,
    VkRenderPassCacheMiss,
    VkFramebufferCacheLookup,
    VkFramebufferCacheMiss,
}

#[inline]
pub fn measure<T>(stage: Stage, work: impl FnOnce() -> T) -> T {
    let _scope = Scope::enter(stage);
    work()
}

#[cfg(not(all(feature = "finish-trace", not(target_arch = "wasm32"))))]
#[inline]
pub fn measure_vk_begin<T>(_: u64, _: usize, _: usize, work: impl FnOnce() -> T) -> T {
    work()
}

#[cfg(not(all(feature = "finish-trace", not(target_arch = "wasm32"))))]
#[inline]
pub fn record_render_pre_pass(_: bool, _: bool) {}

#[cfg(all(feature = "finish-trace", not(target_arch = "wasm32")))]
pub use native::{capture, measure_vk_begin, record_render_pre_pass, BeginTimes, Capture, Mode, RenderPrePassTotals, Scope, Totals, VkBeginTotals};

#[cfg(not(all(feature = "finish-trace", not(target_arch = "wasm32"))))]
#[derive(Debug)]
pub struct Scope;

#[cfg(not(all(feature = "finish-trace", not(target_arch = "wasm32"))))]
impl Scope {
    #[inline]
    pub fn enter(_: Stage) -> Self {
        Self
    }

    #[inline]
    pub fn render_pass(_: Option<&str>) -> Self {
        Self
    }
}

impl Scope {
    #[inline]
    pub fn stop(self) {}
}

#[cfg(all(feature = "finish-trace", not(target_arch = "wasm32")))]
mod native {
    use super::Stage;
    use core::{cell::{Cell, RefCell}, marker::PhantomData};
    use std::time::Instant;

    const MODE_OFF: u8 = 0;
    const MODE_FULL: u8 = 1;
    const MODE_BEGIN: u8 = 2;

    fn samples_cycles(stage: Stage) -> bool {
        matches!(
            stage,
            Stage::CoreReplay
                | Stage::RenderPassShadow
                | Stage::RenderPassForward
                | Stage::RenderPassOther
                | Stage::RenderPassSetup
                | Stage::RenderPassCommands
                | Stage::RenderPassFinalize
                | Stage::ComputePass
                | Stage::VkCommandBufferAllocate
                | Stage::VkCommandBufferBegin
        )
    }

    const STAGES: [(Stage, &str); Stage::VkFramebufferCacheMiss as usize + 1] = [
        (Stage::EncoderLookup, "encoder_lookup"),
        (Stage::EncoderDataLock, "encoder_data_lock"),
        (Stage::SnatchLock, "snatch_lock"),
        (Stage::CoreReplay, "core_replay"),
        (Stage::CommandBufferPublish, "command_buffer_publish"),
        (Stage::RenderPassShadow, "render_pass_shadow"),
        (Stage::RenderPassForward, "render_pass_forward"),
        (Stage::RenderPassOther, "render_pass_other"),
        (Stage::RenderPassSetup, "render_pass_setup"),
        (Stage::RenderPassCommands, "render_pass_commands"),
        (Stage::RenderPassFinalize, "render_pass_finalize"),
        (Stage::ComputePass, "compute_pass"),
        (Stage::VkCommandBufferAllocate, "vk_command_buffer_allocate"),
        (Stage::VkCommandBufferBegin, "vk_command_buffer_begin"),
        (Stage::VkCommandBufferEnd, "vk_command_buffer_end"),
        (Stage::VkRenderPassBegin, "vk_render_pass_begin"),
        (Stage::VkRenderPassEnd, "vk_render_pass_end"),
        (Stage::VkRenderPassCacheLock, "vk_render_pass_cache_lock"),
        (Stage::VkRenderPassCacheLookup, "vk_render_pass_cache_lookup"),
        (Stage::VkRenderPassCacheMiss, "vk_render_pass_cache_miss"),
        (Stage::VkFramebufferCacheLookup, "vk_framebuffer_cache_lookup"),
        (Stage::VkFramebufferCacheMiss, "vk_framebuffer_cache_miss"),
    ];

    #[derive(Clone, Copy, Debug, Default)]
    pub struct Totals {
        pub calls: u32,
        pub wall_ns: u64,
        pub thread_cycles: Option<u64>,
    }

    impl Totals {
        pub fn add(&mut self, other: Self) {
            if other.calls == 0 {
                return;
            }
            self.thread_cycles = if self.calls == 0 {
                other.thread_cycles
            } else {
                self.thread_cycles.zip(other.thread_cycles).map(|(a, b)| a + b)
            };
            self.calls += other.calls;
            self.wall_ns += other.wall_ns;
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Mode {
        Full,
        Outer,
        Begin,
    }

    #[derive(Clone, Copy, Debug, Default)]
    pub struct BeginTimes {
        pub calls: u32,
        pub wall_ns: u64,
        pub max_wall_ns: u64,
    }

    impl BeginTimes {
        fn add(&mut self, other: Self) {
            self.calls += other.calls;
            self.wall_ns += other.wall_ns;
            self.max_wall_ns = self.max_wall_ns.max(other.max_wall_ns);
        }
    }

    #[derive(Clone, Copy, Debug, Default)]
    pub struct VkBeginTotals {
        pub total: BeginTimes,
        pub first_free_count: usize,
        pub refill_calls: u32,
        pub from_refill: BeginTimes,
        pub already_free: BeginTimes,
        pub unclassified: BeginTimes,
    }

    impl VkBeginTotals {
        fn add(&mut self, other: Self) {
            self.total.add(other.total);
            self.refill_calls += other.refill_calls;
            self.from_refill.add(other.from_refill);
            self.already_free.add(other.already_free);
            self.unclassified.add(other.unclassified);
        }
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct RenderPrePassTotals {
        pub calls: u64,
        pub empty_barrier_pairs: u64,
        pub empty: u64,
    }

    #[derive(Clone, Debug, Default)]
    pub struct Capture {
        pub thread_id: Option<u32>,
        pub thread_cycles: Option<u64>,
        pub vk_begin: Option<VkBeginTotals>,
        pub render_pre_pass: RenderPrePassTotals,
        stages: [Totals; STAGES.len()],
    }

    impl Capture {
        pub fn stages(&self) -> impl Iterator<Item = (&'static str, Totals)> + '_ {
            STAGES.iter().filter_map(|&(stage, name)| {
                let sample = self.stages[stage as usize];
                (sample.calls != 0).then_some((name, sample))
            })
        }

        pub fn add_details(&mut self, other: &Self) {
            for (total, sample) in self.stages.iter_mut().zip(other.stages) {
                total.add(sample);
            }
            if let Some(sample) = other.vk_begin {
                if let Some(total) = self.vk_begin.as_mut() {
                    total.add(sample);
                } else {
                    self.vk_begin = Some(sample);
                }
            }
            self.render_pre_pass.calls += other.render_pre_pass.calls;
            self.render_pre_pass.empty_barrier_pairs += other.render_pre_pass.empty_barrier_pairs;
            self.render_pre_pass.empty += other.render_pre_pass.empty;
        }
    }

    #[derive(Clone, Copy)]
    enum BufferSource {
        FromRefill,
        AlreadyFree,
        Unclassified,
    }

    struct Active {
        classify_render_pass: fn(Option<&str>) -> Stage,
        capture: Capture,
        last_begin: Option<(u64, usize, BufferSource)>,
    }

    impl Active {
        fn record_vk_begin(&mut self, pool: u64, free_before: usize, free_after: usize, wall_ns: u64) {
            // The free list is LIFO. Carry provenance only along an uninterrupted
            // sequence of pops from the same native command pool in this finish.
            let source = if free_before == 0 {
                BufferSource::FromRefill
            } else {
                match self.last_begin {
                    None => BufferSource::AlreadyFree,
                    Some((last_pool, remaining, source)) if last_pool == pool && remaining == free_before => source,
                    _ => BufferSource::Unclassified,
                }
            };
            self.last_begin = Some((pool, free_after, source));
            let begin = self.capture.vk_begin.get_or_insert_with(|| VkBeginTotals { first_free_count: free_before, ..Default::default() });
            let sample = BeginTimes { calls: 1, wall_ns, max_wall_ns: wall_ns };
            begin.refill_calls += u32::from(free_before == 0);
            begin.total.add(sample);
            match source {
                BufferSource::FromRefill => begin.from_refill.add(sample),
                BufferSource::AlreadyFree => begin.already_free.add(sample),
                BufferSource::Unclassified => begin.unclassified.add(sample),
            }
        }
    }

    std::thread_local! {
        static MODE: Cell<u8> = const { Cell::new(MODE_OFF) };
        static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
    }

    /// Captures scopes on the calling thread and restores any enclosing capture.
    pub fn capture<T>(mode: Mode, classify_render_pass: fn(Option<&str>) -> Stage, work: impl FnOnce() -> T) -> (T, Capture) {
        struct Restore(Option<Active>, u8);
        impl Drop for Restore {
            fn drop(&mut self) {
                MODE.set(self.1);
                ACTIVE.with(|slot| slot.replace(self.0.take()));
            }
        }
        let next_mode = match mode {
            Mode::Outer => MODE_OFF,
            Mode::Full => MODE_FULL,
            Mode::Begin => MODE_BEGIN,
        };
        let prev_mode = MODE.replace(next_mode);
        let active = (mode != Mode::Outer).then(|| Active { classify_render_pass, capture: Capture::default(), last_begin: None });
        let _restore = Restore(ACTIVE.with(|slot| slot.replace(active)), prev_mode);
        let thread_id = thread_counters::id();
        let cycle_start = thread_counters::cycles();
        let result = work();
        let thread_cycles = cycle_delta(cycle_start);
        let mut capture = ACTIVE.with(|slot| slot.take().map_or_else(Capture::default, |active| active.capture));
        capture.thread_id = thread_id;
        capture.thread_cycles = thread_cycles;
        (result, capture)
    }

    fn cycle_delta(start: Option<u64>) -> Option<u64> {
        start.and_then(|start| thread_counters::cycles()?.checked_sub(start))
    }

    #[derive(Debug)]
    #[must_use]
    pub struct Scope(Option<(Stage, Option<u64>, Instant)>, PhantomData<*const ()>);

    impl Scope {
        #[inline]
        fn stage(stage: Stage) -> (Stage, Option<u64>, Instant) {
            let cycles = samples_cycles(stage).then(thread_counters::cycles).flatten();
            (stage, cycles, Instant::now())
        }

        #[inline]
        pub fn enter(stage: Stage) -> Self {
            if MODE.get() != MODE_FULL {
                return Self(None, PhantomData);
            }
            Self(Some(Self::stage(stage)), PhantomData)
        }

        #[inline]
        pub fn render_pass(label: Option<&str>) -> Self {
            if MODE.get() != MODE_FULL {
                return Self(None, PhantomData);
            }
            let classify = ACTIVE.with_borrow(|slot| slot.as_ref().map(|active| active.classify_render_pass));
            Self(classify.map(|classify| Self::stage(classify(label))), PhantomData)
        }
    }

    #[inline]
    pub fn measure_vk_begin<T>(pool: u64, free_before: usize, free_after: usize, work: impl FnOnce() -> T) -> T {
        match MODE.get() {
            MODE_OFF => work(),
            MODE_BEGIN => {
                let start = Instant::now();
                let result = work();
                let wall_ns = start.elapsed().as_nanos() as u64;
                ACTIVE.with_borrow_mut(|slot| {
                    if let Some(active) = slot { active.record_vk_begin(pool, free_before, free_after, wall_ns); }
                });
                result
            }
            _ => {
                let _scope = Scope(Some(Scope::stage(Stage::VkCommandBufferBegin)), PhantomData);
                work()
            }
        }
    }

    /// Records a render pre-pass in the active full capture without sampling time.
    #[inline]
    pub fn record_render_pre_pass(empty_barrier_pair: bool, no_extra_work: bool) {
        if MODE.get() != MODE_FULL {
            return;
        }
        ACTIVE.with_borrow_mut(|slot| {
            if let Some(active) = slot.as_mut() {
                let totals = &mut active.capture.render_pre_pass;
                totals.calls += 1;
                totals.empty_barrier_pairs += u64::from(empty_barrier_pair);
                totals.empty += u64::from(empty_barrier_pair && no_extra_work);
            }
        });
    }

    impl Drop for Scope {
        fn drop(&mut self) {
            if let Some((stage, cycles, start)) = self.0 {
                let wall_ns = start.elapsed().as_nanos() as u64;
                let thread_cycles = cycle_delta(cycles);
                ACTIVE.with_borrow_mut(|slot| {
                    if let Some(active) = slot {
                        active.capture.stages[stage as usize].add(Totals { calls: 1, wall_ns, thread_cycles });
                    }
                });
            }
        }
    }

    #[cfg(windows)]
    mod thread_counters {
        use core::ffi::c_void;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThread() -> *mut c_void;
            fn GetCurrentThreadId() -> u32;
            fn QueryThreadCycleTime(thread: *mut c_void, cycles: *mut u64) -> i32;
        }

        pub fn id() -> Option<u32> {
            // This function always returns the ID of the calling thread.
            Some(unsafe { GetCurrentThreadId() })
        }

        pub fn cycles() -> Option<u64> {
            let mut count = 0;
            // The current thread pseudo-handle remains valid and count is writable.
            (unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut count) } != 0).then_some(count)
        }
    }

    #[cfg(not(windows))]
    mod thread_counters {
        pub fn id() -> Option<u32> {
            None
        }

        pub fn cycles() -> Option<u64> {
            None
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn scopes_record_only_in_the_active_capture() {
            let disabled = Scope::enter(Stage::CoreReplay);
            assert!(disabled.0.is_none());
            let (_, outer) = capture(Mode::Full, |_| Stage::RenderPassOther, || {
                let _scope = Scope::enter(Stage::CoreReplay);
                let (_, inner) = capture(Mode::Full, |_| Stage::RenderPassForward, || {
                    let _pass = Scope::render_pass(Some("label"));
                });
                assert_eq!(inner.stages().map(|(name, total)| (name, total.calls)).collect::<alloc::vec::Vec<_>>(), [("render_pass_forward", 1)]);
                let _pass = Scope::render_pass(None);
            });
            assert_eq!(outer.stages().map(|(name, total)| (name, total.calls)).collect::<alloc::vec::Vec<_>>(), [("core_replay", 1), ("render_pass_other", 1)]);
            assert!(Scope::enter(Stage::CoreReplay).0.is_none());
        }

        #[test]
        fn missing_cycles_invalidate_only_measured_totals() {
            let mut total = Totals::default();
            total.add(Totals { calls: 1, wall_ns: 10, thread_cycles: Some(25) });
            total.add(Totals::default());
            assert_eq!(total.thread_cycles, Some(25));
            total.add(Totals { calls: 1, wall_ns: 20, thread_cycles: None });
            total.add(Totals { calls: 1, wall_ns: 30, thread_cycles: Some(55) });
            assert_eq!((total.calls, total.wall_ns, total.thread_cycles), (3, 60, None));
        }

        #[test]
        fn modes_record_separate_detail_and_restore_after_unwind() {
            fn classify(_: Option<&str>) -> Stage { Stage::RenderPassOther }
            let (_, full) = capture(Mode::Full, classify, || {
                let (_, outer) = capture(Mode::Outer, classify, || {
                    assert!(Scope::enter(Stage::CoreReplay).0.is_none());
                    let value = measure_vk_begin(1, 0, 15, || 7);
                    assert_eq!(value, 7);
                });
                assert!(outer.stages().next().is_none() && outer.vk_begin.is_none());
                let unwind = std::panic::catch_unwind(|| {
                    capture(Mode::Begin, classify, || measure_vk_begin(1, 0, 15, || panic!("stop")));
                });
                assert!(unwind.is_err());
                measure_vk_begin(1, 0, 15, || {});
            });
            assert!(full.vk_begin.is_none());
            assert_eq!(full.stages().map(|(name, totals)| (name, totals.calls)).collect::<alloc::vec::Vec<_>>(), [("vk_command_buffer_begin", 1)]);
            assert!(Scope::enter(Stage::CoreReplay).0.is_none());
        }

        #[test]
        fn render_pre_pass_counts_empty_barriers_and_empty_work_separately() {
            let (_, full) = capture(Mode::Full, |_| Stage::RenderPassOther, || {
                record_render_pre_pass(false, false);
                record_render_pre_pass(false, true);
                record_render_pre_pass(true, false);
                record_render_pre_pass(true, false);
                record_render_pre_pass(true, true);
            });
            assert_eq!(full.render_pre_pass, RenderPrePassTotals { calls: 5, empty_barrier_pairs: 3, empty: 1 });
            assert!(full.stages().next().is_none() && full.vk_begin.is_none());
        }

        #[test]
        fn render_pre_pass_counts_are_isolated_by_mode_and_nested_capture() {
            record_render_pre_pass(true, true);
            fn classify(_: Option<&str>) -> Stage { Stage::RenderPassOther }
            let (_, full) = capture(Mode::Full, classify, || {
                record_render_pre_pass(false, true);
                for mode in [Mode::Begin, Mode::Outer] {
                    let (_, inner) = capture(mode, classify, || record_render_pre_pass(true, true));
                    assert_eq!(inner.render_pre_pass, RenderPrePassTotals::default());
                }
                let (_, inner) = capture(Mode::Full, classify, || record_render_pre_pass(true, false));
                assert_eq!(inner.render_pre_pass, RenderPrePassTotals { calls: 1, empty_barrier_pairs: 1, empty: 0 });
                let unwind = std::panic::catch_unwind(|| {
                    capture(Mode::Full, classify, || {
                        record_render_pre_pass(true, true);
                        panic!("stop");
                    });
                });
                assert!(unwind.is_err());
                record_render_pre_pass(true, true);
            });
            assert_eq!(full.render_pre_pass, RenderPrePassTotals { calls: 2, empty_barrier_pairs: 1, empty: 1 });
        }

        #[test]
        fn render_pre_pass_details_merge_adds_each_counter() {
            let (_, mut first) = capture(Mode::Full, |_| Stage::RenderPassOther, || record_render_pre_pass(true, true));
            let (_, second) = capture(Mode::Full, |_| Stage::RenderPassOther, || {
                record_render_pre_pass(false, true);
                record_render_pre_pass(true, false);
            });
            first.add_details(&Capture::default());
            first.add_details(&second);
            assert_eq!(first.render_pre_pass, RenderPrePassTotals { calls: 3, empty_barrier_pairs: 2, empty: 1 });
            assert_eq!(second.render_pre_pass, RenderPrePassTotals { calls: 2, empty_barrier_pairs: 1, empty: 0 });
        }

        #[test]
        fn begin_tracks_refills_and_marks_discontinuous_provenance() {
            let (_, capture) = capture(Mode::Begin, |_| Stage::RenderPassOther, || {
                assert!(Scope::enter(Stage::CoreReplay).0.is_none());
                assert!(Scope::render_pass(None).0.is_none());
                measure_vk_begin(1, 1, 0, || {});
                measure_vk_begin(1, 0, 15, || {});
                measure_vk_begin(1, 15, 14, || {});
                measure_vk_begin(2, 15, 14, || {});
                measure_vk_begin(1, 14, 13, || {});
                measure_vk_begin(1, 0, 15, || {});
            });
            assert!(capture.stages().next().is_none());
            let stats = capture.vk_begin.unwrap();
            assert_eq!((stats.total.calls, stats.first_free_count, stats.refill_calls), (6, 1, 2));
            assert_eq!((stats.already_free.calls, stats.from_refill.calls, stats.unclassified.calls), (1, 3, 2));
            assert_eq!(stats.total.wall_ns, stats.already_free.wall_ns + stats.from_refill.wall_ns + stats.unclassified.wall_ns);
            assert_eq!(stats.total.max_wall_ns, stats.already_free.max_wall_ns.max(stats.from_refill.max_wall_ns).max(stats.unclassified.max_wall_ns));
        }

        #[test]
        fn begin_details_merge_preserves_initial_free_count_and_maximum() {
            let first = BeginTimes { calls: 1, wall_ns: 10, max_wall_ns: 10 };
            let second = BeginTimes { calls: 2, wall_ns: 70, max_wall_ns: 55 };
            let mut left = Capture { vk_begin: Some(VkBeginTotals { total: first, first_free_count: 5, already_free: first, ..Default::default() }), ..Default::default() };
            let right = Capture { vk_begin: Some(VkBeginTotals { total: second, refill_calls: 1, from_refill: second, ..Default::default() }), ..Default::default() };
            left.add_details(&right);
            let stats = left.vk_begin.unwrap();
            assert_eq!((stats.total.calls, stats.total.wall_ns, stats.total.max_wall_ns), (3, 80, 55));
            assert_eq!((stats.first_free_count, stats.refill_calls, stats.already_free.calls, stats.from_refill.calls), (5, 1, 1, 2));
        }
    }
}
