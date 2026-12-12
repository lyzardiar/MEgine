//! Unified multi-threaded task pools wrapping `bevy_tasks` + per-frame `FrameArena`.
//!
//! By wrapping `bevy_tasks::{ComputeTaskPool, IoTaskPool, AsyncComputeTaskPool}` directly,
//! MEngine v2 guarantees a single shared thread-pool topology across ECS scheduling,
//! transform propagation, culling, and asset cooking — zero dual-pool core contention.

use bevy_tasks::{AsyncComputeTaskPool, ComputeTaskPool, IoTaskPool, Task, TaskPoolBuilder};
pub use bevy_tasks::{ConditionalSend, ConditionalSendFuture};
use bumpalo::Bump;
use std::future::Future;

#[derive(Clone, Copy, Debug)]
pub struct TaskPoolConfig {
    pub compute_threads: usize,
    pub io_threads: usize,
    pub async_compute_threads: usize,
}

impl Default for TaskPoolConfig {
    #[cfg(target_arch = "wasm32")]
    fn default() -> Self { Self { compute_threads: 1, io_threads: 1, async_compute_threads: 1 } }

    #[cfg(not(target_arch = "wasm32"))]
    fn default() -> Self {
        let total = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let compute = total.saturating_sub(2).max(1);
        let io = (total / 4).clamp(2, 6);
        let async_compute = (total / 4).clamp(1, 4);
        Self {
            compute_threads: compute,
            io_threads: io,
            async_compute_threads: async_compute,
        }
    }
}

/// Idempotently initialize the global compute, IO, and async-compute task pools.
pub fn init_task_pools(config: TaskPoolConfig) {
    ComputeTaskPool::get_or_init(|| {
        TaskPoolBuilder::new()
            .num_threads(config.compute_threads)
            .thread_name("me-compute".to_owned())
            .build()
    });
    IoTaskPool::get_or_init(|| {
        TaskPoolBuilder::new()
            .num_threads(config.io_threads)
            .thread_name("me-io".to_owned())
            .build()
    });
    AsyncComputeTaskPool::get_or_init(|| {
        TaskPoolBuilder::new()
            .num_threads(config.async_compute_threads)
            .thread_name("me-async".to_owned())
            .build()
    });
}

#[inline]
pub fn compute_pool() -> &'static ComputeTaskPool {
    if let Some(pool) = ComputeTaskPool::try_get() { return pool; }
    init_task_pools(TaskPoolConfig::default());
    ComputeTaskPool::get()
}

#[inline]
pub fn io_pool() -> &'static IoTaskPool {
    init_task_pools(TaskPoolConfig::default());
    IoTaskPool::get()
}

#[inline]
pub fn async_compute_pool() -> &'static AsyncComputeTaskPool {
    init_task_pools(TaskPoolConfig::default());
    AsyncComputeTaskPool::get()
}

/// Parallel mutable chunk iteration executed on the shared `ComputeTaskPool`.
pub fn par_chunks_mut<T, F>(slice: &mut [T], chunk_size: usize, f: F)
where
    T: Send,
    F: Fn(&mut [T]) + Send + Sync,
{
    if slice.is_empty() {
        return;
    }
    let chunk_size = chunk_size.max(1);
    #[cfg(target_arch = "wasm32")]
    for chunk in slice.chunks_mut(chunk_size) { f(chunk); }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if slice.len() <= chunk_size {
            f(slice);
            return;
        }
        compute_pool().scope(|scope| {
            for chunk in slice.chunks_mut(chunk_size) {
                let f_ref = &f;
                scope.spawn(async move { f_ref(chunk); });
            }
        });
    }
}

/// Spawn a background IO/cooking task onto `IoTaskPool`.
#[inline]
pub fn spawn_io<T: Send + 'static>(fut: impl Future<Output = T> + Send + 'static) -> Task<T> {
    spawn_platform_io(fut)
}

/// Schedule native IO on the pool and browser futures on the JS event loop.
#[inline]
pub fn spawn_platform_io<T: ConditionalSend + 'static>(fut: impl ConditionalSendFuture<Output = T> + 'static) -> Task<T> {
    #[cfg(not(target_arch = "wasm32"))]
    { io_pool().spawn(fut) }
    #[cfg(target_arch = "wasm32")]
    { io_pool().spawn_local(fut) }
}

/// Block the current thread on a single future (helper for synchronous CLI / test boundaries).
#[inline]
pub fn block_on<T>(fut: impl Future<Output = T>) -> T {
    bevy_tasks::block_on(fut)
}

/// Per-frame linear bump allocator (`reset()` at frame boundary, zero per-object `malloc`).
pub struct FrameArena {
    bump: Bump,
}

impl Default for FrameArena {
    fn default() -> Self {
        Self::with_capacity(256 * 1024)
    }
}

impl FrameArena {
    pub fn with_capacity(bytes: usize) -> Self {
        Self {
            bump: Bump::with_capacity(bytes),
        }
    }

    #[inline]
    pub fn reset(&mut self) {
        self.bump.reset();
    }

    #[inline]
    pub fn allocated_bytes(&self) -> usize {
        self.bump.allocated_bytes()
    }

    #[inline]
    pub fn alloc_slice_copy<T: Copy>(&self, src: &[T]) -> &mut [T] {
        self.bump.alloc_slice_copy(src)
    }

    #[inline]
    pub fn alloc_slice_fill_iter<T, I>(&self, iter: I) -> &mut [T]
    where
        I: IntoIterator<Item = T>,
        I::IntoIter: ExactSizeIterator,
    {
        self.bump.alloc_slice_fill_iter(iter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn platform_io_uses_native_pool() {
        let caller = std::thread::current().id();
        let worker = block_on(spawn_platform_io(async { std::thread::current().id() }));
        assert_ne!(worker, caller);
    }

    #[test]
    fn par_chunks_mut_updates_all_elements() {
        let mut data: Vec<u32> = (0..10_000).collect();
        par_chunks_mut(&mut data, 512, |chunk| {
            for v in chunk.iter_mut() {
                *v = v.wrapping_mul(3).wrapping_add(1);
            }
        });
        assert_eq!(data[0], 1);
        assert_eq!(data[9999], 9999 * 3 + 1);
    }

    #[test]
    fn frame_arena_resets_cleanly() {
        let mut arena = FrameArena::with_capacity(4096);
        let slice = arena.alloc_slice_copy(&[1u32, 2, 3, 4]);
        assert_eq!(slice, &[1, 2, 3, 4]);
        arena.reset();
        assert!(arena.allocated_bytes() >= 4096);
    }
}
