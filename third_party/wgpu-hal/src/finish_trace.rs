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

#[cfg(all(feature = "finish-trace", not(target_arch = "wasm32")))]
pub use native::{capture, Capture, Scope, Totals};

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
    use core::{cell::RefCell, marker::PhantomData};
    use std::time::Instant;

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

    #[derive(Clone, Debug, Default)]
    pub struct Capture {
        pub thread_id: Option<u32>,
        pub thread_cycles: Option<u64>,
        stages: [Totals; STAGES.len()],
    }

    impl Capture {
        pub fn stages(&self) -> impl Iterator<Item = (&'static str, Totals)> + '_ {
            STAGES.iter().filter_map(|&(stage, name)| {
                let sample = self.stages[stage as usize];
                (sample.calls != 0).then_some((name, sample))
            })
        }

        pub fn add_stages(&mut self, other: &Self) {
            for (total, sample) in self.stages.iter_mut().zip(other.stages) {
                total.add(sample);
            }
        }
    }

    struct Active {
        classify_render_pass: fn(Option<&str>) -> Stage,
        capture: Capture,
    }

    std::thread_local! {
        static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
    }

    /// Captures scopes on the calling thread and restores any enclosing capture.
    pub fn capture<T>(classify_render_pass: fn(Option<&str>) -> Stage, work: impl FnOnce() -> T) -> (T, Capture) {
        struct Restore(Option<Active>);
        impl Drop for Restore {
            fn drop(&mut self) {
                ACTIVE.with(|slot| slot.replace(self.0.take()));
            }
        }
        let _restore = Restore(ACTIVE.with(|slot| slot.replace(Some(Active { classify_render_pass, capture: Capture::default() }))));
        let thread_id = thread_counters::id();
        let cycle_start = thread_counters::cycles();
        let result = work();
        let thread_cycles = cycle_delta(cycle_start);
        let mut capture = ACTIVE.with(|slot| slot.take().expect("finish trace is active").capture);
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
        pub fn enter(stage: Stage) -> Self {
            let active = ACTIVE.with_borrow(Option::is_some);
            Self(active.then(|| (stage, thread_counters::cycles(), Instant::now())), PhantomData)
        }

        #[inline]
        pub fn render_pass(label: Option<&str>) -> Self {
            let classify = ACTIVE.with_borrow(|slot| slot.as_ref().map(|active| active.classify_render_pass));
            Self(classify.map(|classify| (classify(label), thread_counters::cycles(), Instant::now())), PhantomData)
        }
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
            let (_, outer) = capture(|_| Stage::RenderPassOther, || {
                let _scope = Scope::enter(Stage::CoreReplay);
                let (_, inner) = capture(|_| Stage::RenderPassForward, || {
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
    }
}
